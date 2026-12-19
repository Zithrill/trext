//! Mermaid diagrams drawn as text: flowcharts and sequence diagrams, the two
//! kinds that turn up most in plans and specs. Anything else, or anything
//! this cannot parse, is left to be shown as its source.

use crate::width::str_width;
use std::collections::HashMap;

const UP: u8 = 1;
const DOWN: u8 = 2;
const LEFT: u8 = 4;
const RIGHT: u8 = 8;

/// A grid of characters on which lines join up where they meet.
struct Canvas {
    width: usize,
    height: usize,
    text: Vec<char>,
    lines: Vec<u8>,
}

impl Canvas {
    fn new(width: usize, height: usize) -> Canvas {
        Canvas { width, height, text: vec![' '; width * height], lines: vec![0; width * height] }
    }

    fn join(&mut self, x: usize, y: usize, bits: u8) {
        if x < self.width && y < self.height {
            self.lines[y * self.width + x] |= bits;
        }
    }

    fn put(&mut self, x: usize, y: usize, c: char) {
        if x < self.width && y < self.height {
            self.text[y * self.width + x] = c;
        }
    }

    fn horizontal(&mut self, y: usize, a: usize, b: usize) {
        let (lo, hi) = (a.min(b), a.max(b));
        for x in lo..=hi {
            self.join(x, y, if x > lo { LEFT } else { 0 } | if x < hi { RIGHT } else { 0 });
        }
    }

    fn vertical(&mut self, x: usize, a: usize, b: usize) {
        let (lo, hi) = (a.min(b), a.max(b));
        for y in lo..=hi {
            self.join(x, y, if y > lo { UP } else { 0 } | if y < hi { DOWN } else { 0 });
        }
    }

    /// Writes text, which covers any line under it. A wide character takes
    /// two cells; the second is marked so it is not printed.
    fn write(&mut self, x: usize, y: usize, text: &str) {
        let mut at = x;
        for c in text.chars() {
            self.put(at, y, c);
            at += 1;
            if crate::width::char_width(c) == 2 {
                self.put(at, y, '\0');
                at += 1;
            }
        }
    }

    fn frame(&mut self, x: usize, y: usize, w: usize, h: usize, round: bool) {
        let (right, bottom) = (x + w - 1, y + h - 1);
        let corners = if round { ['╭', '╮', '╰', '╯'] } else { ['┌', '┐', '└', '┘'] };
        for i in x + 1..right {
            self.put(i, y, '─');
            self.put(i, bottom, '─');
        }
        for j in y + 1..bottom {
            self.put(x, j, '│');
            self.put(right, j, '│');
        }
        self.put(x, y, corners[0]);
        self.put(right, y, corners[1]);
        self.put(x, bottom, corners[2]);
        self.put(right, bottom, corners[3]);
    }

    fn rows(&self) -> Vec<String> {
        let mut out = Vec::with_capacity(self.height);
        for y in 0..self.height {
            let mut row = String::new();
            for x in 0..self.width {
                let i = y * self.width + x;
                match self.text[i] {
                    '\0' => {}
                    ' ' => row.push(match self.lines[i] {
                        0 => ' ',
                        b if b & (LEFT | RIGHT) == 0 => '│',
                        b if b & (UP | DOWN) == 0 => '─',
                        b if b == DOWN | RIGHT => '┌',
                        b if b == DOWN | LEFT => '┐',
                        b if b == UP | RIGHT => '└',
                        b if b == UP | LEFT => '┘',
                        b if b == UP | DOWN | RIGHT => '├',
                        b if b == UP | DOWN | LEFT => '┤',
                        b if b == LEFT | RIGHT | DOWN => '┬',
                        b if b == LEFT | RIGHT | UP => '┴',
                        _ => '┼',
                    }),
                    c => row.push(c),
                }
            }
            out.push(row.trim_end().to_string());
        }
        while out.last().is_some_and(|l| l.is_empty()) {
            out.pop();
        }
        out
    }
}

