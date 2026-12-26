//! Git's merge of a design's tables, row by row: what git runs for one table, and the config that has git run it.

use std::collections::BTreeSet;
use std::fmt::{self, Write as _};
use std::io;
use std::path::Path;

use fair_base::{DesignFile, NodeKey, RepoPath, Word as _};
use fair_checkout::Checkout;
use fair_form::{Format, Print};
use fair_git::MergeDriver;
use fair_lang::{IdsMerged, IdsTable};
use fair_os::{Disk, WholeFile as _};
use fair_ties::{ConfirmedTable, TiesMerged, TiesTable};

use crate::confirming::{confirmed_path, counted};
use crate::error::GitResult as _;
use crate::{Opening, ProjectError};

/// The driver, whose command falls back to git's own merge of the lines where fairbanks gives no answer. That is a conflict even where the lines merge, since nobody read the table they give.
const DRIVER: MergeDriver = MergeDriver {
    name: "fair-table",
    title: "the rows of a fair design's tables",
    command: "fairbanks merge driver %O %A %B %P; s=$?; [ $s -le 1 ] && exit $s; git merge-file -L ours -L base -L theirs %A %O %B; exit 1",
};

/// What a merge of one table came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableMerge {
    /// The table holds the rows of both sides.
    Settled,
    /// The table holds conflict markers around the rows that the sides changed apart.
    Met,
    /// A side does not read, so no row was merged and the file is as it was.
    Unread,
}

/// A merge of one table, with what it says to the person who merges.
#[derive(Clone, Debug)]
pub struct MergedTable {
    /// What it came to.
    pub merge: TableMerge,
    said: String,
}

impl fmt::Display for MergedTable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// The three files git gives a merge driver, and the path of the file they are versions of.
#[derive(Clone, Copy, Debug)]
pub struct MergeOf<'a> {
    /// The file as the two sides last shared it, empty where they never did.
    pub base: &'a Path,
    /// The file of the side merged into, where the merge is written.
    pub ours: &'a Path,
    /// The file of the side merged in.
    pub theirs: &'a Path,
    /// The file's path in the repository.
    pub at: &'a Path,
}

/// Merges one table of a design by its rows, and writes it over `ours`.
///
/// # Errors
/// When a file cannot be read or written.
pub fn merge_table(of: MergeOf<'_>) -> Result<MergedTable, ProjectError> {
    todo!()
}

impl MergeOf<'_> {
    /// Its base, ours and theirs, each with every line read, or which of them does not read so, with why.
    fn read<T: Format<Fault: fmt::Display>>(
        &self,
        whole: fn(T) -> Result<T, T::Fault>,
    ) -> Result<Result<[T; 3], String>, ProjectError> {
        todo!()
    }

    /// Writes `table` over ours, which says `said` of it, each a line.
    fn write(
        &self,
        table: &dyn Print,
        merge: TableMerge,
        said: &[String],
    ) -> Result<MergedTable, ProjectError> {
        todo!()
    }
}

fn merged_ids(
    of: MergeOf<'_>,
    [base, ours, theirs]: &[IdsTable; 3],
) -> Result<MergedTable, ProjectError> {
    todo!()
}

fn merged_ties(
    of: MergeOf<'_>,
    [base, ours, theirs]: &[TiesTable; 3],
) -> Result<MergedTable, ProjectError> {
    todo!()
}

/// The first of the rows that meet, each in words, and how many more there are.
fn shown(mut met: Vec<String>) -> Vec<String> {
    todo!()
}

fn merged_confirmed(
    of: MergeOf<'_>,
    [base, ours, theirs]: &[ConfirmedTable; 3],
) -> Result<MergedTable, ProjectError> {
    todo!()
}

/// The first few of `nodes`, and how many more there are.
fn named(nodes: &BTreeSet<NodeKey>) -> String {
    todo!()
}

/// The lines of a `.gitattributes` that give the tables of every design below it to the driver.
const ATTRIBUTES: &str = "\
**/design/meta/ids.tsv merge=fair-table
**/design/meta/ties.tsv merge=fair-table
**/design/meta/confirmed.tsv merge=fair-table
";

/// What a repository's config came to hold of the driver.
#[derive(Debug)]
pub struct MergeSetup(Setup);

#[derive(Debug)]
enum Setup {
    /// What it held: it states the driver already, or the repository asks for none.
    AsItWas,
    /// The driver, which the repository's attributes name.
    Stated,
    /// The driver, which its attributes do not name.
    Unasked,
    /// What it held, since git failed.
    Failed(ProjectError),
}

impl MergeSetup {
    /// Prints what a person has to know of it, nothing where the config is as it was.
    ///
    /// # Errors
    /// When `out` cannot be written.
    pub fn print(&self, out: &mut dyn io::Write) -> io::Result<()> {
        todo!()
    }
}

/// Has git merge the tables of the design folder `dir` by row from now on, where the repository's attributes name the driver and git's config does not state it. A failure is part of what it gives, since it follows a write of the design that stands.
#[must_use]
pub fn keep_merging_by_row(dir: &Path, opening: &Opening) -> MergeSetup {
    todo!()
}

/// Has git run the driver in the repository at `dir`, a bare one too, whatever its config stated for it.
///
/// # Errors
/// When git fails, as where `dir` is in no repository.
pub fn merge_by_row(dir: &Path, opening: &Opening) -> Result<MergeSetup, ProjectError> {
    todo!()
}
