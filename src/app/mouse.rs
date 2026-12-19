//! The mouse: selecting text, clicking links and tasks, and the pointer's
//! shape. The viewer takes the mouse from the terminal so that a selection
//! follows the document, not the screen. Holding Shift, or pressing `M`,
//! gives it back for the terminal's own selection.

use super::{App, Mode};
use crate::layout::{Line, Role};
use crate::rexio;
use crate::select::{self, Pos};
use crate::tty::{Input, Key, Mouse, MouseKind};
use std::time::{Duration, Instant};

const MULTI_CLICK: Duration = Duration::from_millis(450);
/// Lines per notch of the wheel.
const WHEEL: isize = 3;

/// What a drag picks up at a time: set by a single, double or triple click.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Unit {
    Cell,
    Word,
    Block,
}

/// A selection: where it began and where it reaches. Each end is a range,
/// so that a selection by word or by block grows a whole unit at a time.
#[derive(Clone, Copy, Debug)]
pub(super) struct Selection {
    origin: (Pos, Pos),
    head: (Pos, Pos),
}

impl Selection {
    pub(super) fn range(&self) -> (Pos, Pos) {
        (self.origin.0.min(self.head.0), self.origin.1.max(self.head.1))
    }
}

struct Drag {
    unit: Unit,
    origin: (Pos, Pos),
    /// Where the pointer is on screen, for scrolling at the edges.
    at: (usize, usize),
    moved: bool,
}

pub(super) struct MouseState {
    /// Whether the viewer has the mouse, or the terminal does.
    pub on: bool,
    pub selection: Option<Selection>,
    drag: Option<Drag>,
    /// The last press: when, where, and which click in a row it was.
    clicks: Option<(Instant, usize, usize, usize)>,
    shape: &'static str,
    pub hover_link: Option<usize>,
    /// The block a keyboard selection began on.
    pub visual: Option<usize>,
}

impl MouseState {
    pub(super) fn new(on: bool) -> MouseState {
        MouseState { on, selection: None, drag: None, clicks: None, shape: "text", hover_link: None, visual: None }
    }

    /// Forgets everything that points into the laid-out document.
    pub(super) fn reset(&mut self) {
        self.selection = None;
        self.drag = None;
        self.hover_link = None;
        self.visual = None;
    }
}

impl App {
    /// One block opened wide, in place of the document.
    fn zoomed(&self) -> bool {
        matches!(self.mode, Mode::Zoom { .. })
    }

    /// What is on screen to select from: its lines, the line on the top
    /// row, and the cell that the left edge of the screen shows (less than
    /// zero when there is a margin).
    pub(super) fn shown(&self) -> (&[Line], usize, isize) {
        match &self.mode {
            Mode::Zoom { lines, x, y } => (lines, *y, *x as isize - 1),
            _ => (&self.doc.lines, self.top, -(self.geometry().1 as isize)),
        }
    }

    /// The position under a screen cell. `None` off the text.
    fn position_at(&self, x: usize, y: usize) -> Option<Pos> {
        let (lines, top, left) = self.shown();
        let line = top + y;
        if y >= self.view_rows() || line >= lines.len() {
            return None;
        }
        Some(Pos { line, cell: (x as isize + left).max(0) as usize })
    }

    /// The same, but a cell off the text counts as the nearest row, so a
    /// drag can run past the edges.
    fn nearest_position(&self, x: usize, y: usize) -> Option<Pos> {
        let (lines, top, left) = self.shown();
        let last = lines.len().checked_sub(1)?;
        let line = (top + y.min(self.view_rows() - 1)).min(last);
        Some(Pos { line, cell: (x as isize + left).max(0) as usize })
    }

