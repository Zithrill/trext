//! A Markdown parser: CommonMark's everyday subset plus GitHub tables, task
//! lists, strikethrough, bare-URL links, callouts, footnotes, emoji codes and
//! TeX maths. It aims to read real documents well, not to pass the CommonMark
//! conformance suite.

use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub enum Inline {
    Text(String),
    Code(String),
    Emph(Vec<Inline>),
    Strong(Vec<Inline>),
    Strike(Vec<Inline>),
    Link {
        text: Vec<Inline>,
        url: String,
    },
    Image {
        alt: String,
        url: String,
    },
    /// TeX source between dollar signs.
    Math(String),
    /// A reference to footnote number N, counted from 1.
    Footnote(usize),
    SoftBreak,
    HardBreak,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub blocks: Vec<Block>,
    pub task: Option<bool>,
    pub line: usize,
}

/// A GitHub or Obsidian callout: `> [!NOTE] Optional title`.
#[derive(Debug, Clone, PartialEq)]
pub struct Callout {
    pub kind: String,
    pub title: String,
}

/// `line` is the zero-based source line a block starts on.
#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Heading { level: u8, inlines: Vec<Inline>, line: usize },
    Paragraph { inlines: Vec<Inline>, line: usize },
    Code { lang: String, text: String, line: usize },
    Quote { callout: Option<Callout>, blocks: Vec<Block>, line: usize },
    Math { text: String, line: usize },
    Footnote { number: usize, blocks: Vec<Block>, line: usize },
    List { ordered: bool, start: usize, tight: bool, items: Vec<Item>, line: usize },
    Table { aligns: Vec<Align>, head: Vec<Vec<Inline>>, rows: Vec<Vec<Vec<Inline>>>, line: usize },
    Rule { line: usize },
}

/// What inline parsing needs to know about the rest of the document.
#[derive(Default)]
pub struct Refs {
    /// Link reference definitions, by lowercased label.
    links: HashMap<String, String>,
    /// Footnote labels in the order they are defined.
    notes: Vec<String>,
}

/// A footnote definition: its label, source line and text lines.
type Note = (String, usize, Vec<String>);

struct Src {
    no: usize,
    text: String,
}

pub fn parse(source: &str) -> Vec<Block> {
    let mut lines: Vec<Src> = source.lines().enumerate().map(|(no, l)| Src { no, text: expand_tabs(l) }).collect();

    let mut blocks = Vec::new();
    // Front matter: a leading `---` block of metadata, shown as YAML.
    if lines.first().is_some_and(|l| l.text.trim_end() == "---") {
        if let Some(end) = lines.iter().skip(1).position(|l| matches!(l.text.trim_end(), "---" | "...")) {
            let body: Vec<&str> = lines[1..=end].iter().map(|l| l.text.as_str()).collect();
            blocks.push(Block::Code { lang: "yaml".into(), text: body.join("\n"), line: 0 });
            lines.drain(..end + 2);
        }
    }

    let (refs, notes) = collect_refs(&mut lines);
    let view: Vec<(usize, &str)> = lines.iter().map(|l| (l.no, l.text.as_str())).collect();
    blocks.extend(parse_blocks(&view, &refs));
    if let Some(first) = notes.first() {
        blocks.push(Block::Rule { line: first.1 });
    }
    for (index, (_, no, text)) in notes.iter().enumerate() {
        let view: Vec<(usize, &str)> = text.iter().enumerate().map(|(k, t)| (no + k, t.as_str())).collect();
        blocks.push(Block::Footnote { number: index + 1, blocks: parse_blocks(&view, &refs), line: *no });
    }
    blocks
}

fn expand_tabs(line: &str) -> String {
    if !line.contains('\t') {
        return line.to_string();
    }
    let mut out = String::with_capacity(line.len() + 8);
    let mut col = 0;
    for c in line.chars() {
        if c == '\t' {
            let n = 4 - col % 4;
            out.extend(std::iter::repeat_n(' ', n));
            col += n;
        } else {
            out.push(c);
            col += 1;
        }
    }
    out
}

/// Pulls `[label]: url` and `[^label]: text` definitions out of the document.
/// Lines inside fenced code are left alone.
fn collect_refs(lines: &mut Vec<Src>) -> (Refs, Vec<Note>) {
    let mut refs = Refs::default();
    let mut notes: Vec<Note> = Vec::new();
    let mut in_note = false;
    let mut fence: Option<(char, usize)> = None;
    lines.retain(|l| {
        let t = l.text.trim_start();
        // Indented lines right after a footnote definition continue it.
        if in_note {
            if !t.is_empty() && indent_of(&l.text) >= 2 {
                notes.last_mut().unwrap().2.push(t.to_string());
                return false;
            }
            in_note = false;
        }
        if let Some((ch, n)) = fence {
            if is_closing_fence(t, ch, n) {
                fence = None;
            }
            return true;
        }
        if let Some((ch, n, _)) = fence_open(&l.text) {
            fence = Some((ch, n));
            return true;
        }
        if indent_of(&l.text) > 3 || !t.starts_with('[') {
            return true;
        }
        let Some(close) = t.find("]:") else { return true };
        if let Some(label) = t[..close].strip_prefix("[^") {
            if label.is_empty() || label.contains(' ') {
                return true;
            }
            refs.notes.push(label.to_lowercase());
            notes.push((label.to_lowercase(), l.no, vec![t[close + 2..].trim().to_string()]));
            in_note = true;
            return false;
        }
        let label = t[1..close].trim().to_lowercase();
        let rest = t[close + 2..].trim();
        if label.is_empty() || rest.is_empty() {
            return true;
        }
        let url = rest.split_whitespace().next().unwrap_or("");
        let url = url.trim_start_matches('<').trim_end_matches('>');
        refs.links.entry(label).or_insert_with(|| url.to_string());
        false
    });
    (refs, notes)
}

fn indent_of(s: &str) -> usize {
    s.len() - s.trim_start_matches(' ').len()
}

fn is_blank(s: &str) -> bool {
    s.trim().is_empty()
}

