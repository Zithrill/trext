//! Turns parsed Markdown into lines of styled text that fit a given width.

use crate::highlight::{self, Kind};
use crate::image::{self, ImageInfo};
use crate::math;
use crate::md::{self, Align, Block, Inline};
use crate::remote;
use crate::style::{Style, Theme};
use crate::width::{char_width, str_width};
use crate::wiki;
use std::collections::HashMap;
use std::path::PathBuf;

/// What a span is, when text is selected and copied.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Role {
    /// Text of the document.
    #[default]
    Text,
    /// Decoration: margins, bars, borders and padding. Never selected.
    Frame,
    /// The gap between two table cells. Copied as a tab.
    Sep,
}

/// How a rendered line joins the one after it, when both are copied.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Join {
    /// A real line break.
    #[default]
    Break,
    /// The line was wrapped at a space: the two are one line of text.
    Space,
    /// The line was cut mid-word: the two join with nothing between.
    Tight,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub text: String,
    pub style: Style,
    /// Index into `Doc::links`.
    pub link: Option<usize>,
    pub role: Role,
}

impl Span {
    fn new(text: impl Into<String>, style: Style) -> Span {
        Span { text: text.into(), style, link: None, role: Role::Text }
    }

    fn frame(text: impl Into<String>, style: Style) -> Span {
        Span { role: Role::Frame, ..Span::new(text, style) }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub spans: Vec<Span>,
    /// The source line this came from.
    pub src: usize,
    /// For a row of an image: the image and which of its rows this is. The
    /// spans then hold only the indentation in front of it.
    pub image: Option<(usize, usize)>,
    pub heading: Option<usize>,
    /// Index into `Doc::blocks`: the block this line belongs to.
    pub block: Option<usize>,
    pub join: Join,
    /// For a row of an image: the text it stands for when copied.
    pub copy: Option<String>,
    /// For a line of a table: which table of the document, and which of its
    /// rows. A row whose cells wrap takes several lines.
    pub row: Option<(usize, usize)>,
    /// A line of a drawing, such as a diagram: it makes sense only whole.
    pub art: bool,
    /// For a line of a list: how many lists deep it sits, counted from 0.
    pub list: Option<u8>,
}

impl Line {
    fn of(spans: Vec<Span>, src: usize) -> Line {
        Line { spans, src, ..Line::default() }
    }
    pub fn width(&self) -> usize {
        self.spans.iter().map(|s| str_width(&s.text)).sum()
    }
    pub fn plain(&self) -> String {
        self.spans.iter().map(|s| s.text.as_str()).collect()
    }
}

#[derive(Clone, Debug)]
pub struct Heading {
    pub level: u8,
    pub text: String,
    pub slug: String,
    pub line: usize,
}

#[derive(Clone, Debug)]
pub struct Link {
    pub url: String,
    pub line: usize,
}

#[derive(Clone, Debug)]
pub struct Image {
    pub info: ImageInfo,
    pub cols: usize,
    /// A heading drawn as a picture, which copies as its text; not a
    /// picture from the document.
    pub heading: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BlockKind {
    Heading,
    Paragraph,
    Code,
    Table,
    Math,
}

/// A leaf block of the document: something the reader can point at.
#[derive(Clone, Debug)]
pub struct BlockInfo {
    /// The source line it starts on.
    pub src: usize,
    pub kind: BlockKind,
    /// For the first block of a task-list item: whether it is ticked.
    pub task: Option<bool>,
    /// Code and tables keep their content, to be laid out again unwrapped.
    pub content: Option<Block>,
}

#[derive(Default)]
pub struct Doc {
    pub lines: Vec<Line>,
    pub blocks: Vec<BlockInfo>,
    /// Footnote number and the block that holds its text.
    pub notes: Vec<(usize, usize)>,
    /// Remote images the document wants that have not been downloaded.
    pub remote_images: Vec<String>,
    pub headings: Vec<Heading>,
    pub links: Vec<Link>,
    pub images: Vec<Image>,
}

pub struct Options {
    pub width: usize,
    /// Size of one terminal cell in pixels, when images can be shown.
    pub cell: Option<(usize, usize)>,
    pub max_image_rows: usize,
    /// Where relative image paths start from.
    pub base_dir: PathBuf,
    pub theme: Theme,
    /// False for plain-text output, which has no backgrounds to draw with.
    pub color: bool,
    pub app: &'static str,
    /// The folder wiki links are looked up in, and the document's own path.
    pub notes: Option<(PathBuf, PathBuf)>,
    /// For a document that came from the network: its address. Such a
    /// document can name remote images only, never local files.
    pub origin: Option<String>,
    /// Remote images already downloaded, by address.
    pub fetched: HashMap<String, PathBuf>,
    /// When set, the two top levels of heading are drawn large as images.
    pub headings: Option<HeadingArt>,
}

#[derive(Clone)]
pub struct HeadingArt {
    pub font: std::rc::Rc<crate::font::Font>,
    /// The colours for level 1 and level 2.
    pub colors: [(u8, u8, u8); 2],
}

enum Atom {
    Word(Vec<Span>),
    /// `true` when the space stands for a line break in the source.
    Space(Style, Option<usize>, bool),
    Break,
}

struct Ctx<'a> {
    opts: &'a Options,
    doc: Doc,
    list_depth: usize,
    /// Notes being embedded, outermost first, to stop a note embedding itself.
    embedding: Vec<PathBuf>,
    /// Tables laid out so far.
    tables: usize,
}

pub fn layout(blocks: &[Block], opts: &Options) -> Doc {
    let mut ctx = Ctx { opts, doc: Doc::default(), list_depth: 0, embedding: Vec::new(), tables: 0 };
    let lines = ctx.blocks(blocks, opts.width.max(8), false);
    let mut doc = ctx.doc;
    doc.lines = lines;
    for (i, line) in doc.lines.iter().enumerate() {
        if let Some(h) = line.heading {
            if doc.headings[h].line == usize::MAX {
                doc.headings[h].line = i;
            }
        }
        for span in &line.spans {
            if let Some(l) = span.link {
                if doc.links[l].line == usize::MAX {
                    doc.links[l].line = i;
                }
            }
        }
    }
    doc
}

pub fn slug(text: &str) -> String {
    let mut s = String::new();
    for c in text.trim().chars() {
        if c.is_alphanumeric() || c == '_' {
            s.extend(c.to_lowercase());
        } else if c == ' ' || c == '-' {
            s.push('-');
        }
    }
    s
}

impl Ctx<'_> {
    fn theme(&self) -> &Theme {
        &self.opts.theme
    }

