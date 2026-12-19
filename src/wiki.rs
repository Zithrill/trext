//! Wiki links (`[[Note]]`) and backlinks, within one folder of notes.
//!
//! The folder is the nearest one above the document that holds a `.obsidian`
//! or `.git` folder, or else the document's own. Nothing outside it is read.

use std::path::{Path, PathBuf};

const MAX_NOTES: usize = 5000;
const MAX_DEPTH: usize = 8;
const MAX_NOTE_BYTES: u64 = 1024 * 1024;

pub fn root_of(document: &Path) -> PathBuf {
    let dir = document.parent().unwrap_or(Path::new("/"));
    let mut at = Some(dir);
    while let Some(d) = at {
        if d.join(".obsidian").is_dir() || d.join(".git").exists() {
            return d.to_path_buf();
        }
        at = d.parent();
    }
    dir.to_path_buf()
}

fn is_note(path: &Path) -> bool {
    path.extension().is_some_and(|e| ["md", "markdown", "mdx"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Every Markdown file under `root`, within limits, skipping hidden and
/// build folders.
pub fn notes(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || matches!(name.as_str(), "node_modules" | "target" | "build" | "dist" | "vendor")
            {
                continue;
            }
            let path = entry.path();
            // Symbolic links are not followed, so the walk stays inside root.
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() && depth < MAX_DEPTH {
                stack.push((path, depth + 1));
            } else if kind.is_file() && is_note(&path) {
                found.push(path);
                if found.len() >= MAX_NOTES {
                    return found;
                }
            }
        }
    }
    found.sort();
    found
}

/// The target of a wiki link, without its `#heading` and `|label` parts.
pub fn split_target(target: &str) -> (&str, Option<&str>) {
    let target = target.split('|').next().unwrap_or(target);
    match target.split_once('#') {
        Some((name, heading)) => (name.trim(), Some(heading.trim())),
        None => (target.trim(), None),
    }
}

/// Finds the file a wiki link names: by path from the root or from the
/// linking note, or by file name anywhere under the root. Among several
/// with the same name, the one nearest the linking note wins.
pub fn resolve(root: &Path, from: &Path, name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.contains("..") || name.starts_with('/') {
        return None;
    }
    let from_dir = from.parent().unwrap_or(root);
    for base in [from_dir, root] {
        for candidate in [base.join(name), base.join(format!("{name}.md"))] {
            // The real path gives the name as it is on disk, whatever case
            // the link used, and shows a link that leads out of the folder.
            if let Ok(real) = std::fs::canonicalize(&candidate) {
                if real.is_file() && real.starts_with(root) {
                    return Some(real);
                }
            }
        }
    }
    let wanted = name.rsplit('/').next().unwrap_or(name).to_lowercase();
    let wanted_stem = wanted.strip_suffix(".md").unwrap_or(&wanted);
    let mut matches: Vec<PathBuf> = notes(root)
        .into_iter()
        .filter(|p| p.file_stem().is_some_and(|s| s.to_string_lossy().to_lowercase() == wanted_stem))
        .collect();
    let shared = |p: &PathBuf| p.components().zip(from_dir.components()).take_while(|(a, b)| a == b).count();
    matches.sort_by_key(|p| (std::cmp::Reverse(shared(p)), p.components().count()));
    matches.into_iter().next()
}

pub struct Backlink {
    pub file: PathBuf,
    /// Source line, counted from 0.
    pub line: usize,
    pub text: String,
}

/// Every line under `root` that links to `target`, by wiki link or by an
/// ordinary Markdown link.
pub fn backlinks(root: &Path, target: &Path) -> Vec<Backlink> {
    let mut out = Vec::new();
    for note in notes(root) {
        if note == target || std::fs::metadata(&note).map(|m| m.len()).unwrap_or(u64::MAX) > MAX_NOTE_BYTES {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&note) else { continue };
        let dir = note.parent().unwrap_or(root);
        let mut fenced = false;
        for (number, line) in text.lines().enumerate() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                fenced = !fenced;
            }
            if fenced {
                continue;
            }
            let mut links_here = false;
            let mut rest = line;
            while let Some(start) = rest.find("[[") {
                let after = &rest[start + 2..];
                let Some(end) = after.find("]]") else { break };
                let (name, _) = split_target(&after[..end]);
                if !name.is_empty() && resolve(root, &note, name).as_deref() == Some(target) {
                    links_here = true;
                }
                rest = &after[end + 2..];
            }
            let mut rest = line;
            while let Some(start) = rest.find("](") {
                let after = &rest[start + 2..];
                let Some(end) = after.find(')') else { break };
                let link = after[..end].split(['#', ' ']).next().unwrap_or("");
                if !link.is_empty() && !link.contains("://") {
                    let path = dir.join(crate::layout::percent_decode(link));
                    if std::fs::canonicalize(&path).ok().as_deref() == Some(target) {
                        links_here = true;
                    }
                }
                rest = &after[end + 1..];
            }
            if links_here {
                out.push(Backlink { file: note.clone(), line: number, text: line.trim().to_string() });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_links_and_finds_backlinks() {
        let root = std::env::temp_dir().join(format!("trext-wiki-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::write(root.join("Home.md"), "See [[Topic]] and [[sub/Deep|deep note]].\n").unwrap();
        std::fs::write(root.join("Topic.md"), "Back to [home](Home.md).\n```\n[[Home]] in code\n```\n").unwrap();
        std::fs::write(root.join("sub/Deep.md"), "Up: [[Home#Top]]\n").unwrap();
        let root = std::fs::canonicalize(&root).unwrap();
        let home = root.join("Home.md");

        assert_eq!(root_of(&root.join("sub/Deep.md")), root);
        assert_eq!(split_target("Note#Part|Label"), ("Note", Some("Part")));
        assert_eq!(resolve(&root, &home, "topic"), Some(root.join("Topic.md")));
        assert_eq!(resolve(&root, &home, "sub/Deep"), Some(root.join("sub/Deep.md")));
        assert_eq!(resolve(&root, &home, "Deep"), Some(root.join("sub/Deep.md")));
        assert_eq!(resolve(&root, &home, "../outside"), None);
        assert_eq!(resolve(&root, &home, "Missing"), None);

        let back = backlinks(&root, &home);
        let files: Vec<String> =
            back.iter().map(|b| b.file.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(files, vec!["Topic.md", "Deep.md"]);
        assert_eq!(back[0].line, 0);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