/// An opening code fence: its character, length and info string.
fn fence_open(line: &str) -> Option<(char, usize, &str)> {
    if indent_of(line) > 3 {
        return None;
    }
    let t = line.trim_start();
    let ch = t.chars().next()?;
    if ch != '`' && ch != '~' {
        return None;
    }
    let n = t.chars().take_while(|&c| c == ch).count();
    if n < 3 {
        return None;
    }
    let info = t[n..].trim();
    if ch == '`' && info.contains('`') {
        return None;
    }
    Some((ch, n, info))
}

fn is_closing_fence(trimmed: &str, ch: char, n: usize) -> bool {
    let count = trimmed.chars().take_while(|&c| c == ch).count();
    count >= n && trimmed[count..].trim().is_empty()
}

fn heading(line: &str) -> Option<(u8, &str)> {
    if indent_of(line) > 3 {
        return None;
    }
    let t = line.trim_start();
    let n = t.chars().take_while(|&c| c == '#').count();
    if n == 0 || n > 6 {
        return None;
    }
    let rest = &t[n..];
    if !rest.is_empty() && !rest.starts_with(' ') {
        return None;
    }
    let mut text = rest.trim();
    // A closing run of #s is decoration.
    let stripped = text.trim_end_matches('#');
    if stripped.is_empty() || stripped.ends_with(' ') {
        text = stripped.trim_end();
    }
    Some((n as u8, text))
}

fn is_rule(line: &str) -> bool {
    if indent_of(line) > 3 {
        return false;
    }
    let t = line.trim();
    let Some(ch) = t.chars().next() else { return false };
    if !matches!(ch, '-' | '*' | '_') {
        return false;
    }
    t.chars().all(|c| c == ch || c == ' ') && t.chars().filter(|&c| c == ch).count() >= 3
}

struct Marker {
    ordered: bool,
    /// The bullet character, or the delimiter after an ordered number.
    kind: char,
    start: usize,
    /// Columns from the line start to the item's content.
    content: usize,
    indent: usize,
}

fn list_marker(line: &str) -> Option<Marker> {
    let indent = indent_of(line);
    let t = &line[indent..];
    let mut chars = t.chars();
    let first = chars.next()?;
    let (ordered, kind, start, width) = if matches!(first, '-' | '+' | '*') {
        (false, first, 0, 1)
    } else if first.is_ascii_digit() {
        let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits > 9 {
            return None;
        }
        let delim = t[digits..].chars().next()?;
        if delim != '.' && delim != ')' {
            return None;
        }
        (true, delim, t[..digits].parse().unwrap_or(1), digits + 1)
    } else {
        return None;
    };
    let rest = &t[width..];
    if !rest.is_empty() && !rest.starts_with(' ') {
        return None;
    }
    let spaces = indent_of(rest);
    let pad = if rest.trim().is_empty() || spaces > 4 { 1 } else { spaces };
    Some(Marker { ordered, kind, start, content: indent + width + pad, indent })
}

fn html_block_start(line: &str) -> bool {
    if indent_of(line) > 3 {
        return false;
    }
    let t = line.trim_start();
    let Some(rest) = t.strip_prefix('<') else { return false };
    if rest.starts_with("!--") {
        return true;
    }
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
    if name.is_empty() {
        return false;
    }
    let after = rest[name.len()..].chars().next();
    if !matches!(after, None | Some(' ') | Some('>') | Some('/')) {
        return false;
    }
    const BLOCK_TAGS: &[&str] = &[
        "p",
        "div",
        "img",
        "a",
        "details",
        "summary",
        "table",
        "thead",
        "tbody",
        "tr",
        "td",
        "th",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "ul",
        "ol",
        "li",
        "br",
        "hr",
        "center",
        "picture",
        "source",
        "pre",
        "blockquote",
        "section",
        "figure",
        "figcaption",
        "video",
        "iframe",
        "audio",
        "embed",
        "object",
        "kbd",
        "sub",
        "sup",
        "span",
        "b",
        "i",
        "em",
        "strong",
        "code",
    ];
    BLOCK_TAGS.contains(&name.to_lowercase().as_str())
}

fn table_delimiter(line: &str) -> Option<Vec<Align>> {
    let t = line.trim();
    if !t.contains('-') || !(t.contains('|') || t.contains(':')) {
        return None;
    }
    let cells = split_row(t);
    let mut aligns = Vec::new();
    for cell in cells {
        let c = cell.trim();
        let core = c.trim_start_matches(':').trim_end_matches(':');
        if core.is_empty() || !core.chars().all(|ch| ch == '-') {
            return None;
        }
        aligns.push(match (c.starts_with(':'), c.ends_with(':')) {
            (true, true) => Align::Center,
            (false, true) => Align::Right,
            _ => Align::Left,
        });
    }
    if aligns.is_empty() { None } else { Some(aligns) }
}

/// Splits a table row on unescaped pipes outside code spans.
fn split_row(line: &str) -> Vec<String> {
    let t = line.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut in_code = false;
    let mut chars = t.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                cur.push('|');
                chars.next();
            }
            '`' => {
                in_code = !in_code;
                cur.push(c);
            }
            '|' if !in_code => {
                cells.push(std::mem::take(&mut cur));
            }
            _ => cur.push(c),
        }
    }
    if !cur.trim().is_empty() {
        cells.push(cur);
    }
    cells.iter().map(|c| c.trim().to_string()).collect()
}

/// Whether a line begins a block that may interrupt a paragraph.
fn starts_block(line: &str) -> bool {
    if fence_open(line).is_some() || heading(line).is_some() || is_rule(line) {
        return true;
    }
    if indent_of(line) <= 3 && line.trim_start().starts_with('>') {
        return true;
    }
    if let Some(m) = list_marker(line) {
        let has_text = !line[m.content.min(line.len())..].trim().is_empty();
        return has_text && (!m.ordered || m.start == 1);
    }
    html_block_start(line)
}

