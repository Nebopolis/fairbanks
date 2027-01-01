//! What a worker or a person states that the protocol owns: a reviewer's
//! end, a run's ask, what a review reads and why a choice was made, each
//! read at the wire's edge into its own type, whose fields and docs are the
//! tool's schema, and whose ids are their owners', read through their
//! owners' parses. What a worker states of its work, its rows, its reading
//! and its findings, is `fair-project`'s, which the engine names too. The
//! host binds each to what only it knows and the engine checks it into its
//! own values.

use std::collections::BTreeMap;
use std::fmt;

use fair_base::{FieldsSchema, ModelName, NamedPath, SentWords};
use serde::{Deserialize, Serialize};

use crate::Error;

/// What a reviewer's last call says, which is the `reviewed` tool's arguments.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, FieldsSchema)]
pub struct ReviewEnd {
    /// The open rows your prompt says you close that you checked and that no longer hold: each row's key, its node and cause, with why. A row you do not name stays. A major row cannot close here.
    #[serde(default)]
    pub closes: BTreeMap<fair_carry::RowId, fair_project::NonBlankWords>,
    /// What is wrong at each mismatch your brief asks about, by the mismatch's id. Leave none out. A review whose brief names no mismatch sends none.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub mismatches: BTreeMap<fair_carry::MismatchId, fair_carry::WhatIsWrong>,
}

/// What a `run` asks for, as the `run` tool's arguments give it: [`ScopedRun`]'s own form, read with its rules. With paths, it plans only the tiles that write them and the stale tiles they wait on; `apply`, the key of a row whose suggested edit a layer applies, replaces the rest.
#[derive(Deserialize, FieldsSchema)]
pub(crate) struct RunRead {
    /// Layer names, as status lists them. Without paths, every unit of each runs again, with
    /// the stale tiles they wait on and the tiles that follow what they change. `rework`,
    /// `compare`, `critique` and `build_on` work on the design itself: name one alone, with
    /// design folders in paths.
    #[serde(default)]
    layers: Vec<fair_lang::LayerName>,
    /// Outputs to write again, as repository paths of files or directories, such as src/list.rs
    /// or docs/usage.md. The run plans only the tiles that write them, the stale tiles they wait
    /// on, and the tiles that follow what they change. With layers, those layers' units in that
    /// scope run again.
    #[serde(default)]
    paths: Vec<NamedPath>,
    /// A git revision. Default: the job branch tip.
    #[serde(default)]
    at: Option<fair_project::Rev>,
    /// A direction its briefs hold.
    #[serde(default)]
    note: Option<SentWords>,
    /// The key of a row whose suggested edit a layer applies, as the open rows and the brief
    /// name it. The layer writes its output with the suggested edit as its direction, as a change
    /// whose cause is the row.
    #[serde(default)]
    apply: Option<fair_carry::RowId>,
    /// A model every task of this run's change runs on, in place of the project's model
    /// settings, for this change alone. Give it when a change does not settle after a
    /// rerun on the usual models.
    #[serde(default)]
    model: Option<ModelName>,
}

/// A run that names what it runs: a row to apply, or layers and paths. It is written as the `run` tool's arguments, and read through them with their rules.
#[derive(Clone, Debug, Serialize, Deserialize, FieldsSchema)]
#[serde(try_from = "RunRead")]
pub struct ScopedRun {
    /// What it runs.
    #[serde(flatten)]
    pub scope: RunScope,
    /// The revision it runs at, none for the job branch tip.
    pub at: Option<fair_project::Rev>,
    /// A direction its briefs hold.
    pub note: Option<SentWords>,
    /// The model every task of its change runs on, in place of the project's.
    pub model: Option<ModelName>,
}

/// What a run runs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, FieldsSchema)]
#[serde(untagged)]
pub enum RunScope {
    /// The edit a row suggests, by the row's key.
    Apply {
        /// The row.
        #[serde(rename = "apply")]
        row: fair_carry::RowId,
    },
    /// The units of some layers, or that write some paths, or both.
    Units(Units),
}

/// The units a run runs: those of its layers, or that write its paths, or both. Only a run's read with a layer or a path makes one, so it is never empty.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, FieldsSchema)]
pub struct Units {
    layers: Vec<fair_lang::LayerName>,
    paths: Vec<NamedPath>,
}

impl Units {
    /// The layers.
    #[must_use]
    pub fn layers(&self) -> &[fair_lang::LayerName] {
        &self.layers
    }

    /// The paths.
    #[must_use]
    pub fn paths(&self) -> &[NamedPath] {
        &self.paths
    }
}

/// A row to apply alone, or at least one layer or path.
impl TryFrom<RunRead> for ScopedRun {
    type Error = Error;

