use std::collections::BTreeSet;

use fair_base::{NodeKey, NodePath, ObjectId, PartKey};
use fair_layer::Writes;
use fair_layer::engine::{Batch, Revision};
use fair_project::{NewMessage, ReadCommit, Repository, Snapshot, ViewCommit};
use fair_ties::MergeSide;

/// The subject of the commit of what a pass decided.
const DECIDED: &str = "fair: what the pass decided";
use serde::{Deserialize, Serialize};

use crate::error::Carried;
use crate::look::OwedCarry;
use crate::state::StateRead;
use crate::{CarryError, Carrying, Engine, IndexMade, Notice, trees};

/// The most pass batches one pass change runs at once, keeping worktrees bounded and landing incremental progress.
pub(crate) const PASS_CHANGE_BATCHES: usize = 4;

/// What a pass's reads leave for its changes, held inside [`crate::owed::Owed`]: the batches left, what it decided with no worker, which the next pass change holds as accepted, and the nodes the last round's batches asked about.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PassLeft {
    pub(crate) batches: Vec<Batch>,
    pub(crate) decided: Option<PassDecided>,
    pub(crate) asked: Vec<NodeKey>,
}

/// What a pass decided with no worker: the commit it wrote that over, and the commit it wrote, whose files and rows a pass change writes over its input.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PassDecided {
    pub(crate) over: ViewCommit,
    pub(crate) commit: ReadCommit,
}

/// What a pass read decided and left, read off the owner, which [`Carrying::pass_read`] takes; or the carry the tip owes first, which leaves the pass owed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PassRead {
    tip: ViewCommit,
    carry: Option<OwedCarry>,
    batches: Vec<Batch>,
    decided: Option<PassDecided>,
    asked: Vec<NodeKey>,
    said: Vec<crate::LayerWords>,
    notices: Vec<Notice>,
    open: usize,
}

impl PassRead {
    /// The read of `tip`, which owes `carry` before the pass's next batch: the pass takes nothing from it.
    fn yields(tip: &ViewCommit, carry: OwedCarry) -> PassRead {
        PassRead {
            tip: tip.clone(),
            carry: Some(carry),
            batches: Vec::new(),
            decided: None,
            asked: Vec::new(),
            said: Vec::new(),
            notices: Vec::new(),
            open: 0,
        }
    }

    /// The carry the tip owes before the pass's next batch, which the read found in place of the pass's work.
    pub(crate) fn carry(&self) -> Option<&OwedCarry> {
        self.carry.as_ref()
    }

    /// What the pass could not decide or write, worded for a finding.
    pub(crate) fn said(&self) -> &[crate::LayerWords] {
        &self.said
    }

    /// What to raise: changed nodes with no id, and once the pass ends, the nodes its batches asked about that no row places.
    pub(crate) fn notices(&self) -> &[Notice] {
        &self.notices
    }
}

/// The tip a pass read, and the commit of what it decided.
impl fair_base::Parts<ObjectId> for PassRead {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        each(self.tip.id().object());
        if let Some(decided) = &self.decided {
            each(decided.commit.id().object());
        }
    }
}

