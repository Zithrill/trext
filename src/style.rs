//! Colours, text styles and the theme derived from the terminal's own palette.

use std::fmt::Write;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Color {
    #[default]
    Default,
    /// One of the terminal's palette colours, so it follows the user's theme.
    Idx(u8),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Style {
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub dim: bool,
    pub reverse: bool,
}

impl Style {
    pub fn fg(mut self, c: Color) -> Self {
        self.fg = c;
        self
    }
    pub fn bg(mut self, c: Color) -> Self {
        self.bg = c;
        self
    }
    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }
    pub fn italic(mut self) -> Self {
        self.italic = true;
        self
    }
    pub fn underline(mut self) -> Self {
        self.underline = true;
        self
    }
    pub fn strike(mut self) -> Self {
        self.strike = true;
        self
    }
    pub fn reverse(mut self) -> Self {
        self.reverse = true;
        self
    }

    /// Writes the escape sequence that selects this style from a reset state.
    pub fn write_sgr(&self, out: &mut String) {
        out.push_str("\x1b[0");
        if self.bold {
            out.push_str(";1");
        }
        if self.dim {
            out.push_str(";2");
        }
        if self.italic {
            out.push_str(";3");
        }
        if self.underline {
            out.push_str(";4");
        }
        if self.reverse {
            out.push_str(";7");
        }
        if self.strike {
            out.push_str(";9");
        }
        match self.fg {
            Color::Default => {}
            Color::Idx(i) if i < 8 => {
                let _ = write!(out, ";{}", 30 + i);
            }
            Color::Idx(i) if i < 16 => {
                let _ = write!(out, ";{}", 90 + i - 8);
            }
            Color::Idx(i) => {
                let _ = write!(out, ";38;5;{i}");
            }
            Color::Rgb(r, g, b) => {
                let _ = write!(out, ";38;2;{r};{g};{b}");
            }
        }
        match self.bg {
            Color::Default => {}
            Color::Idx(i) if i < 8 => {
                let _ = write!(out, ";{}", 40 + i);
            }
            Color::Idx(i) if i < 16 => {
                let _ = write!(out, ";{}", 100 + i - 8);
            }
            Color::Idx(i) => {
                let _ = write!(out, ";48;5;{i}");
            }
            Color::Rgb(r, g, b) => {
                let _ = write!(out, ";48;2;{r};{g};{b}");
            }
        }
        out.push('m');
    }
}

fn blend(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> Color {
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color::Rgb(mix(a.0, b.0), mix(a.1, b.1), mix(a.2, b.2))
}

/// Every colour the renderer uses. Accents are palette indices, so they come
/// from the terminal's theme. Tints are blended from its foreground and
/// background, so they sit correctly on light and dark themes alike.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Theme {
    pub text: Style,
    pub muted: Style,
    pub faint: Style,
    pub h1: Style,
    pub h2: Style,
    pub h3: Style,
    pub h_minor: Style,
    pub rule: Style,
    pub link: Style,
    pub code_inline: Style,
    pub code_block: Style,
    pub code_edge: Style,
    pub quote_bar: Style,
    pub quote_text: Style,
    pub table_border: Style,
    pub table_head: Style,
    pub bullet: Style,
    pub task_done: Style,
    pub bar: Style,
    pub bar_badge: Style,
    pub bar_accent: Style,
    pub search_hit: Style,
    pub search_current: Style,
    pub selected: Style,
    pub changed: Style,
    pub keyword: Style,
    pub string: Style,
    pub comment: Style,
    pub number: Style,
    pub type_name: Style,
    pub function: Style,
    pub added: Style,
    pub removed: Style,
    pub math: Style,
    /// Callout colours: note, tip, important, warning, caution.
    pub callouts: [Style; 5],
    pub cursor: Style,
    pub note: Style,
    /// Only the background counts: it goes behind selected text.
    pub selection: Style,
}

impl Theme {
    /// A span's style when it is selected: its own colours on the
    /// selection's background.
    pub fn selected_over(&self, mut style: Style) -> Style {
        style.bg = self.selection.bg;
        style.reverse = self.selection.reverse;
        style
    }