    fn blocks(&mut self, blocks: &[Block], width: usize, tight: bool) -> Vec<Line> {
        let mut out: Vec<Line> = Vec::new();
        for (i, block) in blocks.iter().enumerate() {
            let lines = self.block(block, width, i == 0);
            if lines.is_empty() {
                continue;
            }
            if !out.is_empty() && !tight {
                let src = out.last().map(|l| l.src).unwrap_or(0);
                out.push(Line::of(Vec::new(), src));
            }
            out.extend(lines);
        }
        out
    }

    fn block(&mut self, block: &Block, width: usize, first: bool) -> Vec<Line> {
        let leaf = match block {
            Block::Heading { line, .. } => Some((BlockKind::Heading, *line, false)),
            Block::Paragraph { line, .. } => Some((BlockKind::Paragraph, *line, false)),
            Block::Code { line, .. } => Some((BlockKind::Code, *line, true)),
            Block::Table { line, .. } => Some((BlockKind::Table, *line, true)),
            Block::Math { line, .. } => Some((BlockKind::Math, *line, false)),
            _ => None,
        };
        let mut lines = match block {
            Block::Heading { level, inlines, line } => self.heading(*level, inlines, *line, width, first),
            Block::Paragraph { inlines, line } => self.paragraph(inlines, *line, width),
            Block::Code { lang, text, line } if lang == "math" => self.math(text, *line),
            Block::Code { lang, text, line } if lang == "mermaid" => match self.diagram(text, *line) {
                Some(lines) => lines,
                None => self.code(lang, text, *line, width),
            },
            Block::Code { lang, text, line } => self.code(lang, text, *line, width),
            Block::Math { text, line } => self.math(text, *line),
            Block::Quote { callout, blocks, line } => self.quote(callout.as_ref(), blocks, *line, width),
            Block::Footnote { number, blocks, .. } => self.footnote(*number, blocks, width),
            Block::List { ordered, start, tight, items, .. } => self.list(*ordered, *start, *tight, items, width),
            Block::Table { aligns, head, rows, line } => self.table(aligns, head, rows, *line, width),
            Block::Rule { line } => vec![Line::of(vec![Span::frame("─".repeat(width), self.theme().rule)], *line)],
        };
        if let Some((kind, src, keep)) = leaf {
            let id = self.doc.blocks.len();
            self.doc.blocks.push(BlockInfo { src, kind, task: None, content: keep.then(|| block.clone()) });
            for line in &mut lines {
                if !line.spans.is_empty() || line.image.is_some() {
                    line.block = Some(id);
                }
            }
        }
        lines
    }

    fn quote(&mut self, callout: Option<&md::Callout>, blocks: &[Block], src: usize, width: usize) -> Vec<Line> {
        let t = *self.theme();
        let inner = self.blocks(blocks, width.saturating_sub(2).max(8), false);
        let Some(callout) = callout else {
            let bar = Span::frame("│ ", t.quote_bar);
            return inner
                .into_iter()
                .map(|mut l| {
                    l.spans.insert(0, bar.clone());
                    l
                })
                .collect();
        };
        let (look, icon, name) = match callout.kind.as_str() {
            "tip" | "hint" | "success" | "done" => (1, "✦", "Tip"),
            "important" | "info" | "abstract" | "summary" | "example" => (2, "❖", "Important"),
            "warning" | "attention" | "question" | "todo" => (3, "▲", "Warning"),
            "caution" | "danger" | "error" | "failure" | "bug" => (4, "■", "Caution"),
            _ => (0, "◆", "Note"),
        };
        let style = t.callouts[look];
        // The kind's own name is the title unless the author gave one, or
        // used a kind that only looks like one of the five.
        let title = if !callout.title.is_empty() {
            callout.title.clone()
        } else if name.eq_ignore_ascii_case(&callout.kind) {
            name.to_string()
        } else {
            let mut c = callout.kind.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        };
        let mut bar_style = style;
        bar_style.bold = false;
        let bar = Span::frame("┃ ", bar_style);
        let head = vec![bar.clone(), Span::frame(format!("{icon} "), style), Span::new(title, style)];
        let mut out = vec![Line::of(head, src)];
        for mut line in inner {
            line.spans.insert(0, bar.clone());
            out.push(line);
        }
        out
    }

