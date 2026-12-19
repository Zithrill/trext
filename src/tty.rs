//! The terminal: raw mode, size, and decoding what it sends back.
//!
//! This is the only module with `unsafe`. It declares the four C library
//! calls it needs itself, which is what lets the crate have no dependencies.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::os::raw::{c_int, c_ulong};
use std::sync::Mutex;

/// Storage for the C `struct termios`. Its layout differs between systems,
/// so it is kept opaque and only ever filled in and changed by the C library.
/// 256 bytes is several times the largest real one.
#[repr(C, align(8))]
#[derive(Clone, Copy)]
struct Termios([u8; 256]);

#[repr(C)]
#[derive(Default)]
struct Winsize {
    rows: u16,
    cols: u16,
    x_pixels: u16,
    y_pixels: u16,
}

unsafe extern "C" {
    fn tcgetattr(fd: c_int, termios: *mut Termios) -> c_int;
    fn tcsetattr(fd: c_int, actions: c_int, termios: *const Termios) -> c_int;
    fn cfmakeraw(termios: *mut Termios);
    fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
}

#[cfg(target_os = "linux")]
const TIOCGWINSZ: c_ulong = 0x5413;
#[cfg(not(target_os = "linux"))]
const TIOCGWINSZ: c_ulong = 0x4008_7468;
const TCSAFLUSH: c_int = 2;

/// Alternate screen, no cursor, no line wrap, wheel as arrow keys, and
/// notices when the colour scheme or the pane's focus changes.
const ENTER: &str = "\x1b[?1049h\x1b[?25l\x1b[?7l\x1b[?1007h\x1b[?2031h\x1b[?1004h";
/// Also gives back the mouse and the terminal's own pointer, in case the
/// viewer had them.
const LEAVE: &str = "\x1b_Ga=d,d=A,q=2\x1b\\\x1b[?1003l\x1b[?1006l\x1b]22;text\x1b\\\x1b[?1004l\x1b[?2031l\x1b[?7h\x1b[0m\x1b[?25h\x1b[?1049l";
/// Reports of every button, wheel and movement, with coordinates as text.
const MOUSE_ON: &str = "\x1b[?1003h\x1b[?1006h";
const MOUSE_OFF: &str = "\x1b[?1003l\x1b[?1006l";

static SAVED: Mutex<Option<(File, Termios)>> = Mutex::new(None);

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Size {
    pub cols: usize,
    pub rows: usize,
    /// Pixel size of one cell, when the terminal reports it.
    pub cell: Option<(usize, usize)>,
}

pub struct Tty {
    file: File,
}

impl Tty {
    /// Opens the controlling terminal, so standard input stays free for a
    /// document piped in.
    pub fn open() -> io::Result<Tty> {
        let file = OpenOptions::new().read(true).write(true).open("/dev/tty")?;
        Ok(Tty { file })
    }

    pub fn enter(&mut self) -> io::Result<()> {
        let fd = self.file.as_raw_fd();
        let mut termios = Termios([0; 256]);
        // SAFETY: `termios` is a writable buffer larger than `struct termios`
        // and `fd` is an open terminal.
        if unsafe { tcgetattr(fd, &mut termios) } != 0 {
            return Err(io::Error::last_os_error());
        }
        *SAVED.lock().unwrap() = Some((self.file.try_clone()?, termios));
        let mut raw = termios;
        // SAFETY: `raw` holds the attributes just read; both calls only read
        // or write within that buffer.
        unsafe {
            cfmakeraw(&mut raw);
            if tcsetattr(fd, TCSAFLUSH, &raw) != 0 {
                return Err(io::Error::last_os_error());
            }
        }
        self.write(ENTER)
    }

    pub fn size(&self) -> Size {
        let mut ws = Winsize::default();
        // SAFETY: TIOCGWINSZ writes one `struct winsize`, which `ws` matches.
        let ok = unsafe { ioctl(self.file.as_raw_fd(), TIOCGWINSZ, &mut ws as *mut Winsize) } == 0;
        if !ok || ws.cols == 0 || ws.rows == 0 {
            return Size { cols: 80, rows: 24, cell: None };
        }
        let cell = (ws.x_pixels > 0 && ws.y_pixels > 0)
            .then(|| ((ws.x_pixels / ws.cols) as usize, (ws.y_pixels / ws.rows) as usize))
            .filter(|&(w, h)| w > 0 && h > 0);
        Size { cols: ws.cols as usize, rows: ws.rows as usize, cell }
    }

    pub fn write(&mut self, s: &str) -> io::Result<()> {
        self.file.write_all(s.as_bytes())?;
        self.file.flush()
    }

    /// Takes the mouse from the terminal, or gives it back.
    pub fn mouse(&mut self, on: bool) -> io::Result<()> {
        self.write(if on { MOUSE_ON } else { MOUSE_OFF })
    }

