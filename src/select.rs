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

/// What a selection covers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Region {
    /// Everything from one position to another, in reading order.
    Run(Pos, Pos),
    /// Whole cells of a table: these columns, on these rendered lines.
    Cells { first: usize, last: usize, cols: (usize, usize) },
    /// Text inside one cell of a table, which may wrap over several lines.
    Cell { from: Pos, to: Pos, col: usize },
}

/// A line of a table that is only its border.
fn is_rule(line: &Line) -> bool {
    line.row.is_some() && !line.spans.iter().any(|s| s.role != Role::Frame)
}

/// The columns of a table line, each as the cells it spans: first, and one
/// past the last. The separators between columns belong to neither.
fn columns(line: &Line) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let (mut start, mut cell) = (0, 0);
    for span in &line.spans {
        let width: usize = span.text.chars().map(char_width).sum();
        if span.role == Role::Sep {
            out.push((start, cell));
            start = cell + width;
        }
        cell += width;
    }
    out.push((start, usize::MAX));
    out
}

fn column_at(line: &Line, cell: usize) -> usize {
    let all = columns(line);
    all.iter().position(|&(_, end)| cell < end).unwrap_or(all.len() - 1)
}

/// Works out what a selection between two positions covers. Inside one
/// table it goes by cells; anywhere else it runs in reading order.
pub fn region(lines: &[Line], from: Pos, to: Pos) -> Region {
    // A drawing is taken whole once a selection spans more than one of
    // its lines. Within one line, a label can still be picked out.
    let art = |index: usize| lines.get(index).is_some_and(|l| l.art);
    let (mut from, mut to) = (from, to);
    if from.line != to.line {
        if art(from.line) {
            while from.line > 0 && art(from.line - 1) {
                from.line -= 1;
            }
            from.cell = 0;
        }
        if art(to.line) {
            while art(to.line + 1) {
                to.line += 1;
            }
            to.cell = usize::MAX;
        }
    }
    // An end on a border counts as on the row beside it.
    let off_rule = |mut pos: Pos, down: bool| {
        while lines.get(pos.line).is_some_and(is_rule) {
            match (down, pos.line) {
                (true, _) => pos.line += 1,
                (false, 0) => break,
                (false, _) => pos.line -= 1,
            }
        }
        pos
    };
    let (a, b) = (off_rule(from, true), off_rule(to, false));
    let row = |pos: Pos| lines.get(pos.line).filter(|l| !is_rule(l)).and_then(|l| l.row);
    let (Some(first_row), Some(last_row)) = (row(a), row(b)) else { return Region::Run(from, to) };
    if first_row.0 != last_row.0 || a.line > b.line {
        return Region::Run(from, to);
    }
    let (ca, cb) = (column_at(&lines[a.line], a.cell), column_at(&lines[b.line], b.cell));
    if first_row == last_row && ca == cb && a <= b {
        return Region::Cell { from: a, to: b, col: ca };
    }
    // Whole rows: every line of the first and of the last.
    let (mut first, mut last) = (a.line, b.line);
    while first > 0 && lines[first - 1].row == Some(first_row) && !is_rule(&lines[first - 1]) {
        first -= 1;
    }
    while lines.get(last + 1).is_some_and(|l| l.row == Some(last_row) && !is_rule(l)) {
        last += 1;
    }
    Region::Cells { first, last, cols: (ca.min(cb), ca.max(cb)) }
}

/// The cells of one line that a region covers, first and last.
pub fn range_on(region: &Region, lines: &[Line], index: usize) -> Option<(usize, usize)> {
    let line = lines.get(index)?;
    match *region {
        Region::Run(a, b) => (index >= a.line && index <= b.line)
            .then(|| (if index == a.line { a.cell } else { 0 }, if index == b.line { b.cell } else { usize::MAX })),
        Region::Cells { first, last, cols } => {
            if index < first || index > last || is_rule(line) {
                return None;
            }
            let all = columns(line);
            let from = all.get(cols.0)?.0;
            let to = all.get(cols.1).or(all.last())?.1;
            Some((from, to.saturating_sub(1)))
        }
        Region::Cell { from, to, col } => {
            if index < from.line || index > to.line || is_rule(line) {
                return None;
            }
            let (start, end) = *columns(line).get(col)?;
            let first = if index == from.line { from.cell.max(start) } else { start };
            let last = if index == to.line { to.cell.min(end.saturating_sub(1)) } else { end.saturating_sub(1) };
            (first <= last).then_some((first, last))
        }
    }
}

