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
    let toks = tokenize(toml);
    let mut out = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        let kind = match toks.get(i) {
            Some(TomlTok::Ident(key)) if key == "disallowed-methods" => Some(BanKind::Method),
            Some(TomlTok::Ident(key)) if key == "disallowed-types" => Some(BanKind::Type),
            _ => None,
        };
        let opens = matches!(toks.get(i + 1), Some(TomlTok::Eq))
            && matches!(toks.get(i + 2), Some(TomlTok::LBracket));
        let Some(kind) = kind.filter(|_| opens) else {
            i += 1;
            continue;
        };
        i += 3;
        let mut bracket_depth = 1usize;
        let mut table: Option<(Option<String>, Option<String>)> = None;
        while i < toks.len() && bracket_depth > 0 {
            match &toks[i] {
                TomlTok::LBracket => bracket_depth += 1,
                TomlTok::RBracket => bracket_depth -= 1,
                TomlTok::LBrace if bracket_depth == 1 => table = Some((None, None)),
                TomlTok::RBrace if bracket_depth == 1 => {
                    if let Some((Some(path), reason)) = table.take() {
                        out.push(Banned { path, reason, kind });
                    }
                }
                TomlTok::Str(path) if bracket_depth == 1 && table.is_none() => {
                    out.push(Banned {
                        path: path.clone(),
                        reason: None,
                        kind,
                    });
                }
                TomlTok::Ident(key)
                    if bracket_depth == 1 && matches!(toks.get(i + 1), Some(TomlTok::Eq)) =>
                {
                    if let (Some((path, reason)), Some(TomlTok::Str(value))) =
                        (table.as_mut(), toks.get(i + 2))
                    {
                        match key.as_str() {
                            "path" => *path = Some(value.clone()),
                            "reason" => *reason = Some(value.clone()),
                            _ => {}
                        }
                    }
                    i += 2;
                }
                _ => {}
            }
            i += 1;
        }
    }
    out
}

/// The tokens of a TOML text, as far as the lists of bans need them.
fn tokenize(src: &str) -> Vec<TomlTok> {
    let bytes = src.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < bytes.len() {
        match bytes[i] {
            b' ' | b'\t' | b'\r' | b'\n' => i += 1,
            b'#' => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'=' | b'[' | b']' | b'{' | b'}' | b',' => {
                out.push(match bytes[i] {
                    b'=' => TomlTok::Eq,
                    b'[' => TomlTok::LBracket,
                    b']' => TomlTok::RBracket,
                    b'{' => TomlTok::LBrace,
                    b'}' => TomlTok::RBrace,
                    _ => TomlTok::Comma,
                });
                i += 1;
            }
            b'"' => {
                i += 1;
                let mut val = String::new();
                while i < bytes.len() {
                    if bytes[i] == b'\\' && i + 1 < bytes.len() {
                        let next_ch = src[i + 1..].chars().next().unwrap_or('\0');
                        match next_ch {
                            '"' => val.push('"'),
                            '\\' => val.push('\\'),
                            'n' => val.push('\n'),
                            't' => val.push('\t'),
                            'r' => val.push('\r'),
                            other => val.push(other),
                        }
                        i += 1 + next_ch.len_utf8();
                    } else if bytes[i] == b'"' {
                        i += 1;
                        break;
                    } else {
                        let ch = src[i..].chars().next().unwrap_or('\0');
                        val.push(ch);
                        i += ch.len_utf8();
                    }
                }
                out.push(TomlTok::Str(val));
            }
            b'\'' => {
                i += 1;
                let start = i;
                while i < bytes.len() && bytes[i] != b'\'' {
                    i += 1;
                }
                out.push(TomlTok::Str(src[start..i].to_owned()));
                if i < bytes.len() {
                    i += 1;
                }
            }
            b if b.is_ascii_alphanumeric() || b == b'_' || b == b'-' => {
                let start = i;
                while i < bytes.len()
                    && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'-')
                {
                    i += 1;
                }
                out.push(TomlTok::Ident(src[start..i].to_owned()));
            }
            _ => {
                let ch = src[i..].chars().next().unwrap_or('\0');
                i += ch.len_utf8();
                out.push(TomlTok::Other);
            }
        }
    }
    out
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

disallowed-types = [
    { path = "a::Secret", reason = "crate root" },
]
"#;
        let ban = |path: &str, reason: Option<&str>, kind| Banned {
            path: path.to_owned(),
            reason: reason.map(str::to_owned),
            kind,
        };
        assert_eq!(
            banned(toml),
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
    }
}
