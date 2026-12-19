//! What changed since the reader last looked: a line diff against a saved
//! copy of the document as it was then.

use crate::image::cache_dir;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

/// This line is new or different.
pub const CHANGED: u8 = 1;
/// Lines were removed just above this one.
pub const REMOVED_ABOVE: u8 = 2;

/// Beyond this many cell comparisons the middle of a diff is not aligned
/// line by line, just marked as changed.
const WORK_LIMIT: usize = 4_000_000;

/// One mark per line of `new`, saying how it differs from `old`.
pub fn marks(old: &[&str], new: &[&str]) -> Vec<u8> {
    let mut out = vec![0u8; new.len()];
    let prefix = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let suffix = old[prefix..].iter().rev().zip(new[prefix..].iter().rev()).take_while(|(a, b)| a == b).count();
    let a = &old[prefix..old.len() - suffix];
    let b = &new[prefix..new.len() - suffix];
    let mark_removed = |out: &mut Vec<u8>, at: usize| {
        // Removed text at the very end is marked on the last line.
        if let Some(slot) = out.get_mut(at).or(None) {
            *slot |= REMOVED_ABOVE;
        } else if let Some(last) = out.last_mut() {
            *last |= REMOVED_ABOVE;
        }
    };
    if a.is_empty() && b.is_empty() {
        return out;
    }
    if b.is_empty() {
        mark_removed(&mut out, prefix);
        return out;
    }
    if a.is_empty() || a.len() * b.len() > WORK_LIMIT {
        for slot in &mut out[prefix..prefix + b.len()] {
            *slot |= CHANGED;
        }
        return out;
    }

    // Longest common subsequence, from the ends back to the start.
    let (n, m) = (a.len(), b.len());
    let mut table = vec![0u32; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            table[at(i, j)] =
                if a[i] == b[j] { table[at(i + 1, j + 1)] + 1 } else { table[at(i + 1, j)].max(table[at(i, j + 1)]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if a[i] == b[j] {
            i += 1;
            j += 1;
        } else if table[at(i, j + 1)] >= table[at(i + 1, j)] {
            out[prefix + j] |= CHANGED;
            j += 1;
        } else {
            mark_removed(&mut out, prefix + j);
            i += 1;
        }
    }
    for slot in &mut out[prefix + j..prefix + m] {
        *slot |= CHANGED;
    }
    if i < n {
        mark_removed(&mut out, prefix + m);
    }
    // A line that replaced another is a change, not a change plus a removal.
    for k in 0..out.len() {
        let replaced = out[k] & CHANGED != 0 || (k > 0 && out[k - 1] & CHANGED != 0);
        if replaced {
            out[k] &= !REMOVED_ABOVE;
        }
    }
    out
}

/// The starts of each run of marked lines, for stepping between changes.
pub fn regions(marks: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut inside = false;
    for (i, &m) in marks.iter().enumerate() {
        if m != 0 && !inside {
            out.push(i);
        }
        inside = m != 0;
    }
    out
}

fn seen_file(app: &str, path: &Path) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    cache_dir(app).join("seen").join(format!("{:016x}.md", hasher.finish()))
}

/// The document as it was when the reader last looked, if that is known.
pub fn load_seen(app: &str, path: &Path) -> Option<String> {
    std::fs::read_to_string(seen_file(app, path)).ok()
}

pub fn save_seen(app: &str, path: &Path, source: &str) {
    let file = seen_file(app, path);
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(file, source);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_additions_changes_and_removals() {
        let old = ["a", "b", "c", "d"];
        assert_eq!(marks(&old, &old), vec![0, 0, 0, 0]);
        assert_eq!(marks(&old, &["a", "b", "x", "c", "d"]), vec![0, 0, CHANGED, 0, 0]);
        assert_eq!(marks(&old, &["a", "B", "c", "d"]), vec![0, CHANGED, 0, 0]);
        assert_eq!(marks(&old, &["a", "d"]), vec![0, REMOVED_ABOVE]);
        assert_eq!(marks(&old, &["a", "b", "c"]), vec![0, 0, REMOVED_ABOVE]);
        assert_eq!(marks(&[], &["a"]), vec![CHANGED]);
        assert_eq!(regions(&[0, 1, 1, 0, 2, 0]), vec![1, 4]);
    }
}
