//! Finding codes reported when checking a ties file.

use fair_base::Codes;

/// Finding codes for the ties table.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Codes)]
#[codes(word = "ties")]
pub enum TiesCode {
    /// A row's target is missing, or its code cannot be read.
    #[codes(code = "gone", severity = Error)]
    Gone,
    /// A line of the ties file failed to parse.
    #[codes(code = "unread", severity = Error)]
    Unread,
}
