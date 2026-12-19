//! Fetching from the network, for remote images and remote documents.
//!
//! Everything here treats the far end as hostile:
//!
//! - HTTPS only, on the standard port, with no user name in the URL.
//! - The host is resolved first and refused if any of its addresses is
//!   private, loopback or link-local, so a document cannot reach into the
//!   local network. The connection is then pinned to the address checked.
//! - Redirects are followed by hand, a few at most, each one checked again.
//! - Downloads have a size limit and a time limit, send no cookies or
//!   credentials, and are checked to be what was asked for before use.
//!
//! The transfer itself is done by the system's `curl`, because TLS cannot be
//! done with the standard library alone.

use crate::image::cache_dir;
use crate::rexio;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::net::{IpAddr, ToSocketAddrs};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, SystemTime};

const MAX_HOPS: usize = 4;
const CACHE_FOR: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Image,
    Markdown,
}

#[derive(Debug, PartialEq)]
pub struct Url {
    pub host: String,
    /// Path and query, starting with a slash.
    pub rest: String,
}

/// Accepts only `https://host/path` with a plain host name.
pub fn parse(url: &str) -> Result<Url, String> {
    let after = url.strip_prefix("https://").ok_or("only https:// addresses are fetched")?;
    if url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("the address contains spaces or control characters".into());
    }
    let (authority, rest) = match after.find(['/', '?', '#']) {
        Some(i) => (&after[..i], &after[i..]),
        None => (after, "/"),
    };
    if authority.contains('@') {
        return Err("addresses with a user name are not fetched".into());
    }
    let host = match authority.rsplit_once(':') {
        Some((host, "443")) => host,
        Some(_) => return Err("only the standard HTTPS port is used".into()),
        None => authority,
    };
    let valid = !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    // A bare number is an address, not a name: those are never fetched.
    if !valid || !host.contains('.') || host.parse::<IpAddr>().is_ok() {
        return Err("not a public host name".into());
    }
    let lower = host.to_lowercase();
    if ["localhost", ".local", ".internal", ".lan", ".home", ".localdomain"].iter().any(|s| lower.ends_with(s)) {
        return Err("local host names are not fetched".into());
    }
    let rest = rest.split('#').next().unwrap_or("/");
    let rest = if rest.starts_with('/') { rest.to_string() } else { format!("/{rest}") };
    Ok(Url { host: lower, rest })
}

/// Whether an address is on the public internet.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            !(v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.is_unspecified()
                || v4.is_documentation()
                || o[0] == 0
                || (o[0] == 100 && (64..128).contains(&o[1]))
                || (o[0] == 192 && o[1] == 0 && o[2] == 0)
                || (o[0] == 198 && (o[1] == 18 || o[1] == 19))
                || o[0] >= 240)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public(IpAddr::V4(v4));
            }
            let first = v6.segments()[0];
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80
                || first == 0x2001 && v6.segments()[1] == 0xdb8
                || first == 0x64)
        }
    }
}

/// Resolves a relative link found in a remote document.
pub fn join(base: &str, link: &str) -> Option<String> {
    if link.starts_with("https://") {
        return Some(link.to_string());
    }
    if link.contains("://") || link.starts_with("//") || link.starts_with("data:") {
        return None;
    }
    let url = parse(base).ok()?;
    let base_path = url.rest.split('?').next().unwrap_or("/");
    let mut parts: Vec<&str> = if link.starts_with('/') {
        Vec::new()
    } else {
        let mut dir: Vec<&str> = base_path.split('/').filter(|p| !p.is_empty()).collect();
        dir.pop();
        dir
    };
    for part in link.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    Some(format!("https://{}/{}", url.host, parts.join("/")))
}

fn cache_file(app: &str, url: &str) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    url.hash(&mut hasher);
    cache_dir(app).join("remote").join(format!("{:016x}", hasher.finish()))
}

fn looks_right(kind: Kind, data: &[u8]) -> bool {
    match kind {
        // Raster formats only: an SVG can pull in other content.
        Kind::Image => {
            data.starts_with(b"\x89PNG\r\n\x1a\n")
                || data.starts_with(&[0xff, 0xd8, 0xff])
                || data.starts_with(b"GIF8")
                || (data.len() > 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WEBP")
        }
        Kind::Markdown => !data.contains(&0) && std::str::from_utf8(data).is_ok(),
    }
}

/// Downloads `url` and returns the file it was saved to. A recent copy in
/// the cache is used without touching the network.
pub fn fetch(url: &str, kind: Kind, max_bytes: u64, app: &str) -> Result<PathBuf, String> {
    let file = cache_file(app, url);
    let fresh = std::fs::metadata(&file)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age < CACHE_FOR);
    if fresh {
        return Ok(file);
    }
    std::fs::create_dir_all(file.parent().unwrap()).map_err(|e| e.to_string())?;
    let temp = file.with_extension(format!("part{}", std::process::id()));
    let result = download(url, kind, max_bytes, &temp);
    match result {
        Ok(()) => std::fs::rename(&temp, &file).map(|()| file).map_err(|e| e.to_string()),
        Err(e) => {
            let _ = std::fs::remove_file(&temp);
            Err(e)
        }
    }
}

