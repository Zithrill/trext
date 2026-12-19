//! Drawing the viewer: the document, its gutter marks, the overlays and the
//! status bar.

use super::{App, Mode, display_name, file_name};
use crate::NAME;
use crate::diff;
use crate::image;
use crate::layout::{self, Draw, Line, Role, Span};
use crate::select;
use crate::style::Style;
use crate::width::{str_width, truncate};
use std::fmt::Write as _;

impl App {
    pub(super) fn draw(&mut self) {
        self.dirty = false;
        let rows = self.view_rows();
        let (width, margin) = self.geometry();
        let mut pre = String::new();
        let mut out = String::from("\x1b[?2026h");
        if self.had_images {
            out.push_str(image::CLEAR_PLACEMENTS);
            self.had_images = false;
        }
        let mode = std::mem::replace(&mut self.mode, Mode::Normal);
        match &mode {
            Mode::Help => self.draw_help(rows, margin, &mut out),
            Mode::Outline { filter, selected } => self.draw_outline(filter, *selected, rows, width, margin, &mut out),
            Mode::Zoom { lines, x, y } => self.draw_zoom(lines, *x, *y, rows, &mut out),
            Mode::Backlinks { items, selected } => self.draw_backlinks(items, *selected, rows, width, margin, &mut out),
            _ => self.draw_document(rows, width, margin, &mut pre, &mut out),
        }
        self.mode = mode;
        self.draw_status(&mut out);
        out.push_str("\x1b[?2026l");
        // Image data goes first, outside the frame, so a large picture does
        // not hold up the redraw.
        if !pre.is_empty() {
            let _ = self.tty.write(&pre);
        }
        let _ = self.tty.write(&out);
    }

    /// The marks in the margin beside a line: what changed, where the cursor
    /// is, and which blocks carry a comment.
    fn gutter(&self, index: usize, line: &Line, margin: usize, out: &mut String) {
        let theme = self.theme;
        let mark = self.line_marks.get(index).copied().unwrap_or(0);
        let changed = mark & diff::CHANGED != 0;
        let flashing = line.block.is_some()
            && self.flash.is_some_and(|(from, to, _, all)| line.src >= from && line.src < to && (all || changed));
        let change: Option<(&str, Style)> = if changed || flashing {
            Some((if flashing { "▌" } else { "▎" }, theme.changed))
        } else if mark & diff::REMOVED_ABOVE != 0 {
            Some(("▔", theme.removed))
        } else {
            None
        };
        let commented = line.block.is_some_and(|b| self.comment_on(b).is_some());
        // A selected picture is marked here, since it cannot be tinted.
        let picked = line.image.is_some_and(|(i, _)| self.selected_picture() == Some(i))
            && self.mouse.selection.is_some_and(|s| index >= s.range().0.line && index <= s.range().1.line);
        let pointed = picked || line.block.is_some() && line.block == self.cursor;
        let pointer: Option<(&str, Style)> = if commented {
            Some(("●", theme.note))
        } else if pointed {
            Some(("┃", theme.cursor))
        } else {
            None
        };
        // Two columns when the margin has them; otherwise the pointer wins.
        let cells: [Option<(&str, Style)>; 2] =
            if margin >= 2 { [change, pointer] } else { [None, pointer.or(change)] };
        if cells.iter().all(Option::is_none) {
            if margin > 0 {
                let _ = write!(out, "\x1b[{margin}C");
            }
            return;
        }
        out.push_str(&" ".repeat(margin.saturating_sub(2)));
        for cell in cells.iter().skip(2usize.saturating_sub(margin)) {
            match cell {
                Some((glyph, style)) => {
                    style.write_sgr(out);
                    out.push_str(glyph);
                    out.push_str("\x1b[0m");
                }
                None => out.push(' '),
            }
        }
    }