/// The rows of a table on the lines `first..=last`, one line of text each,
/// with a tab between cells. A cell that wraps is one piece again.
fn rows_text(lines: &[Line], first: usize, last: usize, cols: Option<(usize, usize)>) -> String {
    let mut rows: Vec<((usize, usize), Vec<Vec<String>>)> = Vec::new();
    for line in lines.iter().take(last + 1).skip(first).filter(|l| !is_rule(l)) {
        let Some(id) = line.row else { continue };
        let all = columns(line);
        let (from, to) = cols.unwrap_or((0, all.len() - 1));
        if rows.last().is_none_or(|(row, _)| *row != id) {
            rows.push((id, vec![Vec::new(); to.min(all.len() - 1) + 1 - from.min(all.len() - 1)]));
        }
        let cells = &mut rows.last_mut().unwrap().1;
        for (slot, &(start, end)) in cells.iter_mut().zip(all.iter().skip(from)) {
            let part = piece(line, start, end.saturating_sub(1)).unwrap_or_default();
            if !part.trim().is_empty() {
                slot.push(part.trim().to_string());
            }
        }
    }
    let row_text = |cells: &Vec<Vec<String>>| cells.iter().map(|parts| parts.join(" ")).collect::<Vec<_>>().join("\t");
    rows.iter().map(|(_, cells)| row_text(cells)).collect::<Vec<_>>().join("\n")
}

/// The text a region covers.
pub fn text_of(lines: &[Line], region: &Region) -> String {
    match *region {
        Region::Run(from, to) => text(lines, from, to),
        Region::Cells { first, last, cols } => rows_text(lines, first, last, Some(cols)),
        Region::Cell { from, to, .. } => {
            let parts = (from.line..=to.line).filter_map(|index| {
                let (first, last) = range_on(region, lines, index)?;
                piece(&lines[index], first, last).map(|p| p.trim().to_string()).filter(|p| !p.is_empty())
            });
            parts.collect::<Vec<_>>().join(" ")
        }
    }
}