fn parse_blocks(lines: &[(usize, &str)], refs: &Refs) -> Vec<Block> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let (no, line) = lines[i];
        if is_blank(line) {
            i += 1;
            continue;
        }

        if let Some((ch, n, info)) = fence_open(line) {
            let strip = indent_of(line);
            let mut body = Vec::new();
            i += 1;
            while i < lines.len() {
                let l = lines[i].1;
                i += 1;
                if indent_of(l) <= 3 && is_closing_fence(l.trim_start(), ch, n) {
                    break;
                }
                let cut = indent_of(l).min(strip);
                body.push(&l[cut..]);
            }
            let lang = info.split_whitespace().next().unwrap_or("").trim_matches(|c| c == '{' || c == '}' || c == '.');
            out.push(Block::Code { lang: lang.to_lowercase(), text: body.join("\n"), line: no });
            continue;
        }

        if let Some((level, text)) = heading(line) {
            out.push(Block::Heading { level, inlines: parse_inlines(text, refs), line: no });
            i += 1;
            continue;
        }

        if is_rule(line) {
            out.push(Block::Rule { line: no });
            i += 1;
            continue;
        }

        if indent_of(line) <= 3 && line.trim_start().starts_with('>') {
            let mut inner: Vec<(usize, &str)> = Vec::new();
            while i < lines.len() {
                let (n, l) = lines[i];
                let t = l.trim_start();
                if indent_of(l) <= 3 && t.starts_with('>') {
                    let rest = &t[1..];
                    inner.push((n, rest.strip_prefix(' ').unwrap_or(rest)));
                } else if !is_blank(l) && !starts_block(l) && inner.last().is_some_and(|p| !is_blank(p.1)) {
                    inner.push((n, l));
                } else {
                    break;
                }
                i += 1;
            }
            let mut callout = None;
            if let Some(rest) = inner.first().and_then(|l| l.1.trim().strip_prefix("[!")) {
                if let Some(close) = rest.find(']') {
                    let kind = &rest[..close];
                    if !kind.is_empty() && kind.chars().all(|c| c.is_ascii_alphabetic()) {
                        // Obsidian adds + or - after the bracket to fold the callout.
                        let title = rest[close + 1..].trim().trim_start_matches(['+', '-']).trim();
                        callout = Some(Callout { kind: kind.to_lowercase(), title: title.to_string() });
                        inner.remove(0);
                    }
                }
            }
            out.push(Block::Quote { callout, blocks: parse_blocks(&inner, refs), line: no });
            continue;
        }

        if let Some(first) = list_marker(line) {
            let (block, next) = parse_list(lines, i, &first, refs);
            out.push(block);
            i = next;
            continue;
        }

        if indent_of(line) >= 4 {
            let mut body = Vec::new();
            while i < lines.len() && (is_blank(lines[i].1) || indent_of(lines[i].1) >= 4) {
                let l = lines[i].1;
                body.push(if l.len() >= 4 { &l[4..] } else { "" });
                i += 1;
            }
            while body.last().is_some_and(|l| l.trim().is_empty()) {
                body.pop();
            }
            out.push(Block::Code { lang: String::new(), text: body.join("\n"), line: no });
            continue;
        }

        if html_block_start(line) {
            let mut raw = Vec::new();
            while i < lines.len() && !is_blank(lines[i].1) {
                raw.push(lines[i].1.trim());
                i += 1;
            }
            let inlines = parse_inlines(&raw.join("\n"), refs);
            if inlines.iter().any(|x| !matches!(x, Inline::SoftBreak | Inline::HardBreak)) {
                out.push(Block::Paragraph { inlines, line: no });
            }
            continue;
        }

        if line.contains('|') && i + 1 < lines.len() {
            if let Some(aligns) = table_delimiter(lines[i + 1].1) {
                let head = split_row(line);
                if head.len() == aligns.len() {
                    let head = head.iter().map(|c| parse_inlines(c, refs)).collect();
                    let mut rows = Vec::new();
                    i += 2;
                    while i < lines.len() && !is_blank(lines[i].1) && !starts_block(lines[i].1) {
                        let mut cells: Vec<Vec<Inline>> =
                            split_row(lines[i].1).iter().map(|c| parse_inlines(c, refs)).collect();
                        cells.resize(aligns.len(), Vec::new());
                        rows.push(cells);
                        i += 1;
                    }
                    out.push(Block::Table { aligns, head, rows, line: no });
                    continue;
                }
            }
        }

        if line.trim_start().starts_with("$$") {
            let first = line.trim()[2..].trim();
            let mut body = Vec::new();
            i += 1;
            if let Some(whole) = first.strip_suffix("$$") {
                body.push(whole.trim());
            } else {
                if !first.is_empty() {
                    body.push(first);
                }
                while i < lines.len() {
                    let l = lines[i].1.trim();
                    i += 1;
                    if let Some(last) = l.strip_suffix("$$") {
                        if !last.trim().is_empty() {
                            body.push(last.trim());
                        }
                        break;
                    }
                    body.push(l);
                }
            }
            out.push(Block::Math { text: body.join("\n"), line: no });
            continue;
        }

        // A paragraph, possibly turned into a heading by an underline.
        let mut text = vec![line.trim_start()];
        i += 1;
        let mut setext = None;
        while i < lines.len() {
            let l = lines[i].1;
            if is_blank(l) {
                break;
            }
            let t = l.trim();
            if indent_of(l) <= 3 && !t.is_empty() && (t.chars().all(|c| c == '=') || t.chars().all(|c| c == '-')) {
                setext = Some(if t.starts_with('=') { 1 } else { 2 });
                i += 1;
                break;
            }
            if starts_block(l) {
                break;
            }
            if l.contains('|') && i + 1 < lines.len() && table_delimiter(lines[i + 1].1).is_some() {
                break;
            }
            text.push(l.trim_start());
            i += 1;
        }
        let joined = text.join("\n");
        let inlines = parse_inlines(joined.trim_end(), refs);
        out.push(match setext {
            Some(level) => Block::Heading { level, inlines, line: no },
            None => Block::Paragraph { inlines, line: no },
        });
    }
    out
}

