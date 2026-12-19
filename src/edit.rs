//! Small edits written straight to the file being viewed.
//!
//! Each edit refuses unless the file on disk is exactly what the viewer last
//! read, and replaces the file in one step, so an edit can never clobber a
//! change made elsewhere or leave a half-written file.

use std::io::Write;
use std::path::Path;

/// The position of the state character inside `[ ]` or `[x]` on a task-list
/// line, as a byte offset into the line.
fn task_box(line: &str) -> Option<usize> {
    let indent = line.len() - line.trim_start().len();
    let rest = &line[indent..];
    // Block quote markers may come before the list marker.
    let mut offset = indent;
    let mut rest = rest;
    while let Some(after) = rest.strip_prefix('>') {
        let trimmed = after.trim_start();
        offset += rest.len() - trimmed.len();
        rest = trimmed;
    }
    let marker = if rest.starts_with(['-', '+', '*']) {
        1
    } else {
        let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits == 0 || !rest[digits..].starts_with(['.', ')']) {
            return None;
        }
        digits + 1
    };
    let after = &rest[marker..];
    let spaces = after.len() - after.trim_start().len();
    if spaces == 0 {
        return None;
    }
    let body = after.trim_start().as_bytes();
    let boxed = body.len() >= 3 && body[0] == b'[' && body[2] == b']' && matches!(body[1], b' ' | b'x' | b'X');
    boxed.then_some(offset + marker + spaces + 1)
}

/// Returns `source` with the task on `line` (zero-based) ticked or unticked.
pub fn toggled(source: &str, line: usize) -> Result<String, String> {
    let mut start = 0;
    for (index, text) in source.split_inclusive('\n').enumerate() {
        if index == line {
            let at = start + task_box(text).ok_or("That line is not a task")?;
            let mut out = source.to_string();
            let new = if source.as_bytes()[at] == b' ' { "x" } else { " " };
            out.replace_range(at..at + 1, new);
            return Ok(out);
        }
        start += text.len();
    }
    Err("That line is not in the file".into())
}

/// Replaces the file's contents with `new`, if the file still holds `expected`.
pub fn write_guarded(path: &Path, expected: &str, new: &str) -> Result<(), String> {
    let current = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    if current != expected {
        return Err("The file changed on disk, so nothing was written".into());
    }
    let dir = path.parent().ok_or("The file has no folder")?;
    let name = path.file_name().ok_or("The file has no name")?.to_string_lossy();
    let temp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(new.as_bytes())?;
        file.sync_all()?;
        std::fs::set_permissions(&temp, std::fs::metadata(path)?.permissions())?;
        std::fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggles_only_task_lines() {
        let source = "# T\n- [ ] one\n  1. [x] two\n> - [X] three\n- plain\r\n";
        assert_eq!(toggled(source, 1).unwrap(), "# T\n- [x] one\n  1. [x] two\n> - [X] three\n- plain\r\n");
        assert_eq!(toggled(source, 2).unwrap(), "# T\n- [ ] one\n  1. [ ] two\n> - [X] three\n- plain\r\n");
        assert_eq!(toggled(source, 3).unwrap(), "# T\n- [ ] one\n  1. [x] two\n> - [ ] three\n- plain\r\n");
        assert!(toggled(source, 4).is_err());
        assert!(toggled(source, 0).is_err());
        assert!(toggled(source, 9).is_err());
    }

    #[test]
    fn refuses_when_the_file_moved_on() {
        let path = std::env::temp_dir().join(format!("trext-edit-test-{}.md", std::process::id()));
        std::fs::write(&path, "- [ ] a\n").unwrap();
        assert!(write_guarded(&path, "something else", "- [x] a\n").is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "- [ ] a\n");
        write_guarded(&path, "- [ ] a\n", "- [x] a\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "- [x] a\n");
        std::fs::remove_file(&path).unwrap();
    }
}
