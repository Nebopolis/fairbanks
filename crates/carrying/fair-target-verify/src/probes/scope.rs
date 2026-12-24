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
        Self(LayerFacts::new(fair_base::fixed!(LayerName, "probes")))
    }
}

impl Layer for ProbeLayer {
    type Shape = Option<ProbeScope>;
    type Form = PlainFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        &self.0
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, PlainFolder, Covering>,
    ) -> Result<Self::Shape, LayerError> {
        let probes = ProbeScope::declared(over.design(), own.deliverable(), own.ships());
        // Ephemeral files first appear when the runner stages the checkout.
        let needed = !probes.required.is_empty()
            || is_ephemeral(over.design(), own.ships())
            || over.files().is_dir(&probes.directory)?;
        Ok(needed.then_some(probes))
    }

    fn units(&self, _: &Over<'_>, _: &Self::Shape, _: &mut Units) {}

    fn steps(&self, _: Direction) -> Steps<'_, Self::Shape> {
        Steps::none()
    }

    fn brief(&self, task: &TaskOver<'_, Self::Shape>) -> Result<BriefText, LayerError> {
        Ok(task.new_brief())
    }

    fn runs(&self) -> Option<&dyn RunsPrograms<Self::Shape>> {
        Some(self)
    }
}

impl RunsPrograms<Option<ProbeScope>> for ProbeLayer {
    fn programs(&self, shape: &Option<ProbeScope>) -> Vec<StageProgram> {
        shape
            .iter()
            .map(|scope| {
                StageProgram::host(
                    scope
                        .directory
                        .join(&fair_base::fixed!(RepoPath, ".observe")),
                )
            })
            .collect()
    }

    fn reached(&self, shape: &Option<ProbeScope>, nodes: &BTreeSet<NodeKey>) -> bool {
        shape
            .as_ref()
            .is_some_and(|scope| scope.required.iter().any(|(key, _)| nodes.contains(key)))
    }

    fn judge(
        &self,
        _: &Over<'_>,
        shape: &Option<ProbeScope>,
        outputs: &[(RepoPath, &Path)],
        _: &fair_os::Stop,
        found: &mut Findings,
    ) -> Result<(), LayerError> {
        if let Some(scope) = shape {
            let root = outputs
                .first()
                .and_then(|(_, file)| parse_host_output_meta(file).dir);
            scope.judge(root.as_deref(), found);
        }
        Ok(())
    }
}

pub(crate) struct ProbeScope {
    directory: RepoDir,
    required: Vec<(NodeKey, String)>,
}

impl ProbeScope {
    fn declared(design: &Design, scope: &Deliverable, folder: &RepoDir) -> Self {
        let required = design
            .observed_nodes()
            .into_iter()
            .filter_map(|path| {
                let (key, _) = design.selected(&path)?;
                let part = design.part(&PartKey::Section(key))?;
                design
                    .holds_part(scope, part)
                    .then(|| (key, path.word().to_string()))
            })
            .collect();
        Self {
            directory: folder.below(&fair_base::fixed!(RepoDir, "probes")),
            required,
        }
    }

    fn run(&self, (top, project): (&Path, &Path)) -> Result<Observations, String> {
        let required = self
            .required
            .iter()
            .map(|(_, name)| name.clone())
            .collect::<Vec<_>>();
        observe(
            (top, project),
            &top.join(self.directory.path_text()),
            &required,
        )
    }

