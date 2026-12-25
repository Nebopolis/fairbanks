//! The methods and types a repository's `clippy.toml` bans, read from its text.

/// A method or type `clippy.toml` bans: its path, why, and which list bans it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Banned {
    /// The path the list names.
    pub path: String,
    /// The reason it gives, where it gives one.
    pub reason: Option<String>,
    /// Whether it is a method or a type.
    pub kind: BanKind,
}

/// The list of `clippy.toml` that bans an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BanKind {
    /// `disallowed-methods`.
    Method,
    /// `disallowed-types`.
    Type,
}

#[derive(Debug, PartialEq, Eq)]
enum TomlTok {
    Ident(String),
    Str(String),
    Eq,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Comma,
    Other,
}

/// Each method and type the `clippy.toml` text `toml` bans, in the order written: each bare
/// string of `disallowed-methods` and `disallowed-types`, and each inline table's `path` with its
/// `reason`.
#[must_use]
pub fn banned(toml: &str) -> Vec<Banned> {
    todo!()
}

/// The tokens of a TOML text, as far as the lists of bans need them.
fn tokenize(src: &str) -> Vec<TomlTok> {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::{BanKind, Banned, banned};

    #[test]
    fn bans_are_read_from_both_lists_with_their_reasons_and_nothing_else() {
        todo!()
    }
}