    fn try_from(read: RunRead) -> Result<ScopedRun, Error> {
        let RunRead {
            layers,
            paths,
            at,
            note,
            apply,
            model,
        } = read;
        let named = !layers.is_empty() || !paths.is_empty();
        let scope = match apply {
            Some(row) if !named => RunScope::Apply { row },
            Some(_) => return Err(Error::from(crate::CallRefused::ApplyAlone)),
            None if named => RunScope::Units(Units { layers, paths }),
            None => return Err(Error::from(crate::CallRefused::RunUnscoped)),
        };
        Ok(ScopedRun {
            scope,
            at,
            note,
            model,
        })
    }
}

/// What `review` reads: a dry run of the commits up to a revision or of a diff on the job branch tip, or a fresh reviewer's range. It is written as one of its words, and read through them with their rules.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, FieldsSchema)]
#[serde(rename_all = "snake_case", try_from = "ReviewOfRead")]
pub enum ReviewOf {
    /// The commits up to this revision, which shares history with the tip.
    Rev(fair_project::Rev),
    /// A unified diff applied to the tip.
    Diff(fair_project::Patch),
    /// A fresh reviewer of this range.
    Reviewer(ReviewRange),
}

/// What `review` reads as a person gives it: [`ReviewOf`]'s own form, read with its rules. Give rev or diff, or reviewer in place of both.
#[derive(Deserialize, FieldsSchema)]
pub(crate) struct ReviewOfRead {
    /// A git revision, such as a branch, tag or commit, whose commits a dry run imports.
    #[serde(default)]
    rev: Option<fair_project::Rev>,
    /// A unified diff, as `git diff` prints it, which a dry run applies to the job branch tip.
    #[serde(default)]
    diff: Option<fair_project::Patch>,
    /// Launch a fresh reviewer in place of a dry run. Its findings arrive as finding events that block nothing. `next` covers the job's work since the last finished review; `between` covers from its `from`, default the job's fork, to its `to`, default the job's work now, and with neither the job's whole work. In a tooled job, from and to must be views, as settled events and status name them.
    #[serde(default)]
    reviewer: Option<ReviewRange>,
}

/// A reviewer when one is asked, as `reviewer` wins over a rev or a diff; else a rev or a diff, and not both.
impl TryFrom<ReviewOfRead> for ReviewOf {
    type Error = Error;

    fn try_from(read: ReviewOfRead) -> Result<ReviewOf, Error> {
        match (read.reviewer, read.rev, read.diff) {
            (Some(range), _, _) => Ok(ReviewOf::Reviewer(range)),
            (None, Some(rev), None) => Ok(ReviewOf::Rev(rev)),
            (None, None, Some(diff)) => Ok(ReviewOf::Diff(diff)),
            (None, _, _) => Err(Error::from(crate::CallRefused::ReviewOf)),
        }
    }
}

/// What a reviewer the supervisor launches covers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, FieldsSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReviewRange {
    /// From the last tip a review the host started read to the job's work now.
    Next,
    /// From `from`, or the job's fork, to `to`, or the job's work now.
    Between {
        /// The revision the range starts after.
        #[serde(default)]
        from: Option<fair_project::Rev>,
        /// The revision the range ends at.
        #[serde(default)]
        to: Option<fair_project::Rev>,
    },
}

/// Why a choice was made: a text that says something. It is written as that text, and read back through its rule.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, fair_base::TextSchema)]
#[serde(try_from = "String", into = "String")]
pub struct Why(String);

impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for Why {
    type Error = Error;

    fn try_from(text: String) -> Result<Why, Error> {
        if text.trim().is_empty() {
            return Err(Error::from(crate::CallRefused::NoWhy));
        }
        Ok(Why(text))
    }
}

impl From<Why> for String {
    fn from(why: Why) -> String {
        why.0
    }
}

#[cfg(test)]
mod tests {
    use fair_form::{Format as _, Json};

    use super::*;

    /// `text` read as a `T`.
    fn read<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, fair_form::Fault> {
        Json::<T>::read_bytes(text.as_bytes()).map(|Json(read)| read)
    }

    #[test]
    fn a_run_names_at_least_one_layer_or_path_and_crosses_as_its_ask() {
        assert!(read::<ScopedRun>("{}").is_err());
        assert!(read::<ScopedRun>(r#"{ "note": "again" }"#).is_err());
        let run = read::<ScopedRun>(r#"{ "paths": ["src/list.rs"], "note": "again" }"#).unwrap();
        let RunScope::Units(units) = &run.scope else {
            panic!("{run:?}");
        };
        assert_eq!(units.paths().len(), 1);
        let sent = fair_form::Whole::printed(&Json(&run)).0;
        assert!(sent.contains(r#""paths":["src/list.rs"]"#), "{sent}");
        assert_eq!(read::<ScopedRun>(&sent).unwrap().scope, run.scope);
    }

    #[test]
    fn why_refuses_blank_text() {
        assert!(read::<Why>(r#""   ""#).is_err());
        let why = read::<Why>(r#""the test passed""#).unwrap();
        assert_eq!(why.to_string(), "the test passed");
        assert_eq!(
            fair_form::Whole::printed(&Json(&why)).0,
            r#""the test passed""#
        );
    }
}
