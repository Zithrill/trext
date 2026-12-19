//! What the reader can do to the block under the cursor: tick it, copy it,
//! zoom it, edit it, or comment on it for the agent.

use super::{App, Comment, Mode, file_name};
use crate::edit;
use crate::layout::{self, BlockKind};
use crate::md::Block;
use crate::rexio;
use crate::width::truncate;
use std::process::Stdio;

impl App {
    fn block_visible(&self, block: usize) -> bool {
        let (first, last) = self.block_lines[block];
        first != usize::MAX && last >= self.top && first < self.top + self.view_rows()
    }

    /// The block the cursor is on. If the cursor has not been used yet, it
    /// appears on the first block in view.
    pub(super) fn cursor_block(&mut self) -> Option<usize> {
        if self.cursor.is_none() {
            self.cursor = (0..self.doc.blocks.len()).find(|&b| {
                let (first, _) = self.block_lines[b];
                first != usize::MAX && first >= self.top
            });
        }
        self.cursor
    }

    pub(super) fn move_cursor(&mut self, forward: bool) {
        let count = self.doc.blocks.len();
        let Some(current) = self.cursor else {
            self.cursor_block();
            return;
        };
        let next = if forward { (current + 1).min(count.saturating_sub(1)) } else { current.saturating_sub(1) };
        self.cursor = Some(next);
        let (first, last) = self.block_lines[next];
        let rows = self.view_rows();
        if first < self.top {
            self.top = first.saturating_sub(1);
        } else if last >= self.top + rows {
            // Show the whole block when it fits, its start when it does not.
            self.top = (last + 2).saturating_sub(rows).min(first).min(self.max_top());
        }
        self.dirty = true;
    }

    /// After scrolling, a cursor left off screen moves to the nearest block
    /// still in view.
    pub(super) fn keep_cursor_in_view(&mut self) {
        let Some(current) = self.cursor else { return };
        if current >= self.doc.blocks.len() || self.block_visible(current) {
            return;
        }
        let above = self.block_lines[current].1 < self.top;
        let visible: Vec<usize> = (0..self.doc.blocks.len()).filter(|&b| self.block_visible(b)).collect();
        if let Some(&b) = if above { visible.first() } else { visible.last() } {
            self.cursor = Some(b);
        }
    }

    /// The source lines a block covers, and their text.
    fn block_source(&self, block: usize) -> (usize, String) {
        let info = &self.doc.blocks[block];
        if let Some(Block::Code { text, .. }) = &info.content {
            return (info.src, text.clone());
        }
        let lines: Vec<&str> = self.source.lines().collect();
        let end = self.doc.blocks.iter().map(|b| b.src).filter(|&s| s > info.src).min().unwrap_or(lines.len());
        let mut text: Vec<&str> = lines[info.src.min(lines.len())..end.min(lines.len())].to_vec();
        while text.last().is_some_and(|l| l.trim().is_empty()) {
            text.pop();
        }
        (info.src, text.join("\n"))
    }

    /// Return on the cursor: tick a task, or zoom a table or code block.
    pub(super) fn act_on_cursor(&mut self) {
        let Some(block) = self.cursor else { return };
        if self.doc.blocks[block].task.is_some() {
            self.toggle_task();
        } else if self.doc.blocks[block].content.is_some() {
            self.zoom();
        }
    }

    // --- quick edits ------------------------------------------------------

    pub(super) fn toggle_task(&mut self) {
        // With no cursor yet, the first task in view is the one meant.
        if self.cursor.is_none() {
            self.cursor =
                (0..self.doc.blocks.len()).find(|&b| self.doc.blocks[b].task.is_some() && self.block_visible(b));
        }
        let Some(block) = self.cursor else {
            self.say("No task here");
            return;
        };
        if self.doc.blocks[block].task.is_none() {
            self.say("The cursor is not on a task (J and K move it)");
            return;
        }
        if let Err(e) = self.toggle_line(self.doc.blocks[block].src) {
            self.say(e);
        }
    }

