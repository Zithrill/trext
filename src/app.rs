//! The interactive viewer: its state, event loop, keys and control commands.
//! Drawing is in `app/draw.rs`; the things a key can do to the document are
//! in `app/actions.rs`.

mod actions;
mod draw;
mod mouse;

use crate::config::{self, Remote, Settings};
use crate::ctl::{self, Event};
use crate::diff;
use crate::layout::{self, Doc, Line, Options};
use crate::md::{self, Block};
use crate::remote;
use crate::rexio;
use crate::style::Theme;
use crate::tty::{self, Input, Key, Size, Tty};
use crate::wiki::Backlink;
use crate::{APP, NAME};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime};

const MAX_WIDTH: usize = 100;
const TICK: Duration = Duration::from_millis(150);
const FLASH: Duration = Duration::from_secs(4);
/// Asks for the foreground, the background, the two palette colours that
/// headings use, and the colour scheme.
const COLOR_QUERY: &str = "\x1b]10;?\x07\x1b]11;?\x07\x1b]4;4;?\x07\x1b]4;5;?\x07\x1b[?996n";

pub struct Config {
    /// `None` reads the document from standard input.
    pub path: Option<PathBuf>,
    pub width: Option<usize>,
    pub images: bool,
    pub follow: bool,
    /// Source line to start at, counted from 1.
    pub line: Option<usize>,
    /// The Rex pane that comments are sent to.
    pub reply_to: Option<String>,
    /// A document to fetch from the network instead of reading a file.
    pub url: Option<String>,
    /// `--remote` or `--no-remote`, overriding the settings file for this run.
    pub remote: Option<bool>,
    /// `false` leaves the mouse to the terminal, whatever the settings say.
    pub mouse: bool,
}

enum Mode {
    Normal,
    Search(String),
    /// Typing a comment on the block under the cursor.
    Comment(String),
    Outline {
        filter: String,
        selected: usize,
    },
    Help,
    /// One table or code block at its natural width, scrolled both ways.
    Zoom {
        lines: Vec<Line>,
        x: usize,
        y: usize,
    },
    /// The notes that link to this one.
    Backlinks {
        items: Vec<Backlink>,
        selected: usize,
    },
}

struct Hit {
    line: usize,
    start: usize,
    len: usize,
}

struct Comment {
    path: PathBuf,
    /// Source line of the block it is about, counted from 0.
    src: usize,
    quote: String,
    text: String,
}

struct App {
    tty: Tty,
    config: Config,
    path: Option<PathBuf>,
    source: String,
    stamp: Option<(SystemTime, u64)>,
    blocks: Vec<Block>,
    doc: Doc,
    /// First and last rendered line of each block in `doc.blocks`.
    block_lines: Vec<(usize, usize)>,
    size: Size,
    top: usize,
    foreground: Option<(u8, u8, u8)>,
    background: Option<(u8, u8, u8)>,
    dark: bool,
    theme: Theme,
    mode: Mode,
    query: String,
    hits: Vec<Hit>,
    current_hit: usize,
    selected_link: Option<usize>,
    /// The block the reader is pointing at, once they have used the cursor.
    cursor: Option<usize>,
    back: Vec<(PathBuf, usize)>,
    forward: Vec<(PathBuf, usize)>,
    message: Option<(String, Instant)>,
    follow: bool,
    /// Source lines to emphasise for a moment, and whether that is every
    /// line in the range (a line another program pointed at) or only the
    /// changed ones among them (the latest reload).
    flash: Option<(usize, usize, Instant, bool)>,
    /// The document as the reader last saw it.
    seen: String,
    /// One mark per rendered line: how it differs from `seen`.
    line_marks: Vec<u8>,
    /// Rendered lines where a run of changes starts.
    changes: Vec<usize>,
    comments: Vec<Comment>,
    reply_to: Option<String>,
    /// While pinned, documents offered by other programs wait instead of
    /// replacing this one.
    pinned: bool,
    offered: Vec<PathBuf>,
    focused: bool,
    /// The file changed while the pane was not focused.
    unseen: bool,
    last_change: Option<Instant>,
    status_sent: String,
    resume_sent: Option<(PathBuf, usize)>,
    resume_at: Instant,
    /// Images already sent to the terminal, by content key.
    sent: HashMap<u64, u32>,
    had_images: bool,
    settings: Settings,
    mouse: mouse::MouseState,
    /// The font for large headings, and the palette colours to draw them in.
    heading_font: Option<std::rc::Rc<crate::font::Font>>,
    palette: HashMap<u8, (u8, u8, u8)>,
    /// The address of a document that came from the network.
    origin: Option<String>,
    /// The reader allowed remote images for the document on screen.
    remote_allowed: bool,
    fetched: HashMap<String, PathBuf>,
    fetching: HashSet<String>,
    failed: HashSet<String>,
    events: Sender<Event>,
    dirty: bool,
    quit: bool,
    /// Leave, then start the program again in this pane.
    restart: bool,
    /// When the program's own file was last written, as it was at the start.
    exe_stamp: Option<SystemTime>,
    /// A newer build has been installed since this one started.
    update_ready: bool,
}