fn parse_list(lines: &[(usize, &str)], start: usize, first: &Marker, refs: &Refs) -> (Block, usize) {
    let mut items = Vec::new();
    let mut tight = true;
    let mut i = start;
    let mut blank_before_item = false;

    while i < lines.len() {
        let (no, line) = lines[i];
        let Some(m) = list_marker(line) else { break };
        if m.ordered != first.ordered || m.kind != first.kind || m.indent > first.indent + 3 || is_rule(line) {
            break;
        }
        if blank_before_item {
            tight = false;
        }
        let mut inner: Vec<(usize, &str)> = vec![(no, &line[m.content.min(line.len())..])];
        i += 1;
        let mut pending_blank = 0;
        while i < lines.len() {
            let (n, l) = lines[i];
            if is_blank(l) {
                pending_blank += 1;
                i += 1;
                continue;
            }
            if indent_of(l) >= m.content {
                if pending_blank > 0 {
                    for k in 0..pending_blank {
                        inner.push((lines[i - pending_blank + k].0, ""));
                    }
                }
                pending_blank = 0;
                inner.push((n, &l[m.content..]));
                i += 1;
                continue;
            }
            if pending_blank == 0 && !starts_block(l) && list_marker(l).is_none() {
                // A lazy continuation of the item's paragraph.
                inner.push((n, l.trim_start()));
                i += 1;
                continue;
            }
            break;
        }
        blank_before_item = pending_blank > 0;
        // Hand back the blank lines that were only separators.
        i -= pending_blank;
        if blank_before_item {
            i += pending_blank;
        }

        let mut blocks = parse_blocks(&inner, refs);
        if inner.iter().any(|l| is_blank(l.1)) && blocks.len() > 1 {
            let nested_only = blocks.iter().skip(1).all(|b| matches!(b, Block::List { .. }));
            if !nested_only {
                tight = false;
            }
        }
        let mut task = None;
        if let Some(Block::Paragraph { inlines, .. }) = blocks.first_mut() {
            if let Some(Inline::Text(t)) = inlines.first_mut() {
                for (mark, done) in [("[ ] ", false), ("[x] ", true), ("[X] ", true)] {
                    if let Some(rest) = t.strip_prefix(mark) {
                        *t = rest.to_string();
                        task = Some(done);
                        break;
                    }
                }
            }
        }
        items.push(Item { blocks, task, line: no });
        if !blank_before_item && i < lines.len() && list_marker(lines[i].1).is_none() {
            break;
        }
    }
    (Block::List { ordered: first.ordered, start: first.start, tight, items, line: lines[start].0 }, i)
}

// ---------------------------------------------------------------------------
// Inlines

enum Tok {
    Node(Inline),
    Delim { ch: char, count: usize, open: bool, close: bool },
}

pub fn parse_inlines(text: &str, refs: &Refs) -> Vec<Inline> {
    let chars: Vec<char> = text.chars().collect();
    let toks = tokenize(&chars, refs);
    resolve_emphasis(toks)
}

fn is_punct(c: char) -> bool {
    c.is_ascii_punctuation() || (!c.is_alphanumeric() && !c.is_whitespace() && (c as u32) > 0x7F && !c.is_alphabetic())
}

fn push_text(toks: &mut Vec<Tok>, s: &str) {
    if s.is_empty() {
        return;
    }
    if let Some(Tok::Node(Inline::Text(t))) = toks.last_mut() {
        t.push_str(s);
    } else {
        toks.push(Tok::Node(Inline::Text(s.to_string())));
    }
}