/// The text between two positions, both included, in reading order.
pub fn text(lines: &[Line], from: Pos, to: Pos) -> String {
    let mut out = String::new();
    // How the last line taken joins what follows, and whether a blank line
    // has gone by since.
    let mut join = Join::Break;
    let mut blank = false;
    let end = to.line.min(lines.len().saturating_sub(1));
    let mut index = from.line;
    while index <= end {
        let Some(line) = lines.get(index) else { break };
        let first = if index == from.line { from.cell } else { 0 };
        let last = if index == to.line { to.cell } else { usize::MAX };
        let mut next = index + 1;
        let mut found = if let Some((table, _)) = line.row {
            // A table is taken row by row, so that cells stay whole: a row
            // that the selection only partly reaches is taken entire.
            let mut start = index;
            while start > 0 && lines[start - 1].row == line.row && !is_rule(&lines[start - 1]) {
                start -= 1;
            }
            while next <= end && lines[next].row.is_some_and(|(t, _)| t == table) {
                next += 1;
            }
            while lines.get(next).is_some_and(|l| l.row == lines[next - 1].row && !is_rule(l)) {
                next += 1;
            }
            Some(rows_text(lines, start, next - 1, None)).filter(|t| !t.is_empty())
        } else if line.image.is_some() {
            line.copy.clone()
        } else if line.spans.is_empty() {
            blank = true;
            None
        } else {
            piece(line, first, last)
        };
        let line_join = if line.row.is_some() { Join::Break } else { line.join };
        index = next;
        let Some(found) = found.as_mut() else { continue };
        if line_join != Join::Tight {
            found.truncate(found.trim_end().len());
        }
        // Starting partway into a line leaves no stray space at the front.
        let partway = out.is_empty() && from.cell > 0;
        if partway {
            *found = found.trim_start().to_string();
        }
        // An item of a list inside a list keeps its indentation.
        let fresh = out.is_empty() || blank || join == Join::Break;
        if let (Some(depth), true, false, None) = (line.list.filter(|&d| d > 0), fresh, partway, line.row) {
            found.insert_str(0, &"  ".repeat(depth as usize));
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
        out.push_str(found);
        join = line_join;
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

    const TABLE: &str = "Before\n\n| # | Words said | Note |\n| --- | --- | --- |\n| 1 | Good. Can you hear me fine? I can hear you | first |\n| 2 | And I think | second one |\n\nAfter";

    fn find(lines: &[Line], needle: &str) -> Pos {
        for (line, l) in lines.iter().enumerate() {
            let text: String = l.spans.iter().map(|s| s.text.as_str()).collect();
            if let Some(i) = text.find(needle) {
                return Pos { line, cell: text[..i].chars().map(char_width).sum() };
            }
        }
        panic!("{needle} is not in the document");
    }

    #[test]
    fn inside_one_cell_a_selection_stays_in_it() {
        let l = lines(TABLE, 34);
        // The second column wraps, so this drag crosses lines of one cell.
        let (from, to) = (find(&l, "Good."), find(&l, "hear you"));
        assert!(to.line > from.line, "the cell should wrap");
        let region = region(&l, from, Pos { cell: to.cell + 7, ..to });
        assert!(matches!(region, Region::Cell { col: 1, .. }), "{region:?}");
        assert_eq!(text_of(&l, &region), "Good. Can you hear me fine? I can hear you");
    }

    #[test]
    fn across_cells_a_selection_takes_whole_cells() {
        let l = lines(TABLE, 34);
        let region = region(&l, find(&l, "Good."), find(&l, "And I"));
        assert!(matches!(region, Region::Cells { cols: (1, 1), .. }), "{region:?}");
        assert_eq!(text_of(&l, &region), "Good. Can you hear me fine? I can hear you\nAnd I think");
        let wide = super::region(&l, find(&l, "Good."), find(&l, "second"));
        assert_eq!(text_of(&l, &wide), "Good. Can you hear me fine? I can hear you\tfirst\nAnd I think\tsecond one");
        // Only the chosen columns are marked on a line.
        let Region::Cells { first, .. } = region else { unreachable!() };
        let (a, b) = range_on(&region, &l, first).unwrap();
        assert!(a > 0 && b < 34, "{a}..{b}");
    }

    #[test]
    fn a_run_through_a_table_keeps_cells_whole() {
        let l = lines(TABLE, 34);
        let text = all(&l);
        assert_eq!(
            text,
            "Before\n\n#\tWords said\tNote\n1\tGood. Can you hear me fine? I can hear you\tfirst\n2\tAnd I think\tsecond one\n\nAfter"
        );
    }

    #[test]
    fn a_run_that_ends_inside_a_row_takes_the_whole_row() {
        let l = lines(TABLE, 34);
        let end = find(&l, "Good.");
        let got = text(&l, Pos { line: 0, cell: 0 }, end);
        assert_eq!(got, "Before\n\n#\tWords said\tNote\n1\tGood. Can you hear me fine? I can hear you\tfirst");
    }

    #[test]
    fn a_diagram_is_taken_whole() {
        let l = lines("Above\n\n```mermaid\ngraph TD\n  A[Start] --> B[End]\n```\n\nBelow", 40);
        let (start, end) = (find(&l, "Start"), find(&l, "End"));
        // A drag from one box to the other takes every line of the drawing.
        let Region::Run(a, b) = region(&l, start, end) else { panic!("not a run") };
        assert!(l[a.line].art && a.cell == 0 && b.cell == usize::MAX);
        assert!(!l[a.line - 1].art && !l[b.line + 1].art);
        let text = text_of(&l, &region(&l, start, end));
        assert!(text.starts_with("┌") && text.contains("│ Start │") && text.trim_end().ends_with("┘"), "{text}");
        // On one line, the label alone can be picked.
        let label = region(&l, start, Pos { cell: start.cell + 4, ..start });
        assert_eq!(text_of(&l, &label), "Start");
        // Coming in from above takes the whole drawing too.
        let from_above = text_of(&l, &region(&l, Pos { line: 0, cell: 0 }, start));
        assert!(from_above.starts_with("Above\n\n┌") && from_above.contains("│ End │"), "{from_above}");
    }

    #[test]
    fn nested_lists_keep_their_shape_and_callouts_lose_their_icon() {
        let l = lines("- one\n  - inner that is long enough to wrap\n    - deepest\n- two", 24);
        assert_eq!(all(&l), "• one\n  ◦ inner that is long enough to wrap\n    ▪ deepest\n• two");
        let l = lines("> [!WARNING]\n> Mind the gap.", 40);
        assert_eq!(all(&l), "Warning\nMind the gap.");
    }

    #[test]
    fn no_stray_space_when_starting_partway() {
        let l = lines("- Her ten cuts", 40);
        assert_eq!(text(&l, Pos { line: 0, cell: 1 }, Pos { line: 0, cell: usize::MAX }), "Her ten cuts");
    }
}
