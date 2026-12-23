use std::collections::BTreeSet;

use fair_base::{RepoEntry, RepoPath};
use fair_project::{Diff, NewMessage, ReadCommit, Repository};

use crate::CarryError;
use crate::trees::{self, WrittenBy};

/// The opening of what a resumed worker reads of the edits its task kept.
pub(crate) const KEPT_BEFORE_WAITING: &str =
    "The edits this task's worker made before it waited are in your tree, over what landed since";

/// Kept edits brought over a landing: the commit the worker resumes from, and each file both
/// the edits and the landing changed, which holds the landing's version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KeptOver {
    commit: ReadCommit,
    met: Vec<RepoPath>,
}

impl KeptOver {
    /// The edits a worker kept, what `kept` holds over `from`, the commit its task's steps left,
    /// brought over `onto` by `by`, each file outside `grant` left out: the one way a worker's
    /// edits outlive its seat or a park. A file the landing changed too is left as landed and
    /// named; none where `kept` is none or holds no edit in `grant`.
    pub(crate) fn of(
        repository: &Repository,
        kept: Option<(&ReadCommit, &ReadCommit)>,
        onto: &ReadCommit,
        grant: &[RepoEntry],
        by: WrittenBy<'_>,
    ) -> Result<Option<KeptOver>, CarryError> {
        let Some((from, kept)) = kept else {
            return Ok(None);
        };
        let from = repository.at(from)?;
        let mut mine = trees::since(&repository.at(kept)?, &from)?;
        mine.retain(|path, _| grant.iter().any(|entry| entry.covers(path)));
        if mine.is_empty() {
            return Ok(None);
        }
        let landing = repository.at(onto)?;
        let landed = trees::since(&landing, &from)?;
        let met: BTreeSet<RepoPath> = (mine.iter())
            .filter(|(path, file)| landed.get(*path).is_some_and(|now| now != *file))
            .map(|(path, _)| path.clone())
            .collect();
        let brought: Diff = (mine.into_iter())
            .filter(|(path, _)| !met.contains(path) && !landed.contains_key(path))
            .collect();
        let (tree, met) = match trees::brought(&landing, by, &brought)? {
            Ok(tree) => (tree, met),
            Err(_) => (
                landing,
                met.into_iter().chain(brought.into_keys()).collect(),
            ),
        };
        let commit =
            repository.commit_of(&tree, &[onto], &NewMessage::new("Keep a worker's edits"))?;
        Ok(Some(KeptOver {
            commit,
            met: met.into_iter().collect(),
        }))
    }

    /// The commit the worker resumes from.
    pub(crate) fn commit(&self) -> &ReadCommit {
        &self.commit
    }

    /// Each file both the edits and the landing changed.
    pub(crate) fn met(&self) -> &[RepoPath] {
        &self.met
    }
}

/// What a worker resumed from kept edits reads, with `met`, each file both those edits and the
/// landing changed.
pub(crate) fn kept_words(met: &[RepoPath]) -> crate::LayerWords {
    let mut text = fair_base::CitedText::new().text(&format!(
        "\n{KEPT_BEFORE_WAITING}: a workaround of yours that this landing made needless is yours to remove."
    ));
    if !met.is_empty() {
        text = text.text(" Each of these files changed both in those edits and in what landed since, so your tree holds what landed and those edits of it are not in it; make them again over it: ");
        for (at, path) in met.iter().enumerate() {
            if at > 0 {
                text = text.text(", ");
            }
            text = text.cite(fair_base::Cited::from(path.clone()));
        }
        text = text.text(".");
    }
    fair_base::said!(text.text("\n"))
}
