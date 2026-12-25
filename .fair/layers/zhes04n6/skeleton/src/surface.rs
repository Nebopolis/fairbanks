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
struct SourceText(String);

impl Format for SourceText {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<SourceText, Fault> {
        todo!()
    }
}

/// Returns the final path segment of `dir`, if any.
fn dir_basename(dir: &str) -> &str {
    todo!()
}

/// Normalizes a deliverable name for loose identifier matching (`-` -> `_`).
fn ident_form(name: &str) -> String {
    todo!()
}

/// Whether `filter` matches code deliverable `deliv` / `code` by label, directory path, or basename.
fn matches_deliverable(
    design: &fair_lang::Design,
    deliv: &Deliverable,
    code: &CodeDeliverable,
    filter: &str,
) -> bool {
    todo!()
}

/// Candidate tokens that downstream source files in any language use to import or reference `deliv`.
fn caller_tokens(
    design: &fair_lang::Design,
    deliv: &Deliverable,
    code: &CodeDeliverable,
) -> Vec<String> {
    todo!()
}

/// Whether `line` contains `token` bounded on both sides by non-identifier characters.
fn line_mentions_token(line: &str, token: &str) -> bool {
    todo!()
}

/// ASCII identifier character predicate for token boundary checks.
fn is_ident_byte(b: u8) -> bool {
    todo!()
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
        todo!()
    }

    /// Appends upstream tied signatures (`ties.tsv` `carries` + `fair-code` `ReadItem::facts`)
    /// for design nodes imported by `deliv` from other deliverables.
    fn push_upstream_tied_surface(
        &self,
        deliv: &Deliverable,
        ties_at: &fair_ties::TiesAt,
        out: &mut String,
    ) {
        todo!()
    }

    /// Scans other code deliverables' live source files (never `deliv` itself) via
    /// `CodeLanguage::of_source` and prints bounded caller usage examples referencing `deliv`.
    fn push_downstream_caller_examples(
        &self,
        deliv: &Deliverable,
        code: &CodeDeliverable,
        out: &mut String,
    ) -> Result<(), ProjectError> {
        todo!()
    }
}

/// Extracts imported identifier names from an import line mentioning one of `pkg_tokens`
/// (supports Rust `use pkg::{A, B}`, JS/TS `import { A, B } from 'pkg'`, Python `from pkg import A, B`).
fn collect_imported_symbols(line: &str, pkg_tokens: &[String], out: &mut BTreeSet<String>) {
    todo!()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{collect_imported_symbols, line_mentions_token};

    #[test]
    fn token_boundary_matches_whole_identifiers_only() {
        todo!()
    }

    #[test]
    fn collect_imported_symbols_extracts_multi_language_imports() {
        todo!()
    }
}