    fn draw_document(&mut self, rows: usize, width: usize, margin: usize, pre: &mut String, out: &mut String) {
        let theme = self.theme;
        // (image, first row shown, rows shown, screen row, column)
        let mut bands: Vec<(usize, usize, usize, usize, usize)> = Vec::new();
        let region = self.region();
        for row in 0..rows {
            let _ = write!(out, "\x1b[{};1H\x1b[0m\x1b[2K", row + 1);
            let index = self.top + row;
            let Some(line) = self.doc.lines.get(index) else { continue };
            self.gutter(index, line, margin, out);
            // The characters of this line that are selected.
            let chosen = region
                .and_then(|region| select::range_on(&region, &self.doc.lines, index))
                .map(|(first, last)| select::char_range(line, first, last));
            if let Some((image, image_row)) = line.image {
                layout::write_spans(&line.spans, &Draw { skip: 0, max: width, links: None }, &|_, _| None, out);
                // A selected picture shows the selection behind it.
                if chosen.is_some() {
                    theme.selected_over(theme.text).write_sgr(out);
                    out.push_str(&" ".repeat(self.doc.images[image].cols));
                    out.push_str("\x1b[0m");
                }
                let column = margin + line.width();
                match bands.last_mut() {
                    Some(b) if b.0 == image && b.1 + b.2 == image_row && b.3 + b.2 == row => b.2 += 1,
                    _ => bands.push((image, image_row, 1, row, column)),
                }
                continue;
            }
            let hits: Vec<(usize, usize, bool)> = self
                .hits
                .iter()
                .enumerate()
                .filter(|(_, h)| h.line == index)
                .map(|(i, h)| (h.start, h.start + h.len, i == self.current_hit))
                .collect();
            let selected = self.selected_link;
            let hovered = self.mouse.hover_link;
            // Whole cells are tinted edge to edge, padding included.
            let solid = line.row.is_some() && matches!(region, Some(select::Region::Cells { .. }));
            let over = |at: usize, span: &Span| -> Option<Style> {
                if chosen.is_some_and(|(from, to)| at >= from && at < to) && (solid || span.role != Role::Frame) {
                    return Some(theme.selected_over(span.style));
                }
                for &(from, to, current) in &hits {
                    if at >= from && at < to {
                        return Some(if current { theme.search_current } else { theme.search_hit });
                    }
                }
                if span.link.is_some() && span.link == selected {
                    return Some(theme.selected);
                }
                // The link under the pointer stands out a little.
                (span.link.is_some() && span.link == hovered).then(|| span.style.bold())
            };
            layout::write_spans(&line.spans, &Draw { skip: 0, max: width, links: Some(&self.doc.links) }, &over, out);
        }

        for (placement, (index, first, count, row, column)) in bands.into_iter().enumerate() {
            let Some((cell_w, cell_h)) = self.size.cell else { break };
            let img = &self.doc.images[index];
            let id = match self.sent.get(&img.info.key) {
                Some(&id) => id,
                None => {
                    let Ok(data) = std::fs::read(&img.info.png) else { continue };
                    let id = self.sent.len() as u32 + 1;
                    image::transmit(id, &data, pre);
                    self.sent.insert(img.info.key, id);
                    id
                }
            };
            // The band of the picture that these rows show, in its own pixels.
            let scale = (img.cols * cell_w) as f64 / img.info.width as f64;
            let per_row = cell_h as f64 / scale;
            let y = ((first as f64 * per_row).round() as u32).min(img.info.height - 1);
            let height = ((count as f64 * per_row).round() as u32).clamp(1, img.info.height - y);
            let _ = write!(out, "\x1b[{};{}H", row + 1, column + 1);
            image::place(id, placement as u32 + 1, img.cols, (y, height, img.info.width), out);
            self.had_images = true;
        }
    }

    fn draw_zoom(&self, lines: &[Line], x: usize, y: usize, rows: usize, out: &mut String) {
        let max = self.size.cols.saturating_sub(2);
        let theme = self.theme;
        let region = self.mouse.selection.map(|s| s.range()).map(|(from, to)| select::region(lines, from, to));
        for row in 0..rows {
            let _ = write!(out, "\x1b[{};1H\x1b[0m\x1b[2K ", row + 1);
            if let Some(line) = lines.get(y + row) {
                let chosen = region
                    .and_then(|region| select::range_on(&region, lines, y + row))
                    .map(|(first, last)| select::char_range(line, first, last));
                let solid = line.row.is_some() && matches!(region, Some(select::Region::Cells { .. }));
                let over = |at: usize, span: &Span| -> Option<Style> {
                    let inside = chosen.is_some_and(|(from, to)| at >= from && at < to);
                    (inside && (solid || span.role != Role::Frame)).then(|| theme.selected_over(span.style))
                };
                layout::write_spans(&line.spans, &Draw { skip: x, max, links: None }, &over, out);
            }
        }
    }