    fn footnote(&mut self, number: usize, blocks: &[Block], width: usize) -> Vec<Line> {
        let t = *self.theme();
        let marker = format!("{} ", superscript(number));
        let indent = str_width(&marker);
        let first_block = self.doc.blocks.len();
        let mut lines = self.blocks(blocks, width.saturating_sub(indent).max(8), true);
        if self.doc.blocks.len() > first_block {
            self.doc.notes.push((number, first_block));
        }
        for (n, line) in lines.iter_mut().enumerate() {
            let lead =
                if n == 0 { Span::new(marker.clone(), t.function) } else { Span::frame(" ".repeat(indent), t.text) };
            line.spans.insert(0, lead);
        }
        lines
    }

    /// A Mermaid diagram drawn as text. `None` when it is a kind that cannot
    /// be drawn, which then shows as its source.
    fn diagram(&mut self, source: &str, src: usize) -> Option<Vec<Line>> {
        let t = *self.theme();
        let rows = crate::mermaid::render(source)?;
        Some(
            rows.into_iter()
                .map(|row| Line { art: true, ..Line::of(vec![Span::frame("  ", t.text), Span::new(row, t.text)], src) })
                .collect(),
        )
    }

    fn math(&mut self, tex: &str, src: usize) -> Vec<Line> {
        let t = *self.theme();
        math::to_unicode(tex)
            .into_iter()
            .enumerate()
            .map(|(i, text)| Line::of(vec![Span::frame("    ", t.text), Span::new(text, t.math)], src + 1 + i))
            .collect()
    }

    fn heading(&mut self, level: u8, inlines: &[Inline], src: usize, width: usize, first: bool) -> Vec<Line> {
        let t = *self.theme();
        let style = match level {
            1 => t.h1,
            2 => t.h2,
            3 => t.h3,
            _ => t.h_minor,
        };
        let text = md::plain_text(inlines);
        let index = self.doc.headings.len();
        self.doc.headings.push(Heading { level, text: text.clone(), slug: slug(&text), line: usize::MAX });

        // Plain headings of the top two levels can be drawn large.
        let plain = inlines.iter().all(|i| matches!(i, Inline::Text(_)));
        let art = if plain { self.heading_image(level, &text, width) } else { None };
        let mut lines: Vec<Line> = match art {
            Some((image, rows)) => (0..rows)
                .map(|row| Line {
                    src,
                    image: Some((image, row)),
                    copy: (row == 0).then(|| text.clone()),
                    ..Line::default()
                })
                .collect(),
            None => {
                let mut atoms = Vec::new();
                self.atoms(inlines, style, None, true, &mut atoms);
                wrap(atoms, width).into_iter().map(|(spans, _, join)| Line { join, ..Line::of(spans, src) }).collect()
            }
        };
        if lines.is_empty() {
            lines.push(Line::of(Vec::new(), src));
        }
        lines[0].heading = Some(index);
        match level {
            1 => lines.push(Line::of(vec![Span::frame("━".repeat(width), style_fg(t.rule, t.h1))], src)),
            2 => lines.push(Line::of(vec![Span::frame("─".repeat(width), t.rule)], src)),
            _ => {}
        }
        // Extra air above a major heading.
        if level <= 2 && !first {
            lines.insert(0, Line::of(Vec::new(), src));
        }
        lines
    }

    /// Draws a heading as an image, two rows tall, and returns the image and
    /// its row count. `None` when it cannot or should not be drawn that way.
    fn heading_image(&mut self, level: u8, text: &str, width: usize) -> Option<(usize, usize)> {
        use std::hash::{Hash, Hasher};
        const ROWS: usize = 2;
        let art = self.opts.headings.as_ref()?;
        let (cell_w, cell_h) = self.opts.cell?;
        if level > 2 || text.trim().is_empty() || !art.font.covers(text) {
            return None;
        }
        let color = art.colors[level as usize - 1];
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        (text, level, cell_w, cell_h, color).hash(&mut hasher);
        let key = hasher.finish();
        let dir = image::cache_dir(self.opts.app).join("headings");
        let file = dir.join(format!("{key:016x}.png"));
        let known = std::fs::read(&file).ok().and_then(|d| image::png_size(&d));
        let (w, h) = match known {
            Some((w, h)) => (w as usize, h as usize),
            None => {
                let size = cell_h as f32 * if level == 1 { 1.55 } else { 1.2 };
                let (drawn, h, coverage) = art.font.draw(text, size, ROWS * cell_h);
                let w = drawn.div_ceil(cell_w) * cell_w;
                if w / cell_w > width {
                    return None;
                }
                std::fs::create_dir_all(&dir).ok()?;
                std::fs::write(&file, crate::font::png(&coverage, drawn, h, w, color)).ok()?;
                (w, h)
            }
        };
        let cols = w / cell_w;
        if cols == 0 || cols > width {
            return None;
        }
        let info = ImageInfo { png: file, width: w as u32, height: h as u32, key };
        self.doc.images.push(Image { info, cols, heading: true });
        Some((self.doc.images.len() - 1, ROWS))
    }

