//! Documentation lint deferral list and scratch-copy relaxation helpers for pre-comment stages.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use fair_form::{Format, Print, Printer, Raw};
use fair_os::{Disk, WholeFile as _};

/// The text of a manifest or crate root, read whole and written back as it is.
struct Whole(String);

impl Format for Whole {
    type Fault = fair_form::Fault;

    fn read(raw: Raw<'_>) -> Result<Whole, fair_form::Fault> {
        Ok(Whole(raw.text()?.to_owned()))
    }
}

impl Print for Whole {
    fn print(&self, out: &mut Printer<'_>) -> std::io::Result<()> {
        out.text(&self.0);
        Ok(())
    }
}

/// Documentation lints deferred during pre-comment stages (`bodies` and pre-comments verification) and enforced in `comments` and `settle`.
pub const DEFERRED_DOC_LINTS: &[&str] = &[
    "missing_docs",
    "clippy::missing_errors_doc",
    "clippy::missing_panics_doc",
    "clippy::missing_safety_doc",
    "clippy::doc_markdown",
    "clippy::doc_link_with_quotes",
    "clippy::doc_lazy_continuation",
    "clippy::doc_broken_link",
    "clippy::doc_comment_double_space_linebreaks",
    "clippy::doc_overindented_list_items",
    "clippy::doc_nested_refdefs",
    "clippy::doc_suspicious_footnotes",
    "clippy::empty_docs",
    "clippy::empty_line_after_doc_comments",
    "clippy::tabs_in_doc_comments",
];

fn is_deferred_doc_lint(entry: &str) -> bool {
    let compact: String = entry.chars().filter(|c| !c.is_whitespace()).collect();
    DEFERRED_DOC_LINTS.contains(&compact.as_str())
}

fn is_deferred_toml_key(section: &str, key: &str) -> bool {
    let is_rust = matches!(section, "lints.rust" | "workspace.lints.rust");
    let is_clippy = matches!(section, "lints.clippy" | "workspace.lints.clippy");
    DEFERRED_DOC_LINTS.iter().any(|lint| {
        if let Some(clippy_name) = lint.strip_prefix("clippy::") {
            is_clippy && key == clippy_name
        } else {
            is_rust && key == *lint
        }
    })
}

/// Advances past a line comment, nested block comment, or Rust string/raw-string/char literal
/// starting at `i`, returning `true` when `i` moved.
fn skip_non_code(src: &str, i: &mut usize) -> bool {
    let bytes = src.as_bytes();
    let Some(&b) = bytes.get(*i) else {
        return false;
    };
    if b == b'/' && bytes.get(*i + 1) == Some(&b'/') {
        *i += 2;
        while *i < bytes.len() && bytes[*i] != b'\n' {
            *i += 1;
        }
        return true;
    }
    if b == b'/' && bytes.get(*i + 1) == Some(&b'*') {
        *i += 2;
        let mut depth = 1usize;
        while *i < bytes.len() && depth > 0 {
            if bytes[*i] == b'/' && bytes.get(*i + 1) == Some(&b'*') {
                depth += 1;
                *i += 2;
            } else if bytes[*i] == b'*' && bytes.get(*i + 1) == Some(&b'/') {
                depth -= 1;
                *i += 2;
            } else {
                *i += 1;
            }
        }
        return true;
    }
    if b == b'\'' {
        let next = *i + 1;
        if bytes.get(next) == Some(&b'\\') {
            let mut j = next + 2;
            while j < bytes.len() && bytes[j] != b'\'' && bytes[j] != b'\n' {
                j += 1;
            }
            if bytes.get(j) == Some(&b'\'') {
                *i = j + 1;
                return true;
            }
        } else if let Some(ch) = src.get(next..).and_then(|s| s.chars().next()) {
            let after = next + ch.len_utf8();
            if bytes.get(after) == Some(&b'\'') {
                *i = after + 1;
                return true;
            }
        }
    }
    if b == b'"' {
        *i += 1;
        while *i < bytes.len() {
            if bytes[*i] == b'\\' {
                *i = (*i + 2).min(bytes.len());
            } else if bytes[*i] == b'"' {
                *i += 1;
                break;
            } else {
                *i += 1;
            }
        }
        return true;
    }
    let raw_r = if b == b'r' {
        Some(*i)
    } else if matches!(b, b'b' | b'c') && bytes.get(*i + 1) == Some(&b'r') {
        Some(*i + 1)
    } else {
        None
    };
    if let Some(r_pos) = raw_r {
        let mut j = r_pos + 1;
        while bytes.get(j) == Some(&b'#') {
            j += 1;
        }
        if bytes.get(j) == Some(&b'"') {
            let hashes = j - (r_pos + 1);
            j += 1;
            while j < bytes.len() {
                if bytes[j] == b'"'
                    && j + 1 + hashes <= bytes.len()
                    && bytes[j + 1..j + 1 + hashes].iter().all(|&c| c == b'#')
                {
                    j += 1 + hashes;
                    break;
                }
                j += 1;
            }
            *i = j;
            return true;
        }
    }
    false
}

