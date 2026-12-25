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
        todo!()
    }
}

impl Print for Whole {
    fn print(&self, out: &mut Printer<'_>) -> std::io::Result<()> {
        todo!()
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
    todo!()
}

fn is_deferred_toml_key(section: &str, key: &str) -> bool {
    todo!()
}

/// Advances past a line comment, nested block comment, or Rust string/raw-string/char literal
/// starting at `i`, returning `true` when `i` moved.
fn skip_non_code(src: &str, i: &mut usize) -> bool {
    todo!()
}

/// Splits top-level comma-separated entries inside a lint attribute argument list.
fn split_lint_entries(inner: &str) -> Vec<&str> {
    todo!()
}

/// Rewrites crate-level `#![warn(...)]`, `#![deny(...)]`, and `#![forbid(...)]` attributes so
/// lints in [`DEFERRED_DOC_LINTS`] are not enforced during pre-comment stages while every non-doc
/// lint keeps its original level. Intended only for ephemeral scratch or pooled check copies.
#[must_use]
pub fn relax_crate_doc_lints(src: &str) -> String {
    todo!()
}

/// Downgrades `forbid` entries for [`DEFERRED_DOC_LINTS`] in `[lints.*]` / `[workspace.lints.*]`
/// tables of a `Cargo.toml` copy to `warn` so CLI or `RUSTFLAGS` `-A <lint>` flags can defer them.
#[must_use]
pub fn relax_toml_doc_forbids(toml_text: &str) -> String {
    todo!()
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
        todo!()
    }
}

impl Drop for RelaxedDocLints {
    fn drop(&mut self) {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use fair_os::{Disk, Scratch, WholeFile as _};

    use super::{RelaxedDocLints, Whole, relax_crate_doc_lints, relax_toml_doc_forbids};

    #[test]
    fn a_crate_root_is_relaxed_whatever_characters_it_holds() {
        todo!()
    }

    #[test]
    fn a_relaxed_folder_is_put_back_whatever_its_files_hold() {
        todo!()
    }

    #[test]
    fn relax_crate_doc_lints_handles_sole_mixed_and_non_doc_attributes() {
        todo!()
    }

    #[test]
    fn relax_toml_doc_forbids_downgrades_only_deferred_doc_lints() {
        todo!()
    }
}
