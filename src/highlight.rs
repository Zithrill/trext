//! A small syntax highlighter for fenced code: one generic lexer, configured
//! per language family. It marks comments, strings, numbers, keywords, types
//! and function names, which is what makes code readable at a glance.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Plain,
    Keyword,
    Str,
    Comment,
    Number,
    Type,
    Function,
    Added,
    Removed,
}

struct Lang {
    line_comments: &'static [&'static str],
    block_comment: Option<(&'static str, &'static str)>,
    quotes: &'static [char],
    triple_quotes: bool,
    keywords: &'static [&'static str],
    /// Capitalised identifiers are type names.
    types: bool,
    /// An identifier before `(` is a function name.
    calls: bool,
}

const C_LIKE: Lang = Lang {
    line_comments: &["//"],
    block_comment: Some(("/*", "*/")),
    quotes: &['"', '\''],
    triple_quotes: false,
    keywords: &[],
    types: true,
    calls: true,
};

fn lang(name: &str) -> Option<Lang> {
    Some(match name {
        "rust" | "rs" => Lang {
            quotes: &['"'],
            keywords: &[
                "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
                "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref",
                "return", "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use",
                "where", "while",
            ],
            ..C_LIKE
        },
        "c" | "h" | "cpp" | "c++" | "cc" | "hpp" | "objc" | "objective-c" | "arduino" | "glsl" => Lang {
            keywords: &[
                "auto",
                "bool",
                "break",
                "case",
                "char",
                "class",
                "const",
                "continue",
                "default",
                "do",
                "double",
                "else",
                "enum",
                "extern",
                "false",
                "float",
                "for",
                "if",
                "include",
                "define",
                "inline",
                "int",
                "long",
                "namespace",
                "new",
                "nullptr",
                "private",
                "protected",
                "public",
                "return",
                "short",
                "signed",
                "sizeof",
                "static",
                "struct",
                "switch",
                "template",
                "this",
                "true",
                "typedef",
                "union",
                "unsigned",
                "using",
                "virtual",
                "void",
                "volatile",
                "while",
            ],
            ..C_LIKE
        },
        "js" | "javascript" | "jsx" | "ts" | "typescript" | "tsx" | "mjs" => Lang {
            quotes: &['"', '\'', '`'],
            keywords: &[
                "async",
                "await",
                "break",
                "case",
                "catch",
                "class",
                "const",
                "continue",
                "default",
                "delete",
                "do",
                "else",
                "export",
                "extends",
                "false",
                "finally",
                "for",
                "from",
                "function",
                "if",
                "import",
                "in",
                "instanceof",
                "interface",
                "let",
                "new",
                "null",
                "of",
                "return",
                "static",
                "super",
                "switch",
                "this",
                "throw",
                "true",
                "try",
                "type",
                "typeof",
                "undefined",
                "var",
                "void",
                "while",
                "yield",
            ],
            ..C_LIKE
        },
        "swift" | "kotlin" | "kt" | "java" | "scala" | "dart" | "cs" | "csharp" => Lang {
            keywords: &[
                "abstract",
                "actor",
                "as",
                "async",
                "await",
                "break",
                "case",
                "catch",
                "class",
                "const",
                "continue",
                "default",
                "defer",
                "do",
                "else",
                "enum",
                "extends",
                "extension",
                "false",
                "final",
                "finally",
                "for",
                "func",
                "fun",
                "guard",
                "if",
                "implements",
                "import",
                "in",
                "init",
                "interface",
                "internal",
                "is",
                "let",
                "new",
                "nil",
                "null",
                "object",
                "override",
                "package",
                "private",
                "protected",
                "protocol",
                "public",
                "return",
                "self",
                "static",
                "struct",
                "super",
                "switch",
                "this",
                "throw",
                "throws",
                "true",
                "try",
                "val",
                "var",
                "void",
                "when",
                "where",
                "while",
            ],
            ..C_LIKE
        },
        "go" | "golang" => Lang {
            quotes: &['"', '\'', '`'],
            keywords: &[
                "break",
                "case",
                "chan",
                "const",
                "continue",
                "default",
                "defer",
                "else",
                "fallthrough",
                "false",
                "for",
                "func",
                "go",
                "goto",
                "if",
                "import",
                "interface",
                "map",
                "nil",
                "package",
                "range",
                "return",
                "select",
                "struct",
                "switch",
                "true",
                "type",
                "var",
            ],
            ..C_LIKE
        },
        "scad" | "openscad" => Lang {
            keywords: &[
                "module", "function", "if", "else", "for", "let", "include", "use", "true", "false", "undef", "each",
            ],
            types: false,
            ..C_LIKE
        },
        "css" | "scss" | "less" => Lang { line_comments: &[], types: false, calls: false, ..C_LIKE },
        "json" | "jsonc" | "json5" => {
            Lang { keywords: &["true", "false", "null"], types: false, calls: false, ..C_LIKE }
        }
        "python" | "py" | "python3" => Lang {
            line_comments: &["#"],
            block_comment: None,
            quotes: &['"', '\''],
            triple_quotes: true,
            keywords: &[
                "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif", "else",
                "except", "False", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda", "None",
                "nonlocal", "not", "or", "pass", "raise", "return", "True", "try", "while", "with", "yield", "self",
            ],
            types: true,
            calls: true,
        },
        "lua" => Lang {
            line_comments: &["--"],
            block_comment: Some(("--[[", "]]")),
            quotes: &['"', '\''],
            triple_quotes: false,
            keywords: &[
                "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "goto", "if", "in", "local",
                "nil", "not", "or", "repeat", "return", "then", "true", "until", "while",
            ],
            types: false,
            calls: true,
        },
        "sh" | "bash" | "zsh" | "fish" | "shell" | "console" | "shellsession" | "make" | "makefile" | "dockerfile"
        | "docker" => Lang {
            line_comments: &["#"],
            block_comment: None,
            quotes: &['"', '\''],
            triple_quotes: false,
            keywords: &[
                "if",
                "then",
                "else",
                "elif",
                "fi",
                "for",
                "in",
                "do",
                "done",
                "while",
                "until",
                "case",
                "esac",
                "function",
                "return",
                "exit",
                "export",
                "local",
                "set",
                "end",
                "begin",
                "and",
                "or",
                "not",
                "FROM",
                "RUN",
                "COPY",
                "ENV",
                "CMD",
                "ENTRYPOINT",
                "WORKDIR",
                "EXPOSE",
                "ARG",
            ],
            types: false,
            calls: false,
        },
        "ruby" | "rb" | "perl" | "pl" | "r" | "elixir" | "ex" | "nix" | "tcl" | "powershell" | "ps1" => Lang {
            line_comments: &["#"],
            block_comment: None,
            quotes: &['"', '\''],
            triple_quotes: false,
            keywords: &[
                "begin",
                "break",
                "case",
                "class",
                "def",
                "defmodule",
                "do",
                "else",
                "elsif",
                "end",
                "ensure",
                "false",
                "for",
                "function",
                "if",
                "in",
                "let",
                "module",
                "my",
                "next",
                "nil",
                "not",
                "or",
                "and",
                "require",
                "rescue",
                "return",
                "self",
                "sub",
                "then",
                "true",
                "unless",
                "until",
                "use",
                "when",
                "while",
                "with",
                "yield",
            ],
            types: true,
            calls: true,
        },
        "yaml" | "yml" | "toml" | "ini" | "conf" | "cfg" | "properties" | "env" | "dotenv" => Lang {
            line_comments: &["#", ";"],
            block_comment: None,
            quotes: &['"', '\''],
            triple_quotes: false,
            keywords: &["true", "false", "null", "yes", "no", "on", "off"],
            types: false,
            calls: false,
        },
        "sql" | "sqlite" | "postgres" | "psql" | "mysql" => Lang {
            line_comments: &["--"],
            block_comment: Some(("/*", "*/")),
            quotes: &['\'', '"'],
            triple_quotes: false,
            keywords: &[
                "select",
                "from",
                "where",
                "and",
                "or",
                "not",
                "null",
                "insert",
                "into",
                "values",
                "update",
                "set",
                "delete",
                "create",
                "table",
                "index",
                "view",
                "drop",
                "alter",
                "add",
                "column",
                "primary",
                "key",
                "foreign",
                "references",
                "join",
                "left",
                "right",
                "inner",
                "outer",
                "on",
                "as",
                "group",
                "by",
                "order",
                "having",
                "limit",
                "offset",
                "union",
                "distinct",
                "case",
                "when",
                "then",
                "else",
                "end",
                "is",
                "in",
                "like",
                "between",
                "exists",
                "default",
                "unique",
                "begin",
                "commit",
                "with",
            ],
            types: false,
            calls: true,
        },
        "html" | "xml" | "svg" | "vue" | "svelte" | "plist" => Lang {
            line_comments: &[],
            block_comment: Some(("<!--", "-->")),
            quotes: &['"', '\''],
            triple_quotes: false,
            keywords: &[],
            types: false,
            calls: false,
        },
        _ => return None,
    })
}