/// The pass and the tip's code index, read off the owner through [`StateRead`].
impl StateRead<'_> {
    /// Reads the pass over `head` off the owner, with the tip's index and the repository's history: an import the tip owes first; else what each pass layer decides with no worker, written as blobs, the batches it leaves, only those over the deliverables of outputs that owe a carry while the tip owes one, and what it says; the carry itself once nothing of those deliverables is left; and when the pass leaves nothing, the nodes the last round's batches asked about that no row places.
    pub(crate) fn read_pass(
        &self,
        engine: &Engine,
        repository: &Repository,
        head: &ViewCommit,
    ) -> Result<PassRead, CarryError> {
        let tree = repository.at(head)?;
        let carry = self.owed_before_pass(engine, &tree)?;
        // Imported outputs change the code the pass ties, and a compared node's stamps leave its code owing no carry, so either goes first and the pass reads again.
        if let Some(first @ (OwedCarry::Import | OwedCarry::Compared(_))) = carry {
            return Ok(PassRead::yields(head, first));
        }
        // A carry reads the rows the pass decides and its batches state for the same deliverable, so while the tip owes one, only the batches over its deliverables run before it: a pass holds no carry behind its batches over other deliverables.
        let stale: Option<BTreeSet<NodeKey>> = match &carry {
            Some(OwedCarry::Start { deliverables, .. }) => Some(deliverables.clone()),
            _ => None,
        };
        let at = engine.read(tree.at()?, self.found());
        let indexes = self.indexes(repository)?;
        let line = repository.laid(head)?.code;
        let (mut said, mut batches, mut asked, mut unnamed) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut decided: Option<Snapshot<'_>> = None;
        let mut open = 0;
        for layer in engine.passes() {
            let name = layer.name();
            let failed = |e| CarryError(Carried::Layer(name.clone(), e));
            let index = indexes.of(layer);
            let (found, rows) = trees::open(&tree, |rows| {
                let mut found = Vec::new();
                for stage_at in at.of_layer(layer) {
                    let wrote = stage_at.pass(index, (repository, &line), rows);
                    found.push(wrote.map_err(failed)?);
                }
                Ok(found)
            })?;
            let mut files = Writes::new();
            for one in &found {
                files.extend(one.files().clone());
                said.extend(one.refused().iter().cloned());
                unnamed.extend(one.unnamed().iter().cloned());
                let holds = stale.as_ref().is_none_or(|stale| {
                    (one.batches().iter()).all(|batch| stale.contains(&batch.stage().deliverable))
                });
                if holds {
                    batches.extend(one.batches().iter().cloned());
                    asked.extend(one.asked());
                }
            }
            if !files.is_empty() || !rows.is_empty() {
                let by = trees::WrittenBy::Taken;
                decided = Some(match decided.take() {
                    None => rows.written([(by, &files)])?,
                    Some(over) => {
                        let files = trees::files(&over, by, &files)?;
                        // An earlier pass's row of a link this one also wrote stands.
                        trees::tied(files, &rows.edit(repository)?)??.standing(MergeSide::Ours)?
                    }
                });
            }
            for stage_at in at.of_layer(layer) {
                open += stage_at.open_count().map_err(failed)?;
            }
        }
        let decided = match decided {
            Some(decided) if decided.tree() != tree.tree() => Some(PassDecided {
                over: head.clone(),
                commit: repository.commit_of(&decided, &[head], &NewMessage::new(DECIDED))?,
            }),
            Some(_) | None => None,
        };
        // With nothing of its own deliverables left to decide or ask, the pass yields to the carry and reads again once it lands.
        if stale.is_some()
            && batches.is_empty()
            && decided.is_none()
            && let Some(carry) = carry
        {
            return Ok(PassRead::yields(head, carry));
        }
        let mut notices = Vec::new();
        if !unnamed.is_empty() {
            notices.push(Notice(crate::task::NoticeKind::Unnamed(unnamed)));
        }
        let left_asked = &self.owed().pass_left().asked;
        // A pass goes on while a round ties a node it asked, so a round that tied none ends it.
        if decided.is_none()
            && !left_asked.is_empty()
            && left_asked.iter().all(|node| asked.contains(node))
        {
            batches.clear();
            asked.clear();
        }
        if batches.is_empty() && decided.is_none() && !left_asked.is_empty() {
            let paths = undecided_paths(engine, &at, left_asked)?;
            if !paths.is_empty() {
                notices.push(Notice(crate::task::NoticeKind::Undecided(paths)));
            }
        }
        Ok(PassRead {
            tip: head.clone(),
            carry: None,
            batches,
            decided,
            asked,
            said,
            notices,
            open,
        })
    }

    /// What the tip at `tree` owes before the pass's batches, as the look at a quiet tip finds it; none where a design file does not read, which says nothing of what the tip owes.
    fn owed_before_pass(
        &self,
        engine: &Engine,
        tree: &Snapshot<'_>,
    ) -> Result<Option<OwedCarry>, CarryError> {
        if !tree.at()?.design().unread().is_empty() {
            return Ok(None);
        }
        self.carry_owed(tree, &engine.look(tree, self.found())?)
    }

    /// The commit over `input` with what the pass decided with no worker written over it, its rows applied to the input's table by the one rule an older edit reaches a newer table by, so a row of a link someone changed since the pass read the tip keeps that later word; which a pass change holds as accepted.
    pub(crate) fn pass_decided(
        &self,
        repository: &Repository,
        input: &ReadCommit,
    ) -> Result<ReadCommit, CarryError> {
        let Some(decided) = self.owed().pass_decided() else {
            return Ok(input.clone());
        };
        let (onto, over, to) = (
            repository.at(input)?,
            repository.at(&decided.over)?,
            repository.at(&decided.commit)?,
        );
        let by = trees::WrittenBy::Taken;
        // A pass writes no design text, so the replay brings none for the language to take.
        let tied = trees::replayed(&onto, by, &over, &to)?
            .map_err(|why| CarryError(Carried::Kept(why.paths())))?;
        let tree = tied.standing(MergeSide::Ours)?;
        Ok(repository.commit_of(&tree, &[input], &NewMessage::new(DECIDED))?)
    }

    /// The code tree of `tip` when the state keeps no index of the same code; none when already indexed.
    pub(crate) fn index_due(
        &self,
        repository: &Repository,
        tip: &ViewCommit,
    ) -> Result<Option<fair_base::TreeId>, CarryError> {
        let code = repository.code_tree(tip)?;
        Ok((self.index())
            .is_none_or(|index| index.code != code)
            .then_some(code))
    }
}

/// The paths of the nodes among `asked`, which the pass's last round asked about, that no row places at `at`, raised once the pass ends.
fn undecided_paths(
    engine: &Engine,
    at: &Revision<'_>,
    asked: &[NodeKey],
) -> Result<Vec<NodePath>, CarryError> {
    let mut unplaced = Vec::new();
    for layer in engine.passes() {
        let failed = |e| CarryError(Carried::Layer(layer.name().clone(), e));
        for stage_at in at.of_layer(layer) {
            unplaced.extend(stage_at.unplaced(asked).map_err(failed)?);
        }
    }
    Ok((unplaced.into_iter())
        .filter_map(|key| {
            let part = at.at().design().part(&PartKey::Section(key))?;
            part.as_node()?.label.path().cloned()
        })
        .collect())
}

/// The pass and the tip's code index.
impl Carrying {
    /// Owes a pass read and gives its id.
    pub(crate) fn owe_pass(&mut self) -> crate::OwedId {
        self.state.edit_owed().owe_pass()
    }

    /// Takes a pass's read, read while a pass is owed over the pass as it stands: what it decided and its batches wait for `Ask::Pass`, or it ends when it leaves neither, with the decisions still open.
    pub(crate) fn pass_read(&mut self, read: PassRead) -> Option<usize> {
        let PassRead {
            batches,
            decided,
            asked,
            open,
            ..
        } = read;
        let ends = self.state.edit_owed().pass_read(batches, decided, asked);
        ends.then_some(open)
    }

    /// Keeps `made`, read while the state kept no index of its code, as the code index, which plans, wakes and passes read.
    pub(crate) fn index_made(&mut self, made: IndexMade) {
        let state = &mut self.state;
        *state.index.edit(&mut state.clock) = Some(made);
    }
}
