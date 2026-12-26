//! Language-agnostic cross-deliverable surface projection: combines the design
//! surface with live upstream tied signatures (`ties.tsv` + `fair-code`) and
//! live downstream caller examples scanned from other deliverables' source
//! files, without reading the target deliverable's own code or skeleton.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use fair_base::{FilesAs as _, RepoPath};
use fair_code::CodeLanguage;
use fair_form::{Fault, Format, Raw};
use fair_lang::Deliverable;
use fair_ties::{CodeDeliverable, CodeRole, TieRole};

use crate::{ProjectAt, ProjectError, ProjectFailed, Wanted};

/// Maximum matching caller lines emitted per downstream source file.
const MAX_LINES_PER_FILE: usize = 8;
/// Maximum total downstream caller lines emitted per deliverable.
const MAX_LINES_PER_DELIVERABLE: usize = 60;

/// Plain UTF-8 source text format for scanning downstream caller files.
pub(crate) struct SourceText(pub(crate) String);

impl Format for SourceText {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<SourceText, Fault> {
        Ok(SourceText(raw.text()?.to_owned()))
    }
}

/// Returns the final path segment of `dir`, if any.
fn dir_basename(dir: &str) -> &str {
    dir.rsplit('/').next().unwrap_or(dir)
}

/// Normalizes a deliverable name for loose identifier matching (`-` -> `_`).
fn ident_form(name: &str) -> String {
    name.replace('-', "_")
}

/// Whether `filter` matches code deliverable `deliv` / `code` by label, directory path, or basename.
fn matches_deliverable(
    design: &fair_lang::Design,
    deliv: &Deliverable,
    code: &CodeDeliverable,
    filter: &str,
) -> bool {
    let dir = code.dir.path_text();
    let base = dir_basename(dir);
    let shown = design.shown(deliv.key).cited().to_string();
    let norm = ident_form(filter);
    filter == dir
        || filter == base
        || filter == shown
        || norm == ident_form(base)
        || norm == ident_form(&shown)
}

/// Candidate tokens that downstream source files in any language use to import or reference `deliv`.
fn caller_tokens(
    design: &fair_lang::Design,
    deliv: &Deliverable,
    code: &CodeDeliverable,
) -> Vec<String> {
    let mut set = BTreeSet::new();
    let dir = code.dir.path_text();
    let base = dir_basename(dir);
    if !base.is_empty() {
        set.insert(base.to_owned());
        set.insert(ident_form(base));
    }
    let shown = design.shown(deliv.key).cited().to_string();
    if let Some(last) = shown.rsplit('.').next()
        && !last.is_empty()
    {
        set.insert(last.to_owned());
        set.insert(ident_form(last));
    }
    set.into_iter().collect()
}

