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

/// Whether the file at `path` is a table of the design that two sides' changes merge into row by row: the ids table, the ties table or the confirmations.
#[must_use]
pub fn merges_as_rows(path: &RepoPath) -> bool {
    DesignFile::merges_as_rows(path) || *path == confirmed_path()
}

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
        f.write_str(&self.said)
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
    let is = |path: &RepoPath| {
        let name = Path::new(path.as_str()).file_name();
        name.is_some() && name == of.at.file_name()
    };
    let read = if is(&RepoPath::from(&DesignFile::IDS)) {
        (of.read::<IdsTable>(Ok)?).map(|sides| merged_ids(of, &sides))
    } else if is(&RepoPath::from(&DesignFile::Ties)) {
        (of.read(TiesTable::whole)?).map(|sides| merged_ties(of, &sides))
    } else if is(&confirmed_path()) {
        (of.read::<ConfirmedTable>(Ok)?).map(|sides| merged_confirmed(of, &sides))
    } else {
        Err("it is no table that fairbanks merges".to_owned())
    };
    read.unwrap_or_else(|why| {
        Ok(MergedTable {
            merge: TableMerge::Unread,
            said: format!("{}: not merged by row: {why}\n", of.at.display()),
        })
    })
}

impl MergeOf<'_> {
    /// Its base, ours and theirs, each with every line read, or which of them does not read so, with why.
    fn read<T: Format<Fault: fmt::Display>>(
        &self,
        whole: fn(T) -> Result<T, T::Fault>,
    ) -> Result<Result<[T; 3], String>, ProjectError> {
        let one = |side: &str, path: &Path| -> Result<Result<T, String>, ProjectError> {
            let held = Disk::read::<T>(path).map_err(|why| crate::error::io(path, &why))?;
            let table = match held.present() {
                Ok(Some(table)) => whole(table),
                Ok(None) => return Ok(Err(format!("{side} is not there"))),
                Err(why) => Err(why),
            };
            Ok(table.map_err(|why| format!("{side} does not read: {why}")))
        };
        let (base, ours, theirs) = (
            one("the base", self.base)?,
            one("ours", self.ours)?,
            one("theirs", self.theirs)?,
        );
        Ok(base.and_then(|base| Ok([base, ours?, theirs?])))
    }

    /// Writes `table` over ours, which says `said` of it, each a line.
    fn write(
        &self,
        table: &dyn Print,
        merge: TableMerge,
        said: &[String],
    ) -> Result<MergedTable, ProjectError> {
        self.ours.write_whole(table)?;
        let mut lines = String::new();
        for line in said {
            let _ = writeln!(lines, "{}: {line}", self.at.display());
        }
        Ok(MergedTable { merge, said: lines })
    }
}

fn merged_ids(
    of: MergeOf<'_>,
    [base, ours, theirs]: &[IdsTable; 3],
) -> Result<MergedTable, ProjectError> {
    match ours.merged(base, theirs) {
        IdsMerged::Settled { table, restated } => {
            let said = (!restated.is_empty()).then(|| {
                format!(
                    "both sides changed the text of {}: run `fairbanks design fmt` on the merged design",
                    counted(restated.len(), "node"),
                )
            });
            of.write(&table, TableMerge::Settled, said.as_slice())
        }
        IdsMerged::Met(meeting) => {
            let met = meeting.met().iter().map(ToString::to_string);
            of.write(&meeting, TableMerge::Met, &shown(met.collect()))
        }
    }
}

