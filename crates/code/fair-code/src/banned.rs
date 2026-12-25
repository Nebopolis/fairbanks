//! The methods and types a repository's `clippy.toml` bans, read from its text.

use fair_form::{Fault, Format as _, Toml};
use serde::Deserialize;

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

/// The lists of `clippy.toml` that ban a method or a type.
#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct BanLists {
    #[serde(default)]
    disallowed_methods: Vec<BanEntry>,
    #[serde(default)]
    disallowed_types: Vec<BanEntry>,
}

/// An entry of a list: a bare path, or a table that may say why.
#[derive(Deserialize)]
#[serde(untagged)]
enum BanEntry {
    Path(String),
    Table {
        path: String,
        reason: Option<String>,
    },
}

impl BanEntry {
    fn banned(self, kind: BanKind) -> Banned {
        let (path, reason) = match self {
            BanEntry::Path(path) => (path, None),
            BanEntry::Table { path, reason } => (path, reason),
        };
        Banned { path, reason, kind }
    }
}

/// Each method the `clippy.toml` text `toml` bans, then each type, in the order its list has them: each bare
/// string of `disallowed-methods` and `disallowed-types`, and each table's `path` with its
/// `reason`.
///
/// # Errors
/// The text is no TOML, or one of the lists holds an entry clippy does not take.
pub fn banned(toml: &str) -> Result<Vec<Banned>, Fault> {
    let Toml(lists) = Toml::<BanLists>::read_bytes(toml.as_bytes())?;
    let methods = (lists.disallowed_methods.into_iter()).map(|ban| ban.banned(BanKind::Method));
    let types = (lists.disallowed_types.into_iter()).map(|ban| ban.banned(BanKind::Type));
    Ok(methods.chain(types).collect())
}

#[cfg(test)]
mod tests {
    use super::{BanKind, Banned, banned};

    #[test]
    fn bans_are_read_from_both_lists_with_their_reasons_and_nothing_else() {
        let toml = r#"
disallowed-methods = [
    # Comment mentioning "a::fake::Ignored::call"
    { path = "a::declared::Parts::new", reason = "owner [with ] bracket", replacement = "a::Other::call", allow-invalid = true },
    { path = 'a::table::Edit::nodes',
      reason = 'use "a::Quoted::call"' },
    "a::table::Edit::within",
]

disallowed-macros = [
    { path = "a::macro_ignored", reason = "macro" },
]

"disallowed-types" = [
    { "path" = "a::Secret", reason = "crate root" },
]
"#;
        let ban = |path: &str, reason: Option<&str>, kind| Banned {
            path: path.to_owned(),
            reason: reason.map(str::to_owned),
            kind,
        };
        assert_eq!(
            banned(toml).unwrap(),
            vec![
                ban(
                    "a::declared::Parts::new",
                    Some("owner [with ] bracket"),
                    BanKind::Method
                ),
                ban(
                    "a::table::Edit::nodes",
                    Some("use \"a::Quoted::call\""),
                    BanKind::Method
                ),
                ban("a::table::Edit::within", None, BanKind::Method),
                ban("a::Secret", Some("crate root"), BanKind::Type),
            ]
        );
        assert_eq!(banned("too-many-lines-threshold = 9\n").unwrap(), []);
        assert!(banned("disallowed-methods = [\"a::b\"\n").is_err());
    }
}
