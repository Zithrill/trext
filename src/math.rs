//! TeX maths shown as Unicode text.
//!
//! This covers what appears in everyday documents: symbols, Greek letters,
//! superscripts and subscripts, fractions and roots. Anything it does not
//! know is left as written, so nothing is lost.

const SYMBOLS: &[(&str, &str)] = &[
    ("alpha", "α"),
    ("beta", "β"),
    ("gamma", "γ"),
    ("delta", "δ"),
    ("epsilon", "ε"),
    ("varepsilon", "ε"),
    ("zeta", "ζ"),
    ("eta", "η"),
    ("theta", "θ"),
    ("vartheta", "ϑ"),
    ("iota", "ι"),
    ("kappa", "κ"),
    ("lambda", "λ"),
    ("mu", "μ"),
    ("nu", "ν"),
    ("xi", "ξ"),
    ("pi", "π"),
    ("varpi", "ϖ"),
    ("rho", "ρ"),
    ("sigma", "σ"),
    ("varsigma", "ς"),
    ("tau", "τ"),
    ("upsilon", "υ"),
    ("phi", "φ"),
    ("varphi", "ϕ"),
    ("chi", "χ"),
    ("psi", "ψ"),
    ("omega", "ω"),
    ("Gamma", "Γ"),
    ("Delta", "Δ"),
    ("Theta", "Θ"),
    ("Lambda", "Λ"),
    ("Xi", "Ξ"),
    ("Pi", "Π"),
    ("Sigma", "Σ"),
    ("Upsilon", "Υ"),
    ("Phi", "Φ"),
    ("Psi", "Ψ"),
    ("Omega", "Ω"),
    ("times", "×"),
    ("cdot", "·"),
    ("div", "÷"),
    ("pm", "±"),
    ("mp", "∓"),
    ("leq", "≤"),
    ("le", "≤"),
    ("geq", "≥"),
    ("ge", "≥"),
    ("neq", "≠"),
    ("ne", "≠"),
    ("approx", "≈"),
    ("equiv", "≡"),
    ("sim", "∼"),
    ("simeq", "≃"),
    ("cong", "≅"),
    ("propto", "∝"),
    ("infty", "∞"),
    ("partial", "∂"),
    ("nabla", "∇"),
    ("sum", "∑"),
    ("prod", "∏"),
    ("int", "∫"),
    ("iint", "∬"),
    ("oint", "∮"),
    ("forall", "∀"),
    ("exists", "∃"),
    ("nexists", "∄"),
    ("in", "∈"),
    ("notin", "∉"),
    ("ni", "∋"),
    ("subset", "⊂"),
    ("subseteq", "⊆"),
    ("supset", "⊃"),
    ("supseteq", "⊇"),
    ("cup", "∪"),
    ("cap", "∩"),
    ("emptyset", "∅"),
    ("varnothing", "∅"),
    ("land", "∧"),
    ("wedge", "∧"),
    ("lor", "∨"),
    ("vee", "∨"),
    ("neg", "¬"),
    ("lnot", "¬"),
    ("to", "→"),
    ("rightarrow", "→"),
    ("leftarrow", "←"),
    ("gets", "←"),
    ("leftrightarrow", "↔"),
    ("Rightarrow", "⇒"),
    ("implies", "⟹"),
    ("Leftarrow", "⇐"),
    ("Leftrightarrow", "⇔"),
    ("iff", "⟺"),
    ("mapsto", "↦"),
    ("uparrow", "↑"),
    ("downarrow", "↓"),
    ("longrightarrow", "⟶"),
    ("cdots", "⋯"),
    ("ldots", "…"),
    ("dots", "…"),
    ("vdots", "⋮"),
    ("ddots", "⋱"),
    ("angle", "∠"),
    ("perp", "⊥"),
    ("parallel", "∥"),
    ("circ", "∘"),
    ("bullet", "•"),
    ("star", "⋆"),
    ("ast", "∗"),
    ("oplus", "⊕"),
    ("otimes", "⊗"),
    ("langle", "⟨"),
    ("rangle", "⟩"),
    ("lfloor", "⌊"),
    ("rfloor", "⌋"),
    ("lceil", "⌈"),
    ("rceil", "⌉"),
    ("hbar", "ℏ"),
    ("ell", "ℓ"),
    ("Re", "ℜ"),
    ("Im", "ℑ"),
    ("aleph", "ℵ"),
    ("degree", "°"),
    ("prime", "′"),
    ("ll", "≪"),
    ("gg", "≫"),
    ("mid", "∣"),
    ("nmid", "∤"),
    ("therefore", "∴"),
    ("because", "∵"),
    ("top", "⊤"),
    ("bot", "⊥"),
    ("vdash", "⊢"),
    ("models", "⊨"),
    ("setminus", "∖"),
    ("triangle", "△"),
    ("square", "□"),
    ("checkmark", "✓"),
    ("dagger", "†"),
    ("lbrace", "{"),
    ("rbrace", "}"),
    ("lvert", "|"),
    ("rvert", "|"),
    ("vert", "|"),
    ("Vert", "‖"),
    ("quad", "  "),
    ("qquad", "    "),
    ("colon", ":"),
    ("sin", "sin"),
    ("cos", "cos"),
    ("tan", "tan"),
    ("cot", "cot"),
    ("sec", "sec"),
    ("csc", "csc"),
    ("arcsin", "arcsin"),
    ("arccos", "arccos"),
    ("arctan", "arctan"),
    ("sinh", "sinh"),
    ("cosh", "cosh"),
    ("tanh", "tanh"),
    ("log", "log"),
    ("ln", "ln"),
    ("lg", "lg"),
    ("exp", "exp"),
    ("lim", "lim"),
    ("max", "max"),
    ("min", "min"),
    ("sup", "sup"),
    ("inf", "inf"),
    ("det", "det"),
    ("gcd", "gcd"),
    ("arg", "arg"),
    ("deg", "deg"),
    ("dim", "dim"),
    ("ker", "ker"),
    ("Pr", "Pr"),
    ("mod", "mod"),
    ("bmod", "mod"),
];

