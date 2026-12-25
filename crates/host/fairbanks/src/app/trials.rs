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
    let folder = Folder::read(dir, &jobs()?.opening()?)?;
    keyed(folder.at()?.design(), None)
}

/// `design` with a key for each node, a node of `since` under the key it has there.
fn keyed(design: &Design, since: Option<&Design>) -> Result<Design, Error> {
    let keyed = design.keyed_whole(since).map_err(said)?;
    Ok(keyed.unwrap_or_else(|| design.clone()))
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
    let met = met_where(&poking, |_| Ok(true))?;
    writeln!(out, "{}", poking.reported(met))?;
    Ok(true)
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
    let opening = jobs()?.opening()?;
    let folder = Folder::read(dir, &opening)?;
    let before = match base {
        Some(base) => whole(base)?,
        None => keyed(&folder.fork_base(&opening)?.map_err(said)?, None)?,
    };
    let design = keyed(folder.at()?.design(), Some(&before))?;
    let poking = design.poking_since(&before).map_err(said)?;
    if poking.count() == 0 {
        writeln!(
            out,
            "no small change to try: no node that one can change was edited"
        )?;
        return Ok(true);
    }
    let was = before.poking(None).map_err(said)?;
    let stood = AtomicUsize::new(0);
    let met = met_where(&poking, |one| {
        let is_new = !one.met.is_unnoticed() || !was.leaves(one).map_err(said)?;
        stood.fetch_add(usize::from(!is_new), Ordering::Relaxed);
        Ok(is_new)
    })?;
    writeln!(out, "{}", poking.reported(met))?;
    match stood.into_inner() {
        0 => {}
        stood => writeln!(out, "{stood} more went unnoticed before the edit too")?,
    }
    Ok(true)
}

/// What the check says of each small change of `poking` that `is_told` holds of.
fn met_where(
    poking: &Poking<'_>,
    is_told: impl Fn(&Poked) -> Result<bool, Error> + Sync,
) -> Result<Vec<Poked>, Error> {
    let each: Vec<usize> = (0..poking.count()).collect();
    let told = Told::over("trying each change", each.len());
    let met = fair_os::side_by_side(&each, fair_os::cores(), |nth| {
        let met = poking.poke(*nth).map_err(said).and_then(|met| {
            let Some(one) = met else { return Ok(None) };
            Ok(is_told(&one)?.then_some(one))
        });
        told.done();
        met
    });
    let met: Vec<_> = met.into_iter().collect::<Result<_, _>>()?;
    Ok(met.into_iter().flatten().collect())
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