/// Whether `line` contains `token` bounded on both sides by non-identifier characters.
fn line_mentions_token(line: &str, token: &str) -> bool {
    if token.is_empty() {
        return false;
    }
    let bytes = line.as_bytes();
    let mut start = 0;
    while let Some(pos) = line[start..].find(token) {
        let abs = start + pos;
        let before_ok = abs == 0 || !is_ident_byte(bytes[abs - 1]);
        let after = abs + token.len();
        let after_ok = after == bytes.len() || !is_ident_byte(bytes[after]);
        if before_ok && after_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

/// ASCII identifier character predicate for token boundary checks.
fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

impl ProjectAt<'_> {
    /// Projects the design surface, optionally filtered to one named `deliver.code`
    /// deliverable and optionally augmented with live upstream tied signatures
    /// (from `ties.tsv` + `fair-code`) and live downstream caller examples from
    /// other deliverables.
    ///
    /// Never reads the target deliverable's own code or skeleton.
    ///
    /// # Errors
    /// When a named deliverable does not exist, or when ties or downstream source files fail to read.
    pub fn surface_of(
        &self,
        deliverable: Option<&str>,
        with_ties: bool,
    ) -> Result<String, ProjectError> {
        if deliverable.is_none() && !with_ties {
            return Ok(self.design.project_surface());
        }

        let code_by_key: BTreeMap<_, _> = self.code.iter().map(|c| (c.key, c)).collect();
        let mut matched: Vec<(&Deliverable, &CodeDeliverable)> = Vec::new();
        for deliv in self.design.deliverables().iter() {
            let Some(&code) = code_by_key.get(&deliv.key) else {
                continue;
            };
            if deliverable
                .is_none_or(|filter| matches_deliverable(self.design, deliv, code, filter))
            {
                matched.push((deliv, code));
            }
        }
        if let Some(name) = deliverable
            && matched.is_empty()
        {
            return Err(ProjectError(ProjectFailed::NoSuch {
                words: name.to_owned(),
                wanted: Wanted::Node,
            }));
        }

        let mut out = String::new();
        if deliverable.is_none() {
            out.push_str(&self.design.project_surface());
        }
        let ties_at = if with_ties {
            Some(self.ties_at()?)
        } else {
            None
        };

        for (deliv, code) in matched {
            let dir = code.dir.path_text();
            let shown = self.design.shown(deliv.key).cited();
            let _ = writeln!(out, "\n## Deliverable: {shown} ({dir})");
            if let Some(ties_at) = ties_at {
                self.push_upstream_tied_surface(deliv, ties_at, &mut out);
                self.push_downstream_caller_examples(deliv, code, &mut out)?;
            }
        }
        Ok(out)
    }

    /// Appends upstream tied signatures (`ties.tsv` `carries` + `fair-code` `ReadItem::facts`)
    /// for design nodes imported by `deliv` from other deliverables.
    fn push_upstream_tied_surface(
        &self,
        deliv: &Deliverable,
        ties_at: &fair_ties::TiesAt,
        out: &mut String,
    ) {
        let external = self.design.external_uses(deliv);
        let carries = TieRole::code(CodeRole::CARRIES);
        let mut lines: BTreeSet<String> = BTreeSet::new();
        for node in external {
            let cited = self.design.shown(node).cited();
            for row in ties_at.of_node(node) {
                if row.tie().role() != carries {
                    continue;
                }
                let Some(file_at) = row.tie().file() else {
                    continue;
                };
                if file_at.deliverable == deliv.key {
                    continue;
                }
                let Some(code_path) = row.code_path() else {
                    continue;
                };
                let mut entry = format!("- `{cited}` -> `{code_path}`");
                if let Some(item) = row.tie().item() {
                    let _ = write!(entry, " `{item}`");
                }
                if let Some(read_item) = row.item() {
                    let _ = write!(entry, " :: {}", read_item.facts());
                }
                lines.insert(entry);
            }
        }
        out.push_str("\n### Upstream tied surface\n");
        if lines.is_empty() {
            out.push_str("- (none)\n");
        } else {
            for line in lines {
                let _ = writeln!(out, "{line}");
            }
        }
    }

    /// Scans other code deliverables' live source files (never `deliv` itself) via
    /// `CodeLanguage::of_source` and prints bounded caller usage examples referencing `deliv`.
    fn push_downstream_caller_examples(
        &self,
        deliv: &Deliverable,
        code: &CodeDeliverable,
        out: &mut String,
    ) -> Result<(), ProjectError> {
        let tokens = caller_tokens(self.design, deliv, code);
        let mut other_dirs: Vec<_> = self
            .code
            .iter()
            .filter(|other| other.key != deliv.key)
            .map(|other| &other.dir)
            .collect();
        other_dirs.sort();
        other_dirs.dedup();

        let mut source_paths: BTreeSet<RepoPath> = BTreeSet::new();
        for dir in other_dirs {
            let paths = self.files().paths(dir)?;
            for path in paths {
                if CodeLanguage::of_source(&path).is_some() {
                    source_paths.insert(path);
                }
            }
        }

        let mut examples: Vec<String> = Vec::new();
        'files: for path in source_paths {
            let Ok(Ok(Some(text))) = self
                .files()
                .read_as::<SourceText>(&path)
                .map(fair_base::FileOf::present)
            else {
                continue;
            };
            let mut imported_syms: BTreeSet<String> = BTreeSet::new();
            let mut direct_hits: Vec<(usize, &str)> = Vec::new();
            for (idx, line) in text.0.lines().enumerate() {
                let trimmed = line.trim();
                if trimmed.is_empty()
                    || trimmed.starts_with("//")
                    || trimmed.starts_with('#')
                    || !tokens.iter().any(|tok| line_mentions_token(trimmed, tok))
                {
                    continue;
                }
                direct_hits.push((idx + 1, trimmed));
                collect_imported_symbols(trimmed, &tokens, &mut imported_syms);
            }
            if direct_hits.is_empty() {
                continue;
            }
            let file_tokens: Vec<String> = imported_syms.into_iter().collect();

            let mut emitted_lines: BTreeSet<usize> = BTreeSet::new();
            let mut file_hits = 0usize;
            for (line_no, trimmed) in direct_hits {
                emitted_lines.insert(line_no);
                examples.push(format!("- `{path}:{line_no}`: `{trimmed}`"));
                file_hits += 1;
                if examples.len() >= MAX_LINES_PER_DELIVERABLE {
                    break 'files;
                }
                if file_hits >= MAX_LINES_PER_FILE {
                    break;
                }
            }
            if file_hits < MAX_LINES_PER_FILE && !file_tokens.is_empty() {
                for (idx, line) in text.0.lines().enumerate() {
                    let line_no = idx + 1;
                    if emitted_lines.contains(&line_no) {
                        continue;
                    }
                    let trimmed = line.trim();
                    if trimmed.is_empty()
                        || trimmed.starts_with("//")
                        || trimmed.starts_with('#')
                        || !file_tokens
                            .iter()
                            .any(|sym| line_mentions_token(trimmed, sym))
                    {
                        continue;
                    }
                    examples.push(format!("- `{path}:{line_no}`: `{trimmed}`"));
                    file_hits += 1;
                    if examples.len() >= MAX_LINES_PER_DELIVERABLE {
                        break 'files;
                    }
                    if file_hits >= MAX_LINES_PER_FILE {
                        break;
                    }
                }
            }
        }

        out.push_str("\n### Downstream caller examples\n");
        if examples.is_empty() {
            out.push_str("- (none)\n");
        } else {
            for line in examples {
                let _ = writeln!(out, "{line}");
            }
        }
        Ok(())
    }
}

