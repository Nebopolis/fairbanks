//! `lift`: a Rust file, module, crate or workspace lifted into a design
//! folder on disk, declaring the folders it writes by the code target's
//! crate and workspace kinds, or the folder written in the form a lift adds
//! to.

use std::io::Write;

use fair_project::{
    DesignWrites, Folder, FolderLift, IndexFile, LiftKinds, LiftReach, LiftScope, ProjectError,
};
use fair_target_code::{CRATE, TIES_ONLY, WORKSPACE};

use super::error::Error;
use super::wiring::jobs;
use crate::cli::{LiftArgs, LiftWhat};

/// Lifts what `args` names into its design folder, or normalizes the folder, writes each design file that changes, whole, and says how many. A lift also names each member of the code it leaves for a person to state.
///
/// # Errors
/// When a file does not read or write, the lift does not run, the folder holds no design to normalize or none after the lift, or `args` gives `normalize` an option of a lift.
pub(crate) fn lift(args: &LiftArgs, out: &mut dyn Write) -> Result<(), Error> {
    let scope = scope(&args.what);
    if scope.is_none()
        && let Some(option) = lift_option(args)
    {
        return Err(Error::from(std::io::Error::other(format!(
            "`normalize` lifts nothing, so it takes no `{option}`"
        ))));
    }
    let opening = jobs()?.opening()?;
    let Some(scope) = scope else {
        let folder = Folder::read(&args.design, &opening)?;
        return write(&folder, &folder.normalized()?, out);
    };
    let folder = Folder::read_or_new(&args.design, &opening)?;
    let lifted = lifted(&folder, &scope, args)?;
    write(&folder, lifted.writes(), out)?;
    if !lifted.left_out().is_empty() {
        writeln!(
            out,
            "left out, since a lift adds nodes and changes none: state these in the design"
        )?;
        for left in lifted.left_out() {
            writeln!(out, "  {left}")?;
        }
    }
    Ok(())
}

/// The first option of a lift that `args` gives.
fn lift_option(args: &LiftArgs) -> Option<&'static str> {
    [
        (args.inside, "--inside"),
        (args.scip.is_some(), "--scip"),
        (args.rustc.is_some(), "--rustc"),
    ]
    .into_iter()
    .find_map(|(given, option)| given.then_some(option))
}

/// Writes `writes` in `folder` and says how many files they are.
///
/// # Errors
/// When a file does not write.
fn write(folder: &Folder, writes: &DesignWrites, out: &mut dyn Write) -> Result<(), Error> {
    if !writes.is_empty() {
        folder.write(writes)?;
    }
    writeln!(
        out,
        "fairbanks lift: {} files written",
        writes.files().count()
    )?;
    Ok(())
}

/// What the lift of `scope` that `args` asks changes in `folder`.
///
/// # Errors
/// When the lift does not run, or leaves a new folder with no design.
fn lifted(folder: &Folder, scope: &LiftScope, args: &LiftArgs) -> Result<FolderLift, Error> {
    let kinds = LiftKinds::new(&CRATE, &TIES_ONLY, &WORKSPACE).map_err(ProjectError::from)?;
    let scip = args.scip.clone().map(IndexFile::Scip);
    let index = scip.or_else(|| args.rustc.clone().map(IndexFile::Rustc));
    let reach = if args.inside {
        LiftReach::Inside
    } else {
        LiftReach::Surface
    };
    let lifted = folder.lift(scope, reach, kinds, index.as_ref())?;
    if lifted.writes().is_empty() && folder.at()?.design().files().paths().next().is_none() {
        return Err(Error::from(std::io::Error::other(format!(
            "the lift found nothing to state, so {} still holds no design",
            args.design.display()
        ))));
    }
    Ok(lifted)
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