fn tokenize(chars: &[char], refs: &Refs) -> Vec<Tok> {
    let mut toks: Vec<Tok> = Vec::new();
    let mut i = 0;
    let n = chars.len();
    while i < n {
        let c = chars[i];
        match c {
            '\\' => {
                if i + 1 < n && chars[i + 1] == '\n' {
                    toks.push(Tok::Node(Inline::HardBreak));
                    i += 2;
                } else if i + 1 < n && chars[i + 1].is_ascii_punctuation() {
                    push_text(&mut toks, &chars[i + 1].to_string());
                    i += 2;
                } else {
                    push_text(&mut toks, "\\");
                    i += 1;
                }
            }
            '\n' => {
                let mut hard = false;
                if let Some(Tok::Node(Inline::Text(t))) = toks.last_mut() {
                    hard = t.ends_with("  ");
                    let trimmed = t.trim_end_matches(' ').len();
                    t.truncate(trimmed);
                }
                toks.push(Tok::Node(if hard { Inline::HardBreak } else { Inline::SoftBreak }));
                i += 1;
                while i < n && chars[i] == ' ' {
                    i += 1;
                }
            }
            '`' => {
                let run = chars[i..].iter().take_while(|&&c| c == '`').count();
                let mut j = i + run;
                let mut found = None;
                while j < n {
                    if chars[j] == '`' {
                        let r = chars[j..].iter().take_while(|&&c| c == '`').count();
                        if r == run {
                            found = Some(j);
                            break;
                        }
                        j += r;
                    } else {
                        j += 1;
                    }
                }
                match found {
                    Some(end) => {
                        let mut code: String =
                            chars[i + run..end].iter().map(|&c| if c == '\n' { ' ' } else { c }).collect();
                        if code.len() > 2 && code.starts_with(' ') && code.ends_with(' ') && !code.trim().is_empty() {
                            code = code[1..code.len() - 1].to_string();
                        }
                        toks.push(Tok::Node(Inline::Code(code)));
                        i = end + run;
                    }
                    None => {
                        push_text(&mut toks, &"`".repeat(run));
                        i += run;
                    }
                }
            }
            '*' | '_' | '~' => {
                let run = chars[i..].iter().take_while(|&&x| x == c).count();
                let before = if i == 0 { ' ' } else { chars[i - 1] };
                let after = if i + run < n { chars[i + run] } else { ' ' };
                let left = !after.is_whitespace() && (!is_punct(after) || before.is_whitespace() || is_punct(before));
                let right = !before.is_whitespace() && (!is_punct(before) || after.is_whitespace() || is_punct(after));
                let (open, close) = match c {
                    '_' => (left && (!right || is_punct(before)), right && (!left || is_punct(after))),
                    _ => (left, right),
                };
                if c == '~' && run > 2 {
                    push_text(&mut toks, &"~".repeat(run));
                } else {
                    toks.push(Tok::Delim { ch: c, count: run, open, close });
                }
                i += run;
            }
            '!' if starts_with(chars, i, "![[") => match wiki_link(chars, i + 1) {
                // `![[note]]` embeds a note or an image.
                Some((target, label, next)) => {
                    toks.push(Tok::Node(Inline::Image { alt: label, url: format!("wiki:{target}") }));
                    i = next;
                }
                None => {
                    push_text(&mut toks, "!");
                    i += 1;
                }
            },
            '[' if starts_with(chars, i, "[[") && wiki_link(chars, i).is_some() => {
                let (target, label, next) = wiki_link(chars, i).unwrap();
                toks.push(Tok::Node(Inline::Link { text: vec![Inline::Text(label)], url: format!("wiki:{target}") }));
                i = next;
            }
            '!' if i + 1 < n && chars[i + 1] == '[' => {
                if let Some((label, url, next)) = bracket(chars, i + 1, refs) {
                    let alt = plain_text(&parse_inlines(&label, refs));
                    toks.push(Tok::Node(Inline::Image { alt, url }));
                    i = next;
                } else {
                    push_text(&mut toks, "!");
                    i += 1;
                }
            }
            '[' if i + 1 < n && chars[i + 1] == '^' => {
                let close = chars[i..].iter().position(|&c| c == ']').map(|p| i + p);
                let label: Option<String> = close.map(|c| chars[i + 2..c].iter().collect::<String>().to_lowercase());
                match label.and_then(|l| refs.notes.iter().position(|x| *x == l)) {
                    Some(index) => {
                        toks.push(Tok::Node(Inline::Footnote(index + 1)));
                        i = close.unwrap() + 1;
                    }
                    None => {
                        push_text(&mut toks, "[");
                        i += 1;
                    }
                }
            }
            ':' => {
                let mut j = i + 1;
                while j < n
                    && (chars[j].is_ascii_lowercase()
                        || chars[j].is_ascii_digit()
                        || matches!(chars[j], '_' | '+' | '-'))
                {
                    j += 1;
                }
                let name: String = chars[i + 1..j].iter().collect();
                match crate::emoji::lookup(&name) {
                    Some(emoji) if j < n && chars[j] == ':' => {
                        push_text(&mut toks, emoji);
                        i = j + 1;
                    }
                    _ => {
                        push_text(&mut toks, ":");
                        i += 1;
                    }
                }
            }
            '$' => {
                // Maths needs text hugging both dollar signs, and no digit
                // after the closing one, so prices are left alone.
                let double = i + 1 < n && chars[i + 1] == '$';
                let open = if double { 2 } else { 1 };
                let start = i + open;
                let mut found = None;
                if start < n && !chars[start].is_whitespace() {
                    let mut j = start;
                    while j < n && chars[j] != '\n' {
                        if chars[j] == '\\' {
                            j += 2;
                            continue;
                        }
                        if chars[j] == '$' && (!double || (j + 1 < n && chars[j + 1] == '$')) {
                            let after = j + open;
                            let digit_follows = after < n && chars[after].is_ascii_digit();
                            if j > start && !chars[j - 1].is_whitespace() && !digit_follows {
                                found = Some(j);
                            }
                            break;
                        }
                        j += 1;
                    }
                }
                match found {
                    Some(end) => {
                        toks.push(Tok::Node(Inline::Math(chars[start..end].iter().collect())));
                        i = end + open;
                    }
                    None => {
                        push_text(&mut toks, "$");
                        i += 1;
                    }
                }
            }
            '[' => {
                if let Some((label, url, next)) = bracket(chars, i, refs) {
                    toks.push(Tok::Node(Inline::Link { text: parse_inlines(&label, refs), url }));
                    i = next;
                } else {
                    push_text(&mut toks, "[");
                    i += 1;
                }
            }
            '<' => {
                if let Some((nodes, next)) = angle(chars, i, refs) {
                    toks.extend(nodes.into_iter().map(Tok::Node));
                    i = next;
                } else {
                    push_text(&mut toks, "<");
                    i += 1;
                }
            }
            '&' => {
                if let Some((s, next)) = entity(chars, i) {
                    push_text(&mut toks, &s);
                    i = next;
                } else {
                    push_text(&mut toks, "&");
                    i += 1;
                }
            }
            'h' if starts_with(chars, i, "http://") || starts_with(chars, i, "https://") => {
                let boundary = i == 0 || !chars[i - 1].is_alphanumeric();
                let mut j = i;
                while j < n && !chars[j].is_whitespace() && chars[j] != '<' {
                    j += 1;
                }
                // Trailing punctuation belongs to the sentence, not the URL.
                while j > i && matches!(chars[j - 1], '.' | ',' | ';' | ':' | '!' | '?' | '"' | '\'' | '*' | '_' | '~')
                {
                    j -= 1;
                }
                if j > i && chars[j - 1] == ')' {
                    let url: String = chars[i..j].iter().collect();
                    if url.matches(')').count() > url.matches('(').count() {
                        j -= 1;
                    }
                }
                let url: String = chars[i..j].iter().collect();
                if boundary && url.len() > 8 {
                    toks.push(Tok::Node(Inline::Link { text: vec![Inline::Text(url.clone())], url }));
                    i = j;
                } else {
                    push_text(&mut toks, "h");
                    i += 1;
                }
            }
            _ => {
                let mut j = i + 1;
                while j < n
                    && !matches!(
                        chars[j],
                        '\\' | '\n' | '`' | '*' | '_' | '~' | '!' | '[' | '<' | '&' | 'h' | ':' | '$'
                    )
                {
                    j += 1;
                }
                push_text(&mut toks, &chars[i..j].iter().collect::<String>());
                i = j;
            }
        }
    }
    toks
}

/// Parses `[[target]]` or `[[target|label]]` starting at the first bracket.
/// Returns the target, the text to show, and the index after the link.
fn wiki_link(chars: &[char], open: usize) -> Option<(String, String, usize)> {
    let body = open + 2;
    let mut end = body;
    while end + 1 < chars.len() && !(chars[end] == ']' && chars[end + 1] == ']') {
        if matches!(chars[end], '[' | ']' | '\n') {
            return None;
        }
        end += 1;
    }
    if end + 1 >= chars.len() || end == body {
        return None;
    }
    let inner: String = chars[body..end].iter().collect();
    let (target, label) = match inner.split_once('|') {
        Some((t, l)) => (t.trim(), l.trim()),
        None => (inner.trim(), inner.trim()),
    };
    if target.is_empty() {
        return None;
    }
    Some((target.to_string(), label.trim_start_matches('#').to_string(), end + 2))
}

fn starts_with(chars: &[char], i: usize, s: &str) -> bool {
    let mut k = i;
    for c in s.chars() {
        if k >= chars.len() || chars[k] != c {
            return false;
        }
        k += 1;
    }
    true
}