/// Extracts imported identifier names from an import line mentioning one of `pkg_tokens`
/// (supports Rust `use pkg::{A, B}`, JS/TS `import { A, B } from 'pkg'`, Python `from pkg import A, B`).
fn collect_imported_symbols(line: &str, pkg_tokens: &[String], out: &mut BTreeSet<String>) {
    let is_import = line.starts_with("use ")
        || line.starts_with("pub use ")
        || line.starts_with("import ")
        || line.starts_with("from ");
    if !is_import {
        return;
    }
    let slice = if let (Some(open), Some(close)) = (line.find('{'), line.rfind('}'))
        && open < close
    {
        &line[open + 1..close]
    } else if let Some((_, rest)) = line.rsplit_once("::") {
        rest.trim_end_matches(';')
    } else if let Some((_, rest)) = line.split_once("import ") {
        rest
    } else {
        return;
    };
    for part in slice.split(',') {
        let name = part
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_end_matches(';');
        if name.len() >= 3
            && name.bytes().all(is_ident_byte)
            && name.as_bytes()[0].is_ascii_alphabetic()
            && name != "self"
            && name != "super"
            && name != "crate"
            && !pkg_tokens.iter().any(|t| t == name)
        {
            out.insert(name.to_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{collect_imported_symbols, line_mentions_token};

    #[test]
    fn token_boundary_matches_whole_identifiers_only() {
        assert!(line_mentions_token(
            "use sample_pkg::Claimed;",
            "sample_pkg"
        ));
        assert!(line_mentions_token(
            "import { x } from 'sample-pkg';",
            "sample-pkg"
        ));
        assert!(!line_mentions_token(
            "use my_sample_pkg_extra::X;",
            "sample_pkg"
        ));
        assert!(!line_mentions_token("", "sample_pkg"));
    }

    #[test]
    fn collect_imported_symbols_extracts_multi_language_imports() {
        let pkg = vec!["sample_pkg".to_owned(), "sample-pkg".to_owned()];
        let mut syms = BTreeSet::new();
        collect_imported_symbols("use sample_pkg::{Claim, Claimed};", &pkg, &mut syms);
        collect_imported_symbols("import { Alpha, Beta } from 'sample-pkg';", &pkg, &mut syms);
        collect_imported_symbols("from sample_pkg import Gamma, Delta", &pkg, &mut syms);
        assert!(syms.contains("Claim"));
        assert!(syms.contains("Claimed"));
        assert!(syms.contains("Alpha"));
        assert!(syms.contains("Beta"));
        assert!(syms.contains("Gamma"));
        assert!(syms.contains("Delta"));
    }
}
