//! `lift`: a Rust file, module, crate or workspace lifted into a design
//! folder on disk, declaring the folders it writes by the code target's
//! crate and workspace kinds, or the folder written in the form a lift adds
//! to.

use std::io::Write;

use fair_project::{
    DesignWrites, Folder, IndexFile, LiftKinds, LiftReach, LiftScope, ProjectError,
};
use fair_target_code::{CRATE, TIES_ONLY, WORKSPACE};

use super::error::Error;
use super::wiring::jobs;
use crate::cli::{LiftArgs, LiftWhat};

/// Lifts what `args` names into its design folder, or normalizes the folder, writes each design file that changes, whole, and says how many.
///
/// # Errors
/// When a file does not read or write, the lift does not run, or the folder holds no design to normalize or none after the lift.
pub(crate) fn lift(args: &LiftArgs, out: &mut dyn Write) -> Result<(), Error> {
    let opening = jobs()?.opening()?;
    let (folder, writes) = if let Some(scope) = scope(&args.what) {
        fair_os::Disk::make_dir(&args.design)?;
        let folder = Folder::read_or_new(&args.design, &opening)?;
        let writes = lifted(&folder, &scope, args)?;
        (folder, writes)
    } else {
        let folder = Folder::read(&args.design, &opening)?;
        let writes = folder.normalized()?;
        (folder, writes)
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

/// What the lift of `scope` that `args` asks writes in `folder`.
///
/// # Errors
/// When the lift does not run, or leaves a new folder with no design.
fn lifted(folder: &Folder, scope: &LiftScope, args: &LiftArgs) -> Result<DesignWrites, Error> {
    let kinds = LiftKinds::new(&CRATE, &TIES_ONLY, &WORKSPACE).map_err(ProjectError::from)?;
    let scip = args.scip.clone().map(IndexFile::Scip);
    let index = scip.or_else(|| args.rustc.clone().map(IndexFile::Rustc));
    let reach = if args.inside {
        LiftReach::Inside
    } else {
        LiftReach::Surface
    };
    let writes = folder.lift(scope, reach, kinds, index.as_ref())?;
    if writes.is_empty() && folder.at()?.design().files().paths().next().is_none() {
        return Err(Error::from(std::io::Error::other(format!(
            "the lift found nothing to state, so {} still holds no design",
            args.design.display()
        ))));
    }
    Ok(writes)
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