    fn unit_range(&self, pos: Pos, unit: Unit) -> Option<(Pos, Pos)> {
        let (lines, _, _) = self.shown();
        let line = lines.get(pos.line)?;
        match unit {
            Unit::Cell => Some((pos, pos)),
            Unit::Word => select::word_at(line, pos.cell)
                .map(|(a, b)| (Pos { line: pos.line, cell: a }, Pos { line: pos.line, cell: b })),
            Unit::Block => {
                let (first, last) = match line.block.map(|b| self.block_lines[b]) {
                    // The zoomed view holds one block and nothing else.
                    _ if self.zoomed() => (0, lines.len() - 1),
                    Some((first, last)) if first != usize::MAX => (first, last),
                    _ => (pos.line, pos.line),
                };
                Some((Pos { line: first, cell: 0 }, Pos { line: last, cell: usize::MAX }))
            }
        }
    }

    pub(super) fn mouse(&mut self, m: Mouse) {
        let wheel = match m.kind {
            MouseKind::WheelUp => Some(Key::Up),
            MouseKind::WheelDown => Some(Key::Down),
            _ => None,
        };
        match (&self.mode, wheel) {
            (Mode::Normal, _) | (Mode::Zoom { .. }, None) => {}
            // The lists and the zoomed view take the wheel as arrow keys.
            (Mode::Outline { .. } | Mode::Zoom { .. } | Mode::Backlinks { .. }, Some(key)) => {
                for _ in 0..WHEEL {
                    self.input(Input::Key(key));
                }
                if self.mouse.drag.is_some() {
                    self.drag_to(m.x, m.y);
                }
                return;
            }
            (Mode::Outline { .. } | Mode::Backlinks { .. }, None) => {
                self.set_pointer("default");
                return;
            }
            _ => return,
        }
        match m.kind {
            MouseKind::WheelUp | MouseKind::WheelDown => {
                self.scroll_by(if m.kind == MouseKind::WheelUp { -WHEEL } else { WHEEL });
                if self.mouse.drag.is_some() {
                    self.drag_to(m.x, m.y);
                } else {
                    self.hover(m.x, m.y);
                }
            }
            MouseKind::Press if m.button == 0 => self.press(m),
            MouseKind::Press if m.button == 2 => self.copy_at(m.x, m.y),
            MouseKind::Drag if m.button == 0 => self.drag_to(m.x, m.y),
            MouseKind::Release if m.button == 0 => self.release(m),
            MouseKind::Move => self.hover(m.x, m.y),
            _ => {}
        }
    }

    fn press(&mut self, m: Mouse) {
        let Some(pos) = self.position_at(m.x, m.y) else { return };
        let count = match self.mouse.clicks {
            Some((at, x, y, n)) if at.elapsed() < MULTI_CLICK && (x, y) == (m.x, m.y) => n % 3 + 1,
            _ => 1,
        };
        self.mouse.clicks = Some((Instant::now(), m.x, m.y, count));
        self.mouse.visual = None;
        self.dirty = true;
        if let (2, Some(picture)) = (count, self.picture_at(pos)) {
            let file = self.doc.images[picture].info.png.display().to_string();
            self.open_outside(&file);
            return;
        }
        // Shift carries an existing selection on to the new place.
        if let (true, Some(selection)) = (m.shift, self.mouse.selection) {
            self.mouse.drag = Some(Drag { unit: Unit::Cell, origin: selection.origin, at: (m.x, m.y), moved: true });
            self.drag_to(m.x, m.y);
            return;
        }
        let unit = [Unit::Cell, Unit::Word, Unit::Block][count - 1];
        let Some(origin) = self.unit_range(pos, unit) else {
            self.mouse.selection = None;
            self.mouse.drag = None;
            return;
        };
        // One click selects nothing until the pointer moves.
        let whole = unit != Unit::Cell;
        self.mouse.selection = whole.then_some(Selection { origin, head: origin });
        self.mouse.drag = Some(Drag { unit, origin, at: (m.x, m.y), moved: whole });
    }

    fn drag_to(&mut self, x: usize, y: usize) {
        let Some(pos) = self.nearest_position(x, y) else { return };
        let Some(drag) = self.mouse.drag.as_mut() else { return };
        drag.at = (x, y);
        if !drag.moved && pos == drag.origin.0 {
            return;
        }
        drag.moved = true;
        let (unit, origin) = (drag.unit, drag.origin);
        let head = self.unit_range(pos, unit).unwrap_or((pos, pos));
        self.mouse.selection = Some(Selection { origin, head });
        self.set_pointer("text");
        self.dirty = true;
    }

