//! The cells of the verification tables `placed.tsv`, `plan.tsv` and `review.tsv`, and the
//! [`Unrecorded`] error of a table that does not parse. A cell that holds a list
//! separates entries with `;` and fields with `,`, escaping `\`, tabs, line ends, `;`, `,`, `=`,
//! and `#` with a backslash so no row starts as a comment.

use std::fmt;
use std::path::PathBuf;

use fair_form::Fault;

use crate::{TestId, TestTarget};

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
        Unrecorded { file, line, why }
    }
}

impl fmt::Display for Unrecorded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} line {}: {}", self.file, self.line, self.why)
    }
}

impl std::error::Error for Unrecorded {}

impl From<Fault> for Unrecorded {
    fn from(fault: Fault) -> Unrecorded {
        Unrecorded {
            file: "table.tsv",
            line: 0,
            why: fault.to_string(),
        }
    }
}

/// `text` with each character a cell, list, or field separates by escaped.
#[must_use]
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            ';' | ',' | '=' | '#' => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out
}

/// The text that [`escape`] wrote as `text`.
///
/// # Errors
/// `text` holds a backslash that escapes nothing.
pub fn unescape(text: &str) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        out.push(match chars.next() {
            Some('\\') => '\\',
            Some('t') => '\t',
            Some('n') => '\n',
            Some('r') => '\r',
            Some(c @ (';' | ',' | '=' | '#')) => c,
            _ => return Err(format!("`{text}` holds a backslash that escapes nothing")),
        });
    }
    Ok(out)
}

/// The entries of a list cell, none for an empty cell.
pub(crate) fn entries(cell: &str) -> Vec<&str> {
    if cell.is_empty() {
        Vec::new()
    } else {
        fields(cell, ';')
    }
}

/// `text` split at each `sep` no backslash escapes.
#[must_use]
pub fn fields(text: &str, sep: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut start, mut escaped) = (0, false);
    for (at, c) in text.char_indices() {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == sep {
            parts.push(&text[start..at]);
            start = at + c.len_utf8();
        }
    }
    parts.push(&text[start..]);
    parts
}

impl TestId {
    /// Its crate, target and name, each escaped.
    pub(crate) fn cells(&self) -> [String; 3] {
        [
            escape(&self.krate.display().to_string()),
            escape(&self.target.to_string()),
            escape(&self.name),
        ]
    }

    /// The test whose [`TestId::cells`] are `krate`, `target` and `name`.
    pub(crate) fn of_cells([krate, target, name]: [&str; 3]) -> Result<TestId, String> {
        Ok(TestId {
            krate: PathBuf::from(unescape(krate)?),
            target: unescape(target)?
                .parse::<TestTarget>()
                .map_err(|err| err.to_string())?,
            name: unescape(name)?,
        })
    }

    /// Its text in a cell: `crate,target,name`.
    #[must_use]
    pub fn cell(&self) -> String {
        self.cells().join(",")
    }

    /// The test whose [`TestId::cell`] is `cell`.
    ///
    /// # Errors
    /// `cell` is not `crate,target,name`, or a part of it does not read.
    pub fn of_cell(cell: &str) -> Result<TestId, String> {
        let [krate, target, name] = fields(cell, ',')[..] else {
            return Err(format!("test `{cell}` is not `crate,target,name`"));
        };
        TestId::of_cells([krate, target, name])
    }
}

/// The cell that lists `tests`.
#[must_use]
pub fn tests_cell<'t>(tests: impl IntoIterator<Item = &'t TestId>) -> String {
    let cells: Vec<String> = tests.into_iter().map(TestId::cell).collect();
    cells.join(";")
}

/// The tests that `cell` lists.
///
/// # Errors
/// One of them does not read.
pub fn tests_in<C: FromIterator<TestId>>(cell: &str) -> Result<C, String> {
    entries(cell).into_iter().map(TestId::of_cell).collect()
}

#[cfg(test)]
mod tests {
    use super::{entries, escape, fields, unescape};

    #[test]
    fn escape_and_unescape_round_trip_delimiters_and_reject_dangling_backslash() {
        let raw = "a\\b\tc\nd\re;f,g=h#i";
        let escaped = escape(raw);
        assert!(!escaped.contains('\t') && !escaped.contains('\n'));
        assert_eq!(unescape(&escaped).expect("unescapes"), raw);
        assert!(unescape("bad\\x").is_err());
        assert!(unescape("trailing\\").is_err());
    }

    #[test]
    fn entries_and_fields_respect_escaped_separators() {
        assert_eq!(entries(""), Vec::<&str>::new());
        let joined = format!("{};{}", escape("a;b"), escape("c,d"));
        let split = entries(&joined);
        assert_eq!(split.len(), 2);
        assert_eq!(unescape(split[0]).expect("first"), "a;b");
        assert_eq!(unescape(split[1]).expect("second"), "c,d");
        assert_eq!(fields("x\\,y,z", ','), vec!["x\\,y", "z"]);
    }
}
