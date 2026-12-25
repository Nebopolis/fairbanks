//! A check by its name, and a check as a caller asks it, each read once where it arrives.

use std::fmt;

use fair_base::DESIGN_CHECK;
use fair_lang::CheckName;
use fair_layer::engine::StageKey;

/// The word a run's check name starts with, before its stage.
const RUN_WORD: &str = "run:";

/// The most bytes of target words a declared check call takes in all.
const TARGET_MAX: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, fair_base::Leaf, fair_base::Is)]
#[is(on = CheckId)]
pub(crate) enum Which {
    /// The whole design check, which the checks run in process.
    #[is(built = "pub(crate)")]
    Design,
    /// A declared check, which the checks run as a process.
    #[is(built = "pub(crate)")]
    Declared(CheckName),
    /// The run of a stage's programs, whose outputs the stage's layer judges.
    #[is(built = "pub(crate)")]
    Run(StageKey),
}

/// A check by its name: the design check, or one the project declares. It is saved as its name. A status, a run's key and a check's view name it.
#[derive(Clone, Debug, PartialOrd, Ord, Hash, fair_base::Leaf, fair_base::SavedWord)]
pub struct CheckId(pub(crate) Which);

impl CheckId {
    /// Whether this check id names the in-process design check.
    #[must_use]
    pub const fn is_design(&self) -> bool {
        todo!()
    }

    /// Its declared check name, none for the design check and a run.
    pub(crate) const fn declared_name(&self) -> Option<&CheckName> {
        todo!()
    }
}

/// The check a caller names: `design`, or else a declared check by its path, as `jobs.gate`, which [`CheckName`] reads and which never takes `design`; or a run as its saved word `run:KEY/layer`.
impl std::str::FromStr for CheckId {
    type Err = fair_base::Unparsed;

    fn from_str(name: &str) -> Result<CheckId, fair_base::Unparsed> {
        todo!()
    }
}

impl fair_base::Word for CheckId {
    fn word(&self) -> impl fmt::Display + '_ {
        todo!()
    }
}

/// A check as a caller asks it, with how far it runs: the whole design check narrowed to a folder or a node, or a declared check with words added to its command. Read once where a call arrives, by [`CheckCall::read`] or from its written form, and written in that form.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, fair_base::Leaf)]
pub struct CheckCall(pub(crate) CallKind);

/// Which check a call asks, internal to this crate.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, fair_base::Leaf)]
pub(crate) enum CallKind {
    /// The whole design check, its findings and verdict those on the folder or node `scope` names, which the checks resolve against the design they read; the whole design's when none.
    Design { scope: Option<fair_base::NodePath> },
    /// A check the project declares, with `target` added to its command.
    Declared {
        name: CheckName,
        target: CheckTarget,
    },
}

/// The call a result answers: a caller's check call, or the run of the programs of a stage, which the host asks and no caller writes. Only this crate makes one.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    fair_base::Leaf,
    serde::Serialize,
    serde::Deserialize,
)]
pub(crate) enum Called {
    /// A call a caller wrote.
    Check(CheckCall),
    /// The whole run of the programs of a stage.
    Run(StageKey),
    /// A narrowed advisory run of a stage's programs with target filter words.
    RunTargeted {
        stage: StageKey,
        target: CheckTarget,
    },
}

impl Called {
    /// The check it answers.
    pub(crate) fn check(&self) -> CheckId {
        todo!()
    }

    /// Whether it asks its whole check: a stage run is whole only when untargeted.
    pub(crate) fn whole(&self) -> bool {
        todo!()
    }
}

impl From<CheckCall> for Called {
    fn from(call: CheckCall) -> Called {
        todo!()
    }
}

/// The words a call adds to a declared check or stage run, within a kilobyte in all, the one home of that bound. Blank words and embedded line breaks are stripped so host metadata and check keys agree.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, fair_base::Leaf, serde::Serialize,
)]
pub(crate) struct CheckTarget(#[parts(text)] Vec<String>);

impl<'de> serde::Deserialize<'de> for CheckTarget {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        todo!()
    }
}

/// Why a person's or a worker's words do not read as a check's call: the name is no check's, the scope no path, the design check was given more than one word, a target was given it or a scope a declared check, or the target runs past a kilobyte. Every such refusal is only reported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallUnread(Unread);

/// What did not read, for its words.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Unread {
    Name(String),
    Scope(String),
    DesignWords,
    DesignTarget,
    DeclaredScope,
    TooManyWords,
    ForbiddenTargetFlag(String),
}