    /// While the button is held at the top or bottom edge, the document
    /// scrolls under the pointer. Called a few times a second.
    pub(super) fn drag_tick(&mut self) {
        if self.zoomed() {
            return;
        }
        let Some(&Drag { at: (x, y), moved: true, .. }) = self.mouse.drag.as_ref() else { return };
        let step = if y == 0 {
            -2
        } else if y + 1 >= self.view_rows() {
            2
        } else {
            return;
        };
        let before = self.top;
        self.scroll_by(step);
        if self.top != before {
            self.drag_to(x, y);
        }
    }

    fn release(&mut self, m: Mouse) {
        let Some(drag) = self.mouse.drag.take() else { return };
        if !drag.moved {
            self.click(m.x, m.y);
        } else if self.mouse.selection.is_some() {
            if self.settings.copy_on_select {
                self.copy_selection(false);
            } else {
                self.say("y copies · Y copies as Markdown · esc clears");
            }
        }
        self.hover(m.x, m.y);
    }

    /// Whether a cell is on the box of a task.
    fn task_at(&self, pos: Pos) -> Option<usize> {
        if self.zoomed() {
            return None;
        }
        let line = self.doc.lines.get(pos.line)?;
        let block = line.block.filter(|&b| self.doc.blocks[b].task.is_some())?;
        let on_box = select::span_at(line, pos.cell).is_some_and(|s| s.text == "☑" || s.text == "☐");
        on_box.then_some(block)
    }

    /// A click with no drag: follow a link, tick a task, or point the
    /// cursor at the block.
    fn click(&mut self, x: usize, y: usize) {
        let Some(pos) = self.position_at(x, y) else { return };
        self.dirty = true;
        self.mouse.selection = None;
        if self.zoomed() {
            return;
        }
        if let Some(link) = select::link_at(&self.doc.lines[pos.line], pos.cell) {
            let url = self.doc.links[link].url.clone();
            self.follow_link(&url);
            return;
        }
        if let Some(block) = self.task_at(pos) {
            self.cursor = Some(block);
            if let Err(e) = self.toggle_line(self.doc.blocks[block].src) {
                self.say(e);
            }
            return;
        }
        if self.select_picture(pos) {
            self.say("Picture: y copies it · Y its Markdown");
            return;
        }
        self.selected_link = None;
        self.cursor = self.doc.lines[pos.line].block;
    }

    /// The pointer moved with no button held: show what a click would do.
    fn hover(&mut self, x: usize, y: usize) {
        if self.zoomed() {
            let (lines, _, _) = self.shown();
            let text = self.position_at(x, y).and_then(|p| select::span_at(&lines[p.line], p.cell));
            let shape = if text.is_some_and(|s| s.role != Role::Frame) { "text" } else { "default" };
            self.set_pointer(shape);
            return;
        }
        let pos = self.position_at(x, y);
        let line = pos.and_then(|p| self.doc.lines.get(p.line));
        let link = pos.zip(line).and_then(|(p, line)| select::link_at(line, p.cell));
        let shape = match (pos, line) {
            _ if link.is_some() => "pointer",
            (Some(p), _) if self.task_at(p).is_some() || self.picture_at(p).is_some() => "pointer",
            (Some(p), Some(line)) => {
                let text = select::span_at(line, p.cell).is_some_and(|s| s.role != Role::Frame);
                if text || line.copy.is_some() { "text" } else { "default" }
            }
            _ => "default",
        };
        self.set_pointer(shape);
        if link != self.mouse.hover_link {
            // Say where the link goes, and stop saying it on the way out.
            let was = self.mouse.hover_link.and_then(|l| self.doc.links.get(l)).map(|l| l.url.clone());
            if self.message.as_ref().map(|(text, _)| text) == was.as_ref() {
                self.message = None;
            }
            self.mouse.hover_link = link;
            if let Some(url) = link.map(|l| self.doc.links[l].url.clone()) {
                self.say(if url.starts_with("#^") { "footnote".to_string() } else { url });
            }
            self.dirty = true;
        }
    }

