//! The trials of what a design says by itself: `design poke`, `design walk`
//! and `design blind`.

use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use fair_base::{FilesWrite as _, FolderPath, RepoDir};
use fair_lang::{Design, Poked, Poking, Region};
use fair_os::{Disk, Places, WorkingTree};
use fair_project::Folder;

use super::design::nothing;
use super::error::Error;
use super::told::Told;
use super::wiring::jobs;

/// The design in `dir`, with a key for each node, refused while a file of it does not parse.
fn whole(dir: &Path) -> Result<Design, Error> {
    todo!()
}

/// `design` with a key for each node, a node of `since` under the key it has there.
fn keyed(design: &Design, since: Option<&Design>) -> Result<Design, Error> {
    todo!()
}

fn said(why: impl std::fmt::Display) -> Error {
    todo!()
}

fn region(design: &Design, scope: Option<&str>) -> Result<Option<Region>, Error> {
    todo!()
}

/// `design poke`: makes each small change of the design in `dir`, or of `scope` in it, and prints those that no rule or type notices.
///
/// # Errors
/// When the design does not read, `scope` names nothing, or nothing in it can change.
pub(crate) fn poke(dir: &Path, scope: Option<&str>, out: &mut dyn Write) -> Result<bool, Error> {
    todo!()
}

/// `design poke --changed`: makes each small change that the edit from the design in `base`, or from where the branch forked, can have left unnoticed, and leaves out those that went unnoticed before it too.
///
/// # Errors
/// When a design does not read, or there is none before this one.
pub(crate) fn poke_changed(
    dir: &Path,
    base: Option<&Path>,
    out: &mut dyn Write,
) -> Result<bool, Error> {
    todo!()
}

/// What the check says of each small change of `poking` that `is_told` holds of.
fn met_where(
    poking: &Poking<'_>,
    is_told: impl Fn(&Poked) -> Result<bool, Error> + Sync,
) -> Result<Vec<Poked>, Error> {
    todo!()
}

/// `design walk`: prints the layers of the design in `dir` from its entrypoints down, or one node with what to open next.
///
/// # Errors
/// When the design does not read, or `scope` names nothing.
pub(crate) fn walk(dir: &Path, scope: Option<&str>, out: &mut dyn Write) -> Result<bool, Error> {
    todo!()
}

/// `design blind`: writes a copy of the design in `dir` with opaque names and no comments into the folder `to`, and prints what each name stands for.
///
/// # Errors
/// When the design does not read, or `to` is inside it, holds anything or cannot be written.
pub(crate) fn blind(dir: &Path, to: &Path, out: &mut dyn Write) -> Result<bool, Error> {
    todo!()
}

/// Whether `path` lies in `dir`, by the nearest folder above it that is there.
fn is_inside(path: &Path, dir: &Path) -> Result<bool, Error> {
    todo!()
}
