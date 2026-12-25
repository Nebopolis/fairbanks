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
    /// A tied item changed since its tie was confirmed, so someone should look at the node again.
    #[codes(code = "stale", severity = Gap)]
    Stale,
    /// Ties to items that nobody has confirmed, counted over the whole design.
    #[codes(code = "unconfirmed", severity = Gap)]
    Unconfirmed,
    /// The reason of a `tests` row names a statement the design does not hold.
    #[codes(code = "misnamed", severity = Gap)]
    Misnamed,
}