    /// Asks the terminal for a pointer shape (OSC 22), once per change.
    fn set_pointer(&mut self, shape: &'static str) {
        if self.mouse.on && self.mouse.shape != shape {
            self.mouse.shape = shape;
            let _ = self.tty.write(&format!("\x1b]22;{shape}\x1b\\"));
        }
    }

    /// Hands the mouse to the terminal, or takes it back.
    pub(super) fn toggle_mouse(&mut self) {
        // Restore the terminal's own pointer before letting go.
        self.set_pointer("text");
        self.mouse.on = !self.mouse.on;
        self.mouse.reset();
        let _ = self.tty.mouse(self.mouse.on);
        self.say(if self.mouse.on {
            "Mouse: selects in the document (M gives it back to the terminal)"
        } else {
            "Mouse: the terminal's own selection (M takes it back)"
        });
    }

    /// What the selection covers: cells inside a table, a run elsewhere.
    pub(super) fn region(&self) -> Option<select::Region> {
        let (from, to) = self.mouse.selection?.range();
        Some(select::region(self.shown().0, from, to))
    }

    pub(super) fn selected_text(&self) -> String {
        self.region().map(|region| select::text_of(self.shown().0, &region)).unwrap_or_default()
    }

    /// The Markdown source of every block the selection touches.
    pub(super) fn selected_source(&self) -> String {
        let Some((from, to)) = self.mouse.selection.map(|s| s.range()) else { return String::new() };
        let (Some(first), Some(last)) = (self.doc.lines.get(from.line), self.doc.lines.get(to.line)) else {
            return String::new();
        };
        let lines: Vec<&str> = self.source.lines().collect();
        let start = first.block.map_or(first.src, |b| self.doc.blocks[b].src.min(first.src));
        // The last block runs up to where the next one starts.
        let end = self.doc.blocks.iter().map(|b| b.src).filter(|&s| s > last.src).min().unwrap_or(lines.len());
        let mut taken: Vec<&str> = lines.get(start..end.min(lines.len())).unwrap_or(&[]).to_vec();
        while taken.last().is_some_and(|l| l.trim().is_empty()) {
            taken.pop();
        }
        taken.join("\n")
    }

    /// Copies the selection, as text or as its Markdown source. Returns
    /// `false` when there is nothing selected.
    pub(super) fn copy_selection(&mut self, markdown: bool) -> bool {
        if self.mouse.selection.is_none() {
            return false;
        }
        if let (false, Some(picture)) = (markdown, self.selected_picture()) {
            self.copy_picture(picture);
            return true;
        }
        if markdown && self.zoomed() {
            // The zoomed view is one block: its Markdown is that block's.
            self.copy_block();
            return true;
        }
        let text = if markdown { self.selected_source() } else { self.selected_text() };
        if text.is_empty() {
            self.say("Nothing to copy there");
            return true;
        }
        let _ = self.tty.write(&rexio::copy_sequence(&text));
        let lines = text.lines().count();
        let amount = if lines > 1 {
            format!("{lines} lines")
        } else {
            let n = text.chars().count();
            format!("{n} character{}", if n == 1 { "" } else { "s" })
        };
        self.say(format!("Copied {amount}{}", if markdown { " as Markdown" } else { "" }));
        // A keyboard selection ends once it is copied.
        if self.mouse.visual.take().is_some() {
            self.mouse.selection = None;
        }
        true
    }

    /// The picture under a cell, as an index into the document's images.
    fn picture_at(&self, pos: Pos) -> Option<usize> {
        if self.zoomed() {
            return None;
        }
        let line = self.doc.lines.get(pos.line)?;
        let (index, _) = line.image?;
        let image = self.doc.images.get(index).filter(|i| !i.heading)?;
        let left = line.width();
        (pos.cell >= left && pos.cell < left + image.cols).then_some(index)
    }