    fn judge(&self, root: Option<&Path>, found: &mut Findings) {
        let run = root
            .ok_or_else(|| format!("{}: no staged checkout for probes", self.directory))
            .and_then(|root| self.run((root, root)));
        match run {
            Ok(run) => {
                for verdict in run.verdicts(true) {
                    emit_verdict(found, &verdict);
                }
            }
            Err(why) => emit_verdict(
                found,
                &VerifyVerdict::from_parts(VerifyFinding::ProbeFailed, why),
            ),
        }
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
    let mut rows = Vec::new();
    let mut successful = Vec::new();
    for spec in load_probes_dir(dir)? {
        let row = run_probe(&spec, project);
        if matches!(row.status, ProbeStatus::Verified | ProbeStatus::Measured) {
            successful.push(spec);
        }
        rows.push(row);
    }
    Ok(Observations {
        rows,
        coverage: probe_coverage(required, &successful),
        directory: dir.strip_prefix(top).unwrap_or(dir).display().to_string(),
    })
}

const fn probe_status_finding(status: ProbeStatus) -> VerifyFinding {
    match status {
        ProbeStatus::Measured | ProbeStatus::Verified | ProbeStatus::Unavailable => {
            VerifyFinding::ProbeObservation
        }
        ProbeStatus::Contradicted => VerifyFinding::ProbeContradiction,
        ProbeStatus::Failed => VerifyFinding::ProbeFailed,
    }
}

impl Observations {
    fn verdicts(&self, strict: bool) -> impl Iterator<Item = VerifyVerdict> {
        let dir = &self.directory;
        let results = self.rows.iter().map(move |row| {
            VerifyVerdict::from_parts(probe_status_finding(row.status), format!("{dir}: {row}"))
                .with_subject(format!("probe:{}", row.probe))
        });
        results.chain(self.coverage.uncovered.iter().map(move |name| {
            VerifyVerdict::from_parts(
                if strict {
                    VerifyFinding::ProbeFailed
                } else {
                    VerifyFinding::Unchecked
                },
                format!("{dir}: uncovered observed node: {name}"),
            )
            .with_subject(format!("missing:{name}"))
        }))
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
        let keyed = design
            .keyed_whole(None)
            .map_err(|why| io::Error::other(why.to_string()))?;
        let design = keyed.as_ref().unwrap_or(design);
        let scopes: Vec<_> = verification_scopes(design)
            .map(|(scope, folder, _)| ProbeScope::declared(design, scope, &folder))
            .collect();
        let declared = !scopes.is_empty();
        let mut runs = Vec::new();
        let mut ok = true;
        let mut total = 0;
        let mut covered = 0;
        let assigned: BTreeSet<_> = scopes
            .iter()
            .flat_map(|scope| scope.required.iter().map(|(_, name)| name.clone()))
            .collect();
        let all = || {
            design
                .observed_nodes()
                .iter()
                .map(|path| path.word().to_string())
                .collect::<Vec<_>>()
        };
        if override_dir.is_some() || !declared {
            let default = project.join("verify/probes");
            let required = if !declared || require_coverage {
                all()
            } else {
                assigned.into_iter().collect()
            };
            runs.push(
                observe((top, project), override_dir.unwrap_or(&default), &required)
                    .map_err(io::Error::other)?,
            );
        } else {
            if require_coverage {
                for name in all().into_iter().filter(|name| !assigned.contains(name)) {
                    ok = false;
                    total += 1;
                    writeln!(
                        err,
                        "uncovered observed node: {name} has no verification scope"
                    )?;
                }
            }
            for scope in scopes {
                runs.push(scope.run((top, project)).map_err(io::Error::other)?);
            }
        }
        if runs.iter().all(|run| run.rows.is_empty()) {
            let looked = override_dir.map_or_else(
                || {
                    let below = |run: &Observations| top.join(&run.directory).display().to_string();
                    runs.iter().map(below).collect::<Vec<_>>().join(", ")
                },
                |dir| dir.display().to_string(),
            );
            return Err(io::Error::other(format!(
                "no probe in {looked}: no .toml file is there"
            )));
        }
        let mut rows = Vec::new();
        for run in runs {
            for verdict in run.verdicts(declared || require_coverage) {
                if verdict.finding.declared().weigh(None).fails() {
                    ok = false;
                    writeln!(err, "{verdict}")?;
                } else {
                    writeln!(out, "{verdict}")?;
                }
            }
            total += run.coverage.total();
            covered += run.coverage.covered.len();
            rows.extend(run.rows);
        }
        writeln!(
            out,
            "probe coverage: {covered}/{total} observed nodes covered"
        )?;
        Ok((ok, rows))
    }
}
