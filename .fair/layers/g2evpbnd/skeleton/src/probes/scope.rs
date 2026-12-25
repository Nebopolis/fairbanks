//! Each verification folder owes its own observations, including when it ships no files.

use std::collections::BTreeSet;
use std::io::{self, Write};
use std::path::Path;

use fair_base::{NodeKey, PartKey, RepoDir, RepoPath, Word as _};
use fair_lang::{Covering, Deliverable, DeliverableOf, Design, LayerName, PlainFolder};
use fair_layer::{
    BriefText, Direction, Findings, Layer, LayerError, LayerFacts, Over, RunsPrograms,
    StageProgram, Steps, TaskOver, Units,
};

use super::{
    ProbeCoverage, ProbeObservation, ProbeStatus, load_probes_dir, probe_coverage, run_probe,
};
use crate::adapters::parse_host_output_meta;
use crate::oracle::emit_verdict;
use crate::target::{Verify, VerifyFinding, is_ephemeral, verification_scopes};
use crate::verdict::VerifyVerdict;

/// Probes run independently of adapter changes and never ask a worker to make a file.
pub(crate) struct ProbeLayer(LayerFacts);

impl ProbeLayer {
    pub(crate) fn new() -> Self {
        todo!()
    }
}

impl Layer for ProbeLayer {
    type Shape = Option<ProbeScope>;
    type Form = PlainFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        todo!()
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, PlainFolder, Covering>,
    ) -> Result<Self::Shape, LayerError> {
        todo!()
    }

    fn units(&self, _: &Over<'_>, _: &Self::Shape, _: &mut Units) {
        todo!()
    }

    fn steps(&self, _: Direction) -> Steps<'_, Self::Shape> {
        todo!()
    }

    fn brief(&self, task: &TaskOver<'_, Self::Shape>) -> Result<BriefText, LayerError> {
        todo!()
    }

    fn runs(&self) -> Option<&dyn RunsPrograms<Self::Shape>> {
        todo!()
    }
}

impl RunsPrograms<Option<ProbeScope>> for ProbeLayer {
    fn programs(&self, shape: &Option<ProbeScope>) -> Vec<StageProgram> {
        todo!()
    }

    fn reached(&self, shape: &Option<ProbeScope>, nodes: &BTreeSet<NodeKey>) -> bool {
        todo!()
    }

    fn judge(
        &self,
        _: &Over<'_>,
        shape: &Option<ProbeScope>,
        outputs: &[(RepoPath, &Path)],
        _: &fair_os::Stop,
        found: &mut Findings,
    ) -> Result<(), LayerError> {
        todo!()
    }
}

pub(crate) struct ProbeScope {
    directory: RepoDir,
    required: Vec<(NodeKey, String)>,
}

impl ProbeScope {
    fn declared(design: &Design, scope: &Deliverable, folder: &RepoDir) -> Self {
        todo!()
    }

    fn run(&self, (top, project): (&Path, &Path)) -> Result<Observations, String> {
        todo!()
    }

    fn judge(&self, root: Option<&Path>, found: &mut Findings) {
        todo!()
    }
}

struct Observations {
    rows: Vec<ProbeObservation>,
    coverage: ProbeCoverage,
    directory: String,
}

/// The probes of `dir`, each run in the folder `project`, with `dir` named from `top`.
fn observe(
    (top, project): (&Path, &Path),
    dir: &Path,
    required: &[String],
) -> Result<Observations, String> {
    todo!()
}

const fn probe_status_finding(status: ProbeStatus) -> VerifyFinding {
    todo!()
}

impl Observations {
    fn verdicts(&self, strict: bool) -> impl Iterator<Item = VerifyVerdict> {
        todo!()
    }
}

impl Verify {
    /// Runs each declared scope or one explicitly chosen directory, reporting the observations
    /// and returning the verdict and all rows together for optional carry-back. A scope's
    /// directory lies under `top`, where the design's repository paths start, and each probe
    /// runs in the folder `project` that holds the design folder.
    ///
    /// # Errors
    /// The design, a probe directory or a specification cannot be read, no directory holds a probe, or reporting fails.
    pub fn run_probes(
        design: &Design,
        (top, project): (&Path, &Path),
        override_dir: Option<&Path>,
        require_coverage: bool,
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> io::Result<(bool, Vec<ProbeObservation>)> {
        todo!()
    }
}