/// Parses `[label](url)`, `[label][ref]` or `[ref]` starting at the bracket.
/// Returns the label, the destination and the index after the construct.
fn bracket(chars: &[char], open: usize, refs: &Refs) -> Option<(String, String, usize)> {
    let n = chars.len();
    let mut depth = 0;
    let mut j = open;
    let mut close = None;
    while j < n {
        match chars[j] {
            '\\' => j += 1,
            '`' => {
                let run = chars[j..].iter().take_while(|&&c| c == '`').count();
                let mut k = j + run;
                while k < n {
                    if chars[k] == '`' && chars[k..].iter().take_while(|&&c| c == '`').count() == run {
                        break;
                    }
                    k += 1;
                }
                j = if k < n { k + run - 1 } else { j + run - 1 };
            }
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(j);
                    break;
                }
            }
            _ => {}
        }
        j += 1;
    }
    let close = close?;
    let label: String = chars[open + 1..close].iter().collect();
    let after = close + 1;

    if after < n && chars[after] == '(' {
        let mut k = after + 1;
        while k < n && chars[k].is_whitespace() {
            k += 1;
        }
        let mut url = String::new();
        if k < n && chars[k] == '<' {
            k += 1;
            while k < n && chars[k] != '>' && chars[k] != '\n' {
                url.push(chars[k]);
                k += 1;
            }
            k += 1;
        } else {
            let mut parens = 0;
            while k < n {
                let c = chars[k];
                if c == '\\' && k + 1 < n && chars[k + 1].is_ascii_punctuation() {
                    url.push(chars[k + 1]);
                    k += 2;
                    continue;
                }
                if c.is_whitespace() {
                    break;
                }
                if c == '(' {
                    parens += 1;
                } else if c == ')' {
                    if parens == 0 {
                        break;
                    }
                    parens -= 1;
                }
                url.push(c);
                k += 1;
            }
        }
        while k < n && chars[k].is_whitespace() {
            k += 1;
        }
        // An optional title, which is not shown.
        if k < n && matches!(chars[k], '"' | '\'' | '(') {
            let end = if chars[k] == '(' { ')' } else { chars[k] };
            k += 1;
            while k < n && chars[k] != end {
                if chars[k] == '\\' {
                    k += 1;
                }
                k += 1;
            }
            k += 1;
            while k < n && chars[k].is_whitespace() {
                k += 1;
            }
        }
        if k < n && chars[k] == ')' {
            return Some((label, url, k + 1));
        }
        return None;
    }

    if after < n && chars[after] == '[' {
        if let Some(end) = chars[after..].iter().position(|&c| c == ']') {
            let name: String = chars[after + 1..after + end].iter().collect();
            let key = if name.trim().is_empty() { label.clone() } else { name };
            if let Some(url) = refs.links.get(&key.trim().to_lowercase()) {
                return Some((label, url.clone(), after + end + 1));
            }
        }
    }
    let url = refs.links.get(&label.trim().to_lowercase())?;
    Some((label, url.clone(), after))
}

/// The text up to the closing tag for `name`, and the index after that tag.
fn until_close(chars: &[char], from: usize, name: &str) -> Option<(String, usize)> {
    let close_tag = format!("</{name}>");
    let rest: String = chars[from..].iter().collect();
    let pos = rest.to_lowercase().find(&close_tag)?;
    Some((rest[..pos].to_string(), from + rest[..pos + close_tag.len()].chars().count()))
}

/// Handles `<...>`: autolinks, the HTML tags worth showing, and comments.
/// An empty list means the tag is dropped.
fn angle(chars: &[char], start: usize, refs: &Refs) -> Option<(Vec<Inline>, usize)> {
    let n = chars.len();
    if starts_with(chars, start, "<!--") {
        let mut k = start + 4;
        while k + 2 < n && !starts_with(chars, k, "-->") {
            k += 1;
        }
        return Some((Vec::new(), (k + 3).min(n)));
    }
    let end = start + chars[start..].iter().position(|&c| c == '>')?;
    let inner: String = chars[start + 1..end].iter().collect();
    if inner.contains('\n') && !inner.trim_start().starts_with(|c: char| c.is_ascii_alphabetic() || c == '/') {
        return None;
    }
    if (inner.starts_with("http://") || inner.starts_with("https://") || inner.starts_with("mailto:"))
        && !inner.contains(char::is_whitespace)
    {
        return Some((vec![Inline::Link { text: vec![Inline::Text(inner.clone())], url: inner }], end + 1));
    }
    if inner.contains('@') && !inner.contains(char::is_whitespace) && !inner.contains('=') {
        let url = format!("mailto:{inner}");
        return Some((vec![Inline::Link { text: vec![Inline::Text(inner)], url }], end + 1));
    }
    let body = inner.trim_start_matches('/');
    let name: String = body.chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
    if name.is_empty() {
        return None;
    }
    let closing = inner.starts_with('/');
    let dropped = Some((Vec::new(), end + 1));
    match name.as_str() {
        "br" => Some((vec![Inline::HardBreak], end + 1)),
        "img" => {
            let url = attr(&inner, "src").unwrap_or_default();
            let alt = attr(&inner, "alt").unwrap_or_default();
            Some((vec![Inline::Image { alt, url }], end + 1))
        }
        // Embedded pages and media are never loaded: they become links.
        "iframe" | "video" | "audio" | "embed" | "object" | "source" if !closing => {
            let Some(url) = attr(&inner, "src").or_else(|| attr(&inner, "data")).filter(|u| !u.is_empty()) else {
                return dropped;
            };
            let what = match name.as_str() {
                "iframe" | "embed" | "object" => "⧉ embedded page",
                "audio" => "▶ audio",
                _ => "▶ video",
            };
            Some((vec![Inline::Link { text: vec![Inline::Text(what.into())], url }], end + 1))
        }
        "kbd" | "code" | "samp" | "tt" if !closing => match until_close(chars, end + 1, &name) {
            Some((text, next)) => Some((vec![Inline::Code(text)], next)),
            None => dropped,
        },
        "b" | "strong" | "i" | "em" | "del" | "s" | "strike" | "a" | "summary" | "u" | "mark" | "sub" | "sup"
            if !closing =>
        {
            let Some((text, next)) = until_close(chars, end + 1, &name) else { return dropped };
            let content = parse_inlines(text.trim(), refs);
            let nodes = match name.as_str() {
                "b" | "strong" => vec![Inline::Strong(content)],
                "i" | "em" => vec![Inline::Emph(content)],
                "del" | "s" | "strike" => vec![Inline::Strike(content)],
                "a" => match attr(&inner, "href") {
                    Some(url) => vec![Inline::Link { text: content, url }],
                    None => content,
                },
                // The label of a <details> block, which is always shown open.
                "summary" => {
                    let mut label = content;
                    match label.first_mut() {
                        Some(Inline::Text(t)) => t.insert_str(0, "▸ "),
                        _ => label.insert(0, Inline::Text("▸ ".into())),
                    }
                    vec![Inline::Strong(label), Inline::HardBreak]
                }
                _ => content,
            };
            Some((nodes, next))
        }
        _ => dropped,
    }
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_lowercase();
    let mut from = 0;
    loop {
        let pos = lower[from..].find(name)? + from;
        let boundary = pos == 0 || lower.as_bytes()[pos - 1].is_ascii_whitespace();
        let rest = tag[pos + name.len()..].trim_start();
        if boundary && rest.starts_with('=') {
            let v = rest[1..].trim_start();
            let quote = v.chars().next()?;
            return if quote == '"' || quote == '\'' {
                let end = v[1..].find(quote)?;
                Some(v[1..1 + end].to_string())
            } else {
                Some(v.split(|c: char| c.is_whitespace() || c == '>').next().unwrap_or("").to_string())
            };
        }
        from = pos + name.len();
    }
}