    /// `colors` is the terminal's foreground and background when it reported
    /// them; `dark` is the best guess at the scheme otherwise.
    pub fn new(colors: Option<((u8, u8, u8), (u8, u8, u8))>, dark: bool) -> Theme {
        let (fg, bg) = colors.unwrap_or(if dark {
            ((0xdd, 0xdd, 0xdd), (0x1e, 0x1e, 0x1e))
        } else {
            ((0x22, 0x22, 0x22), (0xfa, 0xfa, 0xfa))
        });
        let tint = |t: f32| blend(bg, fg, t);
        let s = Style::default();
        let code_bg = tint(0.07);
        let accent = Color::Idx(4);
        Theme {
            text: s,
            muted: s.fg(tint(0.62)),
            faint: s.fg(tint(0.38)),
            h1: s.fg(accent).bold(),
            h2: s.fg(Color::Idx(5)).bold(),
            h3: s.bold(),
            h_minor: s.fg(tint(0.75)).bold(),
            rule: s.fg(tint(0.25)),
            link: s.fg(accent).underline(),
            code_inline: s.fg(Color::Idx(5)).bg(code_bg),
            code_block: s.bg(code_bg),
            code_edge: s.fg(code_bg),
            quote_bar: s.fg(tint(0.35)),
            quote_text: s.fg(tint(0.75)).italic(),
            table_border: s.fg(tint(0.28)),
            table_head: s.bold(),
            bullet: s.fg(accent),
            task_done: s.fg(Color::Idx(2)),
            bar: s.fg(tint(0.75)).bg(tint(0.12)),
            bar_badge: s.fg(bg_color(bg)).bg(accent).bold(),
            bar_accent: s.fg(accent).bg(tint(0.12)).bold(),
            search_hit: s.fg(Color::Idx(0)).bg(Color::Idx(3)),
            search_current: s.fg(Color::Idx(0)).bg(Color::Idx(11)).bold(),
            selected: s.reverse(),
            changed: s.fg(Color::Idx(2)),
            keyword: s.fg(Color::Idx(5)),
            string: s.fg(Color::Idx(2)),
            comment: s.fg(tint(0.5)).italic(),
            number: s.fg(Color::Idx(6)),
            type_name: s.fg(Color::Idx(6)),
            function: s.fg(accent),
            added: s.fg(Color::Idx(2)),
            removed: s.fg(Color::Idx(1)),
            math: s.fg(Color::Idx(6)).italic(),
            callouts: [
                s.fg(Color::Idx(4)).bold(),
                s.fg(Color::Idx(2)).bold(),
                s.fg(Color::Idx(5)).bold(),
                s.fg(Color::Idx(3)).bold(),
                s.fg(Color::Idx(1)).bold(),
            ],
            cursor: s.fg(accent),
            note: s.fg(Color::Idx(3)),
            selection: s.bg(tint(0.24)),
        }
    }

    /// A theme with no colour at all, for plain-text output.
    pub fn plain() -> Theme {
        let s = Style::default();
        Theme {
            text: s,
            muted: s,
            faint: s,
            h1: s,
            h2: s,
            h3: s,
            h_minor: s,
            rule: s,
            link: s,
            code_inline: s,
            code_block: s,
            code_edge: s,
            quote_bar: s,
            quote_text: s,
            table_border: s,
            table_head: s,
            bullet: s,
            task_done: s,
            bar: s,
            bar_badge: s,
            bar_accent: s,
            search_hit: s,
            search_current: s,
            selected: s,
            changed: s,
            keyword: s,
            string: s,
            comment: s,
            number: s,
            type_name: s,
            function: s,
            added: s,
            removed: s,
            math: s,
            callouts: [s; 5],
            cursor: s,
            note: s,
            selection: s.reverse(),
        }
    }
}

fn bg_color(bg: (u8, u8, u8)) -> Color {
    Color::Rgb(bg.0, bg.1, bg.2)
}