    /// Ticks or unticks the task on a source line and writes the file.
    pub(super) fn toggle_line(&mut self, src: usize) -> Result<(), String> {
        let path = self.path.clone().ok_or("This document did not come from a file")?;
        let new = edit::toggled(&self.source, src)?;
        if let Err(e) = edit::write_guarded(&path, &self.source, &new) {
            self.reload(&path);
            return Err(e);
        }
        // Our own edit is not a change the reader has yet to see.
        if self.seen == self.source {
            self.seen = new.clone();
            self.remember_seen_text(&new);
        } else if let Ok(seen) = edit::toggled(&self.seen, src) {
            // Keep the saved copy in step where the same line exists in it.
            if self.seen.lines().nth(src) == self.source.lines().nth(src) {
                self.seen = seen;
            }
        }
        self.source = new;
        self.stamp = super::stamp_of(&path);
        self.blocks = crate::md::parse(&self.source);
        self.relayout();
        Ok(())
    }

    fn remember_seen_text(&self, text: &str) {
        if let Some(path) = &self.path {
            crate::diff::save_seen(crate::APP, path, text);
        }
    }

    pub(super) fn mark_read(&mut self) {
        self.seen = self.source.clone();
        self.remember_seen();
        self.unseen = false;
        self.flash = None;
        self.relayout();
        self.say("Marked as read");
    }

    pub(super) fn next_change(&mut self, forward: bool) {
        if self.changes.is_empty() {
            self.say("No changes since you last read this");
            return;
        }
        let here = self.top + self.view_rows() / 4;
        let target = if forward {
            self.changes.iter().copied().find(|&l| l > here).unwrap_or(self.changes[0])
        } else {
            self.changes.iter().rev().copied().find(|&l| l < here).unwrap_or(*self.changes.last().unwrap())
        };
        self.scroll_to(target.saturating_sub(self.view_rows() / 4));
        // At either end of the document the view cannot move; say where it is.
        let number = self.changes.iter().position(|&l| l == target).unwrap_or(0) + 1;
        self.say(format!("Change {number} of {}", self.changes.len()));
    }

    pub(super) fn accept_offer(&mut self) {
        match self.offered.pop() {
            Some(path) => self.navigate(&path, None),
            None => self.say("No documents are waiting"),
        }
    }

    // --- copy, zoom, editor -------------------------------------------------

    pub(super) fn copy_block(&mut self) {
        let Some(block) = self.cursor_block() else { return };
        let (_, text) = self.block_source(block);
        let _ = self.tty.write(&rexio::copy_sequence(&text));
        let lines = text.lines().count();
        self.say(format!("Copied {lines} line{}", if lines == 1 { "" } else { "s" }));
    }

    pub(super) fn zoom(&mut self) {
        if self.cursor.is_none() {
            self.cursor =
                (0..self.doc.blocks.len()).find(|&b| self.doc.blocks[b].content.is_some() && self.block_visible(b));
        }
        let content = self.cursor.and_then(|b| self.doc.blocks[b].content.clone());
        let Some(content) = content else {
            self.say("Zoom works on tables and code blocks (J and K move the cursor)");
            return;
        };
        let lines = layout::layout_wide(&content, &self.layout_options());
        self.mouse.reset();
        self.mode = Mode::Zoom { lines, x: 0, y: 0 };
    }

