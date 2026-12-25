//! The trials of what a design says by itself: `design poke`, `design walk`
//! and `design blind`.

use std::io::Write;
use std::num::NonZeroUsize;
use std::path::Path;

use fair_base::{FilesWrite as _, FolderPath, RepoDir};
use fair_lang::{Design, Region};
use fair_os::{Disk, Places, WorkingTree};
use fair_project::Folder;

use super::design::nothing;
use super::error::Error;
use super::wiring::jobs;

/// The design in `dir`, with a key for each node, refused while a file of it does not parse.
fn whole(dir: &Path) -> Result<Design, Error> {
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