pub fn run(config: Config) -> Result<(), String> {
    let mut source = String::new();
    let path = match &config.path {
        Some(p) => Some(std::fs::canonicalize(p).map_err(|e| format!("{}: {e}", p.display()))?),
        None => {
            std::io::stdin().read_to_string(&mut source).map_err(|e| e.to_string())?;
            None
        }
    };

    let mut tty = Tty::open().map_err(|e| format!("no terminal to draw on: {e}"))?;
    let (tx, rx) = mpsc::channel();
    let mut input = tty.reader().map_err(|e| e.to_string())?;
    let input_tx = tx.clone();
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        loop {
            match input.read(&mut buf) {
                Ok(0) | Err(_) => {
                    let _ = input_tx.send(Event::InputClosed);
                    break;
                }
                Ok(n) => {
                    if input_tx.send(Event::Input(buf[..n].to_vec())).is_err() {
                        break;
                    }
                }
            }
        }
    });
    let socket = ctl::serve(APP, tx.clone()).ok();

    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tty::restore();
        default_hook(info);
    }));
    tty.enter().map_err(|e| e.to_string())?;
    let _ = tty.write(COLOR_QUERY);

    let size = tty.size();
    let follow = config.follow;
    let start_line = config.line;
    let reply_to = config.reply_to.clone();
    let mut app = App {
        tty,
        config,
        path: None,
        source,
        stamp: None,
        blocks: Vec::new(),
        doc: Doc::default(),
        block_lines: Vec::new(),
        size,
        top: 0,
        foreground: None,
        background: None,
        dark: true,
        theme: Theme::new(None, true),
        mode: Mode::Normal,
        query: String::new(),
        hits: Vec::new(),
        current_hit: 0,
        selected_link: None,
        cursor: None,
        back: Vec::new(),
        forward: Vec::new(),
        message: None,
        follow,
        flash: None,
        seen: String::new(),
        line_marks: Vec::new(),
        changes: Vec::new(),
        comments: Vec::new(),
        reply_to,
        pinned: false,
        offered: Vec::new(),
        focused: true,
        unseen: false,
        last_change: None,
        status_sent: String::new(),
        resume_sent: None,
        resume_at: Instant::now(),
        sent: HashMap::new(),
        had_images: false,
        settings: config::load(),
        mouse: mouse::MouseState::new(false),
        heading_font: None,
        palette: HashMap::new(),
        origin: None,
        remote_allowed: false,
        fetched: HashMap::new(),
        fetching: HashSet::new(),
        failed: HashSet::new(),
        events: tx,
        dirty: true,
        quit: false,
        restart: false,
        exe_stamp: exe_stamp(),
        update_ready: false,
    };
    if app.settings.mouse && app.config.mouse {
        app.mouse.on = true;
        let _ = app.tty.mouse(true);
    }
    if app.settings.big_headings {
        app.heading_font = crate::font::find(app.settings.heading_font.as_deref()).map(std::rc::Rc::new);
    }
    if let Some(url) = app.config.url.clone() {
        if let Err(e) = app.open_remote(&url) {
            tty::restore();
            return Err(e);
        }
    }
    match path {
        Some(p) => {
            if let Err(e) = app.open(&p, None) {
                tty::restore();
                return Err(e);
            }
        }
        None if app.origin.is_none() => {
            app.blocks = md::parse(&app.source);
            app.seen = app.source.clone();
            app.relayout();
        }
        None => {}
    }
    if let Some(line) = start_line {
        app.goto_source_line(line.saturating_sub(1), false);
    }

    // Give the terminal a moment to report its colours, so the first frame
    // is already in the right theme.
    let started = Instant::now();
    let settle = Duration::from_millis(120);
    let mut pending: Vec<u8> = Vec::new();
    let mut last_tick = Instant::now();
    let mut last_color_query = Instant::now();
    while !app.quit && !app.restart {
        let settled = app.background.is_some() || started.elapsed() >= settle;
        if app.dirty && settled {
            app.draw();
        }
        match rx.recv_timeout(TICK) {
            Ok(Event::Input(bytes)) => {
                pending.extend_from_slice(&bytes);
                for input in tty::parse_input(&mut pending) {
                    app.input(input);
                }
            }
            Ok(Event::Control(request, reply)) => {
                let _ = reply.send(app.control(&request));
            }
            Ok(Event::Fetched(url, result)) => app.fetched(url, result),
            Ok(Event::InputClosed) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
        if last_tick.elapsed() >= TICK {
            last_tick = Instant::now();
            app.tick();
            // The app can change its theme without telling us, so ask now and then.
            if last_color_query.elapsed() >= Duration::from_secs(5) {
                last_color_query = Instant::now();
                let _ = app.tty.write(COLOR_QUERY);
            }
        }
    }
    if app.quit {
        // The reader chose to leave: what is on screen counts as seen, and
        // Rex should not bring the viewer back.
        app.remember_seen();
        let mut bye = rexio::resume_clear().unwrap_or_default();
        if rexio::in_rex() {
            bye.push_str(&rexio::status_report("clear", None, "", ""));
        }
        let _ = app.tty.write(&bye);
    }
    tty::restore();
    if let Some(path) = socket {
        let _ = std::fs::remove_file(path);
    }
    if app.restart {
        // Becomes the installed build, in the same pane, on the same file.
        use std::os::unix::process::CommandExt;
        let program = std::env::current_exe().map_err(|e| e.to_string())?;
        let error = std::process::Command::new(program).args(app.restart_args()).exec();
        return Err(format!("could not restart: {error}"));
    }
    Ok(())
}

/// When the running program's file was last written.
fn exe_stamp() -> Option<SystemTime> {
    std::fs::metadata(std::env::current_exe().ok()?).ok()?.modified().ok()
}