const SUPERSCRIPT: &str = "0⁰1¹2²3³4⁴5⁵6⁶7⁷8⁸9⁹+⁺-⁻=⁼(⁽)⁾nⁿiⁱaᵃbᵇcᶜdᵈeᵉfᶠgᵍhʰjʲkᵏlˡmᵐoᵒpᵖrʳsˢtᵗuᵘvᵛwʷxˣyʸzᶻTᵀ";
const SUBSCRIPT: &str = "0₀1₁2₂3₃4₄5₅6₆7₇8₈9₉+₊-₋=₌(₍)₎aₐeₑhₕiᵢjⱼkₖlₗmₘnₙoₒpₚrᵣsₛtₜuᵤvᵥxₓ";
const DOUBLE_STRUCK: &str = "CℂHℍNℕPℙQℚRℝZℤ";
const SCRIPT: &str = "BℬEℰFℱHℋIℐLℒMℳRℛ";

/// Looks `c` up in a string of `plain, mapped` pairs.
fn mapped(table: &str, c: char) -> Option<char> {
    let mut it = table.chars();
    while let (Some(from), Some(to)) = (it.next(), it.next()) {
        if from == c {
            return Some(to);
        }
    }
    None
}

fn script(text: &str, table: &str, marker: char) -> String {
    let all: Option<String> = text.chars().map(|c| mapped(table, c)).collect();
    match all {
        Some(s) if !s.is_empty() => s,
        _ if text.chars().count() == 1 => format!("{marker}{text}"),
        _ => format!("{marker}({text})"),
    }
}

