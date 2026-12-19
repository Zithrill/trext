//! T-Rext: a Markdown viewer for the Rex terminal.

mod app;
mod config;
mod ctl;
mod diff;
mod edit;
mod emoji;
mod export;
mod font;
mod highlight;
mod image;
mod layout;
mod math;
mod md;
mod mermaid;
mod remote;
mod rexio;
mod select;
mod sha256;
mod style;
mod tty;
mod width;
mod wiki;

use std::io::{IsTerminal, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

pub const NAME: &str = "T-Rext";
/// The command name, also used for cache and socket directories.
pub const APP: &str = "trext";

const USAGE: &str = "\
T-Rext shows Markdown in a terminal pane and reloads it as the file changes.

Usage:
  trext [OPTIONS] FILE         view FILE
  trext [OPTIONS] https://...  view a Markdown page from the network
  trext [OPTIONS] -            view Markdown read from standard input
  trext --print FILE           write the rendered text to standard output
  trext --export FILE [-o OUT] write the document as one HTML file
  trext ctl [--pane ID] COMMAND [ARGUMENT]
                               steer a running viewer
  trext hook                   for a Claude Code hook: show the Markdown file
                               the agent just wrote
  trext skill show|install     print the guide that teaches an agent to use
                               the viewer, or install it for Claude Code

Options:
  --width N        wrap text at N columns (default: the pane, up to 100)
  --no-images      do not draw images
  --remote         load remote images without asking, for this run
  --no-remote      never touch the network, for this run
  --remote-images  with --export: let the page load remote images
  --no-follow      do not scroll to the part of the file that changed
  --no-mouse       leave the mouse to the terminal (in the viewer, M switches)
  --line N         start at source line N
  --reply-to PANE  the Rex pane that comments are sent to
  --color SCHEME   with --print: style the output for a dark or light terminal
  -h, --help       show this help
  -V, --version    show the version

Control commands:
  open FILE[#HEADING]   show another file
  offer FILE            the same, unless the viewer is pinned
  goto HEADING          scroll to a heading
  line N                scroll to source line N
  toggle N              tick or untick the task on source line N
  search TEXT           search for TEXT
  top, bottom, reload, quit
  restart               start again in place, as the build installed now
  follow on|off, pin on|off
  seen                  mark the document as read
  reply PANE            set the pane that comments are sent to
  status, outline, changes
                        report where the viewer is, list its headings, or
                        list what changed since the document was last read
  selection [markdown]  print the text the reader has selected, or the
                        Markdown source of the blocks it touches

Without --pane, ctl talks to the viewer started most recently. ID is a Rex
block ID or the end of one.

Press ? in the viewer for its keys.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{APP}: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Vec<String>) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("ctl") => return control(&args[1..]),
        Some("hook") => return hook(&args[1..]),
        Some("skill") => return skill(&args[1..]),
        _ => {}
    }
    let mut line = None;
    let mut reply_to = None;
    let mut remote = None;
    let mut export_to: Option<Option<String>> = None;
    let mut remote_images = false;
    let mut file: Option<String> = None;
    let mut width = None;
    let mut images = true;
    let mut follow = true;
    let mut mouse = true;
    let mut print = false;
    let mut color: Option<bool> = None;
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            "-V" | "--version" => {
                println!("{APP} {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--width" => {
                let value = it.next().ok_or("--width needs a number")?;
                width = Some(value.parse::<usize>().map_err(|_| "--width needs a number")?.max(20));
            }
            "--line" => {
                let value = it.next().ok_or("--line needs a number")?;
                line = Some(value.parse::<usize>().map_err(|_| "--line needs a number")?);
            }
            "--reply-to" => reply_to = Some(it.next().ok_or("--reply-to needs a pane")?),
            "--remote" => remote = Some(true),
            "--no-remote" => remote = Some(false),
            "--export" => export_to = Some(None),
            "-o" | "--output" => export_to = Some(Some(it.next().ok_or("--output needs a file")?)),
            "--remote-images" => remote_images = true,
            "--no-images" => images = false,
            "--no-follow" => follow = false,
            "--no-mouse" => mouse = false,
            "--print" => print = true,
            "--color" => {
                color = Some(match it.next().as_deref() {
                    Some("dark") => true,
                    Some("light") => false,
                    _ => return Err("--color needs dark or light".into()),
                });
            }
            "-" => file = Some(arg),
            _ if arg.starts_with('-') => return Err(format!("unknown option {arg}; see --help")),
            _ => {
                if file.is_some() {
                    return Err("give one file".into());
                }
                file = Some(arg);
            }
        }
    }
    let file = file.ok_or("no file given; see --help")?;
    // An address typed on the command line is the reader's own request.
    let url = file.starts_with("https://").then(|| file.clone());
    if file.starts_with("http://") {
        return Err("only https:// addresses are fetched".into());
    }
    let path = (file != "-" && url.is_none()).then(|| PathBuf::from(&file));
    if let Some(output) = export_to {
        let path = path.ok_or("--export needs a file")?;
        let source = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let title = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let page = export::html(
            &md::parse(&source),
            &export::Options { title: &title, base_dir: path.parent(), remote_images },
        );
        return match output {
            Some(out) => std::fs::write(&out, page).map_err(|e| format!("{out}: {e}")),
            None => std::io::stdout().write_all(page.as_bytes()).map_err(|e| e.to_string()),
        };
    }
    if print {
        if url.is_some() {
            return Err("--print works on files, not addresses".into());
        }
        return print_document(path, width, color);
    }
    app::run(app::Config { path, width, images, follow, line, reply_to, url, remote, mouse })
}