/// Splits top-level comma-separated entries inside a lint attribute argument list.
fn split_lint_entries(inner: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, ch) in inner.char_indices() {
        match ch {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                let piece = inner[start..idx].trim();
                if !piece.is_empty() {
                    out.push(piece);
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    let tail = inner[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

/// Rewrites crate-level `#![warn(...)]`, `#![deny(...)]`, and `#![forbid(...)]` attributes so
/// lints in [`DEFERRED_DOC_LINTS`] are not enforced during pre-comment stages while every non-doc
/// lint keeps its original level. Intended only for ephemeral scratch or pooled check copies.
#[must_use]
pub fn relax_crate_doc_lints(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut i = 0usize;

    while i < bytes.len() {
        if skip_non_code(src, &mut i) {
            continue;
        }
        if bytes[i..].starts_with(b"#![") {
            let attr_start = i;
            let mut j = i + 3;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            let level_start = j;
            while j < bytes.len() && bytes[j].is_ascii_alphabetic() {
                j += 1;
            }
            let level = &src[level_start..j];
            if matches!(level, "warn" | "deny" | "forbid") {
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if bytes.get(j) == Some(&b'(') {
                    let args_start = j + 1;
                    j += 1;
                    let mut depth = 1usize;
                    while j < bytes.len() && depth > 0 {
                        if skip_non_code(src, &mut j) {
                            continue;
                        }
                        match bytes[j] {
                            b'(' => depth += 1,
                            b')' => depth -= 1,
                            _ => {}
                        }
                        j += 1;
                    }
                    let args_end = j.saturating_sub(1);
                    while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    if depth == 0 && bytes.get(j) == Some(&b']') {
                        let attr_end = j + 1;
                        let entries = split_lint_entries(&src[args_start..args_end]);
                        let kept: Vec<&str> = entries
                            .iter()
                            .copied()
                            .filter(|entry| !is_deferred_doc_lint(entry))
                            .collect();
                        if kept.len() < entries.len() {
                            if kept.is_empty() {
                                edits.push((
                                    level_start,
                                    level_start + level.len(),
                                    "allow".to_owned(),
                                ));
                            } else {
                                let single = format!("#![{level}({})]", kept.join(", "));
                                let replacement = if single.len() <= 100 {
                                    single
                                } else {
                                    format!("#![{level}(\n    {},\n)]", kept.join(",\n    "))
                                };
                                edits.push((attr_start, attr_end, replacement));
                            }
                        }
                        i = attr_end;
                        continue;
                    }
                }
            }
        }
        i += 1;
    }

    if edits.is_empty() {
        return src.to_owned();
    }
    let mut out = String::with_capacity(src.len());
    let mut last = 0usize;
    for (start, end, replacement) in edits {
        out.push_str(&src[last..start]);
        out.push_str(&replacement);
        last = end;
    }
    out.push_str(&src[last..]);
    out
}

/// Downgrades `forbid` entries for [`DEFERRED_DOC_LINTS`] in `[lints.*]` / `[workspace.lints.*]`
/// tables of a `Cargo.toml` copy to `warn` so CLI or `RUSTFLAGS` `-A <lint>` flags can defer them.
#[must_use]
pub fn relax_toml_doc_forbids(toml_text: &str) -> String {
    let mut current_section = String::new();
    let mut out = String::with_capacity(toml_text.len());
    let trailing_newline = toml_text.ends_with('\n');

    for (idx, line) in toml_text.lines().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let trimmed = line.trim();
        if let Some(header) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            let section = header.trim_matches(['[', ']', ' ']);
            if section.starts_with("lints.") || section.starts_with("workspace.lints.") {
                section.clone_into(&mut current_section);
            } else {
                current_section.clear();
            }
            out.push_str(line);
            continue;
        }
        if !current_section.is_empty()
            && let Some((raw_key, _)) = trimmed.split_once('=')
            && is_deferred_toml_key(&current_section, raw_key.trim())
            && line.contains("\"forbid\"")
        {
            out.push_str(&line.replacen("\"forbid\"", "\"warn\"", 1));
            continue;
        }
        out.push_str(line);
    }
    if trailing_newline {
        out.push('\n');
    }
    out
}

/// Guards ephemeral doc-lint relaxation edits made inside a staged directory for pre-comment
/// checks, restoring every modified `Cargo.toml` and `src/{lib,main}.rs` on drop.
pub struct RelaxedDocLints {
    saved: Vec<(PathBuf, String)>,
}

impl RelaxedDocLints {
    /// Relaxes crate-root doc-lint attributes and `Cargo.toml` doc-lint `forbid` entries under
    /// `dir`, returning an RAII guard that restores the exact original file contents on drop. The
    /// guard holds each file before it is written, so one whose write fails halfway is restored
    /// too.
    #[must_use]
    pub fn in_dir(dir: &Path) -> Self {
        let mut relaxed = Self { saved: Vec::new() };
        let Ok(entries) = Disk::files_under(dir, |path| {
            let name = path.file_name();
            name == Some(OsStr::new("target"))
                || name == Some(OsStr::new(".git"))
                || name == Some(OsStr::new(".fair"))
                || name == Some(OsStr::new("node_modules"))
        }) else {
            return relaxed;
        };
        for entry in entries {
            let path = entry.as_path();
            let name = path.file_name();
            let is_manifest = name == Some(OsStr::new("Cargo.toml"));
            let is_crate_root = (name == Some(OsStr::new("lib.rs"))
                || name == Some(OsStr::new("main.rs")))
                && path.parent().and_then(Path::file_name) == Some(OsStr::new("src"));
            if !is_manifest && !is_crate_root {
                continue;
            }
            let Ok(read) = Disk::read::<Whole>(path) else {
                continue;
            };
            let Ok(Some(Whole(orig))) = read.present() else {
                continue;
            };
            let updated = if is_manifest {
                relax_toml_doc_forbids(&orig)
            } else {
                relax_crate_doc_lints(&orig)
            };
            if updated != orig {
                relaxed.saved.push((path.to_path_buf(), orig));
                let _ = path.write_whole(&Whole(updated));
            }
        }
        relaxed
    }
}

impl Drop for RelaxedDocLints {
    fn drop(&mut self) {
        for (path, orig) in self.saved.drain(..) {
            let _ = path.write_whole(&Whole(orig));
        }
    }
}

#[cfg(test)]
mod tests {
    use fair_os::{Disk, Scratch, WholeFile as _};

    use super::{RelaxedDocLints, Whole, relax_crate_doc_lints, relax_toml_doc_forbids};

    #[test]
    fn a_crate_root_is_relaxed_whatever_characters_it_holds() {
        for before in ["\u{feff}", "", "// é\n"] {
            let source = |level: &str| {
                format!("{before}#![{level}(missing_docs)]\npub fn naïve() {{}} // …\n")
            };
            assert_eq!(relax_crate_doc_lints(&source("deny")), source("allow"));
        }
    }

    #[test]
    fn a_relaxed_folder_is_put_back_whatever_its_files_hold() {
        let scratch = Scratch::new().unwrap();
        let sources = [
            ("a/src/lib.rs", "#![deny(missing_docs)]\npub fn a() {}\n"),
            (
                "b/src/lib.rs",
                "#![deny(missing_docs)]\npub fn naïve() {}\n",
            ),
        ];
        let holds = |path: &str| {
            let read = Disk::read::<Whole>(&scratch.path().join(path)).unwrap();
            read.present().unwrap().unwrap().0
        };
        for (path, text) in sources {
            let at = scratch.path().join(path);
            Disk::make_dir(at.parent().unwrap()).unwrap();
            at.write_whole(&Whole(text.to_owned())).unwrap();
        }
        let relaxed = RelaxedDocLints::in_dir(scratch.path());
        for (path, _) in sources {
            assert!(holds(path).starts_with("#![allow(missing_docs)]"), "{path}");
        }
        drop(relaxed);
        for (path, text) in sources {
            assert_eq!(holds(path), text);
        }
    }

    #[test]
    fn relax_crate_doc_lints_handles_sole_mixed_and_non_doc_attributes() {
        let src = "\
#![deny(missing_docs)]
#![forbid(clippy::unwrap_used, missing_docs, clippy::doc_markdown)]
#![warn(unused_variables)]
// #![deny(missing_docs)]
pub const S: &str = \"#![deny(missing_docs)]\";
";
        let relaxed = relax_crate_doc_lints(src);
        assert_eq!(
            relaxed,
            "\
#![allow(missing_docs)]
#![forbid(clippy::unwrap_used)]
#![warn(unused_variables)]
// #![deny(missing_docs)]
pub const S: &str = \"#![deny(missing_docs)]\";
"
        );
    }

    #[test]
    fn relax_toml_doc_forbids_downgrades_only_deferred_doc_lints() {
        let toml = "\
[workspace.lints.rust]
missing_docs = \"forbid\"
unsafe_code = \"forbid\"

[workspace.lints.clippy]
doc_markdown = \"forbid\"
unwrap_used = \"forbid\"
";
        let relaxed = relax_toml_doc_forbids(toml);
        assert_eq!(
            relaxed,
            "\
[workspace.lints.rust]
missing_docs = \"warn\"
unsafe_code = \"forbid\"

[workspace.lints.clippy]
doc_markdown = \"warn\"
unwrap_used = \"forbid\"
"
        );
    }
}