struct Parser<'a> {
    chars: &'a [char],
    pos: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    /// One argument: a braced group, a command, or a single character.
    fn argument(&mut self) -> String {
        while self.peek() == Some(' ') {
            self.pos += 1;
        }
        match self.peek() {
            Some('{') => {
                self.pos += 1;
                let inner = self.sequence(Some('}'));
                if self.peek() == Some('}') {
                    self.pos += 1;
                }
                inner
            }
            Some('\\') => self.command(),
            Some(c) => {
                self.pos += 1;
                c.to_string()
            }
            None => String::new(),
        }
    }

    fn command(&mut self) -> String {
        self.pos += 1;
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            self.pos += 1;
        }
        if self.pos == start {
            // A control symbol such as `\,` or `\{`.
            let Some(c) = self.peek() else { return String::new() };
            self.pos += 1;
            return match c {
                ',' | ';' | ':' | ' ' | '!' => " ".into(),
                '\\' => "\n".into(),
                other => other.to_string(),
            };
        }
        let name: String = self.chars[start..self.pos].iter().collect();
        let wrap = |s: String| if s.chars().count() > 1 { format!("({s})") } else { s };
        match name.as_str() {
            "frac" | "dfrac" | "tfrac" => {
                let top = self.argument();
                let bottom = self.argument();
                format!("{}/{}", wrap(top), wrap(bottom))
            }
            "sqrt" => {
                let mut index = String::new();
                if self.peek() == Some('[') {
                    self.pos += 1;
                    let inner = self.sequence(Some(']'));
                    self.pos += 1;
                    index = script(&inner, SUPERSCRIPT, '^');
                }
                format!("{index}√{}", wrap(self.argument()))
            }
            "text" | "mathrm" | "textrm" | "operatorname" | "mathbf" | "textbf" | "mathit" | "textit" | "mathsf"
            | "mathtt" | "boldsymbol" | "bm" => self.argument(),
            "mathbb" => self.argument().chars().map(|c| mapped(DOUBLE_STRUCK, c).unwrap_or(c)).collect(),
            "mathcal" | "mathscr" => self.argument().chars().map(|c| mapped(SCRIPT, c).unwrap_or(c)).collect(),
            "hat" | "widehat" => format!("{}\u{302}", self.argument()),
            "bar" | "overline" => format!("{}\u{304}", self.argument()),
            "tilde" | "widetilde" => format!("{}\u{303}", self.argument()),
            "vec" => format!("{}\u{20D7}", self.argument()),
            "dot" => format!("{}\u{307}", self.argument()),
            "ddot" => format!("{}\u{308}", self.argument()),
            "left" | "right" | "big" | "Big" | "bigg" | "Bigg" | "displaystyle" | "limits" | "nolimits" => {
                // `\left.` is an invisible delimiter.
                if self.peek() == Some('.') {
                    self.pos += 1;
                }
                String::new()
            }
            "begin" | "end" => {
                self.argument();
                String::new()
            }
            _ => match SYMBOLS.iter().find(|(n, _)| *n == name) {
                Some((_, symbol)) => symbol.to_string(),
                None => format!("\\{name}"),
            },
        }
    }

    fn sequence(&mut self, until: Option<char>) -> String {
        let mut out = String::new();
        while let Some(c) = self.peek() {
            if Some(c) == until {
                break;
            }
            match c {
                '\\' => out.push_str(&self.command()),
                '{' => out.push_str(&self.argument()),
                '}' => self.pos += 1,
                '^' => {
                    self.pos += 1;
                    let arg = self.argument();
                    out.push_str(&script(&arg, SUPERSCRIPT, '^'));
                }
                '_' => {
                    self.pos += 1;
                    let arg = self.argument();
                    out.push_str(&script(&arg, SUBSCRIPT, '_'));
                }
                '&' => {
                    self.pos += 1;
                    out.push_str("  ");
                }
                '~' => {
                    self.pos += 1;
                    out.push(' ');
                }
                _ => {
                    self.pos += 1;
                    out.push(c);
                }
            }
        }
        out
    }
}

/// Converts TeX maths to lines of Unicode text.
pub fn to_unicode(tex: &str) -> Vec<String> {
    let chars: Vec<char> = tex.trim().chars().collect();
    let mut parser = Parser { chars: &chars, pos: 0 };
    let text = parser.sequence(None);
    text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(tex: &str) -> String {
        to_unicode(tex).join(" | ")
    }

    #[test]
    fn symbols_scripts_fractions() {
        assert_eq!(one(r"E = mc^2"), "E = mc²");
        assert_eq!(one(r"\alpha_i \leq \beta^{n+1}"), "αᵢ ≤ βⁿ⁺¹");
        assert_eq!(one(r"\frac{a+b}{2}"), "(a+b)/2");
        assert_eq!(one(r"\sqrt{x^2 + 1}"), "√(x² + 1)");
        assert_eq!(one(r"\sum_{i=0}^{n} x_i"), "∑ᵢ₌₀ⁿ xᵢ");
        assert_eq!(one(r"x \in \mathbb{R}, \vec{v}"), "x ∈ ℝ, v\u{20D7}");
        assert_eq!(one(r"\left( a \right) \unknown"), "( a ) \\unknown");
        assert_eq!(one(r"x^{y_q}"), "x^(y_q)");
    }

    #[test]
    fn line_breaks_split_lines() {
        assert_eq!(to_unicode(r"a &= b \\ c &= d"), vec!["a = b", "c = d"]);
    }
}
