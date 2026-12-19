//! Selecting text in the rendered document. A selection is held in document
//! coordinates (a rendered line and a cell on it), so it can run past the
//! edge of the screen, and what is copied is the document's text: wrapped
//! lines are joined again, and margins, bars and borders are left out.

use crate::layout::{Join, Line, Role, Span};
use crate::width::char_width;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pos {
    pub line: usize,
    pub cell: usize,
}

/// Each character of a line with the cell it starts at and its span.
fn cells(line: &Line) -> impl Iterator<Item = (char, usize, &Span)> {
    let mut cell = 0;
    line.spans.iter().flat_map(|span| span.text.chars().map(move |c| (c, span))).map(move |(c, span)| {
        let at = cell;
        cell += char_width(c);
        (c, at, span)
    })
}

/// Whether a character that starts at `at` lies in the cells `first..=last`.
/// One with no width of its own belongs to the cell before it.
fn within(c: char, at: usize, first: usize, last: usize) -> bool {
    match char_width(c) {
        0 => at > first && at - 1 <= last,
        w => at + w > first && at <= last,
    }
}

pub fn span_at(line: &Line, cell: usize) -> Option<&Span> {
    cells(line).find(|&(c, at, _)| char_width(c) > 0 && within(c, at, cell, cell)).map(|(_, _, span)| span)
}

/// The link under a cell, as an index into the document's links.
pub fn link_at(line: &Line, cell: usize) -> Option<usize> {
    span_at(line, cell).and_then(|span| span.link)
}

/// The characters of a line that fall in the cells `first..=last`, as a
/// range of character indices, for drawing the selection.
pub fn char_range(line: &Line, first: usize, last: usize) -> (usize, usize) {
    let mut range: Option<(usize, usize)> = None;
    for (index, (c, at, _)) in cells(line).enumerate() {
        if within(c, at, first, last) {
            range = Some((range.map_or(index, |r| r.0), index + 1));
        }
    }
    range.unwrap_or((0, 0))
}

/// The cells of the word under `cell`, first and last. A word is a run of
/// letters, digits and underscores; any other character stands alone.
/// `None` over a space or decoration.
pub fn word_at(line: &Line, cell: usize) -> Option<(usize, usize)> {
    let all: Vec<(char, usize, &Span)> = cells(line).collect();
    let here = all.iter().position(|&(c, at, _)| char_width(c) > 0 && within(c, at, cell, cell))?;
    let (c, at, span) = all[here];
    if span.role != Role::Text || c.is_whitespace() {
        return None;
    }
    let wordy = |c: char| c.is_alphanumeric() || c == '_';
    let end_of = |i: usize| all[i].1 + char_width(all[i].0).max(1) - 1;
    if !wordy(c) {
        return Some((at, end_of(here)));
    }
    let same = |i: usize| all[i].2.role == Role::Text && (wordy(all[i].0) || char_width(all[i].0) == 0);
    let (mut from, mut to) = (here, here);
    while from > 0 && same(from - 1) {
        from -= 1;
    }
    while to + 1 < all.len() && same(to + 1) {
        to += 1;
    }
    Some((all[from].1, end_of(to)))
}

/// The text of one line within `first..=last`. `None` for a line that is
/// only decoration, such as a rule or a table's border.
fn piece(line: &Line, first: usize, last: usize) -> Option<String> {
    if !line.spans.iter().any(|s| s.role != Role::Frame) {
        return None;
    }
    let mut out = String::new();
    let mut gap: Option<*const Span> = None;
    for (c, at, span) in cells(line) {
        if !within(c, at, first, last) {
            continue;
        }
        match span.role {
            Role::Text => out.push(c),
            Role::Frame => {}
            // One tab for the whole gap, however wide it is drawn.
            Role::Sep => {
                if gap != Some(span as *const Span) {
                    out.push('\t');
                    gap = Some(span as *const Span);
                }
            }
        }
    }
    Some(out)
}

/// The text between two positions, both included.
pub fn text(lines: &[Line], from: Pos, to: Pos) -> String {
    let mut out = String::new();
    // How the last line taken joins what follows, and whether a blank line
    // has gone by since.
    let mut join = Join::Break;
    let mut blank = false;
    for index in from.line..=to.line.min(lines.len().saturating_sub(1)) {
        let Some(line) = lines.get(index) else { break };
        let first = if index == from.line { from.cell } else { 0 };
        let last = if index == to.line { to.cell } else { usize::MAX };
        let found = if line.image.is_some() {
            line.copy.clone()
        } else if line.spans.is_empty() {
            blank = true;
            None
        } else {
            piece(line, first, last)
        };
        let Some(mut found) = found else { continue };
        if line.join != Join::Tight {
            found.truncate(found.trim_end().len());
        }
        if !out.is_empty() {
            match (blank, join) {
                (true, _) => out.push_str("\n\n"),
                (_, Join::Space) => out.push(' '),
                (_, Join::Tight) => {}
                (_, Join::Break) => out.push('\n'),
            }
        }
        blank = false;
        out.push_str(&found);
        join = line.join;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{self, Options};
    use crate::style::Theme;

    fn lines(source: &str, width: usize) -> Vec<Line> {
        let opts = Options {
            width,
            cell: None,
            max_image_rows: 20,
            base_dir: std::path::PathBuf::from("."),
            theme: Theme::plain(),
            color: false,
            app: "trext-test",
            notes: None,
            origin: None,
            fetched: Default::default(),
            headings: None,
        };
        layout::layout(&crate::md::parse(source), &opts).lines
    }

    fn all(lines: &[Line]) -> String {
        text(lines, Pos { line: 0, cell: 0 }, Pos { line: lines.len(), cell: usize::MAX })
    }

    #[test]
    fn wrapped_paragraph_copies_as_one_line() {
        let l = lines("The quick brown fox jumps over the lazy dog and keeps on running.\n\nSecond one.", 20);
        assert!(l.len() > 4);
        assert_eq!(all(&l), "The quick brown fox jumps over the lazy dog and keeps on running.\n\nSecond one.");
    }

    #[test]
    fn part_of_a_line() {
        let l = lines("alpha beta gamma", 40);
        assert_eq!(text(&l, Pos { line: 0, cell: 6 }, Pos { line: 0, cell: 9 }), "beta");
        assert_eq!(word_at(&l[0], 7), Some((6, 9)));
        assert_eq!(word_at(&l[0], 5), None);
        assert_eq!(char_range(&l[0], 6, 9), (6, 10));
    }

    #[test]
    fn code_keeps_its_lines_and_loses_its_frame() {
        let l = lines("```\nfn main() {\n\n    a_very_long_function_name_that_wraps();\n}\n```", 24);
        assert_eq!(all(&l), "fn main() {\n\n    a_very_long_function_name_that_wraps();\n}");
    }

    #[test]
    fn quotes_lists_and_tables() {
        let l = lines("> quoted words that wrap around here\n\n- one\n- two is long enough to wrap", 16);
        assert_eq!(all(&l), "quoted words that wrap around here\n\n• one\n• two is long enough to wrap");
        let l = lines("| a | bb |\n| --- | ---: |\n| 1 | 2 |", 40);
        assert_eq!(all(&l), "a\tbb\n1\t2");
    }

    #[test]
    fn headings_drop_their_rule() {
        let l = lines("# Title\n\nBody", 30);
        assert_eq!(all(&l), "Title\n\nBody");
    }
}
