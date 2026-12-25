//! Declarative real-world fact-finding probes and evidence tables under `deliver.verify`.

pub(crate) mod scope;

pub(crate) use fair_model::{
    ProbeCoverage, ProbeObservation, ProbeStatus, load_probes_dir, probe_coverage, run_probe,
};