/// Draws a diagram, or returns `None` for a kind this does not cover.
pub fn render(source: &str) -> Option<Vec<String>> {
    let lines: Vec<&str> =
        source.lines().map(|l| l.split("%%").next().unwrap_or("").trim()).filter(|l| !l.is_empty()).collect();
    let first = *lines.first()?;
    let kind = first.split_whitespace().next()?;
    match kind {
        "sequenceDiagram" => sequence(&lines[1..]),
        "graph" | "flowchart" => {
            let sideways = first.split_whitespace().nth(1).is_some_and(|d| matches!(d, "LR" | "RL"));
            flowchart(&lines[1..], sideways)
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Sequence diagrams

fn clean(label: &str) -> String {
    label.replace("<br/>", " ").replace("<br>", " ").trim().trim_matches('"').to_string()
}

fn sequence(lines: &[&str]) -> Option<Vec<String>> {
    enum Step {
        Message { from: usize, to: usize, text: String, dashed: bool, arrow: bool },
        Note { from: usize, to: usize, text: String },
        Frame(String),
    }
    let mut names: Vec<String> = Vec::new();
    let mut labels: HashMap<String, String> = HashMap::new();
    let mut steps: Vec<Step> = Vec::new();
    let index = |names: &mut Vec<String>, name: &str| -> usize {
        let name = name.trim();
        names.iter().position(|n| n == name).unwrap_or_else(|| {
            names.push(name.to_string());
            names.len() - 1
        })
    };

    for line in lines {
        let word = line.split_whitespace().next().unwrap_or("");
        let rest = line[word.len()..].trim();
        match word {
            "participant" | "actor" => {
                let (id, label) = rest.split_once(" as ").unwrap_or((rest, rest));
                index(&mut names, id);
                labels.insert(id.trim().to_string(), clean(label));
            }
            "Note" | "note" => {
                let (place, text) = rest.split_once(':')?;
                let who = place.trim_start_matches("over").trim_start_matches("right of").trim_start_matches("left of");
                let mut ends = who.split(',').map(|n| index(&mut names, n));
                let from = ends.next()?;
                let to = ends.next().unwrap_or(from);
                steps.push(Step::Note { from: from.min(to), to: from.max(to), text: clean(text) });
            }
            "loop" | "alt" | "else" | "opt" | "par" | "and" | "critical" | "break" | "rect" => {
                steps.push(Step::Frame(format!("{word} {rest}").trim().to_string()))
            }
            "end" => steps.push(Step::Frame("end".into())),
            "activate" | "deactivate" | "autonumber" | "title" | "box" | "create" | "destroy" | "link" | "links" => {}
            _ => {
                // A message: `A->>B: text`, with several arrow spellings.
                let (head, text) = line.split_once(':').unwrap_or((line, ""));
                let arrow_at = head.find('-')?;
                let arrow: String =
                    head[arrow_at..].chars().take_while(|c| matches!(c, '-' | '>' | 'x' | ')' | '+')).collect();
                let from = &head[..arrow_at];
                let to = head[arrow_at + arrow.len()..].trim_start_matches(['+', '-']);
                if from.trim().is_empty() || to.trim().is_empty() {
                    return None;
                }
                let (from, to) = (index(&mut names, from), index(&mut names, to));
                steps.push(Step::Message {
                    from,
                    to,
                    text: clean(text),
                    dashed: arrow.starts_with("--"),
                    arrow: arrow.contains('>') || arrow.contains(')') || arrow.contains('x'),
                });
            }
        }
    }
    if names.is_empty() || names.len() > 12 {
        return None;
    }
    let shown: Vec<String> = names.iter().map(|n| labels.get(n).cloned().unwrap_or_else(|| n.clone())).collect();

    // Lifelines sit far enough apart for the widest label between them.
    let count = names.len();
    let mut gap = vec![0usize; count];
    for (i, g) in gap.iter_mut().enumerate().skip(1) {
        *g = (str_width(&shown[i - 1]) + str_width(&shown[i])) / 2 + 6;
    }
    for step in &steps {
        if let Step::Message { from, to, text, .. } = step {
            let (lo, hi) = (*from.min(to), *from.max(to));
            if hi == lo + 1 {
                gap[hi] = gap[hi].max(str_width(text) + 4);
            } else if hi == lo {
                let next = (lo + 1).min(count - 1);
                if next > lo {
                    gap[next] = gap[next].max(str_width(text) + 8);
                }
            }
        }
    }
    let mut column = vec![0usize; count];
    column[0] = str_width(&shown[0]) / 2 + 2;
    for i in 1..count {
        column[i] = column[i - 1] + gap[i];
    }
    let extra = steps
        .iter()
        .map(|s| match s {
            Step::Message { from, to, text, .. } if from == to => column[*from] + str_width(text) + 6,
            Step::Note { from, text, .. } => column[*from] + str_width(text) + 4,
            Step::Frame(text) => str_width(text) + 4,
            _ => 0,
        })
        .max()
        .unwrap_or(0);
    let width = (column[count - 1] + str_width(&shown[count - 1]) / 2 + 4).max(extra);
    let height = 3 + steps.len() * 2 + 2;
    let mut canvas = Canvas::new(width, height);

    for (i, name) in shown.iter().enumerate() {
        let w = str_width(name) + 4;
        let x = column[i] - w / 2;
        canvas.frame(x, 0, w, 3, false);
        canvas.write(x + 2, 1, name);
        canvas.put(column[i], 2, '┬');
        canvas.vertical(column[i], 3, height - 1);
    }
    let mut y = 3;
    for step in &steps {
        match step {
            Step::Message { from, to, text, dashed, arrow } if from == to => {
                let x = column[*from];
                canvas.horizontal(y, x, x + 3);
                canvas.vertical(x + 3, y, y + 1);
                canvas.horizontal(y + 1, x + 1, x + 3);
                canvas.put(x + 1, y + 1, if *arrow { '◀' } else { '─' });
                canvas.write(x + 5, y, text);
                let _ = dashed;
            }
            Step::Message { from, to, text, dashed, arrow } => {
                let (a, b) = (column[*from], column[*to]);
                let (lo, hi) = (a.min(b), a.max(b));
                let space = hi - lo - 1;
                canvas.write(lo + 1 + space.saturating_sub(str_width(text)) / 2, y, text);
                for x in lo + 1..hi {
                    let skip = *dashed && (x - lo) % 2 == 0;
                    canvas.put(x, y + 1, if skip { ' ' } else { '─' });
                }
                if *arrow {
                    if b > a { canvas.put(hi - 1, y + 1, '▶') } else { canvas.put(lo + 1, y + 1, '◀') }
                }
            }
            Step::Note { from, to, text } => {
                let (lo, hi) = (column[*from], column[*to]);
                let w = str_width(text) + 4;
                let x = if hi > lo { (lo + (hi - lo) / 2).saturating_sub(w / 2) } else { lo + 2 };
                canvas.write(x, y, &format!("▏ {text} ▕"));
            }
            Step::Frame(text) => canvas.write(0, y, &format!("╶ {text} ╴")),
        }
        y += 2;
    }
    Some(canvas.rows())
}

// ---------------------------------------------------------------------------
// Flowcharts

struct Node {
    label: String,
    round: bool,
    /// A waypoint on a long edge, not a real node.
    dummy: bool,
    rank: usize,
    x: usize,
    y: usize,
    w: usize,
}

struct Edge {
    from: usize,
    to: usize,
    label: String,
    arrow: bool,
}

/// Reads `id`, `id[label]`, `id(label)`, `id{label}` and friends from the
/// start of `text`. Returns the id, label, roundness and what is left.
fn node(text: &str) -> Option<(String, Option<(String, bool)>, &str)> {
    let text = text.trim_start();
    let id_len =
        text.char_indices().find(|&(_, c)| !(c.is_alphanumeric() || c == '_')).map(|(i, _)| i).unwrap_or(text.len());
    if id_len == 0 {
        return None;
    }
    let id = text[..id_len].to_string();
    let rest = &text[id_len..];
    const SHAPES: &[(&str, &str, bool)] = &[
        ("(((", ")))", true),
        ("((", "))", true),
        ("([", "])", true),
        ("[[", "]]", false),
        ("[(", ")]", true),
        ("{{", "}}", false),
        ("[/", "/]", false),
        ("[\\", "\\]", false),
        ("(", ")", true),
        ("[", "]", false),
        ("{", "}", false),
        (">", "]", false),
    ];
    for (open, close, round) in SHAPES {
        if let Some(body) = rest.strip_prefix(open) {
            let end = body.find(close)?;
            return Some((id, Some((clean(&body[..end]), *round)), &body[end + close.len()..]));
        }
    }
    Some((id, None, rest))
}

/// Reads a link such as `-->`, `---`, `-.->`, `==>`, `-->|label|` or
/// `-- label -->`. Returns the label, whether it has an arrowhead, and the rest.
fn link(text: &str) -> Option<(String, bool, &str)> {
    let text = text.trim_start();
    let is_link = |c: char| matches!(c, '-' | '=' | '.' | '>' | '<');
    let len = text.find(|c| !is_link(c)).unwrap_or(text.len());
    let op = &text[..len];
    if op.chars().filter(|c| matches!(c, '-' | '=' | '.')).count() < 2 {
        return None;
    }
    let rest = text[len..].trim_start();
    if op.ends_with('>') || op.len() >= 3 {
        if let Some(body) = rest.strip_prefix('|') {
            let end = body.find('|')?;
            return Some((clean(&body[..end]), op.contains('>'), &body[end + 1..]));
        }
        return Some((String::new(), op.contains('>'), rest));
    }
    // The label sits inside the link: `-- text -->`.
    let close =
        ["-->", ".->", "==>", "---", "-.-", "==="].iter().filter_map(|c| rest.find(c).map(|i| (i, *c))).min()?;
    let after = &rest[close.0..];
    let closing = after.find(|c| !is_link(c)).unwrap_or(after.len());
    Some((clean(&rest[..close.0]), after[..closing].contains('>'), &after[closing..]))
}

fn flowchart(lines: &[&str], sideways: bool) -> Option<Vec<String>> {
    let mut ids: HashMap<String, usize> = HashMap::new();
    let mut nodes: Vec<Node> = Vec::new();
    let mut edges: Vec<Edge> = Vec::new();
    let mut declare = |nodes: &mut Vec<Node>, id: String, shape: Option<(String, bool)>| -> usize {
        let index = *ids.entry(id.clone()).or_insert_with(|| {
            nodes.push(Node { label: id, round: false, dummy: false, rank: 0, x: 0, y: 0, w: 0 });
            nodes.len() - 1
        });
        if let Some((label, round)) = shape {
            nodes[index].label = label;
            nodes[index].round = round;
        }
        index
    };

    for line in lines {
        let word = line.split_whitespace().next().unwrap_or("");
        if matches!(word, "subgraph" | "end" | "classDef" | "class" | "style" | "linkStyle" | "click" | "direction") {
            continue;
        }
        for statement in line.split(';') {
            let mut rest = statement.trim();
            if rest.is_empty() {
                continue;
            }
            // `A & B --> C`: every node on one side links to every one on the other.
            let mut group = |rest: &mut &str, nodes: &mut Vec<Node>| -> Option<Vec<usize>> {
                let mut found = Vec::new();
                loop {
                    let (id, shape, after) = node(rest)?;
                    found.push(declare(nodes, id, shape));
                    let after = after.trim_start();
                    // A style class after the node is ignored.
                    let after = match after.strip_prefix(":::") {
                        Some(class) => class.trim_start_matches(|c: char| c.is_alphanumeric() || c == '_').trim_start(),
                        None => after,
                    };
                    match after.strip_prefix('&') {
                        Some(more) => *rest = more,
                        None => {
                            *rest = after;
                            return Some(found);
                        }
                    }
                }
            };
            let mut left = group(&mut rest, &mut nodes)?;
            while !rest.trim().is_empty() {
                let (label, arrow, after) = link(rest)?;
                rest = after;
                let right = group(&mut rest, &mut nodes)?;
                for &from in &left {
                    for &to in &right {
                        edges.push(Edge { from, to, label: label.clone(), arrow });
                    }
                }
                left = right;
            }
        }
    }
    let real = nodes.len();
    if real == 0 || real > 40 {
        return None;
    }

    // Ranks: the longest path from a source. An edge that closes a cycle is
    // found by a depth-first walk and laid out backwards.
    let mut state = vec![0u8; real];
    let mut backward = vec![false; edges.len()];
    fn walk(v: usize, edges: &[Edge], state: &mut [u8], backward: &mut [bool]) {
        state[v] = 1;
        for (i, e) in edges.iter().enumerate() {
            if e.from != v || e.from == e.to {
                continue;
            }
            match state[e.to] {
                0 => walk(e.to, edges, state, backward),
                1 => backward[i] = true,
                _ => {}
            }
        }
        state[v] = 2;
    }
    for v in 0..real {
        if state[v] == 0 {
            walk(v, &edges, &mut state, &mut backward);
        }
    }
    let ends = |i: usize, e: &Edge| if backward[i] { (e.to, e.from) } else { (e.from, e.to) };
    for _ in 0..real {
        let mut moved = false;
        for (i, e) in edges.iter().enumerate() {
            let (a, b) = ends(i, e);
            if a != b && nodes[b].rank < nodes[a].rank + 1 {
                nodes[b].rank = nodes[a].rank + 1;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }

    // An edge across several ranks gets a waypoint in each rank it crosses.
    // (from, to, label, arrow at the far end, arrow at the near end)
    let mut segments: Vec<(usize, usize, String, bool, bool)> = Vec::new();
    for (i, e) in edges.iter().enumerate() {
        let (a, b) = ends(i, e);
        if a == b {
            continue;
        }
        let (far_arrow, near_arrow) = if backward[i] { (false, e.arrow) } else { (e.arrow, false) };
        let mut previous = a;
        for rank in nodes[a].rank + 1..nodes[b].rank {
            nodes.push(Node { label: String::new(), round: false, dummy: true, rank, x: 0, y: 0, w: 1 });
            let waypoint = nodes.len() - 1;
            segments.push((
                previous,
                waypoint,
                if previous == a { e.label.clone() } else { String::new() },
                false,
                previous == a && near_arrow,
            ));
            previous = waypoint;
        }
        segments.push((
            previous,
            b,
            if previous == a { e.label.clone() } else { String::new() },
            far_arrow,
            previous == a && near_arrow,
        ));
    }

    let ranks = nodes.iter().map(|n| n.rank).max().unwrap_or(0) + 1;
    let mut layers: Vec<Vec<usize>> = vec![Vec::new(); ranks];
    for (i, n) in nodes.iter().enumerate() {
        layers[n.rank].push(i);
    }
    for n in nodes.iter_mut().filter(|n| !n.dummy) {
        n.w = (str_width(&n.label) + 4).max(5);
    }
    // Where a node would like to be: the average of the nodes that lead to it.
    let wish = |nodes: &[Node], v: usize, sideways: bool| -> Option<usize> {
        let from: Vec<usize> = segments
            .iter()
            .filter(|s| s.1 == v)
            .map(|s| if sideways { nodes[s.0].y + 1 } else { nodes[s.0].x + nodes[s.0].w / 2 })
            .collect();
        (!from.is_empty()).then(|| from.iter().sum::<usize>() / from.len())
    };

    // The widest label on the edges leaving each rank.
    let label_room: Vec<usize> = (0..ranks)
        .map(|rank| segments.iter().filter(|s| nodes[s.0].rank == rank).map(|s| str_width(&s.2)).max().unwrap_or(0))
        .collect();
    if sideways {
        // Ranks are columns; nodes stack downwards within one.
        let mut x = 0;
        for rank in 0..ranks {
            let width = layers[rank].iter().map(|&v| nodes[v].w).max().unwrap_or(1);
            let mut order = layers[rank].clone();
            order.sort_by_key(|&v| wish(&nodes, v, true).unwrap_or(usize::MAX / 2));
            let mut cursor = 0;
            for v in order {
                let y = wish(&nodes, v, true).map(|c| c.saturating_sub(1)).unwrap_or(cursor).max(cursor);
                nodes[v].y = y;
                nodes[v].x = x;
                if nodes[v].dummy {
                    nodes[v].w = width;
                }
                cursor = y + 4;
            }
            x += width + (label_room[rank] + 5).max(6);
        }
    } else {
        // Ranks are rows; nodes sit side by side within one.
        for rank in 0..ranks {
            let mut order = layers[rank].clone();
            order.sort_by_key(|&v| wish(&nodes, v, false).unwrap_or(usize::MAX / 2));
            let mut cursor = 0;
            for v in order {
                let x = wish(&nodes, v, false).map(|c| c.saturating_sub(nodes[v].w / 2)).unwrap_or(cursor).max(cursor);
                nodes[v].x = x;
                nodes[v].y = rank * 6;
                cursor = x + nodes[v].w + 3;
            }
        }
    }

    let width =
        nodes.iter().map(|n| n.x + n.w).max().unwrap_or(1) + label_room.iter().copied().max().unwrap_or(0).max(20) + 2;
    let height = nodes.iter().map(|n| n.y + 3).max().unwrap_or(3) + 1;
    let mut canvas = Canvas::new(width, height);
    for (from, to, label, far_arrow, near_arrow) in &segments {
        let (a, b) = (&nodes[*from], &nodes[*to]);
        if sideways {
            let (start, end) = (a.x + a.w, b.x.saturating_sub(1));
            let (ya, yb) = (a.y + 1, b.y + 1);
            let turn = end.saturating_sub(2).max(start);
            canvas.horizontal(ya, start, turn);
            canvas.vertical(turn, ya, yb);
            canvas.horizontal(yb, turn, end);
            if *far_arrow {
                canvas.put(end, yb, '▶');
            }
            if *near_arrow {
                canvas.put(start, ya, '◀');
            }
            if !label.is_empty() {
                canvas.write(start + 1, ya.saturating_sub(1), label);
            }
        } else {
            let (xa, xb) = (a.x + a.w / 2, b.x + b.w / 2);
            let top = a.y + 3;
            canvas.vertical(xa, top, top + 1);
            canvas.horizontal(top + 1, xa, xb);
            canvas.vertical(xb, top + 1, top + 2);
            if *far_arrow {
                canvas.put(xb, top + 2, '▼');
            }
            if *near_arrow {
                canvas.put(xa, top, '▲');
            }
            // The label goes beside the arrowhead, where edges no longer share a line.
            if !label.is_empty() {
                canvas.write(xb + 2, top + 2, label);
            }
        }
    }
    for n in &nodes {
        if n.dummy {
            // A waypoint just carries its line across the rank.
            if sideways {
                canvas.horizontal(n.y + 1, n.x.saturating_sub(1), n.x + n.w);
            } else {
                canvas.vertical(n.x, n.y.saturating_sub(1), n.y + 3);
            }
            continue;
        }
        for row in 0..3 {
            for col in 0..n.w {
                canvas.put(n.x + col, n.y + row, ' ');
                canvas.lines[(n.y + row) * canvas.width + n.x + col] = 0;
            }
        }
        canvas.frame(n.x, n.y, n.w, 3, n.round);
        canvas.write(n.x + (n.w - str_width(&n.label)) / 2, n.y + 1, &n.label);
    }
    Some(canvas.rows())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flowchart_top_down() {
        let rows = render("graph TD\n  A[Start] --> B{Check}\n  B -->|yes| C[Done]\n  B -->|no| D[Retry]\n  D --> B\n")
            .unwrap();
        let text = rows.join("\n");
        for label in ["Start", "Check", "Done", "Retry", "yes", "no"] {
            assert!(text.contains(label), "{label} missing in\n{text}");
        }
        assert!(text.contains('▼') && text.contains('▲'), "{text}");
        assert!(rows[0].contains("┌") && rows[1].contains("│ Start │"), "{text}");
    }

    #[test]
    fn flowchart_sideways_and_chains() {
        let rows = render("flowchart LR\n  a --> b --> c\n  a -. later .-> c\n").unwrap();
        let text = rows.join("\n");
        assert!(text.contains("│ a │") && text.contains("│ c │") && text.contains('▶'), "{text}");
        assert!(text.contains("later"), "{text}");
    }

    #[test]
    fn sequence_diagram() {
        let rows = render(
            "sequenceDiagram\n  participant A as Alice\n  A->>Bob: Hello\n  Bob-->>A: Hi\n  Note over A,Bob: done\n",
        )
        .unwrap();
        let text = rows.join("\n");
        assert!(text.contains("│ Alice │") && text.contains("│ Bob │"), "{text}");
        assert!(text.contains("Hello") && text.contains('▶') && text.contains('◀') && text.contains("done"), "{text}");
    }

    #[test]
    fn other_kinds_are_left_alone() {
        assert_eq!(render("pie title Pets\n \"Dogs\" : 3"), None);
        assert_eq!(render("graph TD\n ???"), None);
    }
}