fair_base::error!(CallUnread(Unread): fair_base::Uncited {
    Unread::Name(name) => [
        "`",
        text(name),
        "` names no check; write `",
        text(DESIGN_CHECK),
        "` or a declared check's path",
    ],
    Unread::Scope(scope) => [
        "`",
        text(scope),
        "` is no design scope; write `.` or a folder or node path",
    ],
    Unread::DesignWords => ["the design check takes at most one scope word"],
    Unread::DesignTarget => ["the design check takes a scope, not target words"],
    Unread::DeclaredScope => ["a declared check takes target words, not a scope"],
    Unread::TooManyWords => ["the words that narrow a check run past a kilobyte"],
    Unread::ForbiddenTargetFlag(word) => [
        "`",
        text(word),
        "` is not allowed in check target words",
    ],
});

impl CheckCall {
    /// The call a person writes as `check NAME [WORDS]`: for the design check one optional scope, `.` for the whole design; for a declared check the words added to its command. The words become the written form, read by its one parse.
    ///
    /// # Errors
    /// The name is no check's, the scope no path, the design check is given more than one word, or the words run past a kilobyte.
    pub fn read(name: &str, words: Vec<String>) -> Result<CheckCall, CallUnread> {
        todo!()
    }

    /// The check it asks, without its scope or its target: the identity a status, a run's key and a check's view name.
    #[must_use]
    pub fn check(&self) -> CheckId {
        todo!()
    }

    /// The whole design check, optionally narrowed to `scope`.
    pub(crate) fn design(scope: Option<fair_base::NodePath>) -> CheckCall {
        todo!()
    }

    /// A declared check call.
    pub(crate) fn declared(name: CheckName, target: CheckTarget) -> CheckCall {
        todo!()
    }

    /// Whether it asks its whole check: the design check with no scope, or a declared check with no target.
    pub(crate) fn whole(&self) -> bool {
        todo!()
    }
}

/// Returns `true` when `word` is a Cargo flag that alters toolchain, config, working directory,
/// or command execution rather than selecting build/test targets.
fn is_forbidden_target_flag(word: &str) -> bool {
    todo!()
}

impl CheckTarget {
    /// Normalizes `words` (removing CR/LF, trimming edges, dropping blank entries), enforces
    /// [`TARGET_MAX`], and rejects Cargo flags that override config, toolchain, or runners.
    fn new(words: Vec<String>) -> Result<CheckTarget, CallUnread> {
        todo!()
    }

    /// Its words, in order, as a run adds them to the command.
    pub(crate) fn words(&self) -> &[String] {
        todo!()
    }

    /// Whether no target filter words were supplied.
    pub(crate) fn is_empty(&self) -> bool {
        todo!()
    }
}

/// A call is written as its written form, a check's name with its scope or its target.
impl serde::Serialize for CheckCall {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        todo!()
    }
}

/// A call reads through its written form's one parse.
impl<'de> serde::Deserialize<'de> for CheckCall {
    fn deserialize<R: serde::Deserializer<'de>>(from: R) -> Result<CheckCall, R::Error> {
        todo!()
    }
}

/// A call's schema is its written form's, the `check` tool's arguments.
impl schemars::JsonSchema for CheckCall {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        todo!()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        todo!()
    }
}

/// A check's call as it is written: its name, and its scope or its target.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, fair_base::FieldsSchema)]
struct CallWords {
    /// A declared check's name, or `design` for the design check, as `status` shows it.
    name: String,
    /// The design check only: the folder or node whose findings and verdict it gives, as `jobs` or `jobs.job`. Default: the whole design.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scope: Option<String>,
    /// A declared check only: words added to its command, before any --, to run less of it, each word apart, such as the words that pick one test. Default: none, the whole check.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    target: Vec<String>,
}

impl CallWords {
    /// The written form of a person's `check NAME [WORDS]`: the words as the design check's scope where the name is `design`, else a declared check's target.
    fn of_words(name: &str, words: Vec<String>) -> Result<CallWords, CallUnread> {
        todo!()
    }
}

/// The one parse of a check's call: the name by [`CheckId`]'s parse, the scope by [`fair_base::NodePath::scope`], the target within a kilobyte, and each refused where the other check takes it.
impl TryFrom<CallWords> for CheckCall {
    type Error = CallUnread;

    fn try_from(words: CallWords) -> Result<CheckCall, CallUnread> {
        todo!()
    }
}

impl From<CheckCall> for CallWords {
    fn from(call: CheckCall) -> CallWords {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use fair_form::{Format as _, Json};

    use super::*;

    #[test]
    fn design_check_with_no_scope_reads_the_whole_design() {
        todo!()
    }

    #[test]
    fn blank_target_words_collapse_to_empty_and_deserialize_enforces_cap() {
        todo!()
    }

    #[test]
    fn target_words_reject_cargo_config_and_execution_flags() {
        todo!()
    }
}