    fn paragraph(&mut self, inlines: &[Inline], src: usize, width: usize) -> Vec<Line> {
        let t = *self.theme();
        let mut out = Vec::new();
        let mut pending: Vec<Atom> = Vec::new();
        let mut breaks_before = 0;
        for inline in inlines {
            // An image, or a link around one, that can be drawn becomes a block.
            let (image, link_url) = match inline {
                Inline::Image { alt, url } => (Some((alt, url)), None),
                Inline::Link { text, url } => match text.as_slice() {
                    [Inline::Image { alt, url: src_url }] => (Some((alt, src_url)), Some(url)),
                    _ => (None, None),
                },
                _ => (None, None),
            };
            if let Some((alt, url)) = image {
                if let Some(lines) = self.embed_note(url, width, src + breaks_before) {
                    flush(&mut pending, &mut out, width, src);
                    out.extend(lines);
                    continue;
                }
                if let Some(mut rows) = self.image_rows(url, width, src + breaks_before) {
                    flush(&mut pending, &mut out, width, src);
                    // In copied text a picture is its description, or its name.
                    let name = url.rsplit('/').next().unwrap_or(url);
                    if let Some(first) = rows.first_mut() {
                        first.copy = Some(if alt.is_empty() { name.to_string() } else { alt.to_string() });
                    }
                    out.extend(rows);
                    continue;
                }
                let target = link_url.unwrap_or(url);
                let link = self.link(target);
                let label = if alt.is_empty() { "image" } else { alt };
                let mut span = Span::new(format!("▣ {label}"), t.muted);
                span.link = Some(link);
                pending.push(Atom::Word(vec![span]));
                continue;
            }
            if matches!(inline, Inline::SoftBreak | Inline::HardBreak) {
                breaks_before += 1;
            }
            self.atoms(std::slice::from_ref(inline), t.text, None, false, &mut pending);
        }
        flush(&mut pending, &mut out, width, src);
        out
    }

    fn link(&mut self, url: &str) -> usize {
        self.doc.links.push(Link { url: url.to_string(), line: usize::MAX });
        self.doc.links.len() - 1
    }

    /// `![[note]]`: the named note's content, shown in place.
    fn embed_note(&mut self, url: &str, width: usize, src: usize) -> Option<Vec<Line>> {
        const MAX_BYTES: u64 = 256 * 1024;
        let t = *self.theme();
        let (root, doc) = self.opts.notes.as_ref()?;
        let (name, _) = wiki::split_target(url.strip_prefix("wiki:")?);
        let path = wiki::resolve(root, doc, name)?;
        let is_note =
            path.extension().is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"));
        if !is_note || self.embedding.len() >= 2 || self.embedding.contains(&path) || &path == doc {
            return None;
        }
        if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(u64::MAX) > MAX_BYTES {
            return None;
        }
        let source = std::fs::read_to_string(&path).ok()?;
        let kept = (self.doc.blocks.len(), self.doc.headings.len(), self.doc.notes.len());
        self.embedding.push(path);
        let inner = self.blocks(&md::parse(&source), width.saturating_sub(2).max(8), false);
        self.embedding.pop();
        // The embedded note's blocks are not part of this file: they cannot
        // be pointed at, ticked or listed in the outline.
        self.doc.blocks.truncate(kept.0);
        self.doc.headings.truncate(kept.1);
        self.doc.notes.truncate(kept.2);

        let bar = Span::frame("▏ ", t.quote_bar);
        let mut title = Span::new(format!("↳ {name}"), t.muted);
        title.link = Some(self.link(url));
        let mut out = vec![Line::of(vec![bar.clone(), title], src)];
        for mut line in inner {
            line.block = None;
            line.heading = None;
            line.src = src;
            line.spans.insert(0, bar.clone());
            out.push(line);
        }
        Some(out)
    }

    /// The local file to draw for an image, or `None` when it may not be
    /// shown: missing, not yet downloaded, or out of bounds for this document.
    fn image_file(&mut self, url: &str) -> Option<PathBuf> {
        if url.is_empty() || url.starts_with("data:") {
            return None;
        }
        if let Some(target) = url.strip_prefix("wiki:") {
            let (root, doc) = self.opts.notes.as_ref()?;
            return wiki::resolve(root, doc, wiki::split_target(target).0);
        }
        let address = match &self.opts.origin {
            // Everything a remote document names is remote.
            Some(origin) => Some(remote::join(origin, url)?),
            None if url.starts_with("https://") => Some(url.to_string()),
            None if url.contains("://") => return None,
            None => None,
        };
        if let Some(address) = address {
            if let Some(path) = self.opts.fetched.get(&address) {
                return Some(path.clone());
            }
            if !self.doc.remote_images.contains(&address) {
                self.doc.remote_images.push(address);
            }
            return None;
        }
        let clean = percent_decode(url.split(['#', '?']).next().unwrap_or(url));
        Some(if clean.starts_with('/') { PathBuf::from(&clean) } else { self.opts.base_dir.join(&clean) })
    }

