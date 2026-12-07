use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::Instant;

use globset::{Glob, GlobSetBuilder};
use ignore::WalkBuilder;
use regex::RegexBuilder;
use serde::{Deserialize, Serialize};
use similar::TextDiff;
use winuse_common::{WinUseError, WinUseResult};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FsEntry {
    pub path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub depth: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FsListResult {
    pub root: String,
    pub entries: Vec<FsEntry>,
    pub truncated: bool,
    pub elapsed_ms: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FsReadResult {
    pub path: String,
    pub total_lines: usize,
    pub size_bytes: u64,
    pub start_line: usize,
    pub end_line: usize,
    pub content: String,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FsEditResult {
    pub path: String,
    pub replacements: usize,
    pub diff_preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchMatch {
    pub path: String,
    pub line_number: usize,
    pub line_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FsSearchResult {
    pub root: String,
    pub pattern: String,
    pub matches: Vec<SearchMatch>,
    pub files_scanned: usize,
    pub truncated: bool,
    pub elapsed_ms: f64,
}

/// Fast recursive directory listing respecting `.gitignore` with strict depth & entry caps.
pub fn fs_list(
    root: &Path,
    max_depth: usize,
    show_hidden: bool,
    max_entries: usize,
) -> WinUseResult<FsListResult> {
    let t0 = Instant::now();
    if !root.exists() {
        return Err(WinUseError::InvalidParams(format!(
            "path does not exist: {}",
            root.display()
        )));
    }

    let cap = max_entries.clamp(1, 2000);
    let mut entries = Vec::with_capacity(cap.min(256));
    let mut truncated = false;

    let walker = WalkBuilder::new(root)
        .max_depth(Some(max_depth.clamp(1, 12)))
        .hidden(!show_hidden)
        .git_ignore(true)
        .build();

    for item in walker.flatten() {
        if item.depth() == 0 {
            continue;
        }
        if entries.len() >= cap {
            truncated = true;
            break;
        }
        let meta = item.metadata().ok();
        let is_dir = meta.as_ref().is_some_and(|m| m.is_dir());
        let size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let rel = item
            .path()
            .strip_prefix(root)
            .unwrap_or(item.path())
            .to_string_lossy()
            .into_owned();
        entries.push(FsEntry {
            path: rel,
            is_dir,
            size_bytes,
            depth: item.depth(),
        });
    }

    Ok(FsListResult {
        root: root.to_string_lossy().into_owned(),
        entries,
        truncated,
        elapsed_ms: round2(t0.elapsed().as_secs_f64() * 1000.0),
    })
}

/// Smart file reader supporting 1-based line offsets AND negative offsets (Unix `tail` semantics).
pub fn fs_read(
    path: &Path,
    offset_line: i64,
    limit_lines: usize,
    max_bytes: usize,
) -> WinUseResult<FsReadResult> {
    let meta = fs::metadata(path)?;
    if meta.is_dir() {
        return Err(WinUseError::InvalidParams(format!(
            "'{}' is a directory; use fs_list instead",
            path.display()
        )));
    }
    let size_bytes = meta.len();
    if size_bytes as usize > max_bytes.max(64 * 1024) {
        return Err(WinUseError::InvalidParams(format!(
            "file '{}' is {} bytes, exceeding max_file_read_bytes ({max_bytes})",
            path.display(),
            size_bytes
        )));
    }

    let bytes = fs::read(path)?;
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    let total_lines = lines.len();
    let limit = limit_lines.clamp(1, 2000);

    let start_idx = if offset_line < 0 {
        total_lines.saturating_sub(offset_line.unsigned_abs() as usize)
    } else if offset_line <= 1 {
        0
    } else {
        ((offset_line - 1) as usize).min(total_lines)
    };
    let end_idx = (start_idx + limit).min(total_lines);

    let mut numbered = String::new();
    for (idx, line) in lines[start_idx..end_idx].iter().enumerate() {
        numbered.push_str(&format!("{}: {}\n", start_idx + idx + 1, line));
    }

    Ok(FsReadResult {
        path: path.to_string_lossy().into_owned(),
        total_lines,
        size_bytes,
        start_line: if total_lines == 0 { 0 } else { start_idx + 1 },
        end_line: end_idx,
        content: numbered,
        truncated: end_idx < total_lines,
    })
}

/// Write or append UTF-8 text to a file safely.
pub fn fs_write(path: &Path, content: &str, append: bool) -> WinUseResult<usize> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    if append {
        let mut f = OpenOptions::new().create(true).append(true).open(path)?;
        f.write_all(content.as_bytes())?;
    } else {
        let file_name = path.file_name().and_then(|s| s.to_str()).unwrap_or("file");
        let tmp_name = format!(".{file_name}.winuse_tmp_{}", uuid::Uuid::new_v4().simple());
        let tmp = match path.parent() {
            Some(p) if !p.as_os_str().is_empty() => p.join(tmp_name),
            _ => std::path::PathBuf::from(tmp_name),
        };
        if let Err(e) = fs::write(&tmp, content.as_bytes()) {
            let _ = fs::remove_file(&tmp);
            return Err(e.into());
        }
        if let Err(e) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(e.into());
        }
    }
    Ok(content.len())
}

/// Surgical text replacement with exact-match verification and unified diff preview.
pub fn fs_edit(
    path: &Path,
    old_text: &str,
    new_text: &str,
    replace_all: bool,
) -> WinUseResult<FsEditResult> {
    if old_text.is_empty() {
        return Err(WinUseError::InvalidParams(
            "old_text cannot be empty".into(),
        ));
    }
    let original = fs::read_to_string(path)?;
    let occurrences = original.matches(old_text).count();
    if occurrences == 0 {
        return Err(WinUseError::InvalidParams(format!(
            "old_text not found in '{}'",
            path.display()
        )));
    }
    if occurrences > 1 && !replace_all {
        return Err(WinUseError::InvalidParams(format!(
            "old_text matched {occurrences} locations in '{}'; pass replace_all=true or provide more context",
            path.display()
        )));
    }

    let updated = if replace_all {
        original.replace(old_text, new_text)
    } else {
        original.replacen(old_text, new_text, 1)
    };
    fs_write(path, &updated, false)?;

    let diff = TextDiff::from_lines(&original, &updated);
    let mut preview = String::new();
    for change in diff.iter_all_changes() {
        let sign = match change.tag() {
            similar::ChangeTag::Delete => "-",
            similar::ChangeTag::Insert => "+",
            similar::ChangeTag::Equal => continue,
        };
        preview.push_str(sign);
        preview.push_str(change.value());
        if !change.value().ends_with('\n') {
            preview.push('\n');
        }
        if preview.len() > 4000 {
            preview.push_str("...(diff truncated)\n");
            break;
        }
    }

    Ok(FsEditResult {
        path: path.to_string_lossy().into_owned(),
        replacements: if replace_all { occurrences } else { 1 },
        diff_preview: preview,
    })
}

/// Ripgrep-style recursive code and text search respecting `.gitignore`.
pub fn fs_search(
    root: &Path,
    pattern: &str,
    file_glob: Option<&str>,
    is_regex: bool,
    case_insensitive: bool,
    max_results: usize,
) -> WinUseResult<FsSearchResult> {
    fs_search_filtered(
        root,
        pattern,
        file_glob,
        is_regex,
        case_insensitive,
        max_results,
        &mut |_| false,
    )
}

/// [`fs_search`] with a caller-supplied exclusion: `skip_file` is asked about every file of the
/// walk BEFORE the file is opened, and a file it names is left out entirely. Such a file is not
/// read, cannot match, is not counted in `files_scanned` and cannot set `truncated`, so nothing
/// in the result depends on its content. (Dropping its hits from `matches` afterwards is not
/// enough: with `max_results: 1` the `truncated` flag alone told a caller whether a line of
/// the file matched a pattern of the caller's choice.)
pub fn fs_search_filtered(
    root: &Path,
    pattern: &str,
    file_glob: Option<&str>,
    is_regex: bool,
    case_insensitive: bool,
    max_results: usize,
    skip_file: &mut dyn FnMut(&Path) -> bool,
) -> WinUseResult<FsSearchResult> {
    let t0 = Instant::now();
    if pattern.is_empty() {
        return Err(WinUseError::InvalidParams("pattern cannot be empty".into()));
    }
    let compiled_pattern = if is_regex {
        pattern.to_string()
    } else {
        regex::escape(pattern)
    };
    let re = RegexBuilder::new(&compiled_pattern)
        .case_insensitive(case_insensitive)
        .build()
        .map_err(|e| WinUseError::InvalidParams(format!("invalid search regex: {e}")))?;

    let glob_matcher = if let Some(g) = file_glob {
        if !g.trim().is_empty() {
            let mut b = GlobSetBuilder::new();
            b.add(
                Glob::new(g.trim())
                    .map_err(|e| WinUseError::InvalidParams(format!("invalid file_glob: {e}")))?,
            );
            Some(
                b.build()
                    .map_err(|e| WinUseError::InvalidParams(format!("invalid globset: {e}")))?,
            )
        } else {
            None
        }
    } else {
        None
    };

    let cap = max_results.clamp(1, 500);
    let mut matches = Vec::new();
    let mut files_scanned = 0usize;
    let mut truncated = false;

    let walker = WalkBuilder::new(root).git_ignore(true).build();
    for entry in walker.flatten() {
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        let path = entry.path();
        if skip_file(path) {
            continue;
        }
        if let Some(ref gm) = glob_matcher {
            let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if !gm.is_match(path) && !gm.is_match(fname) {
                continue;
            }
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        // Skip binary/huge files > 4MB.
        if meta.len() > 4 * 1024 * 1024 {
            continue;
        }
        let Ok(bytes) = fs::read(path) else {
            continue;
        };
        if bytes.iter().take(512).any(|&b| b == 0) {
            continue; // binary file
        }
        files_scanned += 1;
        let text = String::from_utf8_lossy(&bytes);
        let rel_path = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .into_owned();
        for (idx, line) in text.lines().enumerate() {
            if re.is_match(line) {
                matches.push(SearchMatch {
                    path: rel_path.clone(),
                    line_number: idx + 1,
                    line_text: line.chars().take(300).collect(),
                });
                if matches.len() >= cap {
                    truncated = true;
                    break;
                }
            }
        }
        if truncated {
            break;
        }
    }

    Ok(FsSearchResult {
        root: root.to_string_lossy().into_owned(),
        pattern: pattern.to_string(),
        matches,
        files_scanned,
        truncated,
        elapsed_ms: round2(t0.elapsed().as_secs_f64() * 1000.0),
    })
}

#[inline]
fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fs_write_read_edit_search_roundtrip() {
        let dir = std::env::temp_dir().join(format!("winuse_fs_{}", uuid::Uuid::new_v4()));
        let file = dir.join("demo.txt");
        fs_write(&file, "alpha\nbeta target\ngamma\ndelta\n", false).unwrap();

        // Tail read with negative offset
        let tail = fs_read(&file, -2, 10, 1024 * 1024).unwrap();
        assert!(tail.content.contains("3: gamma"));
        assert!(tail.content.contains("4: delta"));

        // Surgical edit
        let edited = fs_edit(&file, "beta target", "beta RUST", false).unwrap();
        assert_eq!(edited.replacements, 1);

        // Search
        let found = fs_search(&dir, "RUST", Some("*.txt"), false, false, 50).unwrap();
        assert_eq!(found.matches.len(), 1);
        assert_eq!(found.matches[0].line_number, 2);

        let _ = fs::remove_dir_all(&dir);
    }

    /// A file the caller excludes is invisible to the search: whatever it contains, every
    /// field of the result is the same as if the file did not exist.
    #[test]
    fn a_skipped_file_changes_nothing_in_the_search_result() {
        let dir = std::env::temp_dir().join(format!("winuse_fs_skip_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("visible.txt"), "needle one\nplain\n").unwrap();
        fs::write(
            dir.join("sub").join("hidden.txt"),
            "needle two\nneedle three\n",
        )
        .unwrap();

        let search = |max_results: usize, skip_hidden: bool| {
            let mut opened = Vec::new();
            let res = fs_search_filtered(
                &dir,
                "needle",
                None,
                false,
                false,
                max_results,
                &mut |p: &Path| {
                    opened.push(p.to_path_buf());
                    skip_hidden && p.file_name().is_some_and(|n| n == "hidden.txt")
                },
            )
            .unwrap();
            (res, opened)
        };

        // Without the exclusion all three lines are found and the cap is reported.
        let (all, _) = search(50, false);
        assert_eq!(all.matches.len(), 3);
        assert_eq!(all.files_scanned, 2);
        let (capped, _) = search(2, false);
        assert!(capped.truncated);

        // With it: one match, one file scanned, and a cap of 1 is reached by the visible
        // file alone. The predicate saw the hidden file (it was asked before the open).
        let (res, asked) = search(50, true);
        assert_eq!(res.matches.len(), 1);
        assert_eq!(res.matches[0].path, "visible.txt");
        assert_eq!(res.files_scanned, 1);
        assert!(!res.truncated);
        assert!(asked.iter().any(|p| p.ends_with("hidden.txt")));

        // The result does not depend on what the hidden file contains.
        let describe = |res: &FsSearchResult| {
            (
                res.matches
                    .iter()
                    .map(|m| (m.path.clone(), m.line_number, m.line_text.clone()))
                    .collect::<Vec<_>>(),
                res.files_scanned,
                res.truncated,
            )
        };
        let (with_hits, _) = search(1, true);
        fs::write(dir.join("sub").join("hidden.txt"), "nothing to find\n").unwrap();
        let (without_hits, _) = search(1, true);
        assert_eq!(describe(&with_hits), describe(&without_hits));
        fs::remove_file(dir.join("visible.txt")).unwrap();
        fs::write(dir.join("sub").join("hidden.txt"), "needle\n".repeat(10)).unwrap();
        let (only_hidden, _) = search(1, true);
        assert_eq!(describe(&only_hidden), (Vec::new(), 0, false));

        let _ = fs::remove_dir_all(&dir);
    }
}