fn download(url: &str, kind: Kind, max_bytes: u64, to: &std::path::Path) -> Result<(), String> {
    let mut current = url.to_string();
    for _ in 0..MAX_HOPS {
        let parsed = parse(&current)?;
        let addresses: Vec<IpAddr> = (parsed.host.as_str(), 443)
            .to_socket_addrs()
            .map_err(|_| format!("{} could not be found", parsed.host))?
            .map(|a| a.ip())
            .collect();
        if addresses.is_empty() || !addresses.iter().all(|&ip| is_public(ip)) {
            return Err(format!("{} is not on the public internet", parsed.host));
        }
        let pinned = match addresses[0] {
            IpAddr::V4(ip) => format!("{}:443:{ip}", parsed.host),
            IpAddr::V6(ip) => format!("{}:443:[{ip}]", parsed.host),
        };
        let accept = if kind == Kind::Image {
            "Accept: image/png,image/jpeg,image/gif,image/webp"
        } else {
            "Accept: text/markdown,text/plain"
        };
        let curl = if cfg!(target_os = "macos") { "/usr/bin/curl" } else { "curl" };
        // -q first: ignore any curl configuration file.
        let output = rexio::command(curl)
            .args(["-q", "--silent", "--proto", "=https", "--tlsv1.2", "--max-redirs", "0"])
            .args(["--resolve", &pinned, "--connect-timeout", "5", "--max-time", "15"])
            .args(["--max-filesize", &max_bytes.to_string(), "--user-agent", "trext", "--header", accept])
            .args(["--noproxy", "*", "--output"])
            .arg(to)
            .args(["--write-out", "%{http_code}\n%{redirect_url}", &format!("https://{}{}", parsed.host, parsed.rest)])
            .env_remove("CURL_HOME")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|e| format!("could not run curl: {e}"))?;
        let report = String::from_utf8_lossy(&output.stdout).into_owned();
        let mut lines = report.lines();
        let status = lines.next().unwrap_or("");
        let redirect = lines.next().unwrap_or("").trim();
        if status.starts_with('3') && !redirect.is_empty() {
            current = redirect.to_string();
            continue;
        }
        if status != "200" {
            return Err(if status == "000" {
                "the download failed or was too large".into()
            } else {
                format!("the server answered {status}")
            });
        }
        let size = std::fs::metadata(to).map(|m| m.len()).unwrap_or(u64::MAX);
        if size > max_bytes {
            return Err("the download was too large".into());
        }
        let data = std::fs::read(to).map_err(|e| e.to_string())?;
        if !looks_right(kind, &data) {
            return Err(if kind == Kind::Image {
                "that is not a PNG, JPEG, GIF or WebP image".into()
            } else {
                "that is not text".into()
            });
        }
        return Ok(());
    }
    Err("too many redirects".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_plain_https_hosts() {
        assert_eq!(
            parse("https://Example.com/a/b.png?x=1#frag"),
            Ok(Url { host: "example.com".into(), rest: "/a/b.png?x=1".into() })
        );
        assert_eq!(parse("https://example.com").unwrap().rest, "/");
        for bad in [
            "http://example.com/a.png",
            "https://user@example.com/",
            "https://example.com:8443/",
            "https://localhost/",
            "https://printer.local/x",
            "https://127.0.0.1/",
            "https://[::1]/",
            "https://intranet/",
            "https://example.com/a b",
            "file:///etc/passwd",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn refuses_private_addresses() {
        for private in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.1.1",
            "172.16.0.9",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fe80::1",
            "fd00::1",
            "::ffff:10.0.0.1",
        ] {
            assert!(!is_public(private.parse().unwrap()), "{private}");
        }
        for public in ["1.1.1.1", "140.82.112.3", "2606:4700:4700::1111"] {
            assert!(is_public(public.parse().unwrap()), "{public}");
        }
    }

    #[test]
    fn joins_relative_links() {
        let base = "https://example.com/docs/guide/intro.md";
        assert_eq!(join(base, "img/a.png").as_deref(), Some("https://example.com/docs/guide/img/a.png"));
        assert_eq!(join(base, "../b.md").as_deref(), Some("https://example.com/docs/b.md"));
        assert_eq!(join(base, "/root.png").as_deref(), Some("https://example.com/root.png"));
        assert_eq!(join(base, "../../../../etc").as_deref(), Some("https://example.com/etc"));
        assert_eq!(join(base, "http://other/x"), None);
        assert_eq!(join(base, "file:///etc/passwd"), None);
    }

    #[test]
    fn checks_what_arrived() {
        assert!(looks_right(Kind::Image, b"\x89PNG\r\n\x1a\nrest"));
        assert!(!looks_right(Kind::Image, b"<svg xmlns='http://www.w3.org/2000/svg'>"));
        assert!(looks_right(Kind::Markdown, "# Title".as_bytes()));
        assert!(!looks_right(Kind::Markdown, b"\x00\x01binary"));
    }
}