/// Splits code into lines of `(text, kind)` runs.
pub fn highlight(language: &str, code: &str) -> Vec<Vec<(String, Kind)>> {
    if matches!(language, "diff" | "patch") {
        return code
            .lines()
            .map(|l| {
                let kind = match l.chars().next() {
                    Some('+') => Kind::Added,
                    Some('-') => Kind::Removed,
                    Some('@') => Kind::Function,
                    _ => Kind::Plain,
                };
                vec![(l.to_string(), kind)]
            })
            .collect();
    }
    let Some(spec) = lang(language) else {
        return code.lines().map(|l| vec![(l.to_string(), Kind::Plain)]).collect();
    };
    let case_insensitive = matches!(language, "sql" | "sqlite" | "postgres" | "psql" | "mysql");
    let chars: Vec<char> = code.chars().collect();
    let n = chars.len();
    let mut runs: Vec<(String, Kind)> = Vec::new();
    let at = |i: usize, s: &str| {
        let mut k = i;
        s.chars().all(|c| {
            let ok = k < n && chars[k] == c;
            k += 1;
            ok
        })
    };
    let mut i = 0;
    while i < n {
        let c = chars[i];
        let start = i;
        let kind;
        if let Some((open, close)) = spec.block_comment.filter(|(open, _)| at(i, open)) {
            i += open.chars().count();
            while i < n && !at(i, close) {
                i += 1;
            }
            i = (i + close.chars().count()).min(n);
            kind = Kind::Comment;
        } else if spec.line_comments.iter().any(|lc| at(i, lc))
            && (c != '#' && c != ';' || start == 0 || chars[start - 1].is_whitespace())
        {
            while i < n && chars[i] != '\n' {
                i += 1;
            }
            kind = Kind::Comment;
        } else if spec.quotes.contains(&c) {
            let triple = spec.triple_quotes && i + 2 < n && chars[i + 1] == c && chars[i + 2] == c;
            let multiline = triple || c == '`';
            i += if triple { 3 } else { 1 };
            let mut closed = false;
            while i < n {
                if chars[i] == '\\' {
                    i += 2;
                    continue;
                }
                if chars[i] == '\n' && !multiline {
                    break;
                }
                if chars[i] == c && (!triple || (i + 2 < n && chars[i + 1] == c && chars[i + 2] == c)) {
                    i += if triple { 3 } else { 1 };
                    closed = true;
                    break;
                }
                i += 1;
            }
            i = i.min(n);
            // An apostrophe with no partner on the line is not a string.
            if !closed && c == '\'' {
                i = start + 1;
                kind = Kind::Plain;
            } else {
                kind = Kind::Str;
            }
        } else if c.is_ascii_digit() && (start == 0 || !(chars[start - 1].is_alphanumeric() || chars[start - 1] == '_'))
        {
            while i < n && (chars[i].is_ascii_alphanumeric() || chars[i] == '.' || chars[i] == '_') {
                i += 1;
            }
            kind = Kind::Number;
        } else if c.is_alphabetic() || c == '_' {
            while i < n && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let is_keyword = if case_insensitive {
                spec.keywords.contains(&word.to_lowercase().as_str())
            } else {
                spec.keywords.contains(&word.as_str())
            };
            kind = if is_keyword {
                Kind::Keyword
            } else if spec.calls && i < n && chars[i] == '(' {
                Kind::Function
            } else if spec.types && c.is_uppercase() && word.chars().any(|x| x.is_lowercase()) {
                Kind::Type
            } else {
                Kind::Plain
            };
        } else {
            i += 1;
            kind = Kind::Plain;
        }
        let text: String = chars[start..i].iter().collect();
        match runs.last_mut() {
            Some((t, k)) if *k == kind => t.push_str(&text),
            _ => runs.push((text, kind)),
        }
    }

    // Split the runs into lines.
    let mut lines: Vec<Vec<(String, Kind)>> = vec![Vec::new()];
    for (text, kind) in runs {
        for (idx, part) in text.split('\n').enumerate() {
            if idx > 0 {
                lines.push(Vec::new());
            }
            if !part.is_empty() {
                lines.last_mut().unwrap().push((part.to_string(), kind));
            }
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_tokens() {
        let lines = highlight("rust", "fn main() { // hi\n    let s = \"x\"; }");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0][0], ("fn".to_string(), Kind::Keyword));
        assert!(lines[0].contains(&("main".to_string(), Kind::Function)));
        assert_eq!(lines[0].last().unwrap(), &("// hi".to_string(), Kind::Comment));
        assert!(lines[1].contains(&("\"x\"".to_string(), Kind::Str)));
    }

    #[test]
    fn unknown_language_is_plain() {
        assert_eq!(
            highlight("", "a\nb"),
            vec![vec![("a".to_string(), Kind::Plain)], vec![("b".to_string(), Kind::Plain)]]
        );
    }

    #[test]
    fn apostrophes_are_not_strings() {
        let lines = highlight("sh", "echo don't stop");
        assert!(lines[0].iter().all(|(_, k)| *k != Kind::Str));
    }
}
