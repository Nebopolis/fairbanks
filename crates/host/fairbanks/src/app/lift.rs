//! `lift`: a Rust file, module, crate or workspace lifted into a design
//! folder on disk, declaring the folders it writes by the code target's
//! crate and workspace kinds, or the folder written in the form a lift adds
//! to.

use std::io::Write;

use fair_project::{Folder, IndexFile, LiftKinds, LiftReach, LiftScope, ProjectError};
use fair_target_code::{CRATE, TIES_ONLY, WORKSPACE};

use super::error::Error;
use super::wiring::jobs;
use crate::cli::{LiftArgs, LiftWhat};

/// Lifts what `args` names into its design folder, or normalizes the folder, writes each design file that changes, whole, and says how many.
///
/// # Errors
/// When a file does not read or write, or the lift does not run.
pub(crate) fn lift(args: &LiftArgs, out: &mut dyn Write) -> Result<(), Error> {
    fair_os::Disk::make_dir(&args.design)?;
    let opening = jobs()?.opening()?;
    let folder = Folder::read(&args.design, &opening)?;
    let writes = match scope(&args.what) {
        Some(scope) => {
            let kinds =
                LiftKinds::new(&CRATE, &TIES_ONLY, &WORKSPACE).map_err(ProjectError::from)?;
            let scip = args.scip.clone().map(IndexFile::Scip);
            let index = scip.or_else(|| args.rustc.clone().map(IndexFile::Rustc));
            let reach = if args.inside {
                LiftReach::Inside
            } else {
                LiftReach::Surface
            };
            folder.lift(&scope, reach, kinds, index.as_ref())?
        }
        None => folder.normalized()?,
    };
    if !writes.is_empty() {
        folder.write(&writes)?;
    }
    writeln!(
        out,
        "fairbanks lift: {} files written",
        writes.files().count()
    )?;
    Ok(())
}

/// The scope `what` names, none for `normalize`.
fn scope(what: &LiftWhat) -> Option<LiftScope> {
    Some(match what {
        LiftWhat::Normalize => return None,
        LiftWhat::Workspace { path } => LiftScope::workspace(path.clone()),
        LiftWhat::Crate { path } => LiftScope::krate(path.clone()),
        LiftWhat::Module { path, module } => LiftScope::module(path.clone(), module.clone()),
        LiftWhat::File { path } => LiftScope::file(path.clone()),
    })
}