    /// Lays out an image as rows of cells, or `None` when it cannot be shown.
    fn image_rows(&mut self, url: &str, width: usize, src: usize) -> Option<Vec<Line>> {
        let (cell_w, cell_h) = self.opts.cell?;
        let path = self.image_file(url)?;
        let info = image::load(&path, self.opts.app).ok()?;

        let (w, h) = (info.width as f64, info.height as f64);
        // Cells this tall mean a high-density display, where one image pixel
        // is conventionally shown as two device pixels.
        let density = if cell_h >= 28 { 2.0 } else { 1.0 };
        let mut cols = ((w * density / cell_w as f64).ceil() as usize).clamp(1, width);
        let rows_for = |cols: usize| ((h * (cols * cell_w) as f64 / w) / cell_h as f64).ceil().max(1.0) as usize;
        let mut rows = rows_for(cols);
        let max_rows = self.opts.max_image_rows.max(1);
        if rows > max_rows {
            cols = ((max_rows * cell_h) as f64 * w / h / cell_w as f64).floor().max(1.0) as usize;
            cols = cols.min(width);
            rows = rows_for(cols).min(max_rows);
        }
        let index = self.doc.images.iter().position(|i| i.info == info && i.cols == cols).unwrap_or_else(|| {
            self.doc.images.push(Image { info, cols, heading: false });
            self.doc.images.len() - 1
        });
        Some(
            (0..rows)
                .map(|row| Line { spans: Vec::new(), src, image: Some((index, row)), ..Line::default() })
                .collect(),
        )
    }

    /// Flattens inlines into words and spaces for wrapping.
    fn atoms(&mut self, inlines: &[Inline], style: Style, link: Option<usize>, heading: bool, out: &mut Vec<Atom>) {
        let t = *self.theme();
        for inline in inlines {
            match inline {
                Inline::Text(text) => push_text(text, style, link, out),
                Inline::Code(code) => {
                    let mut s = t.code_inline;
                    if heading {
                        s.bold = true;
                    }
                    push_text(code, s, link, out);
                }
                Inline::Emph(c) => self.atoms(c, style.italic(), link, heading, out),
                Inline::Strong(c) => self.atoms(c, style.bold(), link, heading, out),
                Inline::Strike(c) => self.atoms(c, style.strike(), link, heading, out),
                Inline::Link { text, url } => {
                    let id = self.link(url);
                    let mut s = t.link;
                    s.bold = style.bold;
                    s.italic = style.italic;
                    if heading {
                        s.fg = style.fg;
                    }
                    self.atoms(text, s, Some(id), heading, out);
                }
                Inline::Image { alt, url } => {
                    let id = self.link(url);
                    let label = if alt.is_empty() { "image" } else { alt };
                    let mut span = Span::new(format!("▣ {label}"), t.muted);
                    span.link = Some(id);
                    out.push(Atom::Word(vec![span]));
                }
                Inline::Math(tex) => {
                    let mut s = t.math;
                    s.bold = style.bold;
                    push_text(&math::to_unicode(tex).join(" "), s, link, out);
                }
                Inline::Footnote(number) => {
                    let id = self.link(&format!("#^{number}"));
                    let span = Span { link: Some(id), ..Span::new(superscript(*number), t.function) };
                    match out.last_mut() {
                        Some(Atom::Word(spans)) => spans.push(span),
                        _ => out.push(Atom::Word(vec![span])),
                    }
                }
                Inline::SoftBreak => out.push(Atom::Space(style, link, true)),
                Inline::HardBreak => out.push(Atom::Break),
            }
        }
    }

    fn code(&mut self, lang: &str, text: &str, src: usize, width: usize) -> Vec<Line> {
        let t = *self.theme();
        let inner = width.saturating_sub(2).max(4);
        let base = t.code_block;
        let mut out = Vec::new();
        if self.opts.color {
            out.push(Line::of(vec![Span::frame("▄".repeat(width), t.code_edge)], src));
        }
        for (i, runs) in highlight::highlight(lang, text).into_iter().enumerate() {
            let spans: Vec<Span> = runs
                .into_iter()
                .map(|(text, kind)| {
                    let k = match kind {
                        Kind::Plain => t.text,
                        Kind::Keyword => t.keyword,
                        Kind::Str => t.string,
                        Kind::Comment => t.comment,
                        Kind::Number => t.number,
                        Kind::Type => t.type_name,
                        Kind::Function => t.function,
                        Kind::Added => t.added,
                        Kind::Removed => t.removed,
                    };
                    let mut s = k;
                    s.bg = base.bg;
                    Span::new(text, s)
                })
                .collect();
            let mut rows = hard_wrap(spans, inner);
            if rows.is_empty() {
                // An empty span keeps a blank line of code a line of text.
                rows.push(vec![Span::new("", base)]);
            }
            let last = rows.len() - 1;
            for (n, row) in rows.into_iter().enumerate() {
                let used: usize = row.iter().map(|s| str_width(&s.text)).sum();
                let mut spans = vec![Span::frame(" ", base)];
                spans.extend(row);
                spans.push(Span::frame(" ".repeat(inner.saturating_sub(used) + 1), base));
                // Fenced code starts one line below its fence. A long line
                // cut to fit is still one line when copied.
                let join = if n < last { Join::Tight } else { Join::Break };
                out.push(Line { join, ..Line::of(merge(spans), src + 1 + i) });
            }
        }
        if self.opts.color {
            out.push(Line::of(vec![Span::frame("▀".repeat(width), t.code_edge)], src));
        }
        out
    }

