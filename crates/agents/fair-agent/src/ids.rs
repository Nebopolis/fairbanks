//! A session's id and name, each with one parse and its text form, which is also its saved form.

use std::borrow::Borrow;
use std::fmt;
use std::str::FromStr;

use fair_base::{BranchName, NameWord, Unparsed, is_plain_step};

/// A session's id, as its runtime gave it at launch: one plain path step with no blank, backslash, or control character. It is saved as its text.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, fair_base::Leaf, fair_base::SavedWord,
)]
pub struct SessionId(#[parts(text)] String);

impl SessionId {
    /// An id this crate makes, `prefix` then `n` in hex, which is one word.
    pub(crate) fn made(prefix: &'static str, n: u128) -> SessionId {
        SessionId(format!("{prefix}-{n:x}"))
    }

    /// Its text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The id `text` spells, refused when it is no plain path step or holds a blank, backslash, or control character.
impl FromStr for SessionId {
    type Err = Unparsed;

    fn from_str(text: &str) -> Result<SessionId, Unparsed> {
        let plain = is_plain_step(text)
            && !text.contains(|c: char| c.is_whitespace() || c == '\\' || c.is_control());
        plain
            .then(|| SessionId(text.to_owned()))
            .ok_or_else(|| Unparsed::new("session id", text))
    }
}

impl fair_base::Word for SessionId {
    fn word(&self) -> impl fmt::Display + '_ {
        &*self.0
    }
}

impl Borrow<str> for SessionId {
    fn borrow(&self) -> &str {
        &self.0
    }
}

/// The name a caller launches a session under, which its worktree and a runtime's branch of it go by: one plain path step with no blank or backslash, which git takes as a branch's name. It is saved as its text.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, fair_base::Leaf, fair_base::SavedWord,
)]
pub struct SessionName(BranchName);

impl SessionName {
    /// Its text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    /// It as a branch's name, which a runtime names a session's branch from.
    #[must_use]
    pub fn as_branch(&self) -> &BranchName {
        &self.0
    }
}

/// The name a caller builds of words, which is a plain path step and a branch name with no parse.
impl From<NameWord> for SessionName {
    fn from(word: NameWord) -> SessionName {
        SessionName(word.as_branch())
    }
}

/// The name `text` spells, refused when it is no plain path step, holds a blank or a backslash, or is no branch name.
impl FromStr for SessionName {
    type Err = Unparsed;

    fn from_str(text: &str) -> Result<SessionName, Unparsed> {
        let step = is_plain_step(text);
        let plain =
            step && !text.contains(|c: char| c.is_whitespace() || c.is_control() || c == '\\');
        (plain.then(|| text.parse::<BranchName>().ok()).flatten())
            .map(SessionName)
            .ok_or_else(|| Unparsed::new("session name", text))
    }
}

impl fair_base::Word for SessionName {
    fn word(&self) -> impl fmt::Display + '_ {
        self.as_str()
    }
}

/// A session's id and name are spelled by the runtime that runs it, in its environment or its hook's input.
impl fair_form::Spells for SessionId {}
impl fair_form::Spells for SessionName {}
