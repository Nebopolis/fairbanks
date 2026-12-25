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
    todo!()
}

/// The first option of a lift that `args` gives.
fn lift_option(args: &LiftArgs) -> Option<&'static str> {
    todo!()
}

/// Writes `writes` in `folder` and says how many files they are.
///
/// # Errors
/// When a file does not write.
fn write(folder: &Folder, writes: &DesignWrites, out: &mut dyn Write) -> Result<(), Error> {
    todo!()
}

/// What the lift of `scope` that `args` asks changes in `folder`.
///
/// # Errors
/// When the lift does not run, or leaves a new folder with no design.
fn lifted(folder: &Folder, scope: &LiftScope, args: &LiftArgs) -> Result<FolderLift, Error> {
    todo!()
}

/// The scope `what` names, none for `normalize`.
fn scope(what: &LiftWhat) -> Option<LiftScope> {
    todo!()
}
