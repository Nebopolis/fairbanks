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
        LayerUnit {
            stage: stage.key(),
            unit,
        }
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
        &self.blob
    }

    /// The stage that wrote it, none for a file tiles share or the engine derives.
    #[must_use]
    pub fn by(&self) -> Option<&Stage> {
        self.by.as_ref()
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
    [CarryRecord::path(), crate::Rows::path()]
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
        Ok(RecordRead::lines(raw.text()?))
    }
}

impl RecordRead {
    /// The record `text` holds, read up to its first line that does not read.
    fn lines(text: &str) -> RecordRead {
        let mut read = RecordRead::default();
        let mut lines = text
            .lines()
            .enumerate()
            .filter(|(_, line)| !line.trim().is_empty());
        let Some((first_at, first)) = lines.next() else {
            return read;
        };
        if first == RETIRED {
            return read;
        }
        if first != HEADER {
            read.fault = Some((first_at + 1, RecordFault::Version));
            return read;
        }
        for (at, line) in lines {
            if let Err(fault) = read.line(at + 1, line) {
                read.fault = Some((at + 1, fault));
                break;
            }
        }
        read
    }

    /// Takes in `line`, the record's line number `at`.
    fn line(&mut self, at: usize, line: &str) -> Result<(), RecordFault> {
        let mut stage = |text: &str| {
            let stage: StageKey = text.parse().map_err(|_| RecordFault::Layer)?;
            self.named.entry(stage.clone()).or_insert(at);
            Ok::<StageKey, RecordFault>(stage)
        };
        match line.split('\t').collect::<Vec<_>>().as_slice() {
            [AGREED, node, input] => {
                let node = node.parse().map_err(|_| RecordFault::Agreement)?;
                let input = input.parse().map_err(|_| RecordFault::Agreement)?;
                if self.agreed.insert(node, input).is_some() {
                    return Err(RecordFault::Agreement);
                }
            }
            [AGREED, ..] => return Err(RecordFault::Agreement),
            _ if line.is_empty() || line.starts_with('#') => (),
            ["part", of, unit, digest] => {
                let unit = LayerUnit {
                    stage: stage(of)?,
                    unit: unit.parse::<UnitKey>().map_err(|_| RecordFault::Unit)?,
                };
                let digest: Digest = digest.parse().map_err(|_| RecordFault::Digest)?;
                self.parts.insert(unit, digest);
            }
            ["output", path, blob, by @ ..] if by.len() <= 1 => {
                let path: RepoPath = path.parse().map_err(|_| RecordFault::Output)?;
                let blob: BlobId = blob.parse().map_err(|_| RecordFault::Output)?;
                let by = by.first().map(|by| stage(by)).transpose()?;
                self.outputs.insert(path, (blob, by));
            }
            _ => return Err(RecordFault::Cells),
        }
        Ok(())
    }

    /// The record, each stage key resolved against `layers` once at the read boundary.
    fn checked(self, layers: &Layers) -> Result<CarryRecord, PropagateError> {
        let in_use = layers.in_use();
        let mut resolved = BTreeMap::new();
        let mut unknown: Option<usize> = None;
        for (key, line) in &self.named {
            match in_use.resolve(key) {
                Some(stage) => {
                    resolved.insert(key.clone(), stage);
                }
                None => {
                    unknown = Some(unknown.map_or(*line, |first| first.min(*line)));
                }
            }
        }
        if let Some((line, fault)) = unknown
            .map(|line| (line, RecordFault::Layer))
            .or(self.fault)
        {
            return Err(PropagateError(crate::PropagateFailed::Record {
                line,
                fault,
            }));
        }
        let parts = (self.parts.into_iter())
            .filter_map(|(unit, digest)| {
                let stage = resolved.get(&unit.stage)?.clone();
                Some((unit, (stage, digest)))
            })
            .collect();
        let outputs = (self.outputs.into_iter())
            .map(|(path, (blob, by))| {
                let by = by.and_then(|key| resolved.get(&key).cloned());
                (path, CarriedOutput { blob, by })
            })
            .collect();
        Ok(CarryRecord {
            parts,
            outputs,
            agreed: self.agreed,
        })
    }
}