fn entity(chars: &[char], start: usize) -> Option<(String, usize)> {
    let end = start + chars[start..].iter().take(12).position(|&c| c == ';')?;
    let name: String = chars[start + 1..end].iter().collect();
    let s = match name.as_str() {
        "amp" => "&".to_string(),
        "lt" => "<".to_string(),
        "gt" => ">".to_string(),
        "quot" => "\"".to_string(),
        "apos" => "'".to_string(),
        "nbsp" => "\u{A0}".to_string(),
        "copy" => "©".to_string(),
        "reg" => "®".to_string(),
        "trade" => "™".to_string(),
        "mdash" => "—".to_string(),
        "ndash" => "–".to_string(),
        "hellip" => "…".to_string(),
        "rarr" => "→".to_string(),
        "larr" => "←".to_string(),
        "times" => "×".to_string(),
        "deg" => "°".to_string(),
        _ => {
            let num = name.strip_prefix('#')?;
            let code = match num.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => num.parse().ok()?,
            };
            char::from_u32(code)?.to_string()
        }
    };
    Some((s, end + 1))
}

/// Pairs emphasis delimiters, innermost first, in the manner of CommonMark.
fn resolve_emphasis(mut toks: Vec<Tok>) -> Vec<Inline> {
    let mut i = 0;
    while i < toks.len() {
        let (ch, close_count) = match &toks[i] {
            Tok::Delim { ch, count, close: true, .. } if *count > 0 => (*ch, *count),
            _ => {
                i += 1;
                continue;
            }
        };
        // The nearest opener of the same kind to the left.
        let mut opener = None;
        let mut j = i;
        while j > 0 {
            j -= 1;
            if let Tok::Delim { ch: c, count, open: true, .. } = &toks[j] {
                if *c == ch && *count > 0 && (ch != '~' || *count == close_count) {
                    opener = Some(j);
                    break;
                }
            }
        }
        let Some(o) = opener else {
            i += 1;
            continue;
        };
        let open_count = match &toks[o] {
            Tok::Delim { count, .. } => *count,
            _ => unreachable!(),
        };
        let used = if ch == '~' {
            close_count
        } else if open_count >= 2 && close_count >= 2 {
            2
        } else {
            1
        };
        let inner: Vec<Tok> = toks.drain(o + 1..i).collect();
        let children = flatten(inner);
        let node = match (ch, used) {
            ('~', _) => Inline::Strike(children),
            (_, 2) => Inline::Strong(children),
            _ => Inline::Emph(children),
        };
        // After the drain the closer sits right after the opener.
        if let Tok::Delim { count, .. } = &mut toks[o] {
            *count -= used;
        }
        if let Tok::Delim { count, .. } = &mut toks[o + 1] {
            *count -= used;
        }
        toks.insert(o + 1, Tok::Node(node));
        i = o + 2;
        // The same closer may still close an outer opener.
        if matches!(&toks[i], Tok::Delim { count, .. } if *count > 0) {
            continue;
        }
        i += 1;
    }
    flatten(toks)
}

/// Turns leftover delimiters back into text and merges neighbouring text.
fn flatten(toks: Vec<Tok>) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::new();
    for t in toks {
        let node = match t {
            Tok::Node(n) => n,
            Tok::Delim { ch, count, .. } => {
                if count == 0 {
                    continue;
                }
                Inline::Text(ch.to_string().repeat(count))
            }
        };
        match (out.last_mut(), node) {
            (Some(Inline::Text(a)), Inline::Text(b)) => a.push_str(&b),
            (_, node) => out.push(node),
        }
    }
    out
}