    /// Opens the reader's editor at the source line they are looking at.
    pub(super) fn open_editor(&mut self) {
        let Some(path) = self.path.clone() else {
            self.say("This document did not come from a file");
            return;
        };
        let src = match self.cursor {
            Some(b) => self.doc.blocks[b].src,
            None => self.top_source_line(),
        };
        let line = (src + 1).to_string();
        let file = path.display().to_string();
        let configured =
            ["VISUAL", "EDITOR"].iter().find_map(|v| std::env::var(v).ok().filter(|e| !e.trim().is_empty()));
        let editor = configured.or_else(|| {
            let dirs = std::env::var("PATH").unwrap_or_default();
            ["nvim", "hx", "vim", "vi"]
                .iter()
                .find(|name| dirs.split(':').any(|d| std::path::Path::new(d).join(name).is_file()))
                .map(|s| s.to_string())
        });
        let Some(editor) = editor else {
            self.say("No editor found: set $EDITOR");
            return;
        };
        let mut words: Vec<String> = editor.split_whitespace().map(String::from).collect();
        let name = words[0].rsplit('/').next().unwrap_or("").to_string();
        // Each editor has its own way to be told a line.
        let windowed = match name.as_str() {
            "code" | "cursor" | "codium" | "windsurf" => {
                words.extend(["-g".into(), format!("{file}:{line}")]);
                true
            }
            "zed" | "subl" | "sublime_text" => {
                words.push(format!("{file}:{line}"));
                true
            }
            "mate" => {
                words.extend(["-l".into(), line.clone(), file.clone()]);
                true
            }
            "bbedit" => {
                words.extend([format!("+{line}"), file.clone()]);
                true
            }
            "hx" | "helix" => {
                words.push(format!("{file}:{line}"));
                false
            }
            _ => {
                words.extend([format!("+{line}"), file.clone()]);
                false
            }
        };
        let mut command = if windowed {
            let mut c = rexio::command(&words[0]);
            c.args(&words[1..]);
            c
        } else if let Ok(block) = std::env::var("REX_BLOCK") {
            // A terminal editor gets a pane of its own under this one.
            let mut c = rexio::rex();
            c.args(["split", "-b", &block, "--split=below", "--label", &format!("edit: {}", file_name(&path)), "--"]);
            c.args(&words);
            c
        } else {
            self.say("Outside Rex, set $VISUAL to an editor that opens its own window");
            return;
        };
        match command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
            Ok(mut child) => {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                self.say(format!("Opened {name} at line {line}"));
            }
            Err(e) => self.say(format!("Could not start {name}: {e}")),
        }
    }

    /// Hands a URL or file to the desktop: through Rex when running in it, so
    /// it opens on the machine in front of the reader.
    pub(super) fn open_outside(&mut self, target: &str) {
        let mut cmd = if rexio::in_rex() {
            let mut c = rexio::rex();
            c.arg("open");
            c
        } else if cfg!(target_os = "macos") {
            rexio::command("open")
        } else {
            rexio::command("xdg-open")
        };
        let spawned = cmd.arg(target).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        match spawned {
            Ok(mut child) => {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                self.say(format!("Opened {target}"));
            }
            Err(e) => self.say(format!("Could not open {target}: {e}")),
        }
    }

    // --- comments for the agent ---------------------------------------------

    fn comment_at(&self, src: usize) -> Option<usize> {
        self.comments.iter().position(|c| c.src == src && Some(&c.path) == self.path.as_ref())
    }

    /// The comment on a block, if it has one.
    pub(super) fn comment_on(&self, block: usize) -> Option<&str> {
        self.comment_at(self.doc.blocks[block].src).map(|i| self.comments[i].text.as_str())
    }

    pub(super) fn start_comment(&mut self) {
        if self.path.is_none() {
            self.say("This document did not come from a file");
            return;
        }
        let Some(block) = self.cursor_block() else { return };
        let existing = self.comment_on(block).unwrap_or("").to_string();
        self.mode = Mode::Comment(existing);
    }

    /// Saves the typed comment on the cursor's block. An empty one removes it.
    pub(super) fn add_comment(&mut self, text: &str) {
        let (Some(block), Some(path)) = (self.cursor, self.path.clone()) else { return };
        let (src, source) = self.block_source(block);
        if let Some(existing) = self.comment_at(src) {
            self.comments.remove(existing);
        }
        let text = text.trim();
        if text.is_empty() {
            self.say("Comment removed");
            return;
        }
        let first_line = source.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
        self.comments.push(Comment { path, src, quote: truncate(first_line, 70), text: text.to_string() });
        self.comments.sort_by(|a, b| (&a.path, a.src).cmp(&(&b.path, b.src)));
        let count = self.comments.len();
        self.say(format!("{count} comment{} · C sends", if count == 1 { "" } else { "s" }));
    }

    /// Pastes every comment into the agent's pane, without pressing Return.
    pub(super) fn send_comments(&mut self) {
        if self.comments.is_empty() {
            self.say("No comments yet: c adds one");
            return;
        }
        let mut message = String::new();
        let mut last_path = None;
        for c in &self.comments {
            if last_path != Some(&c.path) {
                if !message.is_empty() {
                    message.push('\n');
                }
                message.push_str(&format!("Review comments on {}:\n", c.path.display()));
                last_path = Some(&c.path);
            }
            message.push_str(&format!("- Line {} (\"{}\"): {}\n", c.src + 1, c.quote, c.text));
        }
        let count = self.comments.len();
        let plural = if count == 1 { "" } else { "s" };
        let sent = match &self.reply_to {
            Some(block) => rexio::paste_into(block, &message).map(|()| block.clone()),
            None => Err(String::new()),
        };
        match sent {
            Ok(block) => {
                self.comments.clear();
                // Put the reader where the text landed, to check and send it.
                let _ = rexio::rex()
                    .args(["focus", &block])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                self.say(format!("Pasted {count} comment{plural} into the agent's pane"));
            }
            Err(reason) => {
                // No pane to send to, or it has gone: the clipboard still works.
                let _ = self.tty.write(&rexio::copy_sequence(&message));
                self.comments.clear();
                let why = if reason.is_empty() { String::new() } else { format!(" ({reason})") };
                self.say(format!("Copied {count} comment{plural} to the clipboard{why}"));
            }
        }
    }

    // --- backlinks and export -------------------------------------------------

    pub(super) fn show_backlinks(&mut self) {
        let Some(path) = self.path.clone() else {
            self.say("Backlinks need a document that is a file");
            return;
        };
        let items = crate::wiki::backlinks(&crate::wiki::root_of(&path), &path);
        if items.is_empty() {
            self.say("No other note links to this one");
        } else {
            self.mode = Mode::Backlinks { items, selected: 0 };
        }
    }

    pub(super) fn key_backlinks(&mut self, key: crate::tty::Key, items: Vec<crate::wiki::Backlink>, selected: usize) {
        use crate::tty::Key;
        let last = items.len().saturating_sub(1);
        let selected = match key {
            Key::Esc | Key::Char('q') | Key::Ctrl('c') => return,
            Key::Enter => {
                let (file, line) = (items[selected].file.clone(), items[selected].line);
                self.navigate(&file, None);
                self.goto_source_line(line, true);
                return;
            }
            Key::Down | Key::Char('j') | Key::Tab => (selected + 1).min(last),
            Key::Up | Key::Char('k') | Key::BackTab => selected.saturating_sub(1),
            _ => selected,
        };
        self.mode = Mode::Backlinks { items, selected };
    }

    /// Writes the document as one HTML file and opens it in the browser.
    pub(super) fn export(&mut self) {
        let title = match (&self.path, &self.origin) {
            (Some(p), _) => file_name(p),
            (None, Some(url)) => url.clone(),
            _ => "document".into(),
        };
        let base = self.path.as_ref().and_then(|p| p.parent()).map(std::path::Path::to_path_buf);
        let opts = crate::export::Options { title: &title, base_dir: base.as_deref(), remote_images: false };
        let page = crate::export::html(&self.blocks, &opts);
        let dir = crate::image::cache_dir(crate::APP).join("export");
        let stem: String =
            title.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '.' { c } else { '_' }).collect();
        let file = dir.join(format!("{stem}.html"));
        let written = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&file, page));
        match written {
            Ok(()) => self.open_outside(&file.display().to_string()),
            Err(e) => self.say(format!("Could not write the export: {e}")),
        }
    }

    pub(super) fn block_kind_name(&self, block: usize) -> &'static str {
        let info = &self.doc.blocks[block];
        if info.task.is_some() {
            return "task";
        }
        match info.kind {
            BlockKind::Heading => "heading",
            BlockKind::Paragraph => "text",
            BlockKind::Code => "code",
            BlockKind::Table => "table",
            BlockKind::Math => "maths",
        }
    }
}
