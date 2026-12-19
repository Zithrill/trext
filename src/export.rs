//! Export to a single HTML file that can be opened, printed or shared.
//!
//! The document is treated as untrusted. All text is escaped, raw HTML from
//! the source never passes through, links are limited to safe schemes, and
//! the page carries a content security policy that forbids scripts. Local
//! images are embedded; remote ones become links unless asked for.

use crate::highlight::{self, Kind};
use crate::image::base64;
use crate::layout::slug;
use crate::math;
use crate::md::{self, Align, Block, Inline};
use std::fmt::Write as _;
use std::path::Path;

const MAX_EMBED_BYTES: u64 = 6 * 1024 * 1024;

const STYLE: &str = "\
:root{color-scheme:light dark;--fg:#1f2328;--bg:#fff;--muted:#59636e;--line:#d1d9e0;--tint:#f6f8fa;--link:#0969da}
@media(prefers-color-scheme:dark){:root{--fg:#e6edf3;--bg:#0d1117;--muted:#9198a1;--line:#3d444d;--tint:#161b22;--link:#4493f8}}
body{font:16px/1.6 -apple-system,BlinkMacSystemFont,'Segoe UI',Helvetica,Arial,sans-serif;color:var(--fg);background:var(--bg);max-width:50rem;margin:2rem auto;padding:0 1.25rem}
h1,h2{border-bottom:1px solid var(--line);padding-bottom:.3em}h1,h2,h3,h4{line-height:1.25;margin-top:1.6em}
a{color:var(--link)}code,pre{font:.875em ui-monospace,SFMono-Regular,Menlo,monospace}
code{background:var(--tint);padding:.15em .35em;border-radius:5px}pre{background:var(--tint);padding:1rem;border-radius:8px;overflow:auto}pre code{background:none;padding:0}
blockquote{margin:0;padding:0 1em;color:var(--muted);border-left:.25em solid var(--line)}
table{border-collapse:collapse;display:block;overflow:auto}th,td{border:1px solid var(--line);padding:.4em .8em}th{background:var(--tint)}
img{max-width:100%}hr{border:0;border-top:1px solid var(--line);margin:2em 0}
.callout{border-left:.25em solid var(--link);padding:.5em 1em;margin:1em 0;background:var(--tint)}.callout>.title{font-weight:600}
.warning{border-color:#9a6700}.caution{border-color:#cf222e}.tip{border-color:#1a7f37}.important{border-color:#8250df}
.task{list-style:none;margin-left:-1.3em}.math{font-style:italic}.footnotes{font-size:.9em;color:var(--muted)}
.k{color:#8250df}.s{color:#1a7f37}.c{color:var(--muted);font-style:italic}.n,.t{color:#0550ae}.f{color:#0969da}.add{color:#1a7f37}.del{color:#cf222e}
@media(prefers-color-scheme:dark){.k{color:#d2a8ff}.s{color:#7ee787}.n,.t{color:#79c0ff}.f{color:#4493f8}}
@media print{body{max-width:none;margin:0}pre{white-space:pre-wrap}}";

pub struct Options<'a> {
    pub title: &'a str,
    /// Where relative image paths start from; `None` for a remote document.
    pub base_dir: Option<&'a Path>,
    /// Whether remote images may be loaded by the exported page.
    pub remote_images: bool,
}

pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// A link target that is safe to put in `href`, or `None`.
fn safe_href(url: &str) -> Option<String> {
    let lower = url.trim().to_lowercase();
    let scheme_end = lower.find(':');
    let first_slash = lower.find(['/', '?', '#']);
    let has_scheme = matches!((scheme_end, first_slash), (Some(c), Some(s)) if c < s)
        || (scheme_end.is_some() && first_slash.is_none());
    if has_scheme && !["https:", "http:", "mailto:"].iter().any(|s| lower.starts_with(s)) {
        return None;
    }
    if url.chars().any(|c| c.is_control()) {
        return None;
    }
    Some(escape(url.trim()))
}

fn mime(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if data.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if data.starts_with(b"GIF8") {
        Some("image/gif")
    } else if data.len() > 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

struct Writer<'a> {
    opts: &'a Options<'a>,
    out: String,
}

pub fn html(blocks: &[Block], opts: &Options) -> String {
    let mut w = Writer { opts, out: String::new() };
    let images = if opts.remote_images { "data: https:" } else { "data:" };
    let _ = write!(
        w.out,
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src {images}; style-src 'unsafe-inline'\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<meta name=\"referrer\" content=\"no-referrer\">\n\
         <title>{}</title>\n<style>{STYLE}</style>\n</head>\n<body>\n",
        escape(opts.title)
    );
    w.blocks(blocks);
    w.out.push_str("</body>\n</html>\n");
    w.out
}

impl Writer<'_> {
    fn blocks(&mut self, blocks: &[Block]) {
        let mut in_notes = false;
        for block in blocks {
            if matches!(block, Block::Footnote { .. }) && !in_notes {
                self.out.push_str("<section class=\"footnotes\"><ol>\n");
                in_notes = true;
            }
            self.block(block);
        }
        if in_notes {
            self.out.push_str("</ol></section>\n");
        }
    }

    fn block(&mut self, block: &Block) {
        match block {
            Block::Heading { level, inlines, .. } => {
                let id = slug(&md::plain_text(inlines));
                let _ = write!(self.out, "<h{level} id=\"{}\">", escape(&id));
                self.inlines(inlines);
                let _ = writeln!(self.out, "</h{level}>");
            }
            Block::Paragraph { inlines, .. } => {
                self.out.push_str("<p>");
                self.inlines(inlines);
                self.out.push_str("</p>\n");
            }
            Block::Code { lang, text, .. } if lang == "math" => self.math_block(text),
            Block::Code { lang, text, .. } => {
                self.out.push_str("<pre><code>");
                for line in highlight::highlight(lang, text) {
                    for (run, kind) in line {
                        let class = match kind {
                            Kind::Plain => "",
                            Kind::Keyword => "k",
                            Kind::Str => "s",
                            Kind::Comment => "c",
                            Kind::Number => "n",
                            Kind::Type => "t",
                            Kind::Function => "f",
                            Kind::Added => "add",
                            Kind::Removed => "del",
                        };
                        if class.is_empty() {
                            self.out.push_str(&escape(&run));
                        } else {
                            let _ = write!(self.out, "<span class=\"{class}\">{}</span>", escape(&run));
                        }
                    }
                    self.out.push('\n');
                }
                self.out.push_str("</code></pre>\n");
            }
            Block::Math { text, .. } => self.math_block(text),
            Block::Quote { callout: Some(c), blocks, .. } => {
                let class = match c.kind.as_str() {
                    "tip" | "hint" | "success" | "done" => "tip",
                    "important" | "info" | "abstract" | "summary" | "example" => "important",
                    "warning" | "attention" | "question" | "todo" => "warning",
                    "caution" | "danger" | "error" | "failure" | "bug" => "caution",
                    _ => "note",
                };
                let mut title = if c.title.is_empty() { c.kind.clone() } else { c.title.clone() };
                if let Some(first) = title.get_mut(0..1) {
                    first.make_ascii_uppercase();
                }
                let _ =
                    write!(self.out, "<div class=\"callout {class}\"><div class=\"title\">{}</div>\n", escape(&title));
                self.blocks(blocks);
                self.out.push_str("</div>\n");
            }
            Block::Quote { blocks, .. } => {
                self.out.push_str("<blockquote>\n");
                self.blocks(blocks);
                self.out.push_str("</blockquote>\n");
            }
            Block::Footnote { number, blocks, .. } => {
                let _ = write!(self.out, "<li id=\"fn-{number}\">");
                self.blocks(blocks);
                self.out.push_str("</li>\n");
            }
            Block::List { ordered, start, items, .. } => {
                if *ordered {
                    let _ = writeln!(self.out, "<ol start=\"{start}\">");
                } else {
                    self.out.push_str("<ul>\n");
                }
                for item in items {
                    match item.task {
                        Some(done) => {
                            let _ = write!(
                                self.out,
                                "<li class=\"task\"><input type=\"checkbox\" disabled{}> ",
                                if done { " checked" } else { "" }
                            );
                        }
                        None => self.out.push_str("<li>"),
                    }
                    // A lone paragraph in an item needs no <p> around it.
                    match item.blocks.as_slice() {
                        [Block::Paragraph { inlines, .. }] => self.inlines(inlines),
                        [Block::Paragraph { inlines, .. }, rest @ ..]
                            if rest.iter().all(|b| matches!(b, Block::List { .. })) =>
                        {
                            self.inlines(inlines);
                            self.blocks(rest);
                        }
                        blocks => self.blocks(blocks),
                    }
                    self.out.push_str("</li>\n");
                }
                self.out.push_str(if *ordered { "</ol>\n" } else { "</ul>\n" });
            }
            Block::Table { aligns, head, rows, .. } => {
                let align = |i: usize| match aligns.get(i) {
                    Some(Align::Center) => " style=\"text-align:center\"",
                    Some(Align::Right) => " style=\"text-align:right\"",
                    _ => "",
                };
                self.out.push_str("<table>\n<thead><tr>");
                for (i, cell) in head.iter().enumerate() {
                    let _ = write!(self.out, "<th{}>", align(i));
                    self.inlines(cell);
                    self.out.push_str("</th>");
                }
                self.out.push_str("</tr></thead>\n<tbody>\n");
                for row in rows {
                    self.out.push_str("<tr>");
                    for (i, cell) in row.iter().enumerate() {
                        let _ = write!(self.out, "<td{}>", align(i));
                        self.inlines(cell);
                        self.out.push_str("</td>");
                    }
                    self.out.push_str("</tr>\n");
                }
                self.out.push_str("</tbody>\n</table>\n");
            }
            Block::Rule { .. } => self.out.push_str("<hr>\n"),
        }
    }

    fn math_block(&mut self, tex: &str) {
        let _ = writeln!(
            self.out,
            "<p class=\"math\">{}</p>",
            escape(&math::to_unicode(tex).join("\n")).replace('\n', "<br>")
        );
    }

    fn inlines(&mut self, inlines: &[Inline]) {
        for inline in inlines {
            match inline {
                Inline::Text(t) => self.out.push_str(&escape(t)),
                Inline::Code(c) => {
                    let _ = write!(self.out, "<code>{}</code>", escape(c));
                }
                Inline::Emph(c) => self.wrap("em", c),
                Inline::Strong(c) => self.wrap("strong", c),
                Inline::Strike(c) => self.wrap("del", c),
                Inline::Math(tex) => {
                    let _ =
                        write!(self.out, "<span class=\"math\">{}</span>", escape(&math::to_unicode(tex).join(" ")));
                }
                Inline::Footnote(n) => {
                    let _ = write!(self.out, "<sup><a href=\"#fn-{n}\">{n}</a></sup>");
                }
                Inline::Link { text, url } => {
                    // Wiki links have nowhere to go outside the viewer.
                    match safe_href(url).filter(|_| !url.starts_with("wiki:")) {
                        Some(href) => {
                            let _ = write!(self.out, "<a href=\"{href}\" rel=\"noreferrer noopener\">");
                            self.inlines(text);
                            self.out.push_str("</a>");
                        }
                        None => self.inlines(text),
                    }
                }
                Inline::Image { alt, url } => self.image(alt, url),
                Inline::SoftBreak => self.out.push('\n'),
                Inline::HardBreak => self.out.push_str("<br>\n"),
            }
        }
    }

    fn wrap(&mut self, tag: &str, children: &[Inline]) {
        let _ = write!(self.out, "<{tag}>");
        self.inlines(children);
        let _ = write!(self.out, "</{tag}>");
    }

    fn image(&mut self, alt: &str, url: &str) {
        let label = if alt.is_empty() { "image" } else { alt };
        if url.starts_with("https://") {
            match safe_href(url) {
                Some(href) if self.opts.remote_images => {
                    let _ =
                        write!(self.out, "<img src=\"{href}\" alt=\"{}\" referrerpolicy=\"no-referrer\">", escape(alt));
                }
                Some(href) => {
                    let _ = write!(self.out, "<a href=\"{href}\" rel=\"noreferrer noopener\">[{}]</a>", escape(label));
                }
                None => self.out.push_str(&escape(label)),
            }
            return;
        }
        // A local file: embed it, so the page stands on its own.
        let embedded =
            self.opts.base_dir.filter(|_| !url.contains("://") && !url.starts_with("wiki:")).and_then(|dir| {
                let clean = crate::layout::percent_decode(url.split(['#', '?']).next().unwrap_or(url));
                let path = if clean.starts_with('/') { Path::new(&clean).to_path_buf() } else { dir.join(&clean) };
                let small = std::fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= MAX_EMBED_BYTES);
                let data = small.then(|| std::fs::read(&path).ok()).flatten()?;
                Some((mime(&data)?, base64(&data)))
            });
        match embedded {
            Some((kind, data)) => {
                let _ = write!(self.out, "<img src=\"data:{kind};base64,{data}\" alt=\"{}\">", escape(alt));
            }
            None => {
                let _ = write!(self.out, "<em>[{}]</em>", escape(label));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn export(source: &str) -> String {
        html(&md::parse(source), &Options { title: "t", base_dir: None, remote_images: false })
    }

    #[test]
    fn escapes_and_structures() {
        let page = export("# A <b>\n\n- [x] done\n\n| a |\n|---|\n| `1<2` |\n");
        assert!(page.contains("<h1 id=\"a\">A </h1>"), "{page}");
        assert!(page.contains("<input type=\"checkbox\" disabled checked> done"));
        assert!(page.contains("<td><code>1&lt;2</code></td>"));
        assert!(page.contains("default-src 'none'; img-src data:;"));
    }

    #[test]
    fn hostile_content_is_defused() {
        let page = export(
            "[x](javascript:alert(1)) [y](data:text/html,hi) ![i](https://t.example/p.png) <script>alert(1)</script> [ok](https://e.x/?a=\"b\")\n",
        );
        assert!(!page.contains("javascript:"), "{page}");
        assert!(!page.contains("href=\"data:"));
        assert!(!page.contains("<script"));
        assert!(!page.contains("<img"));
        assert!(page.contains("<a href=\"https://t.example/p.png\" rel=\"noreferrer noopener\">[i]</a>"));
        assert!(page.contains("href=\"https://e.x/?a=&quot;b&quot;\""));
    }
}