/// The record is stored as its text.
impl Print for CarryRecord {
    fn print(&self, out: &mut Printer<'_>) -> std::io::Result<()> {
        out.text(&self.render());
        Ok(())
    }
}

impl CarryRecord {
    /// The record's file, `carry`, under the folder `fair-project` names for the shared files.
    #[must_use]
    pub fn path() -> RepoPath {
        SharedDir::at_top()
            .dir()
            .join(&fair_base::fixed!(RepoPath, FILE))
    }

    /// The record a snapshot holds, empty when it holds none, each stage resolved against `layers`.
    ///
    /// # Errors
    /// The file does not read as text, or a line does not read.
    pub fn at(snapshot: &Snapshot<'_>, layers: &Layers) -> Result<CarryRecord, PropagateError> {
        let read = (snapshot.read_as::<RecordRead>(&CarryRecord::path()))
            .map_err(ProjectError::from)?
            .present()
            .map_err(|fault| {
                let why = Unreadable::undecodable(&CarryRecord::path(), fair_base::said!(&fault));
                ProjectError::from(why)
            })?;
        read.unwrap_or_default().checked(layers)
    }

    /// The file's text.
    fn render(&self) -> String {
        if self.parts.is_empty() && self.outputs.is_empty() && self.agreed.is_empty() {
            return String::new();
        }
        let mut out = String::from(HEADER);
        out.push('\n');
        for (unit, (_, digest)) in &self.parts {
            let _ = writeln!(
                out,
                "part\t{}\t{}\t{digest}",
                unit.stage,
                fair_base::Word::word(&unit.unit)
            );
        }
        for (path, carried) in &self.outputs {
            let _ = write!(out, "output\t{path}\t{}", carried.blob);
            if let Some(by) = &carried.by {
                let _ = write!(out, "\t{by}");
            }
            out.push('\n');
        }
        for (node, input) in &self.agreed {
            let _ = writeln!(out, "{AGREED}\t{}\t{}", node.word(), input.word());
        }
        out
    }

    /// Keeps a person's agreement when no stamp could advance at the reported
    /// fold. Returns whether the shared record needs to be written.
    pub fn agree(&mut self, ties: &TiesAt, folds: &BTreeMap<NodeKey, ShortHash>) -> bool {
        let mut changed = false;
        for (&node, &fold) in folds {
            if ties.fold(node) == Some(fold)
                && let Some(input) = ties.agreement_input(node)
            {
                changed |= self.agreed.insert(node, input) != Some(input);
            }
        }
        changed
    }

    /// The nodes no code job answers: those waiting on a person, already agreed at these exact inputs, or that someone compared with their code as both are now.
    ///
    /// # Errors
    /// The confirmations or a file a row names does not read.
    pub fn unchanged(
        &self,
        open: &crate::Rows,
        at: &Revision<'_>,
    ) -> Result<BTreeSet<NodeKey>, PropagateError> {
        let mut nodes = open.unchanged();
        if !self.agreed.is_empty() {
            let ties = at.at().ties_at().map_err(ProjectError::from)?;
            nodes.extend(self.agreed.iter().filter_map(|(&node, &input)| {
                (ties.agreement_input(node) == Some(input)).then_some(node)
            }));
        }
        let compared = at.at().compared().map_err(ProjectError::from)?;
        nodes.extend(compared.unstamped().into_keys());
        Ok(nodes)
    }

    /// Drops agreements whose inputs this land changed.
    ///
    /// # Errors
    /// A file a row names does not read.
    pub fn prune_agreements(&mut self, at: &Revision<'_>) -> Result<(), PropagateError> {
        if !self.agreed.is_empty() {
            let ties = at.at().ties_at().map_err(ProjectError::from)?;
            self.agreed
                .retain(|&node, input| ties.agreement_input(node) == Some(*input));
        }
        Ok(())
    }

    /// The inputs `unit` was last carried from.
    #[must_use]
    pub fn part(&self, unit: &LayerUnit) -> Option<Digest> {
        self.parts.get(unit).map(|(_, digest)| *digest)
    }

    /// Each unit of `stage` with the inputs it was last carried from.
    #[must_use]
    pub fn parts_of(&self, stage: &Stage) -> BTreeMap<UnitKey, Digest> {
        (self.parts.iter())
            .filter(|(_, (of, _))| of == stage)
            .map(|(unit, (_, digest))| (unit.unit.clone(), *digest))
            .collect()
    }