fn print_document(path: Option<PathBuf>, width: Option<usize>, color: Option<bool>) -> Result<(), String> {
    let source = match &path {
        Some(p) => std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?,
        None => {
            let mut s = String::new();
            std::io::stdin().read_to_string(&mut s).map_err(|e| e.to_string())?;
            s
        }
    };
    let width = width.unwrap_or_else(|| {
        if std::io::stdout().is_terminal() {
            tty::Tty::open().map(|t| t.size().cols.saturating_sub(2).min(100)).unwrap_or(80)
        } else {
            80
        }
    });
    let opts = layout::Options {
        width,
        cell: None,
        max_image_rows: 20,
        base_dir: path.as_ref().and_then(|p| p.parent()).map(PathBuf::from).unwrap_or_default(),
        theme: match color {
            Some(dark) => style::Theme::new(None, dark),
            None => style::Theme::plain(),
        },
        color: color.is_some(),
        app: APP,
        notes: path.as_ref().and_then(|p| std::fs::canonicalize(p).ok()).map(|p| (wiki::root_of(&p), p)),
        origin: None,
        fetched: Default::default(),
        headings: None,
    };
    let doc = layout::layout(&md::parse(&source), &opts);
    let mut out = String::new();
    for line in &doc.lines {
        if color.is_some() {
            layout::write_spans(
                &line.spans,
                &layout::Draw { skip: 0, max: usize::MAX / 2, links: None },
                &|_, _| None,
                &mut out,
            );
        } else {
            out.push_str(line.plain().trim_end());
        }
        out.push('\n');
    }
    std::io::stdout().write_all(out.as_bytes()).map_err(|e| e.to_string())
}

/// The guide for agents, kept in the binary so it always matches it.
const SKILL: &str = include_str!("../skill/SKILL.md");

fn skill(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("show") | None => {
            print!("{SKILL}");
            Ok(())
        }
        Some("install") => {
            let home = std::env::var("HOME").map_err(|_| "HOME is not set")?;
            let dir = PathBuf::from(home).join(".claude/skills").join(APP);
            std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            let file = dir.join("SKILL.md");
            std::fs::write(&file, SKILL).map_err(|e| format!("{}: {e}", file.display()))?;
            println!("Installed {}", file.display());
            Ok(())
        }
        Some(other) => Err(format!("unknown skill command {other}; use show or install")),
    }
}

/// Runs as a Claude Code `PostToolUse` hook. The hook's JSON arrives on
/// standard input; when the tool wrote a Markdown file, the Rex preview is
/// asked to show it. It never fails the agent's turn and prints nothing.
fn hook(args: &[String]) -> Result<(), String> {
    let mut json = String::new();
    let _ = std::io::stdin().read_to_string(&mut json);
    let Some(file) = rexio::json_field(&json, "file_path") else { return Ok(()) };
    let lower = file.to_lowercase();
    let markdown = [".md", ".markdown", ".mdx"].iter().any(|ext| lower.ends_with(ext));
    // The agent's own notes and settings are not documents to show.
    let private = file.contains("/.claude/") || file.contains("/.git/");
    if !markdown || private || !rexio::in_rex() || !std::path::Path::new(&file).is_file() {
        return Ok(());
    }
    // With --existing, only a preview that is already open is updated.
    let create = !args.iter().any(|a| a == "--existing");
    let request =
        format!("{{\"file\":{},\"focus\":false,\"offer\":true,\"create\":{create}}}", rexio::json_string(&file));
    let _ = rexio::rex()
        .args(["do", "markdown_preview", "--args", &request, "--timeout", "5s"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    Ok(())
}

fn control(args: &[String]) -> Result<(), String> {
    let mut pane = None;
    let mut rest = args;
    if rest.first().map(String::as_str) == Some("--pane") {
        pane = Some(rest.get(1).ok_or("--pane needs an ID")?.as_str());
        rest = &rest[2..];
    }
    let command = rest.first().ok_or("ctl needs a command; see --help")?;
    let mut argument = rest[1..].join(" ");
    if command == "open" || command == "offer" {
        // The viewer may run in another directory, so send a full path.
        let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
        if !argument.starts_with('/') {
            argument = cwd.join(&argument).display().to_string();
        }
    }
    let reply = ctl::send(APP, pane, &format!("{command}\t{argument}"))?;
    match reply.strip_prefix("err") {
        Some(message) => Err(message.trim().to_string()),
        None => {
            let text = reply.strip_prefix("ok").unwrap_or(&reply).trim_start_matches(['\t', '\n']);
            if !text.is_empty() {
                println!("{text}");
            }
            Ok(())
        }
    }
}
