//! Images: reading PNG sizes, converting other formats with tools the system
//! already has, and the Kitty graphics protocol commands that draw them.
//!
//! The terminal decodes PNG itself, so no image decoder is needed here.

use std::collections::hash_map::DefaultHasher;
use std::fmt::Write as _;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::UNIX_EPOCH;

const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";
const MAX_BYTES: u64 = 24 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct ImageInfo {
    /// A PNG file: the original, or a converted copy in the cache.
    pub png: PathBuf,
    pub width: u32,
    pub height: u32,
    /// Changes when the source file changes, so a stale copy is never shown.
    pub key: u64,
}

pub fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || &bytes[..8] != PNG_MAGIC || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    if w == 0 || h == 0 { None } else { Some((w, h)) }
}

pub fn cache_dir(app: &str) -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_CACHE_HOME").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir).join(app);
    }
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    if cfg!(target_os = "macos") { home.join("Library/Caches").join(app) } else { home.join(".cache").join(app) }
}

fn read_head(path: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut buf = vec![0u8; 32];
    let mut f = std::fs::File::open(path).ok()?;
    let n = f.read(&mut buf).ok()?;
    buf.truncate(n);
    Some(buf)
}

/// Prepares a local image for display. Anything that is not a PNG is
/// converted once and cached.
pub fn load(path: &Path, app: &str) -> Result<ImageInfo, String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("not a file".into());
    }
    if meta.len() > MAX_BYTES {
        return Err("image is too large to show".into());
    }
    let mtime = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0);
    let mut hasher = DefaultHasher::new();
    (path, meta.len(), mtime).hash(&mut hasher);
    let key = hasher.finish();

    let head = read_head(path).ok_or("cannot read the file")?;
    if let Some((width, height)) = png_size(&head) {
        return Ok(ImageInfo { png: path.to_path_buf(), width, height, key });
    }

    let dir = cache_dir(app).join("images");
    let cached = dir.join(format!("{key:016x}.png"));
    if let Some((width, height)) = read_head(&cached).and_then(|h| png_size(&h)) {
        return Ok(ImageInfo { png: cached, width, height, key });
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    convert(path, &cached)?;
    let (width, height) =
        read_head(&cached).and_then(|h| png_size(&h)).ok_or("no tool on this system could convert the image")?;
    Ok(ImageInfo { png: cached, width, height, key })
}

fn run(cmd: &mut Command) -> bool {
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

/// Converts with whatever the system offers: `sips` and Quick Look on macOS,
/// ImageMagick or librsvg elsewhere.
fn convert(src: &Path, dst: &Path) -> Result<(), String> {
    let is_svg = src.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"));
    if is_svg {
        if run(Command::new("rsvg-convert").arg("-o").arg(dst).arg(src)) {
            return Ok(());
        }
        if cfg!(target_os = "macos") {
            let dir = dst.with_extension("ql");
            let _ = std::fs::create_dir_all(&dir);
            let ok = run(Command::new("/usr/bin/qlmanage").args(["-t", "-s", "1600", "-o"]).arg(&dir).arg(src));
            let made = dir.join(format!("{}.png", src.file_name().unwrap_or_default().to_string_lossy()));
            let moved = ok && std::fs::rename(&made, dst).is_ok();
            let _ = std::fs::remove_dir_all(&dir);
            if moved {
                return Ok(());
            }
        }
    } else if cfg!(target_os = "macos")
        && run(Command::new("/usr/bin/sips").args(["-s", "format", "png"]).arg(src).arg("--out").arg(dst))
    {
        return Ok(());
    }
    let mut first_frame = src.as_os_str().to_owned();
    first_frame.push("[0]");
    if run(Command::new("magick").arg(&first_frame).arg(dst)) || run(Command::new("convert").arg(&first_frame).arg(dst))
    {
        return Ok(());
    }
    Err("no tool on this system could convert the image".into())
}

pub fn base64(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { TABLE[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[n as usize & 63] as char } else { '=' });
    }
    out
}

/// Sends PNG data to the terminal under `id`, without displaying it.
pub fn transmit(id: u32, png: &[u8], out: &mut String) {
    let data = base64(png);
    let mut rest = data.as_str();
    let mut first = true;
    while !rest.is_empty() {
        let (part, tail) = rest.split_at(rest.len().min(4096));
        rest = tail;
        out.push_str("\x1b_G");
        if first {
            let _ = write!(out, "a=t,f=100,i={id},q=2,");
            first = false;
        }
        let _ = write!(out, "m={};{part}\x1b\\", if rest.is_empty() { 0 } else { 1 });
    }
}

/// Draws a horizontal band of image `id` at the cursor, `cols` cells wide.
/// The height follows from the band's aspect ratio, so nothing is stretched.
pub fn place(id: u32, placement: u32, cols: usize, band: (u32, u32, u32), out: &mut String) {
    let (y, height, width) = band;
    let _ = write!(out, "\x1b_Ga=p,i={id},p={placement},x=0,y={y},w={width},h={height},c={cols},C=1,q=2\x1b\\");
}

/// Removes every image from the screen but keeps the data for reuse.
pub const CLEAR_PLACEMENTS: &str = "\x1b_Ga=d,d=a,q=2\x1b\\";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_known_values() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn reads_png_size() {
        let mut png = PNG_MAGIC.to_vec();
        png.extend_from_slice(&[0, 0, 0, 13]);
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&640u32.to_be_bytes());
        png.extend_from_slice(&480u32.to_be_bytes());
        assert_eq!(png_size(&png), Some((640, 480)));
        assert_eq!(png_size(b"GIF89a"), None);
    }
}