    fn list(&mut self, ordered: bool, start: usize, tight: bool, items: &[md::Item], width: usize) -> Vec<Line> {
        let t = *self.theme();
        let number_width = (start + items.len()).saturating_sub(1).to_string().len();
        let mut out: Vec<Line> = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let marker = match (item.task, ordered) {
                (Some(true), _) => Span::new("☑", t.task_done),
                (Some(false), _) => Span::new("☐", t.muted),
                (None, true) => Span::new(format!("{:>number_width$}.", start + i), t.bullet),
                (None, false) => Span::new(["•", "◦", "▪"][self.list_depth % 3], t.bullet),
            };
            let indent = str_width(&marker.text) + 1;
            self.list_depth += 1;
            let lines = self.blocks(&item.blocks, width.saturating_sub(indent).max(8), tight);
            self.list_depth -= 1;
            if let (Some(block), Some(_)) = (lines.first().and_then(|l| l.block), item.task) {
                self.doc.blocks[block].task = item.task;
                self.doc.blocks[block].src = item.line;
            }
            if !out.is_empty() && !tight {
                out.push(Line::of(Vec::new(), item.line));
            }
            if lines.is_empty() {
                out.push(Line::of(vec![marker], item.line));
                continue;
            }
            for (n, mut line) in lines.into_iter().enumerate() {
                // A line that a list inside this item made sits one deeper.
                line.list = Some(line.list.map_or(0, |depth| depth + 1));
                if n == 0 {
                    line.spans.insert(0, Span::new(" ", t.text));
                    line.spans.insert(0, marker.clone());
                } else {
                    line.spans.insert(0, Span::frame(" ".repeat(indent), t.text));
                }
                out.push(line);
            }
        }
        out
    }

    fn table(
        &mut self,
        aligns: &[Align],
        head: &[Vec<Inline>],
        rows: &[Vec<Vec<Inline>>],
        src: usize,
        width: usize,
    ) -> Vec<Line> {
        let t = *self.theme();
        let table = self.tables;
        self.tables += 1;
        let cols = aligns.len();
        // Flatten every cell once; measure its natural and minimum widths.
        let mut cells: Vec<Vec<Vec<Atom>>> = Vec::new();
        let mut natural = vec![1usize; cols];
        let mut minimum = vec![1usize; cols];
        for (r, row) in std::iter::once(head).chain(rows.iter().map(|r| r.as_slice())).enumerate() {
            let mut out_row = Vec::new();
            for (c, cell) in row.iter().enumerate().take(cols) {
                let mut atoms = Vec::new();
                let style = if r == 0 { t.table_head } else { t.text };
                self.atoms(cell, style, None, false, &mut atoms);
                let (mut total, mut longest) = (0, 0);
                for a in &atoms {
                    match a {
                        Atom::Word(spans) => {
                            let w: usize = spans.iter().map(|s| str_width(&s.text)).sum();
                            total += w;
                            longest = longest.max(w);
                        }
                        Atom::Space(..) => total += 1,
                        Atom::Break => {}
                    }
                }
                natural[c] = natural[c].max(total);
                minimum[c] = minimum[c].max(longest.min(16));
                out_row.push(atoms);
            }
            out_row.resize_with(cols, Vec::new);
            cells.push(out_row);
        }

        // Shrink the widest columns until the table fits.
        let gaps = 3 * cols.saturating_sub(1);
        let mut widths = natural.clone();
        while widths.iter().sum::<usize>() + gaps > width {
            let Some((widest, _)) =
                widths.iter().enumerate().filter(|&(i, &w)| w > minimum[i]).max_by_key(|&(_, &w)| w)
            else {
                break;
            };
            widths[widest] -= 1;
        }

        let separator = |left: &str| -> Vec<Span> {
            let mut s = String::new();
            for (c, w) in widths.iter().enumerate() {
                if c > 0 {
                    s.push_str(left);
                }
                s.push_str(&"─".repeat(*w));
            }
            vec![Span::frame(s, t.table_border)]
        };

        let wrapped: Vec<Vec<Vec<Vec<Span>>>> = cells
            .into_iter()
            .map(|row| {
                row.into_iter()
                    .enumerate()
                    .map(|(c, atoms)| wrap(atoms, widths[c]).into_iter().map(|(spans, _, _)| spans).collect())
                    .collect()
            })
            .collect();
        let any_tall = wrapped.iter().skip(1).any(|row| row.iter().any(|cell: &Vec<Vec<Span>>| cell.len() > 1));

        let mut out = Vec::new();
        for (r, row) in wrapped.iter().enumerate() {
            let height = row.iter().map(|c| c.len()).max().unwrap_or(1).max(1);
            for n in 0..height {
                let mut spans = Vec::new();
                for (c, cell) in row.iter().enumerate() {
                    if c > 0 {
                        spans.push(Span { role: Role::Sep, ..Span::new(" │ ", t.table_border) });
                    }
                    let content = cell.get(n).cloned().unwrap_or_default();
                    let used: usize = content.iter().map(|s| str_width(&s.text)).sum();
                    let pad = widths[c].saturating_sub(used);
                    let (before, after) = match aligns[c] {
                        Align::Left => (0, pad),
                        Align::Right => (pad, 0),
                        Align::Center => (pad / 2, pad - pad / 2),
                    };
                    if before > 0 {
                        spans.push(Span::frame(" ".repeat(before), t.text));
                    }
                    spans.extend(content);
                    if after > 0 && c + 1 < cols {
                        spans.push(Span::frame(" ".repeat(after), t.text));
                    }
                }
                // Header is line 0, the delimiter line 1, rows follow.
                let line_no = if r == 0 { src } else { src + r + 1 };
                out.push(Line { row: Some((table, r)), ..Line::of(merge(spans), line_no) });
            }
            if r == 0 {
                out.push(Line { row: Some((table, r)), ..Line::of(separator("─┼─"), src + 1) });
            } else if any_tall && r + 1 < wrapped.len() {
                let mut sep = separator("─┼─");
                sep[0].style = t.faint;
                out.push(Line { row: Some((table, r)), ..Line::of(sep, src + r + 1) });
            }
        }
        out
    }
}