    /// Selects the whole of the picture under a cell.
    fn select_picture(&mut self, pos: Pos) -> bool {
        let Some(picture) = self.picture_at(pos) else { return false };
        let shows = |line: usize| self.doc.lines.get(line).and_then(|l| l.image).is_some_and(|(i, _)| i == picture);
        let (mut first, mut last) = (pos.line, pos.line);
        while first > 0 && shows(first - 1) {
            first -= 1;
        }
        while shows(last + 1) {
            last += 1;
        }
        let range = (Pos { line: first, cell: 0 }, Pos { line: last, cell: usize::MAX });
        self.mouse.selection = Some(Selection { origin: range, head: range });
        self.cursor = self.doc.lines[pos.line].block;
        true
    }

    /// The picture that the selection is, when it is one picture and no text.
    pub(super) fn selected_picture(&self) -> Option<usize> {
        if self.zoomed() {
            return None;
        }
        let (from, to) = self.mouse.selection?.range();
        let picture = self.doc.lines.get(from.line)?.image.map(|(i, _)| i).filter(|&i| !self.doc.images[i].heading)?;
        let only = (from.line..=to.line)
            .all(|l| self.doc.lines.get(l).is_some_and(|l| l.image.map(|(i, _)| i) == Some(picture)));
        only.then_some(picture)
    }

    fn copy_picture(&mut self, picture: usize) {
        let info = &self.doc.images[picture].info;
        let (width, height) = (info.width, info.height);
        match rexio::copy_image(&info.png) {
            Ok(()) => self.say(format!("Copied the picture ({width}×{height})")),
            Err(e) => self.say(format!("Could not copy the picture: {e}")),
        }
    }

    /// The right button: copies what is under the pointer. That is the
    /// selection if the pointer is in it, else a picture, else a link's
    /// address.
    fn copy_at(&mut self, x: usize, y: usize) {
        let Some(pos) = self.position_at(x, y) else { return };
        self.dirty = true;
        let inside = self.region().and_then(|region| select::range_on(&region, self.shown().0, pos.line));
        if inside.is_some_and(|(first, last)| pos.cell >= first && pos.cell <= last) {
            self.copy_selection(false);
        } else if self.select_picture(pos) {
            self.copy_selection(false);
        } else if self.zoomed() {
            self.say("Right-click copies a selection");
        } else if let Some(link) = select::link_at(&self.doc.lines[pos.line], pos.cell) {
            let url = self.doc.links[link].url.clone();
            let _ = self.tty.write(&rexio::copy_sequence(&url));
            self.say(format!("Copied the link: {url}"));
        } else {
            self.say("Right-click copies a selection, a picture or a link");
        }
    }

    pub(super) fn copy_document(&mut self) {
        let _ = self.tty.write(&rexio::copy_sequence(&self.source));
        self.say("Copied the whole document as Markdown");
    }

    /// Starts or ends a selection made with the keyboard, block by block.
    pub(super) fn toggle_visual(&mut self) {
        if self.mouse.visual.take().is_some() {
            self.mouse.selection = None;
            return;
        }
        let Some(block) = self.cursor_block() else { return };
        self.mouse.visual = Some(block);
        self.extend_visual();
        self.say("Selecting: J K extend · y copies · Y as Markdown · esc ends");
    }

    /// Makes the keyboard selection run from where it began to the cursor.
    pub(super) fn extend_visual(&mut self) {
        let (Some(anchor), Some(cursor)) = (self.mouse.visual, self.cursor) else { return };
        let range = |block: usize| {
            let (first, last) = self.block_lines[block];
            (first != usize::MAX).then_some((Pos { line: first, cell: 0 }, Pos { line: last, cell: usize::MAX }))
        };
        if let (Some(origin), Some(head)) = (range(anchor), range(cursor)) {
            self.mouse.selection = Some(Selection { origin, head });
        }
    }
}