    fn draw_backlinks(
        &self,
        items: &[crate::wiki::Backlink],
        selected: usize,
        rows: usize,
        width: usize,
        margin: usize,
        out: &mut String,
    ) {
        let theme = self.theme;
        let pad = " ".repeat(margin);
        let first = selected.saturating_sub(rows.saturating_sub(3));
        let root = self.path.as_ref().map(|p| crate::wiki::root_of(p));
        for row in 0..rows {
            let _ = write!(out, "\x1b[{};1H\x1b[0m\x1b[2K{pad}", row + 1);
            if row == 0 {
                theme.h1.write_sgr(out);
                let _ =
                    write!(out, "Linked from {} place{}\x1b[0m", items.len(), if items.len() == 1 { "" } else { "s" });
                continue;
            }
            let Some(item) = row.checked_sub(2).and_then(|i| items.get(first + i)) else { continue };
            let name = match &root {
                Some(root) => item.file.strip_prefix(root).unwrap_or(&item.file).display().to_string(),
                None => item.file.display().to_string(),
            };
            let text = truncate(&format!("{name}:{}  {}", item.line + 1, item.text), width.saturating_sub(2));
            let style = if first + row - 2 == selected { theme.selected } else { theme.text };
            style.write_sgr(out);
            let _ = write!(out, " {text} \x1b[0m");
        }
    }

    fn draw_outline(&self, filter: &str, selected: usize, rows: usize, width: usize, margin: usize, out: &mut String) {
        let theme = self.theme;
        let matches = self.outline_matches(filter);
        let position = matches.iter().position(|&i| i == selected).unwrap_or(0);
        let list_rows = rows.saturating_sub(2).max(1);
        let first = position.saturating_sub(list_rows.saturating_sub(1));
        let pad = " ".repeat(margin);
        for row in 0..rows {
            let _ = write!(out, "\x1b[{};1H\x1b[0m\x1b[2K{pad}", row + 1);
            if row == 0 {
                theme.h1.write_sgr(out);
                out.push_str("Outline");
                theme.muted.write_sgr(out);
                let _ = write!(out, "  {}", if filter.is_empty() { "type to filter" } else { filter });
                out.push_str("\x1b[0m");
                continue;
            }
            if row == 1 {
                continue;
            }
            let Some(&heading) = matches.get(first + row - 2) else { continue };
            let h = &self.doc.headings[heading];
            let indent = "  ".repeat((h.level as usize).saturating_sub(1));
            let text = truncate(&format!("{indent}{}", h.text), width.saturating_sub(2));
            let style = if heading == selected {
                theme.selected
            } else if h.level == 1 {
                theme.h3
            } else {
                theme.text
            };
            style.write_sgr(out);
            let _ = write!(out, " {text} \x1b[0m");
        }
        if matches.is_empty() {
            let _ = write!(out, "\x1b[3;1H{pad}");
            theme.muted.write_sgr(out);
            out.push_str(if self.doc.headings.is_empty() {
                "This document has no headings."
            } else {
                "No heading matches."
            });
            out.push_str("\x1b[0m");
        }
    }

    fn draw_help(&self, rows: usize, margin: usize, out: &mut String) {
        const KEYS: &[(&str, &str)] = &[
            ("j k  ↑ ↓  wheel", "scroll"),
            ("space b  d u  g G", "page, half page, top and bottom"),
            ("{  }", "previous, next heading"),
            ("o", "outline: jump to a heading"),
            ("/  n N", "search; next, previous match"),
            ("tab  shift-tab", "select a link; return follows it"),
            ("[  ]", "back, forward"),
            ("", ""),
            ("J  K", "move the cursor to the next, previous block"),
            ("x  or return", "tick or untick the task under the cursor"),
            ("z  or return", "zoom a table or code block to full width"),
            ("y  Y", "copy the block or selection; Y copies as Markdown"),
            ("v", "select block by block with J and K"),
            ("drag", "select text; it is copied when you let go"),
            ("double, triple click", "select a word, a whole block"),
            ("click", "follow a link, tick a task, select a picture"),
            ("right-click", "copy the selection, picture or link under it"),
            ("M", "give the mouse back to the terminal, or take it"),
            ("U", "restart as the newest installed version"),
            ("e", "open your editor at this line"),
            ("c  C", "comment on the block; send the comments to the agent"),
            ("", ""),
            ("B", "backlinks: notes that link to this one"),
            ("E", "export to HTML and open it in the browser"),
            ("R", "load this document's remote images"),
            ("", ""),
            (",  .", "previous, next change since you last read this"),
            ("m", "mark as read"),
            ("p  a", "pin this document; open one that is waiting"),
            ("F  r", "follow changes on or off; reload"),
            ("esc  q", "clear search, selection and cursor; quit"),
        ];
        let theme = self.theme;
        let pad = " ".repeat(margin);
        // In a short pane the blank lines between groups go first.
        let tight = KEYS.len() + 4 > rows;
        let keys: Vec<&(&str, &str)> = KEYS.iter().filter(|k| !(tight && k.0.is_empty())).collect();
        for row in 0..rows {
            let _ = write!(out, "\x1b[{};1H\x1b[0m\x1b[2K{pad}", row + 1);
            if row == 0 {
                theme.h1.write_sgr(out);
                let _ = write!(out, "{NAME} keys\x1b[0m");
            } else if let Some((keys, what)) = row.checked_sub(2).and_then(|i| keys.get(i)) {
                theme.h3.write_sgr(out);
                let _ = write!(out, "{keys:<20}\x1b[0m");
                theme.text.write_sgr(out);
                let _ = write!(out, "{what}\x1b[0m");
            } else if row == keys.len() + 3 {
                theme.muted.write_sgr(out);
                out.push_str("Any key closes this.\x1b[0m");
            }
        }
    }