    pub fn reader(&self) -> io::Result<File> {
        self.file.try_clone()
    }
}

/// Puts the terminal back as it was. Safe to call more than once, and from a
/// panic hook.
pub fn restore() {
    let saved = match SAVED.lock() {
        Ok(mut guard) => guard.take(),
        Err(poisoned) => poisoned.into_inner().take(),
    };
    if let Some((mut file, termios)) = saved {
        let _ = file.write_all(LEAVE.as_bytes());
        let _ = file.flush();
        // SAFETY: `termios` is the buffer `tcgetattr` filled in for this
        // same terminal.
        unsafe {
            tcsetattr(file.as_raw_fd(), TCSAFLUSH, &termios);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key {
    Char(char),
    Ctrl(char),
    Enter,
    Esc,
    Tab,
    BackTab,
    Backspace,
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Input {
    Key(Key),
    Foreground((u8, u8, u8)),
    Background((u8, u8, u8)),
    /// The terminal's colour scheme: `true` for dark.
    Scheme(bool),
    /// The pane gained or lost keyboard focus.
    Focus(bool),
    /// One of the terminal's palette colours.
    Palette(u8, (u8, u8, u8)),
    Mouse(Mouse),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MouseKind {
    Press,
    Release,
    /// Movement with a button held.
    Drag,
    /// Movement with none held.
    Move,
    WheelUp,
    WheelDown,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mouse {
    pub kind: MouseKind,
    /// 0 is the left button, 1 the middle, 2 the right.
    pub button: u8,
    /// The cell, counted from 0 at the top left.
    pub x: usize,
    pub y: usize,
    pub shift: bool,
}

/// A mouse report in the SGR form: `CSI < buttons ; column ; row M`, or `m`
/// for a release.
fn mouse(params: &str, last: u8) -> Option<Input> {
    let mut parts = params.strip_prefix('<')?.split(';').map(|p| p.parse::<usize>().ok());
    let (code, x, y) = (parts.next()??, parts.next()??, parts.next()??);
    let button = (code & 3) as u8;
    let kind = if code & 64 != 0 {
        match button {
            0 => MouseKind::WheelUp,
            1 => MouseKind::WheelDown,
            _ => return None,
        }
    } else if code & 32 != 0 {
        if button == 3 { MouseKind::Move } else { MouseKind::Drag }
    } else if last == b'M' {
        MouseKind::Press
    } else {
        MouseKind::Release
    };
    Some(Input::Mouse(Mouse { kind, button, x: x.saturating_sub(1), y: y.saturating_sub(1), shift: code & 4 != 0 }))
}

/// Decodes everything complete in `buf` and leaves an unfinished escape
/// sequence there for the next read.
pub fn parse_input(buf: &mut Vec<u8>) -> Vec<Input> {
    let mut out = Vec::new();
    let mut i = 0;
    let n = buf.len();
    while i < n {
        let b = buf[i];
        if b == 0x1b {
            if i + 1 >= n {
                // A lone escape byte is the Escape key.
                if n == 1 {
                    out.push(Input::Key(Key::Esc));
                    i += 1;
                }
                break;
            }
            match buf[i + 1] {
                b'[' => {
                    let Some(end) = buf[i + 2..].iter().position(|&c| (0x40..=0x7e).contains(&c)) else { break };
                    let end = i + 2 + end;
                    let params = String::from_utf8_lossy(&buf[i + 2..end]).into_owned();
                    if let Some(input) = csi(&params, buf[end]) {
                        out.push(input);
                    }
                    i = end + 1;
                }
                b'O' => {
                    if i + 2 >= n {
                        break;
                    }
                    if let Some(input) = csi("", buf[i + 2]) {
                        out.push(input);
                    }
                    i += 3;
                }
                b']' | b'_' | b'P' | b'^' => {
                    // A string sequence, ended by BEL or ESC \.
                    let body = i + 2;
                    let mut end = None;
                    let mut k = body;
                    while k < n {
                        if buf[k] == 0x07 {
                            end = Some((k, k + 1));
                            break;
                        }
                        if buf[k] == 0x1b && k + 1 < n && buf[k + 1] == b'\\' {
                            end = Some((k, k + 2));
                            break;
                        }
                        k += 1;
                    }
                    let Some((stop, next)) = end else { break };
                    if buf[i + 1] == b']' {
                        let text = String::from_utf8_lossy(&buf[body..stop]).into_owned();
                        if let Some(input) = osc(&text) {
                            out.push(input);
                        }
                    }
                    i = next;
                }
                _ => i += 2,
            }
            continue;
        }
        match b {
            b'\r' | b'\n' => out.push(Input::Key(Key::Enter)),
            b'\t' => out.push(Input::Key(Key::Tab)),
            0x7f | 0x08 => out.push(Input::Key(Key::Backspace)),
            0x01..=0x1a => out.push(Input::Key(Key::Ctrl((b - 1 + b'a') as char))),
            0x00..=0x1f => {}
            _ => {
                let len = match b {
                    0x00..=0x7f => 1,
                    0xc0..=0xdf => 2,
                    0xe0..=0xef => 3,
                    0xf0..=0xf7 => 4,
                    _ => 1,
                };
                if i + len > n {
                    break;
                }
                if let Ok(s) = std::str::from_utf8(&buf[i..i + len]) {
                    out.extend(s.chars().map(|c| Input::Key(Key::Char(c))));
                }
                i += len;
                continue;
            }
        }
        i += 1;
    }
    buf.drain(..i);
    out
}

fn csi(params: &str, last: u8) -> Option<Input> {
    if params.starts_with('<') && matches!(last, b'M' | b'm') {
        return mouse(params, last);
    }
    let key = match last {
        b'A' => Key::Up,
        b'B' => Key::Down,
        b'C' => Key::Right,
        b'D' => Key::Left,
        b'H' => Key::Home,
        b'F' => Key::End,
        b'Z' => Key::BackTab,
        b'I' if params.is_empty() => return Some(Input::Focus(true)),
        b'O' if params.is_empty() => return Some(Input::Focus(false)),
        b'~' => match params.split(';').next()? {
            "1" | "7" => Key::Home,
            "4" | "8" => Key::End,
            "5" => Key::PageUp,
            "6" => Key::PageDown,
            _ => return None,
        },
        b'n' => {
            // Colour scheme report: CSI ? 997 ; 1 n is dark, ; 2 is light.
            let rest = params.strip_prefix("?997;")?;
            return Some(Input::Scheme(rest == "1"));
        }
        _ => return None,
    };
    Some(Input::Key(key))
}

/// Replies to colour queries: `10;rgb:ffff/ffff/ffff` and `11;...`.
fn osc(text: &str) -> Option<Input> {
    let (code, value) = text.split_once(';')?;
    // A palette reply carries the colour's number first: `4;5;rgb:...`.
    let (index, value) = match code {
        "4" => {
            let (index, value) = value.split_once(';')?;
            (index.parse::<u8>().ok(), value)
        }
        _ => (None, value),
    };
    let rgb = value.strip_prefix("rgb:")?;
    let mut parts = rgb.split('/').map(|p| {
        let v = u32::from_str_radix(p, 16).ok()?;
        // Components come with one to four hex digits.
        Some(match p.len() {
            1 => v * 17,
            2 => v,
            3 => v >> 4,
            _ => v >> 8,
        } as u8)
    });
    let color = (parts.next()??, parts.next()??, parts.next()??);
    match code {
        "4" => Some(Input::Palette(index?, color)),
        "10" => Some(Input::Foreground(color)),
        "11" => Some(Input::Background(color)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouse_reports() {
        let mut buf = b"\x1b[<0;10;5M\x1b[<32;12;6M\x1b[<0;12;6m\x1b[<35;1;1M\x1b[<65;3;4M\x1b[<4;2;2M".to_vec();
        let got: Vec<Mouse> = parse_input(&mut buf)
            .into_iter()
            .map(|i| match i {
                Input::Mouse(m) => m,
                other => panic!("not a mouse report: {other:?}"),
            })
            .collect();
        assert!(buf.is_empty());
        let kinds: Vec<MouseKind> = got.iter().map(|m| m.kind).collect();
        assert_eq!(
            kinds,
            [
                MouseKind::Press,
                MouseKind::Drag,
                MouseKind::Release,
                MouseKind::Move,
                MouseKind::WheelDown,
                MouseKind::Press
            ]
        );
        assert_eq!((got[0].x, got[0].y, got[0].button, got[0].shift), (9, 4, 0, false));
        assert!(got[5].shift);
    }

    #[test]
    fn decodes_keys_and_reports() {
        let mut buf = b"j\x1b[A\x1b[5~\x1bOB\x1b]11;rgb:3333/3333/3333\x07\x1b[?997;2n\xc3\xa9".to_vec();
        assert_eq!(
            parse_input(&mut buf),
            vec![
                Input::Key(Key::Char('j')),
                Input::Key(Key::Up),
                Input::Key(Key::PageUp),
                Input::Key(Key::Down),
                Input::Background((0x33, 0x33, 0x33)),
                Input::Scheme(false),
                Input::Key(Key::Char('é')),
            ]
        );
        assert!(buf.is_empty());
    }

    #[test]
    fn keeps_unfinished_sequences() {
        let mut buf = b"a\x1b[".to_vec();
        assert_eq!(parse_input(&mut buf), vec![Input::Key(Key::Char('a'))]);
        assert_eq!(buf, b"\x1b[");
        let mut lone = b"\x1b".to_vec();
        assert_eq!(parse_input(&mut lone), vec![Input::Key(Key::Esc)]);
    }
}
