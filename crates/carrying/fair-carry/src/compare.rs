//! What a quiet tip compares: the nodes of the design nobody compared with
//! their code as both stand. A worker compares each batch of them, corrects the
//! design where it is wrong and reports where the code is. A corrected node
//! differs from what its worker read, so the next round asks another worker.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{NodeKey, ShortHash};
use fair_layer::engine::Batch;
use fair_project::{Due, Repository, Snapshot};

use crate::engine::Look;
use crate::error::Carried;
use crate::state::StateRead;
use crate::{CarryError, Engine, trees};

/// The rounds of comparisons that follow one edit, so two workers who disagree on a node end.
pub(crate) const ROUNDS: u32 = 3;

/// The batches one round asks at most.
const BATCHES: usize = 4;

/// The batches of nodes nobody ever compared that follow one edit.
const NEVER: usize = 1;

/// The nodes a batch compares, none for a task that compares nothing.
pub(crate) fn compared_by(batch: Option<&Batch>) -> Option<&BTreeMap<NodeKey, ShortHash>> {
    (batch.map(Batch::compares)).filter(|nodes| !nodes.is_empty())
}

impl StateRead<'_> {
    /// The batches the quiet tip at `tree` compares, `look` having read what it owes: nodes that changed before nodes nobody compared, one batch for a design file, and none of a deliverable that owes work, whose code does not follow its design yet. None once the rounds of the edit are used up.
    pub(crate) fn comparisons(
        &self,
        engine: &Engine,
        repository: &Repository,
        tree: &Snapshot<'_>,
        look: &Look,
    ) -> Result<Vec<Batch>, CarryError> {
        let round = self.owed().rounds();
        if round >= ROUNDS {
            return Ok(Vec::new());
        }
        let at = engine.read(tree.at()?, self.found());
        let compared = at.at().compared().map_err(trees::unreadable)?;
        let moved = match &self.work().since {
            Some(since) => (at.at().design()).changed_nodes(repository.at(since)?.design()?),
            None => BTreeSet::new(),
        };
        let owing = look.stale_deliverables();
        let mut due = Vec::new();
        for layer in engine.passes() {
            for stage_at in at.of_layer(layer) {
                if owing.contains(&stage_at.stage().deliverable) {
                    continue;
                }
                let asked = (stage_at.comparisons(&compared, &moved))
                    .map_err(|e| CarryError(Carried::Layer(layer.name().clone(), e)))?;
                due.extend(asked);
            }
        }
        due.sort_by_key(|(why, _)| *why);
        let mut never = if round == 0 { NEVER } else { 0 };
        let mut files = BTreeSet::new();
        due.retain(|(why, batch)| {
            let asks = match why {
                Due::Changed => true,
                Due::Never if never > 0 => {
                    never -= 1;
                    true
                }
                Due::Never => false,
            };
            asks && files.insert(batch.grant().to_vec())
        });
        due.truncate(BATCHES);
        Ok(due.into_iter().map(|(_, batch)| batch).collect())
    }
}