    fn draw_status(&self, out: &mut String) {
        let theme = self.theme;
        let cols = self.size.cols;
        let name = match &self.path {
            Some(p) => file_name(p),
            None => match &self.origin {
                Some(url) => url.rsplit('/').next().unwrap_or(url).to_string(),
                None => "stdin".into(),
            },
        };
        let folder = self.path.as_ref().and_then(|p| p.parent()).map(display_name).unwrap_or_default();
        let typing = matches!(self.mode, Mode::Search(_) | Mode::Comment(_));
        let middle = match &self.mode {
            Mode::Search(text) => format!("/{text}▏"),
            Mode::Comment(text) => format!("comment: {text}▏"),
            Mode::Outline { .. } => "↑↓ move · return jumps · esc closes".into(),
            Mode::Zoom { .. } => match &self.message {
                Some((text, _)) => text.clone(),
                None => "←→ ↑↓ scroll · drag selects · y copies · esc closes".into(),
            },
            Mode::Backlinks { .. } => "↑↓ move · return opens · esc closes".into(),
            Mode::Help => String::new(),
            Mode::Normal => match (&self.message, self.cursor) {
                (Some((text, _)), _) => text.clone(),
                (None, _) if !self.hits.is_empty() => {
                    format!("“{}” {}/{}", self.query, self.current_hit + 1, self.hits.len())
                }
                (None, Some(block)) => match self.comment_on(block) {
                    Some(text) => format!("● {text}"),
                    None => format!("{} · line {}", self.block_kind_name(block), self.doc.blocks[block].src + 1),
                },
                (None, None) => folder,
            },
        };

        // The right side lists what needs attention first; the least
        // important parts are dropped when the pane is narrow.
        let mut parts: Vec<String> = Vec::new();
        if self.update_ready {
            parts.push("new version (U)".into());
        }
        let blocked = self.remote_blocked();
        if blocked > 0 {
            parts.push(format!("{blocked} remote (R)"));
        }
        if !self.offered.is_empty() {
            parts.push(format!("{} waiting (a)", self.offered.len()));
        }
        if !self.comments.is_empty() {
            parts.push(format!("{} comment{}", self.comments.len(), if self.comments.len() == 1 { "" } else { "s" }));
        }
        if !self.changes.is_empty() {
            parts.push(format!("{} change{}", self.changes.len(), if self.changes.len() == 1 { "" } else { "s" }));
        }
        if self.pinned {
            parts.push("pinned".into());
        }
        if self.follow && self.path.is_some() {
            parts.push("follow".into());
        }
        parts.push(format!("{}%", self.percent()));
        parts.push("? help".into());
        let budget = cols.saturating_sub(str_width(&name) + 6);
        while parts.len() > 2 && str_width(&parts.join(" · ")) + 1 > budget / 2 + budget / 4 {
            // Drop from just before the position, keeping what needs action.
            let drop = parts.len() - 3;
            parts.remove(drop);
        }
        let right = format!("{} ", parts.join(" · "));

        let right_w = str_width(&right);
        let room = cols.saturating_sub(right_w + 1);
        let badge = format!(" {} ", truncate(&name, (room / 2).max(8).min(room.saturating_sub(2))));
        let badge_w = str_width(&badge).min(cols);
        let middle = truncate(&middle, room.saturating_sub(badge_w + 1));
        let fill = cols.saturating_sub(badge_w + 1 + str_width(&middle) + right_w);

        let _ = write!(out, "\x1b[{};1H\x1b[0m", self.size.rows);
        theme.bar_badge.write_sgr(out);
        out.push_str(&truncate(&badge, cols));
        if typing {
            theme.bar_accent.write_sgr(out)
        } else {
            theme.bar.write_sgr(out)
        }
        let _ = write!(out, " {middle}");
        theme.bar.write_sgr(out);
        out.push_str(&" ".repeat(fill));
        if badge_w + 1 + str_width(&middle) + right_w <= cols {
            out.push_str(&right);
        }
        out.push_str("\x1b[0m");
    }
}
