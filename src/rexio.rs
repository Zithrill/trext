//! Talking to Rex: its status and resume escape sequences, the clipboard,
//! and the `rex` command for acting on other panes.

use crate::image::base64;
use crate::sha256;
use std::fmt::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const RESUME_TOKEN: &str = "OSC7577_TOKEN";

pub fn in_rex() -> bool {
    std::env::var_os("REX_BLOCK").is_some()
}

/// A command that does not inherit the resume token, as the protocol asks.
pub fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut c = Command::new(program);
    c.env_remove(RESUME_TOKEN);
    c
}

/// The `rex` command line tool, by full path when Rex tells us where it is.
pub fn rex() -> Command {
    match std::env::var_os("REX_BIN_DIR") {
        Some(dir) if Path::new(&dir).join("rex").is_file() => command(Path::new(&dir).join("rex")),
        _ => command("rex"),
    }
}

pub fn json_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Reads the string value of `key` out of a JSON document, without parsing
/// the rest. Enough for the one field a hook needs.
pub fn json_field(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let mut from = 0;
    while let Some(pos) = json[from..].find(&needle) {
        let after = json[from + pos + needle.len()..].trim_start();
        from += pos + needle.len();
        let Some(rest) = after.strip_prefix(':') else { continue };
        let Some(body) = rest.trim_start().strip_prefix('"') else { continue };
        let mut out = String::new();
        let mut chars = body.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => return Some(out),
                '\\' => match chars.next()? {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    'u' => {
                        let hex: String = chars.by_ref().take(4).collect();
                        out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                    }
                    other => out.push(other),
                },
                c => out.push(c),
            }
        }
        return None;
    }
    None
}

/// Pastes text into another pane's input without pressing Return, so the
/// person there decides whether to send it.
pub fn paste_into(block: &str, text: &str) -> Result<(), String> {
    const SCRIPT: &str = r#"
local terminal = "com.superlogical.terminal"
local modes = rex.block.call(terminal, "modes", { block_id = rex.args.block })
if modes == nil then error("the pane is gone", 0) end
local bracketed = false
for _, mode in ipairs(modes.modes or {}) do
  if mode.number == 2004 and mode.set then bracketed = true end
end
local data = rex.args.text
if bracketed then
  data = "\27[200~" .. data .. "\27[201~"
else
  data = data:gsub("\n+", " ")
end
local _, err = rex.block.call(terminal, "write", { block_id = rex.args.block, data = data })
if err ~= nil then error(err, 0) end
"#;
    let args = format!("{{\"block\":{},\"text\":{}}}", json_string(block), json_string(text));
    let output = rex()
        .args(["do", "-e", SCRIPT, "--args", &args])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("could not run rex: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().trim_start_matches("Error: ").to_string())
    }
}

/// Puts a PNG picture on the desktop's clipboard, as a picture. Terminals
/// have no common way to do this, so it goes through the desktop's own tool.
pub fn copy_image(png: &std::path::Path) -> Result<(), String> {
    if std::env::var_os("SSH_CONNECTION").is_some() {
        return Err("a picture cannot be copied over SSH".into());
    }
    let run = |cmd: &mut Command| {
        let status = cmd.stdout(Stdio::null()).stderr(Stdio::null()).status();
        matches!(status, Ok(s) if s.success())
    };
    let done = if cfg!(target_os = "macos") {
        // The path is passed as an argument, never spliced into the script.
        run(command("/usr/bin/osascript")
            .args(["-e", "on run argv", "-e"])
            .arg("set the clipboard to (read (POSIX file (item 1 of argv)) as «class PNGf»)")
            .args(["-e", "end run"])
            .arg(png)
            .stdin(Stdio::null()))
    } else {
        let file = || std::fs::File::open(png).map(Stdio::from).unwrap_or_else(|_| Stdio::null());
        run(command("wl-copy").args(["--type", "image/png"]).stdin(file()))
            || run(command("xclip").args(["-selection", "clipboard", "-t", "image/png"]).stdin(file()))
    };
    if done { Ok(()) } else { Err("no tool here could put a picture on the clipboard".into()) }
}