pub fn plain_text(inlines: &[Inline]) -> String {
    let mut s = String::new();
    for x in inlines {
        match x {
            Inline::Text(t) | Inline::Code(t) | Inline::Math(t) => s.push_str(t),
            Inline::Footnote(_) => {}
            Inline::Emph(c) | Inline::Strong(c) | Inline::Strike(c) => s.push_str(&plain_text(c)),
            Inline::Link { text, .. } => s.push_str(&plain_text(text)),
            Inline::Image { alt, .. } => s.push_str(alt),
            Inline::SoftBreak | Inline::HardBreak => s.push(' '),
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inl(s: &str) -> Vec<Inline> {
        parse_inlines(s, &Refs::default())
    }
    fn t(s: &str) -> Inline {
        Inline::Text(s.to_string())
    }

    #[test]
    fn emphasis() {
        assert_eq!(inl("a *b* c"), vec![t("a "), Inline::Emph(vec![t("b")]), t(" c")]);
        assert_eq!(inl("**b**"), vec![Inline::Strong(vec![t("b")])]);
        assert_eq!(inl("***b***"), vec![Inline::Emph(vec![Inline::Strong(vec![t("b")])])]);
        assert_eq!(inl("snake_case_name"), vec![t("snake_case_name")]);
        assert_eq!(inl("2 * 3 * 4"), vec![t("2 * 3 * 4")]);
        assert_eq!(inl("~~x~~"), vec![Inline::Strike(vec![t("x")])]);
        assert_eq!(inl("**a *b* c**"), vec![Inline::Strong(vec![t("a "), Inline::Emph(vec![t("b")]), t(" c")])]);
    }

    #[test]
    fn code_and_links() {
        assert_eq!(inl("`a*b*`"), vec![Inline::Code("a*b*".into())]);
        assert_eq!(inl("[x](http://y.z \"t\")"), vec![Inline::Link { text: vec![t("x")], url: "http://y.z".into() }]);
        assert_eq!(inl("![alt](a b.png)"), vec![t("![alt](a b.png)")]);
        assert_eq!(inl("![alt](a.png)"), vec![Inline::Image { alt: "alt".into(), url: "a.png".into() }]);
        assert_eq!(
            inl("see https://a.b/c."),
            vec![t("see "), Inline::Link { text: vec![t("https://a.b/c")], url: "https://a.b/c".into() }, t(".")]
        );
        assert_eq!(inl("a<br>b"), vec![t("a"), Inline::HardBreak, t("b")]);
        assert_eq!(inl("<kbd>Cmd</kbd>"), vec![Inline::Code("Cmd".into())]);
        assert_eq!(inl("&lt;x&gt; \\*y\\*"), vec![t("<x> *y*")]);
    }

    #[test]
    fn blocks() {
        let doc = parse(
            "# Title\n\npara one\nstill\n\n- a\n- b\n  - c\n\n1. x\n2. y\n\n> q\n\n```rust\nfn f() {}\n```\n\n---\n",
        );
        assert!(matches!(&doc[0], Block::Heading { level: 1, .. }));
        assert!(matches!(&doc[1], Block::Paragraph { .. }));
        match &doc[2] {
            Block::List { ordered: false, items, tight: true, .. } => {
                assert_eq!(items.len(), 2);
                assert!(matches!(&items[1].blocks[1], Block::List { .. }));
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(&doc[3], Block::List { ordered: true, start: 1, .. }));
        assert!(matches!(&doc[4], Block::Quote { .. }));
        assert!(matches!(&doc[5], Block::Code { lang, text, .. } if lang == "rust" && text == "fn f() {}"));
        assert!(matches!(&doc[6], Block::Rule { .. }));
    }

    #[test]
    fn tables_tasks_refs() {
        let doc =
            parse("| a | b |\n|---|--:|\n| 1 | `x|y` |\n\n- [x] done\n- [ ] todo\n\n[site]\n\n[site]: https://e.x\n");
        match &doc[0] {
            Block::Table { aligns, head, rows, .. } => {
                assert_eq!(aligns, &vec![Align::Left, Align::Right]);
                assert_eq!(head.len(), 2);
                assert_eq!(rows[0][1], vec![Inline::Code("x|y".into())]);
            }
            other => panic!("{other:?}"),
        }
        match &doc[1] {
            Block::List { items, .. } => {
                assert_eq!(items[0].task, Some(true));
                assert_eq!(items[1].task, Some(false));
            }
            other => panic!("{other:?}"),
        }
        assert!(
            matches!(&doc[2], Block::Paragraph { inlines, .. } if matches!(&inlines[0], Inline::Link { url, .. } if url == "https://e.x"))
        );
    }

    #[test]
    fn callouts_footnotes_maths_emoji() {
        let doc = parse(
            "> [!WARNING] Careful\n> body\n\nText[^a] and $x^2$ for $5 or $6 :rocket:\n\n$$\nE = mc^2\n$$\n\n[^a]: The note.\n    More of it.\n",
        );
        assert!(
            matches!(&doc[0], Block::Quote { callout: Some(c), blocks, .. } if c.kind == "warning" && c.title == "Careful" && blocks.len() == 1)
        );
        match &doc[1] {
            Block::Paragraph { inlines, .. } => {
                assert_eq!(inlines[1], Inline::Footnote(1));
                assert_eq!(inlines[3], Inline::Math("x^2".into()));
                assert_eq!(inlines[4], t(" for $5 or $6 🚀"));
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(&doc[2], Block::Math { text, .. } if text == "E = mc^2"));
        assert!(matches!(&doc[3], Block::Rule { .. }));
        assert!(matches!(&doc[4], Block::Footnote { number: 1, blocks, .. } if blocks.len() == 1));
    }

    #[test]
    fn wiki_links_and_embeds() {
        assert_eq!(inl("[[Note]]"), vec![Inline::Link { text: vec![t("Note")], url: "wiki:Note".into() }]);
        assert_eq!(
            inl("[[Note#Part|shown]]"),
            vec![Inline::Link { text: vec![t("shown")], url: "wiki:Note#Part".into() }]
        );
        assert_eq!(inl("![[pic.png]]"), vec![Inline::Image { alt: "pic.png".into(), url: "wiki:pic.png".into() }]);
        assert_eq!(inl("[[a](b)]"), vec![t("["), Inline::Link { text: vec![t("a")], url: "b".into() }, t("]")]);
        assert_eq!(
            inl("<iframe src=\"https://e.x/v\"></iframe>"),
            vec![Inline::Link { text: vec![t("⧉ embedded page")], url: "https://e.x/v".into() }]
        );
    }

    #[test]
    fn html_tags() {
        assert_eq!(
            inl("<b>x</b> <a href=\"u\">y</a>"),
            vec![Inline::Strong(vec![t("x")]), t(" "), Inline::Link { text: vec![t("y")], url: "u".into() }]
        );
        assert_eq!(inl("<details><summary>More</summary>body</details>")[0], Inline::Strong(vec![t("▸ More")]));
    }

    #[test]
    fn front_matter_and_loose_lists() {
        let doc = parse("---\nname: x\n---\n\nText\n\n- a\n\n- b\n");
        assert!(matches!(&doc[0], Block::Code { lang, .. } if lang == "yaml"));
        assert!(matches!(&doc[2], Block::List { tight: false, items, .. } if items.len() == 2));
    }
}