fn superscript(number: usize) -> String {
    number.to_string().chars().map(|c| "⁰¹²³⁴⁵⁶⁷⁸⁹".chars().nth(c as usize - '0' as usize).unwrap_or(c)).collect()
}

/// Lays one code block or table out at its natural width, with nothing
/// wrapped, for the zoomed view.
pub fn layout_wide(block: &Block, opts: &Options) -> Vec<Line> {
    let width = match block {
        Block::Code { text, .. } => text.lines().map(str_width).max().unwrap_or(0) + 2,
        _ => 4000,
    };
    let mut ctx = Ctx { opts, doc: Doc::default(), list_depth: 0, embedding: Vec::new(), tables: 0 };
    ctx.block(block, width.max(opts.width), true)
}

fn style_fg(base: Style, from: Style) -> Style {
    let mut s = base;
    s.fg = from.fg;
    s
}

fn flush(pending: &mut Vec<Atom>, out: &mut Vec<Line>, width: usize, src: usize) {
    if pending.is_empty() {
        return;
    }
    for (spans, offset, join) in wrap(std::mem::take(pending), width) {
        out.push(Line { join, ..Line::of(spans, src + offset) });
    }
}

fn push_text(text: &str, style: Style, link: Option<usize>, out: &mut Vec<Atom>) {
    let mut word = String::new();
    let emit = |word: &mut String, out: &mut Vec<Atom>| {
        if word.is_empty() {
            return;
        }
        let span = Span { link, ..Span::new(std::mem::take(word), style) };
        // A word continues across a change of style, as in `**bo**ld`.
        if let Some(Atom::Word(spans)) = out.last_mut() {
            spans.push(span);
        } else {
            out.push(Atom::Word(vec![span]));
        }
    };
    for c in text.chars() {
        if c == ' ' || c == '\n' || c == '\t' {
            emit(&mut word, out);
            if !matches!(out.last(), Some(Atom::Space(..))) {
                out.push(Atom::Space(style, link, false));
            }
        } else {
            word.push(c);
        }
    }
    emit(&mut word, out);
}

/// Greedy word wrap. Each line comes with the number of source line breaks
/// that precede it, so a wrapped paragraph still maps back to its source.
fn wrap(atoms: Vec<Atom>, width: usize) -> Vec<(Vec<Span>, usize, Join)> {
    let width = width.max(1);
    let mut lines: Vec<(Vec<Span>, usize, Join)> = Vec::new();
    let mut cur: Vec<Span> = Vec::new();
    let mut cur_w = 0;
    let mut space: Option<Span> = None;
    let mut newlines = 0;
    let mut line_start = 0;

    for atom in atoms {
        match atom {
            Atom::Space(style, link, newline) => {
                if newline {
                    newlines += 1;
                }
                if cur_w > 0 {
                    space = Some(Span { link, ..Span::new(" ", style) });
                }
            }
            Atom::Break => {
                lines.push((merge(std::mem::take(&mut cur)), line_start, Join::Break));
                cur_w = 0;
                space = None;
                newlines += 1;
                line_start = newlines;
            }
            Atom::Word(spans) => {
                let w: usize = spans.iter().map(|s| str_width(&s.text)).sum();
                if cur_w > 0 && cur_w + 1 + w > width {
                    let join = if space.is_some() { Join::Space } else { Join::Tight };
                    lines.push((merge(std::mem::take(&mut cur)), line_start, join));
                    cur_w = 0;
                    space = None;
                    line_start = newlines;
                }
                if cur_w == 0 {
                    line_start = newlines;
                }
                if w > width {
                    // Too long for any line: break it wherever it runs out.
                    let mut rows = hard_wrap(spans, width);
                    let last = rows.pop().unwrap_or_default();
                    for row in rows {
                        lines.push((merge(row), line_start, Join::Tight));
                    }
                    cur_w = last.iter().map(|s| str_width(&s.text)).sum();
                    cur = last;
                    continue;
                }
                if let Some(s) = space.take() {
                    cur.push(s);
                    cur_w += 1;
                }
                cur.extend(spans);
                cur_w += w;
            }
        }
    }
    if !cur.is_empty() {
        lines.push((merge(cur), line_start, Join::Break));
    }
    lines
}

/// Breaks spans into rows of at most `width` cells, at any character.
fn hard_wrap(spans: Vec<Span>, width: usize) -> Vec<Vec<Span>> {
    let width = width.max(1);
    let mut rows: Vec<Vec<Span>> = Vec::new();
    let mut row: Vec<Span> = Vec::new();
    let mut used = 0;
    for mut span in spans {
        let text = std::mem::take(&mut span.text);
        let mut piece = String::new();
        for c in text.chars() {
            let w = char_width(c);
            if used + w > width {
                if !piece.is_empty() {
                    row.push(Span { text: std::mem::take(&mut piece), ..span.clone() });
                }
                rows.push(std::mem::take(&mut row));
                used = 0;
            }
            piece.push(c);
            used += w;
        }
        if !piece.is_empty() {
            row.push(Span { text: piece, ..span });
        }
    }
    if !row.is_empty() {
        rows.push(row);
    }
    rows
}