/// The escape sequence that puts text on the clipboard (OSC 52). It also
/// hands the text to the desktop's own copy tool when there is one, because
/// a terminal may ignore the sequence from a pane that is not focused.
pub fn copy_sequence(text: &str) -> String {
    use std::io::Write;
    let tools: &[&[&str]] = if cfg!(target_os = "macos") {
        &[&["/usr/bin/pbcopy"]]
    } else {
        &[&["wl-copy"], &["xclip", "-selection", "clipboard"]]
    };
    // Over SSH the local tool would set the wrong machine's clipboard.
    if std::env::var_os("SSH_CONNECTION").is_none() {
        for tool in tools {
            let child = command(tool[0])
                .args(&tool[1..])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            if let Ok(mut child) = child {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(text.as_bytes());
                }
                let _ = child.wait();
                break;
            }
        }
    }
    format!("\x1b]52;c;{}\x07", base64(text.as_bytes()))
}

/// Renames this viewer's Rex pane after the document it shows.
pub fn label_pane(name: &str) {
    let Ok(block) = std::env::var("REX_BLOCK") else { return };
    let child = rex()
        .args(["block", "rename", &block, &format!("md: {name}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if let Ok(mut child) = child {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

/// One line of text, safe to put in a status report.
fn tidy(text: &str) -> String {
    let line: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    line.chars().take(200).collect()
}

/// A program status report (OSC 7501). `state` is one of idle, working,
/// done, error or clear.
pub fn status_report(state: &str, progress: Option<usize>, title: &str, message: &str) -> String {
    let mut body = format!("state={state}");
    if state != "clear" {
        if let (Some(p), "working") = (progress, state) {
            let _ = write!(body, ":progress={}", p.min(100));
        }
        let _ = write!(body, ":app=trext:title={}", base64(tidy(title).as_bytes()));
        if !message.is_empty() {
            let _ = write!(body, ":msg={}", base64(tidy(message).as_bytes()));
        }
    }
    format!("\x1b]7501;{body}\x1b\\")
}

fn signed(body: String, token: &str) -> String {
    let mac = sha256::hex(format!("{body}:{token}").as_bytes());
    format!("\x1b]7577;{body}:mac={mac}\x1b\\")
}

fn resume_head() -> Option<(String, String)> {
    let token = std::env::var(RESUME_TOKEN).ok().filter(|t| !t.is_empty())?;
    let time = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some((format!("pid={}:time={time}", std::process::id()), token))
}

/// A program resume report (OSC 7577): how Rex can bring this viewer back
/// after a restart. `None` when the terminal did not offer the feature or
/// the command cannot be expressed.
pub fn resume_report(argv: &[String], cwd: &Path) -> Option<String> {
    let (head, token) = resume_head()?;
    let reportable = |s: &str| !s.chars().any(|c| c.is_control());
    let cwd = cwd.to_str().filter(|c| c.starts_with('/') && reportable(c))?;
    if argv.is_empty() || !argv.iter().all(|a| reportable(a)) {
        return None;
    }
    let args: Vec<String> = argv.iter().map(|a| base64(a.as_bytes())).collect();
    Some(signed(format!("{head}:argv={}:cwd={}", args.join(","), base64(cwd.as_bytes())), &token))
}

/// Tells Rex not to bring this viewer back: sent when the person quits.
pub fn resume_clear() -> Option<String> {
    let (head, token) = resume_head()?;
    Some(signed(format!("{head}:clear=1"), &token))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_round_trip() {
        assert_eq!(json_string("a\"b\\c\nd"), r#""a\"b\\c\nd""#);
        let hook = r#"{"tool_name":"Write","tool_input":{"file_path":"/tmp/a \"b\".md","content":"x"}}"#;
        assert_eq!(json_field(hook, "file_path").as_deref(), Some("/tmp/a \"b\".md"));
        assert_eq!(json_field(hook, "missing"), None);
    }

    #[test]
    fn status_reports_are_well_formed() {
        assert_eq!(status_report("clear", None, "x", "y"), "\x1b]7501;state=clear\x1b\\");
        let r = status_report("working", Some(40), "plan.md", "2 of 5 tasks");
        assert!(r.starts_with("\x1b]7501;state=working:progress=40:app=trext:title=cGxhbi5tZA==:msg="));
    }
}
