use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use fair_base::{
    BlobId, Digest, FilesAs as _, NodeKey, RepoPath, ShortHash, Unreadable, Word as _,
};
use fair_form::{Fault, Format, Print, Printer, Raw};
use fair_layer::UnitKey;
use fair_layer::engine::{Revision, Stage, StageKey};
use fair_project::{ProjectError, SharedDir, Snapshot};
use fair_ties::TiesAt;

use crate::{Layers, PropagateError, RecordFault, Works};

/// A unit of one layer over one deliverable, by its stage's key, which the engine keeps to itself and saves with its state.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct LayerUnit {
    /// The deliverable and the layer, by key.
    pub stage: StageKey,
    /// The unit.
    pub unit: UnitKey,
}

impl LayerUnit {
    /// The key of `unit` of `stage`.
    #[must_use]
    pub fn of(stage: &Stage, unit: UnitKey) -> LayerUnit {
        todo!()
    }
}

/// An output as last carried: the blob its file held, and the stage that wrote it, none for a file tiles share or the engine derives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarriedOutput {
    blob: BlobId,
    by: Option<Stage>,
}

impl CarriedOutput {
    /// The blob its file held when carried.
    #[must_use]
    pub fn blob(&self) -> &BlobId {
        todo!()
    }

    /// The stage that wrote it, none for a file tiles share or the engine derives.
    #[must_use]
    pub fn by(&self) -> Option<&Stage> {
        todo!()
    }
}

/// The carry record, `carry` in the shared folder: what each unit was carried from, and what each output held when carried and which stage wrote it. One sorted line per entry, so it merges cleanly:
///
/// ```text
/// part<TAB>KEY/layer<TAB>unit<TAB>digest
/// output<TAB>path<TAB>blob[<TAB>KEY/layer]
/// # agreed<TAB>node<TAB>input
/// ```
///
/// An agreement that could advance no stamp records only a code decision.
/// Older readers ignore these lines as comments and may ask again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CarryRecord {
    parts: BTreeMap<LayerUnit, (Stage, Digest)>,
    outputs: BTreeMap<RepoPath, CarriedOutput>,
    agreed: BTreeMap<NodeKey, ShortHash>,
}

/// The exact-match first-line version header of the carry record.
const HEADER: &str = "# fair-carry 2";
/// The header of the record before its digests left out a layer's own rows, which reads as no record.
const RETIRED: &str = "# fair-carry 1";
/// The record's file under the shared folder.
const FILE: &str = "carry";
/// The comment reserved for one node's agreement in the version 2 record.
const AGREED: &str = "# agreed";

/// The engine's files under the shared folder, the carry record and the open rows: the one list of them, which a tooled checkout counts among its local edits and no kind's kept folder may hold.
#[must_use]
pub fn engine_files() -> [RepoPath; 2] {
    todo!()
}

/// The record file read line by line, before its stages' layers are resolved against the layers in use: the parts and outputs up to its first line that does not read, that line with its fault, and each stage key it names with the first line that names it.
#[derive(Default)]
struct RecordRead {
    parts: BTreeMap<LayerUnit, Digest>,
    outputs: BTreeMap<RepoPath, (BlobId, Option<StageKey>)>,
    agreed: BTreeMap<NodeKey, ShortHash>,
    fault: Option<(usize, RecordFault)>,
    named: BTreeMap<StageKey, usize>,
}

impl Format for RecordRead {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<RecordRead, Fault> {
        todo!()
    }
}

impl RecordRead {
    /// The record `text` holds, read up to its first line that does not read.
    fn lines(text: &str) -> RecordRead {
        todo!()
    }

    /// Takes in `line`, the record's line number `at`.
    fn line(&mut self, at: usize, line: &str) -> Result<(), RecordFault> {
        todo!()
    }

    /// The record, each stage key resolved against `layers` once at the read boundary.
    fn checked(self, layers: &Layers) -> Result<CarryRecord, PropagateError> {
        todo!()
    }
}

/// The record is stored as its text.
impl Print for CarryRecord {
    fn print(&self, out: &mut Printer<'_>) -> std::io::Result<()> {
        todo!()
    }
}

impl CarryRecord {
    /// The record's file, `carry`, under the folder `fair-project` names for the shared files.
    #[must_use]
    pub fn path() -> RepoPath {
        todo!()
    }

    /// The record a snapshot holds, empty when it holds none, each stage resolved against `layers`.
    ///
    /// # Errors
    /// The file does not read as text, or a line does not read.
    pub fn at(snapshot: &Snapshot<'_>, layers: &Layers) -> Result<CarryRecord, PropagateError> {
        todo!()
    }

    /// The file's text.
    fn render(&self) -> String {
        todo!()
    }

    /// Keeps a person's agreement when no stamp could advance at the reported
    /// fold. Returns whether the shared record needs to be written.
    pub fn agree(&mut self, ties: &TiesAt, folds: &BTreeMap<NodeKey, ShortHash>) -> bool {
        todo!()
    }

    /// The nodes waiting on a person or already agreed at these exact inputs.
    ///
    /// # Errors
    /// A file a row names does not read.
    pub fn unchanged(
        &self,
        open: &crate::Rows,
        at: &Revision<'_>,
    ) -> Result<BTreeSet<NodeKey>, PropagateError> {
        todo!()
    }

    /// Drops agreements whose inputs this land changed.
    ///
    /// # Errors
    /// A file a row names does not read.
    pub fn prune_agreements(&mut self, at: &Revision<'_>) -> Result<(), PropagateError> {
        todo!()
    }

    /// The inputs `unit` was last carried from.
    #[must_use]
    pub fn part(&self, unit: &LayerUnit) -> Option<Digest> {
        todo!()
    }

    /// Each unit of `stage` with the inputs it was last carried from.
    #[must_use]
    pub fn parts_of(&self, stage: &Stage) -> BTreeMap<UnitKey, Digest> {
        todo!()
    }

    /// The stages the record holds a part or an output of.
    #[must_use]
    pub fn stages(&self) -> BTreeSet<&Stage> {
        todo!()
    }

    /// What each output held when carried, and which stage wrote it.
    #[must_use]
    pub fn outputs(&self) -> &BTreeMap<RepoPath, CarriedOutput> {
        todo!()
    }

    /// The record with `units` carried at their inputs, and each output of `written` as the land leaves it, at its blob, or gone; `by` names the stage that wrote each path it names.
    #[must_use]
    pub fn carried(
        &self,
        units: &[((Stage, UnitKey), Digest)],
        written: &BTreeMap<RepoPath, Option<BlobId>>,
        by: &BTreeMap<RepoPath, Stage>,
    ) -> CarryRecord {
        todo!()
    }

    /// The record without each part whose unit `works` proves gone.
    #[must_use]
    pub fn pruned(&self, works: &Works) -> CarryRecord {
        todo!()
    }

    /// The record without `stage`: its parts, and the outputs it wrote.
    #[must_use]
    pub fn without(&self, stage: &Stage) -> CarryRecord {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agreements_round_trip_once_per_node_or_fail_closed() {
        todo!()
    }

    #[test]
    fn carry_record_requires_exact_version_header() {
        todo!()
    }
}