fn stamp_of(path: &Path) -> Option<(SystemTime, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

fn display_name(path: &Path) -> String {
    let text = path.display().to_string();
    match std::env::var("HOME") {
        Ok(home) if !home.is_empty() && text.starts_with(&home) => format!("~{}", &text[home.len()..]),
        _ => text,
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

impl App {
    fn view_rows(&self) -> usize {
        self.size.rows.saturating_sub(1).max(1)
    }

    /// The width of the text column and the blank margin to its left.
    fn geometry(&self) -> (usize, usize) {
        let cols = self.size.cols.max(10);
        let margin = if cols >= 30 { 2 } else { 1 };
        let width = self.config.width.unwrap_or(MAX_WIDTH).min(cols - 2 * margin);
        (width, (cols - width) / 2)
    }

    /// Arranges to start the program again in place, on the same document
    /// and line. Refused when that would lose something.
    fn ask_restart(&mut self) -> Result<(), String> {
        if self.path.is_none() && self.origin.is_none() {
            return Err("A document read from standard input cannot be reopened".into());
        }
        if !self.comments.is_empty() {
            return Err("Send your comments first (C): a restart would lose them".into());
        }
        self.restart = true;
        Ok(())
    }

    /// The command line that brings this viewer back as it is now.
    fn restart_args(&self) -> Vec<String> {
        let mut args: Vec<String> = Vec::new();
        if let Some(width) = self.config.width {
            args.extend(["--width".into(), width.to_string()]);
        }
        let flags = [
            (!self.config.images, "--no-images"),
            (!self.follow, "--no-follow"),
            (!self.mouse.on, "--no-mouse"),
            (self.config.remote == Some(true), "--remote"),
            (self.config.remote == Some(false), "--no-remote"),
        ];
        args.extend(flags.iter().filter(|(on, _)| *on).map(|(_, flag)| flag.to_string()));
        if let Some(pane) = &self.reply_to {
            args.extend(["--reply-to".into(), pane.clone()]);
        }
        args.extend(["--line".into(), (self.top_source_line() + 1).to_string()]);
        match (&self.path, &self.origin) {
            (Some(path), _) => args.push(path.display().to_string()),
            (None, Some(url)) => args.push(url.clone()),
            (None, None) => {}
        }
        args
    }

    fn max_top(&self) -> usize {
        self.doc.lines.len().saturating_sub(self.view_rows())
    }

    fn say(&mut self, text: impl Into<String>) {
        self.message = Some((text.into(), Instant::now()));
        self.dirty = true;
    }

    fn top_source_line(&self) -> usize {
        self.doc.lines.get(self.top).map(|l| l.src).unwrap_or(0)
    }

    fn layout_options(&self) -> Options {
        let (width, _) = self.geometry();
        let base_dir = self
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
        Options {
            width,
            cell: if self.config.images { self.size.cell } else { None },
            max_image_rows: self.view_rows().saturating_sub(2).clamp(4, 40),
            base_dir,
            theme: self.theme,
            color: true,
            app: APP,
            notes: self.path.as_ref().map(|p| (crate::wiki::root_of(p), p.clone())),
            origin: self.origin.clone(),
            fetched: self.fetched.clone(),
            // Headings are drawn once the terminal has said what its
            // heading colours are.
            headings: match (&self.heading_font, self.palette.get(&4), self.palette.get(&5)) {
                (Some(font), Some(&first), Some(&second)) if self.config.images => {
                    Some(layout::HeadingArt { font: font.clone(), colors: [first, second] })
                }
                _ => None,
            },
        }
    }

    /// Saves the current document as the version the reader has seen.
    fn remember_seen(&mut self) {
        if let Some(path) = &self.path {
            diff::save_seen(APP, path, &self.source);
        }
    }

    /// Opens a file, optionally at a heading, replacing the current one.
    fn open(&mut self, path: &Path, fragment: Option<&str>) -> Result<(), String> {
        let source = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        // Leaving a document counts as having seen it.
        if self.path.as_deref() != Some(path) {
            self.remember_seen();
        }
        self.stamp = stamp_of(path);
        self.path = Some(path.to_path_buf());
        self.source = source;
        self.seen = match diff::load_seen(APP, path) {
            Some(seen) => seen,
            None => {
                diff::save_seen(APP, path, &self.source);
                self.source.clone()
            }
        };
        self.blocks = md::parse(&self.source);
        self.top = 0;
        self.selected_link = None;
        self.cursor = None;
        self.flash = None;
        self.message = None;
        self.unseen = false;
        self.hits.clear();
        self.query.clear();
        self.mode = Mode::Normal;
        self.offered.retain(|p| p != path);
        self.origin = None;
        self.remote_allowed = false;
        self.failed.clear();
        self.relayout();
        if let Some(fragment) = fragment {
            self.goto_heading(fragment);
        }
        let _ = self.tty.write(&format!("\x1b]2;{} — {NAME}\x07", file_name(path)));
        rexio::label_pane(&file_name(path));
        Ok(())
    }

    /// Lays the document out again for the current size and theme, keeping
    /// the same source line at the top and the cursor on the same block.
    fn relayout(&mut self) {
        let anchor = self.doc.lines.get(self.top).map(|l| l.src);
        let cursor_src = self.cursor.and_then(|c| self.doc.blocks.get(c)).map(|b| b.src);
        let doc = layout::layout(&self.blocks, &self.layout_options());
        // A selection points at rendered lines, so it lasts only while they do.
        if doc.lines != self.doc.lines {
            self.mouse.reset();
        }
        self.doc = doc;

        self.block_lines = vec![(usize::MAX, 0); self.doc.blocks.len()];
        for (i, line) in self.doc.lines.iter().enumerate() {
            if let Some(b) = line.block {
                let span = &mut self.block_lines[b];
                span.0 = span.0.min(i);
                span.1 = i;
            }
        }
        self.cursor = cursor_src.and_then(|src| self.doc.blocks.iter().position(|b| b.src >= src));

        // Each rendered line stands for the source lines up to the next one.
        let old: Vec<&str> = self.seen.lines().collect();
        let new: Vec<&str> = self.source.lines().collect();
        let marks = diff::marks(&old, &new);
        self.line_marks = vec![0; self.doc.lines.len()];
        for (i, line) in self.doc.lines.iter().enumerate() {
            if line.block.is_none() {
                continue;
            }
            let next = self.doc.lines[i + 1..].iter().map(|l| l.src).find(|&s| s > line.src).unwrap_or(line.src + 1);
            for src in line.src..next.min(new.len()) {
                if !new[src].trim().is_empty() || marks[src] & diff::REMOVED_ABOVE != 0 {
                    self.line_marks[i] |= marks[src];
                }
            }
        }
        self.changes = diff::regions(&self.line_marks);

        if let Some(src) = anchor {
            self.top = self.doc.lines.iter().position(|l| l.src >= src).unwrap_or(0);
        }
        self.top = self.top.min(self.max_top());
        if !self.query.is_empty() {
            self.find_hits();
        }
        self.dirty = true;
        self.fetch_wanted();
    }

    // --- remote content ---------------------------------------------------

    /// The rule for this run: the command line wins over the settings file.
    fn remote_rule(&self) -> Remote {
        match self.config.remote {
            Some(true) => Remote::Always,
            Some(false) => Remote::Never,
            None => self.settings.remote,
        }
    }

    fn may_fetch(&self, url: &str) -> bool {
        match self.remote_rule() {
            Remote::Never => false,
            Remote::Always => true,
            Remote::Ask => self.remote_allowed || remote::parse(url).is_ok_and(|u| self.settings.host_listed(&u.host)),
        }
    }

    /// Remote images this document wants that the reader has not allowed.
    fn remote_blocked(&self) -> usize {
        self.doc.remote_images.iter().filter(|u| !self.failed.contains(*u) && !self.may_fetch(u)).count()
    }

    /// Starts downloading the remote images that are allowed, a few at a
    /// time, off the drawing thread.
    fn fetch_wanted(&mut self) {
        const AT_ONCE: usize = 4;
        const PER_DOCUMENT: usize = 60;
        let wanted: Vec<String> = self.doc.remote_images.iter().take(PER_DOCUMENT).cloned().collect();
        for url in wanted {
            if self.fetching.len() >= AT_ONCE {
                break;
            }
            if self.fetching.contains(&url) || self.failed.contains(&url) || !self.may_fetch(&url) {
                continue;
            }
            self.fetching.insert(url.clone());
            let events = self.events.clone();
            let limit = self.settings.remote_max_bytes;
            std::thread::spawn(move || {
                let result = remote::fetch(&url, remote::Kind::Image, limit, APP);
                let _ = events.send(Event::Fetched(url, result));
            });
        }
    }

    fn fetched(&mut self, url: String, result: Result<PathBuf, String>) {
        self.fetching.remove(&url);
        match result {
            Ok(path) => {
                self.fetched.insert(url, path);
                self.relayout();
            }
            Err(reason) => {
                self.failed.insert(url);
                self.say(format!("A remote image was not loaded: {reason}"));
                self.fetch_wanted();
            }
        }
    }

    fn allow_remote(&mut self) {
        if self.remote_rule() == Remote::Never {
            self.say("Remote loading is turned off");
            return;
        }
        let count = self.doc.remote_images.len();
        if count == 0 {
            self.say("This document has no remote images");
            return;
        }
        self.remote_allowed = true;
        self.failed.clear();
        self.fetch_wanted();
        self.say(format!("Loading {count} remote image{}", if count == 1 { "" } else { "s" }));
    }

    /// Shows a Markdown document from the network. It is not watched, cannot
    /// be edited, and can name no local file.
    fn open_remote(&mut self, url: &str) -> Result<(), String> {
        if self.remote_rule() == Remote::Never {
            return Err("remote loading is turned off".into());
        }
        let file = remote::fetch(url, remote::Kind::Markdown, 2 * 1024 * 1024, APP)?;
        let source = std::fs::read_to_string(&file).map_err(|e| e.to_string())?;
        self.remember_seen();
        self.path = None;
        self.stamp = None;
        self.origin = Some(url.to_string());
        self.seen = source.clone();
        self.source = source;
        self.blocks = md::parse(&self.source);
        self.top = 0;
        self.selected_link = None;
        self.cursor = None;
        self.flash = None;
        self.remote_allowed = false;
        self.failed.clear();
        self.hits.clear();
        self.query.clear();
        self.mode = Mode::Normal;
        self.relayout();
        let _ = self.tty.write(&format!("\x1b]2;{url} — {NAME}\x07"));
        Ok(())
    }

    fn set_theme(&mut self) {
        let colors = self.foreground.zip(self.background);
        let dark = match self.background {
            Some((r, g, b)) => (r as u32 * 299 + g as u32 * 587 + b as u32 * 114) / 1000 < 128,
            None => self.dark,
        };
        let theme = Theme::new(colors, dark);
        if theme != self.theme {
            self.theme = theme;
            self.relayout();
        }
    }

    /// Runs a few times a second: picks up resizes and file changes, lets
    /// temporary marks expire, and keeps Rex informed.
    fn tick(&mut self) {
        let size = self.tty.size();
        if size != self.size {
            self.size = size;
            self.relayout();
            let _ = self.tty.write(COLOR_QUERY);
        }
        if let Some(path) = self.path.clone() {
            let stamp = stamp_of(&path);
            if stamp.is_some() && stamp != self.stamp {
                self.reload(&path);
            }
        }
        if self.flash.is_some_and(|(_, _, at, _)| at.elapsed() > FLASH) {
            self.flash = None;
            self.dirty = true;
        }
        if self.message.as_ref().is_some_and(|(_, at)| at.elapsed() > Duration::from_secs(4)) {
            self.message = None;
            self.dirty = true;
        }
        self.drag_tick();
        if !self.update_ready && exe_stamp() != self.exe_stamp {
            // Wait for the file to settle: an install may still be writing it.
            let settled = exe_stamp().is_some_and(|at| at.elapsed().is_ok_and(|age| age > Duration::from_secs(2)));
            if settled {
                self.update_ready = true;
                self.dirty = true;
            }
        }
        self.report_to_rex();
    }

    /// Tells Rex what the tab should show, and how to bring the viewer back
    /// after a restart. Each report is sent only when it changes.
    fn report_to_rex(&mut self) {
        if !rexio::in_rex() {
            return;
        }
        let Some(path) = self.path.clone() else { return };
        let name = file_name(&path);
        let tasks: Vec<bool> = self.doc.blocks.iter().filter_map(|b| b.task).collect();
        let done = tasks.iter().filter(|t| **t).count();
        let progress = (!tasks.is_empty()).then(|| done * 100 / tasks.len());
        let mut message = if tasks.is_empty() { String::new() } else { format!("{done} of {} tasks", tasks.len()) };
        // A viewer does no work itself, so "working" only means the file is
        // being written right now.
        let writing = self.last_change.is_some_and(|at| at.elapsed() < Duration::from_secs(8));
        let state = if self.unseen {
            message = if message.is_empty() { "changed".into() } else { format!("changed · {message}") };
            "done"
        } else if writing {
            "working"
        } else {
            "idle"
        };
        let status = rexio::status_report(state, progress, &name, &message);
        if status != self.status_sent {
            let _ = self.tty.write(&status);
            self.status_sent = status;
        }

        let position = (path.clone(), self.top_source_line());
        if self.resume_sent.as_ref() != Some(&position) && self.resume_at.elapsed() >= Duration::from_secs(1) {
            let program = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| APP.into());
            let argv = [program, "--line".into(), (position.1 + 1).to_string(), path.display().to_string()];
            if let Some(report) = rexio::resume_report(&argv, path.parent().unwrap_or(Path::new("/"))) {
                let _ = self.tty.write(&report);
            }
            self.resume_sent = Some(position);
            self.resume_at = Instant::now();
        }
    }

    fn reload(&mut self, path: &Path) {
        // A file being replaced can be missing or half written for a moment.
        let Ok(source) = std::fs::read_to_string(path) else { return };
        self.stamp = stamp_of(path);
        if source == self.source {
            return;
        }
        let (first, last) = {
            let old: Vec<&str> = self.source.lines().collect();
            let new: Vec<&str> = source.lines().collect();
            let first = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
            let same_tail = old[first.min(old.len())..]
                .iter()
                .rev()
                .zip(new[first.min(new.len())..].iter().rev())
                .take_while(|(a, b)| a == b)
                .count();
            (first, (new.len() - same_tail).max(first + 1))
        };
        self.source = source;
        self.blocks = md::parse(&self.source);
        self.relayout();
        self.flash = Some((first, last, Instant::now(), false));
        self.last_change = Some(Instant::now());
        if !self.focused {
            self.unseen = true;
        }
        if self.follow {
            let rows = self.view_rows();
            let hit = self.doc.lines.iter().position(|l| l.src >= first && l.src < last);
            let hit = hit.or_else(|| self.doc.lines.iter().position(|l| l.src >= first));
            match hit {
                Some(line) if line < self.top || line >= self.top + rows => {
                    self.top = line.saturating_sub(rows / 3).min(self.max_top());
                }
                Some(_) => {}
                None => self.top = self.max_top(),
            }
        }
        self.dirty = true;
    }

    fn scroll_to(&mut self, top: usize) {
        let top = top.min(self.max_top());
        if top != self.top {
            self.top = top;
            self.dirty = true;
        }
        self.keep_cursor_in_view();
    }

    fn scroll_by(&mut self, delta: isize) {
        self.scroll_to(self.top.saturating_add_signed(delta));
    }

    /// Brings a line into view, a little below the top edge.
    fn reveal(&mut self, line: usize) {
        let rows = self.view_rows();
        if line < self.top || line >= self.top + rows {
            self.scroll_to(line.saturating_sub(rows / 4));
        }
        self.dirty = true;
    }

    fn goto_source_line(&mut self, src: usize, flash: bool) {
        let line = self.doc.lines.iter().position(|l| l.src >= src).unwrap_or(usize::MAX);
        self.scroll_to(line.saturating_sub(self.view_rows() / 4));
        if flash {
            self.flash = Some((src, src + 1, Instant::now(), true));
        }
    }

    fn goto_heading(&mut self, name: &str) -> bool {
        let name = name.trim_start_matches('#');
        // `#^3` is footnote 3.
        if let Some(number) = name.strip_prefix('^').and_then(|n| n.parse::<usize>().ok()) {
            let block = self.doc.notes.iter().find(|(n, _)| *n == number).map(|(_, b)| *b);
            return match block.and_then(|b| self.block_lines.get(b)) {
                Some(&(first, _)) if first != usize::MAX => {
                    self.reveal(first);
                    true
                }
                _ => false,
            };
        }
        let wanted = layout::slug(name);
        let lower = name.trim().to_lowercase();
        let found = self
            .doc
            .headings
            .iter()
            .find(|h| h.slug == wanted)
            .or_else(|| self.doc.headings.iter().find(|h| h.text.to_lowercase().contains(&lower)))
            .map(|h| h.line);
        match found {
            Some(line) if line != usize::MAX => {
                self.scroll_to(line.saturating_sub(1));
                true
            }
            _ => false,
        }
    }

    fn jump_heading(&mut self, forward: bool) {
        let current = self.top + 1;
        let target = if forward {
            self.doc.headings.iter().map(|h| h.line).find(|&l| l > current)
        } else {
            self.doc.headings.iter().map(|h| h.line).rev().find(|&l| l < current)
        };
        if let Some(line) = target {
            self.scroll_to(line.saturating_sub(1));
        }
    }

    // --- search ---------------------------------------------------------

    fn find_hits(&mut self) {
        self.hits.clear();
        if self.query.is_empty() {
            return;
        }
        let sensitive = self.query.chars().any(char::is_uppercase);
        let fold = |s: &str| -> Vec<char> {
            if sensitive { s.chars().collect() } else { s.chars().flat_map(char::to_lowercase).collect() }
        };
        let needle = fold(&self.query);
        for (index, line) in self.doc.lines.iter().enumerate() {
            let hay = fold(&line.plain());
            if hay.len() < needle.len() {
                continue;
            }
            let mut i = 0;
            while i + needle.len() <= hay.len() {
                if hay[i..i + needle.len()] == needle[..] {
                    self.hits.push(Hit { line: index, start: i, len: needle.len() });
                    i += needle.len();
                } else {
                    i += 1;
                }
            }
        }
    }

    fn search(&mut self, query: &str) {
        self.query = query.to_string();
        self.find_hits();
        if self.hits.is_empty() {
            if !query.is_empty() {
                self.say(format!("No match for “{query}”"));
            }
            return;
        }
        self.current_hit = self.hits.iter().position(|h| h.line >= self.top).unwrap_or(0);
        self.reveal(self.hits[self.current_hit].line);
    }

    fn next_hit(&mut self, forward: bool) {
        if self.hits.is_empty() {
            return;
        }
        let n = self.hits.len();
        self.current_hit = if forward { (self.current_hit + 1) % n } else { (self.current_hit + n - 1) % n };
        self.reveal(self.hits[self.current_hit].line);
    }

    // --- links and history ------------------------------------------------

    fn select_link(&mut self, forward: bool) {
        let n = self.doc.links.len();
        if n == 0 {
            self.say("No links in this document");
            return;
        }
        let rows = self.view_rows();
        let visible = |line: usize| line >= self.top && line < self.top + rows;
        let next = match self.selected_link {
            Some(i) if visible(self.doc.links[i].line) => {
                if forward {
                    (i + 1) % n
                } else {
                    (i + n - 1) % n
                }
            }
            // Start from what is on screen.
            _ => {
                let first = self.doc.links.iter().position(|l| l.line >= self.top);
                let last = self.doc.links.iter().rposition(|l| l.line < self.top + rows);
                if forward { first.unwrap_or(0) } else { last.unwrap_or(n - 1) }
            }
        };
        self.selected_link = Some(next);
        let line = self.doc.links[next].line;
        if line != usize::MAX {
            self.reveal(line);
        }
        let url = self.doc.links[next].url.clone();
        self.say(if url.starts_with("#^") { "footnote".to_string() } else { url });
    }

    fn follow_link(&mut self, url: &str) {
        if let Some(fragment) = url.strip_prefix('#') {
            if !self.goto_heading(fragment) {
                self.say(format!("No heading “{fragment}”"));
            }
            return;
        }
        if let Some(target) = url.strip_prefix("wiki:") {
            let (name, heading) = crate::wiki::split_target(target);
            if name.is_empty() {
                if !heading.is_some_and(|h| self.goto_heading(h)) {
                    self.say("No such heading");
                }
                return;
            }
            let found = self.path.clone().and_then(|p| crate::wiki::resolve(&crate::wiki::root_of(&p), &p, name));
            match found {
                Some(path) => self.navigate(&path, heading),
                None => self.say(format!("No note named “{name}”")),
            }
            return;
        }
        // In a remote document every link is remote, and only another
        // Markdown page opens here; the rest go to the browser.
        if let Some(origin) = self.origin.clone() {
            match remote::join(&origin, url) {
                Some(address) if address.split(['?', '#']).next().is_some_and(|a| a.ends_with(".md")) => {
                    if let Err(e) = self.open_remote(&address) {
                        self.say(e);
                    }
                }
                Some(address) => self.open_outside(&address),
                None => self.say("That link cannot be followed from a remote document"),
            }
            return;
        }
        if url.contains("://") || url.starts_with("mailto:") {
            self.open_outside(url);
            return;
        }
        let (file, fragment) = match url.split_once('#') {
            Some((f, frag)) => (f, Some(frag)),
            None => (url, None),
        };
        let file = layout::percent_decode(file);
        let base = self.path.as_ref().and_then(|p| p.parent()).map(Path::to_path_buf).unwrap_or_default();
        let target = if file.starts_with('/') { PathBuf::from(&file) } else { base.join(&file) };
        let Ok(target) = std::fs::canonicalize(&target) else {
            self.say(format!("No such file: {file}"));
            return;
        };
        let ext = target.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if target.is_file() && matches!(ext.as_str(), "md" | "markdown" | "mdx" | "txt" | "") {
            self.navigate(&target, fragment);
        } else {
            self.open_outside(&target.display().to_string());
        }
    }

    /// Opens a file in the viewer and remembers where we came from.
    fn navigate(&mut self, target: &Path, fragment: Option<&str>) {
        let here = self.path.clone().map(|p| (p, self.top_source_line()));
        match self.open(target, fragment) {
            Ok(()) => {
                if let Some(here) = here {
                    if here.0 != target {
                        self.back.push(here);
                        self.forward.clear();
                    }
                }
            }
            Err(e) => self.say(e),
        }
    }

    fn history(&mut self, backward: bool) {
        let entry = if backward { self.back.pop() } else { self.forward.pop() };
        let Some((path, src)) = entry else {
            self.say(if backward { "Nothing to go back to" } else { "Nothing to go forward to" });
            return;
        };
        let here = self.path.clone().map(|p| (p, self.top_source_line()));
        if let Err(e) = self.open(&path, None) {
            self.say(e);
            return;
        }
        let top = self.doc.lines.iter().position(|l| l.src >= src).unwrap_or(0);
        self.scroll_to(top);
        if let Some(here) = here {
            if backward { self.forward.push(here) } else { self.back.push(here) }
        }
    }

    // --- input ----------------------------------------------------------

    fn input(&mut self, input: Input) {
        match input {
            Input::Foreground(c) => {
                self.foreground = Some(c);
                self.set_theme();
            }
            Input::Background(c) => {
                self.background = Some(c);
                self.set_theme();
            }
            Input::Scheme(dark) => {
                if dark != self.dark {
                    self.dark = dark;
                    // The colours changed with the scheme; ask for the new ones.
                    let _ = self.tty.write(COLOR_QUERY);
                    self.set_theme();
                }
            }
            Input::Palette(index, color) => {
                if self.palette.insert(index, color) != Some(color) {
                    self.relayout();
                }
            }
            Input::Focus(focused) => {
                self.focused = focused;
                if focused {
                    self.unseen = false;
                }
            }
            Input::Mouse(mouse) => self.mouse(mouse),
            Input::Key(key) => {
                self.dirty = true;
                self.unseen = false;
                match std::mem::replace(&mut self.mode, Mode::Normal) {
                    Mode::Normal => self.key_normal(key),
                    Mode::Search(text) => {
                        if let Some(done) = self.key_text(key, text, Mode::Search) {
                            self.search(&done);
                        }
                    }
                    Mode::Comment(text) => {
                        if let Some(done) = self.key_text(key, text, Mode::Comment) {
                            self.add_comment(&done);
                        }
                    }
                    Mode::Outline { filter, selected } => self.key_outline(key, filter, selected),
                    Mode::Zoom { lines, x, y } => self.key_zoom(key, lines, x, y),
                    Mode::Backlinks { items, selected } => self.key_backlinks(key, items, selected),
                    Mode::Help => {}
                }
            }
        }
    }

    fn key_normal(&mut self, key: Key) {
        let page = self.view_rows().saturating_sub(2).max(1) as isize;
        match key {
            Key::Char('q') | Key::Ctrl('c') => self.quit = true,
            Key::Char('j') | Key::Down | Key::Ctrl('n') => self.scroll_by(1),
            Key::Char('k') | Key::Up | Key::Ctrl('p') => self.scroll_by(-1),
            Key::Char(' ') | Key::PageDown | Key::Ctrl('f') => self.scroll_by(page),
            Key::Char('b') | Key::PageUp | Key::Ctrl('b') => self.scroll_by(-page),
            Key::Char('d') | Key::Ctrl('d') => self.scroll_by(page / 2),
            Key::Char('u') | Key::Ctrl('u') => self.scroll_by(-page / 2),
            Key::Char('g') | Key::Home => self.scroll_to(0),
            Key::Char('G') | Key::End => self.scroll_to(usize::MAX),
            Key::Char('}') => self.jump_heading(true),
            Key::Char('{') => self.jump_heading(false),
            Key::Char('J') => {
                self.move_cursor(true);
                self.extend_visual();
            }
            Key::Char('K') => {
                self.move_cursor(false);
                self.extend_visual();
            }
            Key::Char('v') => self.toggle_visual(),
            Key::Char('U') => {
                if let Err(e) = self.ask_restart() {
                    self.say(e);
                }
            }
            Key::Char('M') => self.toggle_mouse(),
            Key::Char('/') => self.mode = Mode::Search(String::new()),
            Key::Char('n') => self.next_hit(true),
            Key::Char('N') => self.next_hit(false),
            Key::Char('o') => self.mode = Mode::Outline { filter: String::new(), selected: self.current_heading() },
            Key::Char('?') => self.mode = Mode::Help,
            Key::Tab => self.select_link(true),
            Key::BackTab => self.select_link(false),
            Key::Enter => {
                if let Some(url) = self.selected_link.and_then(|i| self.doc.links.get(i)).map(|l| l.url.clone()) {
                    self.follow_link(&url);
                } else {
                    self.act_on_cursor();
                }
            }
            Key::Char('x') => self.toggle_task(),
            Key::Char('z') => self.zoom(),
            Key::Char('y') => {
                if !self.copy_selection(false) {
                    self.copy_block();
                }
            }
            Key::Char('Y') => {
                if !self.copy_selection(true) {
                    self.copy_document();
                }
            }
            Key::Char('e') => self.open_editor(),
            Key::Char('c') => self.start_comment(),
            Key::Char('C') => self.send_comments(),
            Key::Char('m') => self.mark_read(),
            Key::Char('.') => self.next_change(true),
            Key::Char(',') => self.next_change(false),
            Key::Char('p') => {
                self.pinned = !self.pinned;
                self.say(if self.pinned { "Pinned: new documents will wait" } else { "Unpinned" });
            }
            Key::Char('a') => self.accept_offer(),
            Key::Char('R') => self.allow_remote(),
            Key::Char('B') => self.show_backlinks(),
            Key::Char('E') => self.export(),
            Key::Backspace | Key::Left | Key::Char('[') => self.history(true),
            Key::Right | Key::Char(']') => self.history(false),
            Key::Char('r') => {
                if let Some(path) = self.path.clone() {
                    self.stamp = None;
                    self.reload(&path);
                    self.say("Reloaded");
                }
            }
            Key::Char('F') => {
                self.follow = !self.follow;
                self.say(if self.follow { "Following changes" } else { "Not following changes" });
            }
            Key::Esc => {
                self.hits.clear();
                self.query.clear();
                self.selected_link = None;
                self.cursor = None;
                self.message = None;
                self.mouse.selection = None;
                self.mouse.visual = None;
            }
            _ => {}
        }
    }

    /// One key of a line being typed in the status bar. Returns the text
    /// when Return ends it; otherwise stays in the mode or leaves it.
    fn key_text(&mut self, key: Key, mut text: String, mode: fn(String) -> Mode) -> Option<String> {
        match key {
            Key::Enter => return Some(text),
            Key::Esc | Key::Ctrl('c') => {}
            Key::Backspace => {
                if text.pop().is_some() {
                    self.mode = mode(text);
                }
            }
            Key::Ctrl('u') => self.mode = mode(String::new()),
            Key::Char(c) => {
                text.push(c);
                self.mode = mode(text);
            }
            _ => self.mode = mode(text),
        }
        None
    }

    /// The heading the top of the view is under.
    fn current_heading(&self) -> usize {
        self.doc.headings.iter().rposition(|h| h.line <= self.top + 1).unwrap_or(0)
    }

    fn outline_matches(&self, filter: &str) -> Vec<usize> {
        let needle = filter.to_lowercase();
        (0..self.doc.headings.len()).filter(|&i| self.doc.headings[i].text.to_lowercase().contains(&needle)).collect()
    }

    fn key_outline(&mut self, key: Key, mut filter: String, selected: usize) {
        let matches = self.outline_matches(&filter);
        let position = matches.iter().position(|&i| i == selected).unwrap_or(0);
        let step = |delta: isize| -> usize {
            if matches.is_empty() {
                return selected;
            }
            let n = matches.len() as isize;
            matches[(position as isize + delta).rem_euclid(n) as usize]
        };
        match key {
            Key::Esc | Key::Ctrl('c') => {}
            Key::Enter => {
                if let Some(&heading) = matches.get(position) {
                    let line = self.doc.headings[heading].line;
                    self.scroll_to(line.saturating_sub(1));
                }
            }
            Key::Down | Key::Tab | Key::Ctrl('n') => self.mode = Mode::Outline { filter, selected: step(1) },
            Key::Up | Key::BackTab | Key::Ctrl('p') => self.mode = Mode::Outline { filter, selected: step(-1) },
            Key::Backspace => {
                filter.pop();
                let selected = self.outline_matches(&filter).first().copied().unwrap_or(0);
                self.mode = Mode::Outline { filter, selected };
            }
            Key::Char(c) => {
                filter.push(c);
                let selected = self.outline_matches(&filter).first().copied().unwrap_or(0);
                self.mode = Mode::Outline { filter, selected };
            }
            _ => self.mode = Mode::Outline { filter, selected },
        }
    }

    fn key_zoom(&mut self, key: Key, lines: Vec<Line>, x: usize, y: usize) {
        let rows = self.view_rows();
        let widest = lines.iter().map(Line::width).max().unwrap_or(0);
        let max_x = widest.saturating_sub(self.size.cols.saturating_sub(2));
        let max_y = lines.len().saturating_sub(rows);
        let (x, y) = match key {
            // Esc first lets go of a selection, then closes the view.
            Key::Esc if self.mouse.selection.is_some() => {
                self.mouse.reset();
                (x, y)
            }
            Key::Esc | Key::Enter | Key::Char('q') | Key::Char('z') | Key::Ctrl('c') => {
                self.mouse.reset();
                return;
            }
            Key::Char('y') | Key::Char('Y') => {
                // Copying reads what is on screen, so the view goes back first.
                self.mode = Mode::Zoom { lines, x, y };
                if !self.copy_selection(key == Key::Char('Y')) {
                    self.copy_block();
                }
                return;
            }
            Key::Left | Key::Char('h') => (x.saturating_sub(8), y),
            Key::Right | Key::Char('l') => ((x + 8).min(max_x), y),
            Key::Up | Key::Char('k') => (x, y.saturating_sub(1)),
            Key::Down | Key::Char('j') => (x, (y + 1).min(max_y)),
            Key::Char(' ') | Key::PageDown => (x, (y + rows).min(max_y)),
            Key::Char('b') | Key::PageUp => (x, y.saturating_sub(rows)),
            Key::Char('0') | Key::Home => (0, y),
            Key::Char('$') | Key::End => (max_x, y),
            _ => (x, y),
        };
        self.mode = Mode::Zoom { lines, x, y };
    }

    // --- control socket ---------------------------------------------------

    fn control(&mut self, request: &str) -> String {
        let (command, arg) = request.split_once('\t').unwrap_or((request, ""));
        self.dirty = true;
        let ok = || "ok".to_string();
        match command {
            "open" | "offer" => {
                let (file, fragment) = match arg.split_once('#') {
                    Some((f, frag)) if !Path::new(arg).exists() => (f, Some(frag)),
                    _ => (arg, None),
                };
                // Only the reader can make the viewer reach the network.
                if arg.contains("://") {
                    return "err\tonly local files can be opened this way".into();
                }
                let path = match std::fs::canonicalize(file) {
                    Ok(path) => path,
                    Err(e) => return format!("err\t{file}: {e}"),
                };
                // An offer is a suggestion: a pinned viewer keeps its place.
                if command == "offer" && self.pinned && self.path.as_deref() != Some(&path) {
                    if !self.offered.contains(&path) {
                        self.offered.push(path);
                    }
                    return "ok\twaiting: the viewer is pinned".into();
                }
                self.navigate(&path, fragment);
                ok()
            }
            "reply" => {
                self.reply_to = (!arg.is_empty()).then(|| arg.to_string());
                ok()
            }
            "goto" => {
                if self.goto_heading(arg) {
                    ok()
                } else {
                    format!("err\tno heading matches {arg}")
                }
            }
            "line" => match arg.trim().parse::<usize>() {
                Ok(n) => {
                    self.goto_source_line(n.saturating_sub(1), true);
                    ok()
                }
                Err(_) => "err\tline needs a number".into(),
            },
            "toggle" => match arg.trim().parse::<usize>() {
                Ok(n) => match self.toggle_line(n.saturating_sub(1)) {
                    Ok(()) => ok(),
                    Err(e) => format!("err\t{e}"),
                },
                Err(_) => "err\ttoggle needs a line number".into(),
            },
            "search" => {
                self.search(arg);
                format!("ok\t{} matches", self.hits.len())
            }
            "top" => {
                self.scroll_to(0);
                ok()
            }
            "bottom" => {
                self.scroll_to(usize::MAX);
                ok()
            }
            "reload" => {
                if let Some(path) = self.path.clone() {
                    self.stamp = None;
                    self.reload(&path);
                }
                ok()
            }
            "follow" => {
                self.follow = arg != "off";
                ok()
            }
            "pin" => {
                self.pinned = arg != "off";
                ok()
            }
            "seen" => {
                self.mark_read();
                ok()
            }
            // What the reader has selected, as text or as its Markdown.
            "selection" => {
                let text = if arg == "markdown" { self.selected_source() } else { self.selected_text() };
                format!("ok\n{text}")
            }
            "changes" => {
                let mut out = ok();
                for &line in &self.changes {
                    let _ = write!(out, "\n{}\t{}", self.doc.lines[line].src + 1, self.doc.lines[line].plain().trim());
                }
                out
            }
            "status" => {
                let file = self.path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "-".into());
                let tasks: Vec<bool> = self.doc.blocks.iter().filter_map(|b| b.task).collect();
                format!(
                    "ok\tfile={file}\tline={}\tlines={}\tpercent={}\theadings={}\tfollow={}\tpinned={}\tchanges={}\ttasks={}/{}\tcomments={}\tselected={}",
                    self.top_source_line() + 1,
                    self.source.lines().count(),
                    self.percent(),
                    self.doc.headings.len(),
                    if self.follow { "on" } else { "off" },
                    if self.pinned { "on" } else { "off" },
                    self.changes.len(),
                    tasks.iter().filter(|t| **t).count(),
                    tasks.len(),
                    self.comments.len(),
                    self.selected_text().chars().count(),
                )
            }
            "outline" => {
                let mut out = ok();
                for h in &self.doc.headings {
                    let src = self.doc.lines.get(h.line).map(|l| l.src + 1).unwrap_or(0);
                    let _ = write!(out, "\n{}\t{}\t{}", h.level, src, h.text);
                }
                out
            }
            "quit" => {
                self.quit = true;
                ok()
            }
            // Start again as the build that is installed now.
            "restart" => match self.ask_restart() {
                Ok(()) => ok(),
                Err(e) => format!("err\t{e}"),
            },
            other => format!("err\tunknown command {other}"),
        }
    }

    fn percent(&self) -> usize {
        let max = self.max_top();
        if max == 0 { 100 } else { self.top * 100 / max }
    }
}