/// Joins neighbouring spans that look the same.
fn merge(spans: Vec<Span>) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::with_capacity(spans.len());
    for s in spans {
        match out.last_mut() {
            Some(last) if last.style == s.style && last.link == s.link && last.role == s.role => {
                last.text.push_str(&s.text)
            }
            _ => out.push(s),
        }
    }
    out
}

pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = |b: u8| (b as char).to_digit(16);
            if let (Some(hi), Some(lo)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push((hi * 16 + lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// How `write_spans` should draw a run of spans.
pub struct Draw<'a> {
    /// Cells to skip on the left, for sideways scrolling.
    pub skip: usize,
    /// Cells available.
    pub max: usize,
    /// When given, web links become terminal hyperlinks.
    pub links: Option<&'a [Link]>,
}

fn is_web_link(url: &str) -> bool {
    (url.starts_with("https://") || url.starts_with("http://") || url.starts_with("mailto:"))
        && !url.chars().any(|c| c.is_control())
}

/// Writes spans as text with escape sequences. `over` replaces the style of
/// chosen characters, for search hits and the selected link.
pub fn write_spans(spans: &[Span], draw: &Draw, over: &dyn Fn(usize, &Span) -> Option<Style>, out: &mut String) {
    let mut position = 0;
    let mut char_index = 0;
    let mut current: Option<Style> = None;
    let mut open_link: Option<usize> = None;
    'spans: for span in spans {
        for c in span.text.chars() {
            let w = char_width(c);
            let index = char_index;
            char_index += 1;
            if position < draw.skip {
                position += w;
                continue;
            }
            if position + w > draw.skip + draw.max {
                break 'spans;
            }
            let link =
                span.link.filter(|&l| draw.links.is_some_and(|all| all.get(l).is_some_and(|x| is_web_link(&x.url))));
            if link != open_link {
                out.push_str("\x1b]8;;");
                if let Some(l) = link {
                    out.push_str(&draw.links.unwrap()[l].url);
                }
                out.push_str("\x1b\\");
                open_link = link;
            }
            let style = over(index, span).unwrap_or(span.style);
            if current != Some(style) {
                style.write_sgr(out);
                current = Some(style);
            }
            out.push(c);
            position += w;
        }
    }
    if open_link.is_some() {
        out.push_str("\x1b]8;;\x1b\\");
    }
    if current.is_some() {
        out.push_str("\x1b[0m");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(source: &str, width: usize) -> Vec<String> {
        let opts = Options {
            width,
            cell: None,
            max_image_rows: 20,
            base_dir: PathBuf::from("."),
            theme: Theme::plain(),
            color: false,
            app: "test",
            notes: None,
            origin: None,
            fetched: HashMap::new(),
            headings: None,
        };
        layout(&md::parse(source), &opts).lines.iter().map(|l| l.plain().trim_end().to_string()).collect()
    }

    #[test]
    fn wraps_paragraphs() {
        assert_eq!(render("one two three four five", 9), vec!["one two", "three", "four five"]);
        assert_eq!(render("abcdefghijklmnopqr", 8), vec!["abcdefgh", "ijklmnop", "qr"]);
        assert_eq!(render("a  \nb", 20), vec!["a", "b"]);
    }

    #[test]
    fn headings_lists_quotes() {
        assert_eq!(
            render("# Title\n\ntext\n\n## Two\n\n- a\n- b\n  1. c\n\n> q", 12),
            vec![
                "Title",
                "━━━━━━━━━━━━",
                "",
                "text",
                "",
                "",
                "Two",
                "────────────",
                "",
                "• a",
                "• b",
                "  1. c",
                "",
                "│ q"
            ]
        );
    }

    #[test]
    fn tables_align_and_shrink() {
        assert_eq!(
            render("| Name | Value |\n|---|--:|\n| alpha | 1 |\n| b | 22 |", 40),
            vec!["Name  │ Value", "──────┼──────", "alpha │     1", "b     │    22"]
        );
        let narrow = render("| a | b |\n|---|---|\n| one two three four | x |", 14);
        assert!(narrow.iter().all(|l| str_width(l) <= 14), "{narrow:?}");
        assert!(narrow.len() > 3);
    }

    #[test]
    fn code_blocks_and_source_lines() {
        assert_eq!(render("```\nlet x = 1;\n```", 20), vec![" let x = 1;"]);
        let opts = Options {
            width: 20,
            cell: None,
            max_image_rows: 20,
            base_dir: PathBuf::from("."),
            theme: Theme::plain(),
            color: false,
            app: "test",
            notes: None,
            origin: None,
            fetched: HashMap::new(),
            headings: None,
        };
        let doc = layout(&md::parse("# A\n\nfirst\nsecond\n\n## B\n"), &opts);
        assert_eq!(doc.headings.len(), 2);
        assert_eq!(doc.headings[1].slug, "b");
        assert_eq!(doc.lines[doc.headings[1].line].plain(), "B");
        assert_eq!(doc.lines[3].src, 2);
    }
}
