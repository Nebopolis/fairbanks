//! Internal TSV cell escaping and splitting helpers for `placed.tsv` and `plan.tsv`, plus the
//! shared [`Unrecorded`] parse-error type for verification tables. A cell that holds a list
//! separates entries with `;` and fields with `,`, escaping `\`, tabs, line ends, `;`, `,`, `=`,
//! and `#` with a backslash so no row starts as a comment.

use std::fmt;

use fair_form::Fault;

/// Why a verification table (`placed.tsv`, `plan.tsv`, or `review.tsv`) did not parse: the file,
/// the line, and what is wrong with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unrecorded {
    /// The table file name (for example `placed.tsv`, `plan.tsv`, or `review.tsv`).
    pub file: &'static str,
    /// The line, counted from one; zero for the whole file.
    pub line: usize,
    /// What is wrong with it.
    pub why: String,
}

impl Unrecorded {
    /// Constructs a table read error tagged with its file name.
    pub(crate) fn for_file(file: &'static str, line: usize, why: String) -> Unrecorded {
        todo!()
    }
}

impl fmt::Display for Unrecorded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl std::error::Error for Unrecorded {}

impl From<Fault> for Unrecorded {
    fn from(fault: Fault) -> Unrecorded {
        todo!()
    }
}

/// `text` with each character a cell, list, or field separates by escaped.
pub(crate) fn escape(text: &str) -> String {
    todo!()
}

pub(crate) fn unescape(text: &str) -> Result<String, String> {
    todo!()
}

/// The entries of a list cell, none for an empty cell.
pub(crate) fn entries(cell: &str) -> Vec<&str> {
    todo!()
}

/// `text` split at each `sep` no backslash escapes.
pub(crate) fn fields(text: &str, sep: char) -> Vec<&str> {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::{entries, escape, fields, unescape};

    #[test]
    fn escape_and_unescape_round_trip_delimiters_and_reject_dangling_backslash() {
        todo!()
    }

    #[test]
    fn entries_and_fields_respect_escaped_separators() {
        todo!()
    }
}