    /// The stages the record holds a part or an output of.
    #[must_use]
    pub fn stages(&self) -> BTreeSet<&Stage> {
        let parts = self.parts.values().map(|(stage, _)| stage);
        parts
            .chain(self.outputs.values().filter_map(CarriedOutput::by))
            .collect()
    }

    /// What each output held when carried, and which stage wrote it.
    #[must_use]
    pub fn outputs(&self) -> &BTreeMap<RepoPath, CarriedOutput> {
        &self.outputs
    }

    /// The record with `units` carried at their inputs, and each output of `written` as the land leaves it, at its blob, or gone; `by` names the stage that wrote each path it names.
    #[must_use]
    pub fn carried(
        &self,
        units: &[((Stage, UnitKey), Digest)],
        written: &BTreeMap<RepoPath, Option<BlobId>>,
        by: &BTreeMap<RepoPath, Stage>,
    ) -> CarryRecord {
        let mut record = self.clone();
        for ((stage, unit), digest) in units {
            let key = LayerUnit::of(stage, unit.clone());
            record.parts.insert(key, (stage.clone(), *digest));
        }
        for (path, blob) in written {
            match blob {
                Some(blob) => {
                    let carried = CarriedOutput {
                        blob: blob.clone(),
                        by: by.get(path).cloned(),
                    };
                    record.outputs.insert(path.clone(), carried);
                }
                None => {
                    record.outputs.remove(path);
                }
            }
        }
        record
    }

    /// The record without each part whose unit `works` proves gone.
    #[must_use]
    pub fn pruned(&self, works: &Works) -> CarryRecord {
        let mut record = self.clone();
        record.parts.retain(|unit, (stage, _)| {
            let Some(work) = works.get(stage) else {
                return true;
            };
            !work.proves_gone(&unit.unit)
        });
        record
    }

    /// The record without `stage`: its parts, and the outputs it wrote.
    #[must_use]
    pub fn without(&self, stage: &Stage) -> CarryRecord {
        let mut record = self.clone();
        record.parts.retain(|_, (of, _)| of != stage);
        record
            .outputs
            .retain(|_, carried| carried.by.as_ref() != Some(stage));
        record
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agreements_round_trip_once_per_node_or_fail_closed() {
        let entry = "# agreed\t2t46d4sn\t01234567";
        let input = format!("{HEADER}\n{entry}\n");
        let read = RecordRead::lines(&input);
        assert_eq!(read.fault, None);
        let record = CarryRecord {
            agreed: read.agreed,
            ..CarryRecord::default()
        };
        assert_eq!(record.render(), input);
        for bad in [
            entry,
            "# agreed\tnone\t01234567",
            "# agreed\t2t46d4sn\tbad",
            "# agreed",
            "# agreed\t2t46d4sn\t01234567\t",
        ] {
            assert_eq!(
                RecordRead::lines(&format!("{input}{bad}\n")).fault,
                Some((3, RecordFault::Agreement))
            );
        }
        let previous = RecordRead::lines(&format!("{HEADER}\n# older comment\n"));
        assert_eq!(previous.fault, None);
        assert!(previous.agreed.is_empty());
    }

    #[test]
    fn carry_record_requires_exact_version_header() {
        let missing = RecordRead::lines("part\t2t46d4sn/bodies\tsrc/lib.rs\tcbf29ce484222325\n");
        assert_eq!(missing.fault, Some((1, RecordFault::Version)));

        let mismatched = RecordRead::lines(
            "# fair-carry 3\npart\t2t46d4sn/bodies\tsrc/lib.rs\tcbf29ce484222325\n",
        );
        assert_eq!(mismatched.fault, Some((1, RecordFault::Version)));

        // A record of the form before its digests left a layer's own rows out reads as no record.
        let retired = RecordRead::lines(
            "# fair-carry 1\npart\t2t46d4sn/bodies\tsrc/lib.rs\tcbf29ce484222325\n",
        );
        assert_eq!((retired.fault, retired.parts.len()), (None, 0));

        let empty = RecordRead::lines("");
        assert_eq!(empty.fault, None);
    }
}
