//! Incremental program selection for observed nodes.

use std::collections::BTreeSet;
use std::time::Duration;

use fair_form::Whole;
use fair_layer::Target as _;
use fair_layer::engine::InUse;
use fair_os::{Disk, Scratch, WholeFile as _};
use fair_project::{EnvMark, Folder, GitCaller, Identity, Opening};
use fair_target_verify::Verify;

fn setup() -> Result<(InUse, Opening), Box<dyn std::error::Error>> {
    todo!()
}

fn normalized(
    dir: &std::path::Path,
    opening: &Opening,
) -> Result<Folder, fair_project::ProjectError> {
    todo!()
}

#[test]
fn changing_a_fact_reaches_only_its_own_probe_scope_even_before_a_probe_exists() {
    todo!()
}

#[test]
fn probes_run_apart_from_an_adapter_and_see_ephemeral_specs_only_present_at_staging() {
    todo!()
}