fn merged_ties(
    of: MergeOf<'_>,
    [base, ours, theirs]: &[TiesTable; 3],
) -> Result<MergedTable, ProjectError> {
    match ours.merged(base, theirs) {
        TiesMerged::Same => of.write(ours, TableMerge::Settled, &[]),
        TiesMerged::Rows(table) => of.write(&table, TableMerge::Settled, &[]),
        TiesMerged::Met(meeting) => {
            let rows = meeting.rows().to_string();
            // An edit prints each row it writes behind a `+` and each it removes behind a `-`.
            let met = rows.lines().map(|row| match row.strip_prefix('-') {
                Some(row) => format!("the sides changed a tie apart: theirs removed {row}"),
                None => format!(
                    "the sides changed a tie apart: theirs wrote {}",
                    row.trim_start_matches('+')
                ),
            });
            let marked = meeting.marked(None, None);
            of.write(&marked, TableMerge::Met, &shown(met.collect()))
        }
    }
}

/// The first of the rows that meet, each in words, and how many more there are.
fn shown(mut met: Vec<String>) -> Vec<String> {
    const SHOWN: usize = 20;
    let more = met.len().saturating_sub(SHOWN);
    if more > 0 {
        met.truncate(SHOWN);
        met.push(format!(
            "and {more} more, each between conflict markers in the file"
        ));
    }
    met
}

fn merged_confirmed(
    of: MergeOf<'_>,
    [base, ours, theirs]: &[ConfirmedTable; 3],
) -> Result<MergedTable, ProjectError> {
    let (table, dropped) = ours.merged(base, theirs);
    let said = (!dropped.is_empty()).then(|| {
        format!(
            "both sides confirmed {}, each over its own code, so nobody saw what the merge holds: compare {} again, then `fairbanks design confirm` it",
            counted(dropped.len(), "node"),
            named(&dropped),
        )
    });
    of.write(&table, TableMerge::Settled, said.as_slice())
}

/// The first few of `nodes`, and how many more there are.
fn named(nodes: &BTreeSet<NodeKey>) -> String {
    const SHOWN: usize = 8;
    let keys: Vec<String> = (nodes.iter().take(SHOWN))
        .map(|node| node.word().to_string())
        .collect();
    let keys = keys.join(", ");
    match nodes.len().saturating_sub(SHOWN) {
        0 => keys,
        more => format!("{keys} and {more} more"),
    }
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
        match &self.0 {
            Setup::AsItWas => Ok(()),
            Setup::Stated => writeln!(
                out,
                "git merges the design's tables by row in this repository from now on"
            ),
            Setup::Unasked => write!(
                out,
                "git merges by row the tables that `.gitattributes` names. Commit these lines there:\n\n{ATTRIBUTES}"
            ),
            Setup::Failed(why) => writeln!(
                out,
                "git is not set up to merge the design's tables by row: {why}"
            ),
        }
    }
}

/// Has git merge the tables of the design folder `dir` by row from now on, where the repository's attributes name the driver and git's config does not state it. A failure is part of what it gives, since it follows a write of the design that stands.
#[must_use]
pub fn keep_merging_by_row(dir: &Path, opening: &Opening) -> MergeSetup {
    let caller = &opening.caller;
    let ids = fair_base::fixed!(RepoPath, "meta/ids.tsv");
    let set_up = || {
        let found = Checkout::found(dir).map_err(|why| ProjectError::from_git(why.into()))?;
        let asked = found.is_some() && DRIVER.is_named(dir, &ids, caller).git()?;
        if !asked || DRIVER.is_set(dir, caller).git()? {
            return Ok(Setup::AsItWas);
        }
        DRIVER.set(dir, caller).git()?;
        Ok(Setup::Stated)
    };
    MergeSetup(set_up().unwrap_or_else(Setup::Failed))
}

/// Has git run the driver in the repository at `dir`, a bare one too, whatever its config stated for it.
///
/// # Errors
/// When git fails, as where `dir` is in no repository.
pub fn merge_by_row(dir: &Path, opening: &Opening) -> Result<MergeSetup, ProjectError> {
    DRIVER.set(dir, &opening.caller).git()?;
    let ids = RepoPath::from(&DesignFile::IDS);
    let asked = DRIVER.is_named(dir, &ids, &opening.caller).git()?;
    Ok(MergeSetup(if asked {
        Setup::Stated
    } else {
        Setup::Unasked
    }))
}
