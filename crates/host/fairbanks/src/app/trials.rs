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
    let opening = jobs()?.opening()?;
    let folder = Folder::read(dir, &opening)?;
    let design = folder.at()?.design().clone();
    let keyed = design.keyed_whole(None).map_err(said)?;
    Ok(keyed.unwrap_or(design))
}

fn said(why: impl std::fmt::Display) -> Error {
    nothing(why.to_string())
}

fn region(design: &Design, scope: Option<&str>) -> Result<Option<Region>, Error> {
    let region = scope.map(|words| design.region(words));
    region.transpose().map_err(said)
}

/// `design poke`: makes each small change of the design in `dir`, or of `scope` in it, and prints those that no rule or type notices.
///
/// # Errors
/// When the design does not read, `scope` names nothing, or nothing in it can change.
pub(crate) fn poke(dir: &Path, scope: Option<&str>, out: &mut dyn Write) -> Result<bool, Error> {
    let design = whole(dir)?;
    let region = region(&design, scope)?;
    let poking = design.poking(region.as_ref()).map_err(said)?;
    if poking.count() == 0 {
        return Err(nothing(format!(
            "{} says nothing that a small change can make say something else",
            scope.unwrap_or("the design")
        )));
    }
    let each: Vec<usize> = (0..poking.count()).collect();
    // Each core may run as two threads, and the second one slows the first.
    let threads = std::thread::available_parallelism().map_or(1, NonZeroUsize::get);
    let at_once = NonZeroUsize::new(threads.div_ceil(2)).unwrap_or(NonZeroUsize::MIN);
    let met = fair_os::side_by_side(&each, at_once, |nth| poking.poke(*nth));
    let met: Vec<_> = met.into_iter().collect::<Result<_, _>>().map_err(said)?;
    writeln!(
        out,
        "{}",
        poking.reported(met.into_iter().flatten().collect())
    )?;
    Ok(true)
}

/// `design walk`: prints the layers of the design in `dir` from its entrypoints down, or one node with what to open next.
///
/// # Errors
/// When the design does not read, or `scope` names nothing.
pub(crate) fn walk(dir: &Path, scope: Option<&str>, out: &mut dyn Write) -> Result<bool, Error> {
    let design = whole(dir)?;
    let region = region(&design, scope)?;
    writeln!(out, "{}", design.walk_from(region.as_ref()))?;
    Ok(true)
}

/// `design blind`: writes a copy of the design in `dir` with opaque names and no comments into the folder `to`, and prints what each name stands for.
///
/// # Errors
/// When the design does not read, or `to` is inside it, holds anything or cannot be written.
pub(crate) fn blind(dir: &Path, to: &Path, out: &mut dyn Write) -> Result<bool, Error> {
    let design = whole(dir)?;
    let whole_to = Places::working()?.join(to);
    if is_inside(&whole_to, dir)? {
        return Err(nothing(format!("{} is inside the design", to.display())));
    }
    let blinded = design.blinded().map_err(said)?;
    if Disk::list(to)?.is_some_and(|entries| !entries.is_empty()) {
        return Err(nothing(format!("{} is not empty", to.display())));
    }
    Disk::make_dir(to)?;
    let top = RepoDir::from(&FolderPath::top());
    let tree = WorkingTree::mounted(None, top, whole_to);
    let writes = blinded.copy.file_writes().map_err(said)?;
    tree.write_files(&writes).map_err(said)?;
    for name in &blinded.key {
        writeln!(out, "{name}")?;
    }
    Ok(true)
}

/// Whether `path` lies in `dir`, by the nearest folder above it that is there.
fn is_inside(path: &Path, dir: &Path) -> Result<bool, Error> {
    let Some(dir) = Disk::resolved(dir)? else {
        return Ok(false);
    };
    for above in path.ancestors() {
        if let Some(there) = Disk::resolved(above)? {
            return Ok(there.starts_with(&*dir));
        }
    }
    Ok(false)
}
