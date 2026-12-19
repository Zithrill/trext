//! Settings, read from `~/.config/trext/config`: lines of `key = value`.
//!
//! Only the person at the keyboard can relax these. Nothing a document, the
//! control socket or a hook does can change them.

use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Remote {
    /// Nothing is ever fetched.
    Never,
    /// Nothing is fetched until the reader asks for it in a document, except
    /// from the hosts they have listed.
    Ask,
    /// Remote images load from any public host.
    Always,
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub remote: Remote,
    /// Hosts whose images load without asking. A leading dot matches
    /// subdomains too.
    pub remote_hosts: Vec<String>,
    pub remote_max_bytes: u64,
    /// Draw the two top levels of heading large, as images.
    pub big_headings: bool,
    /// A TrueType font file for those headings, instead of the system's.
    pub heading_font: Option<String>,
    /// Take the mouse, for selecting in the document and clicking links.
    pub mouse: bool,
    /// Copy a selection as soon as the mouse button is let go.
    pub copy_on_select: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            remote: Remote::Ask,
            remote_hosts: Vec::new(),
            remote_max_bytes: 8 * 1024 * 1024,
            big_headings: true,
            heading_font: None,
            mouse: true,
            copy_on_select: true,
        }
    }
}

impl Settings {
    pub fn host_listed(&self, host: &str) -> bool {
        self.remote_hosts.iter().any(|h| match h.strip_prefix('.') {
            Some(domain) => host == domain || host.ends_with(h.as_str()),
            None => host == h,
        })
    }
}

pub fn file() -> PathBuf {
    let base = match std::env::var_os("XDG_CONFIG_HOME").filter(|d| !d.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"),
    };
    base.join(crate::APP).join("config")
}

pub fn parse(text: &str) -> Settings {
    let mut settings = Settings::default();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let Some((key, value)) = line.split_once('=') else { continue };
        let value = value.trim();
        match key.trim() {
            "remote" => {
                settings.remote = match value {
                    "never" | "off" | "no" => Remote::Never,
                    "always" | "on" | "yes" => Remote::Always,
                    _ => Remote::Ask,
                }
            }
            "remote_hosts" => {
                settings.remote_hosts =
                    value.split([',', ' ']).map(|h| h.trim().to_lowercase()).filter(|h| !h.is_empty()).collect()
            }
            "big_headings" => settings.big_headings = !matches!(value, "off" | "no" | "false"),
            "mouse" => settings.mouse = !matches!(value, "off" | "no" | "false"),
            "copy_on_select" => settings.copy_on_select = !matches!(value, "off" | "no" | "false"),
            "heading_font" => settings.heading_font = (!value.is_empty()).then(|| value.to_string()),
            "remote_max_bytes" => {
                if let Ok(n) = value.replace('_', "").parse::<u64>() {
                    settings.remote_max_bytes = n.clamp(1024, 64 * 1024 * 1024);
                }
            }
            _ => {}
        }
    }
    settings
}

pub fn load() -> Settings {
    std::fs::read_to_string(file()).map(|t| parse(&t)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_settings() {
        let s = parse(
            "# comment\nremote = always\nremote_hosts = example.com, .github.io\nremote_max_bytes = 1_000_000\nother = x\n",
        );
        assert_eq!(s.remote, Remote::Always);
        assert!(s.host_listed("example.com"));
        assert!(s.host_listed("pages.github.io"));
        assert!(s.host_listed("github.io"));
        assert!(!s.host_listed("notgithub.io"));
        assert!(!s.host_listed("evil-example.com"));
        assert_eq!(s.remote_max_bytes, 1_000_000);
        assert_eq!(parse("").remote, Remote::Ask);
        assert_eq!(parse("remote = never").remote, Remote::Never);
    }
}
