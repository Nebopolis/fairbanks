//! The design tool's writes of the ties table: code rows named by node, file and item, added all or none, or removed, and what the tool prints of each.

use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};

use clap::ValueEnum;
use fair_base::{Cell, FieldsSchema, NodeKey, RepoPath, Unparsed, Word as _};
use fair_code::CodeItems;
use fair_form::{Fault, Format, Raw};
use fair_lang::NodeName;
use fair_os::Disk;
use fair_ties::{CodeAt, CodeRole, Fallen, FileAt, Recorder, Tie, TieRole, TieRows as _, TiedItem};
use serde::{Deserialize, Serialize};

use crate::confirming::NotRecorded;
use crate::error::io;
use crate::{DesignWrites, NamedCodeFile, ProjectAt, ProjectError};

/// The most files one node's `carries` rows name before the tool warns.
const MOST_FILES: usize = 3;

/// How many near item names a refusal lists.
const NEAR: usize = 5;

/// The word that names standard input as the rows' file.
const STDIN: &str = "-";

/// The role of a row `tie` writes.
#[derive(Clone, Copy, Debug, ValueEnum, Serialize, Deserialize, FieldsSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CodeRoleName {
    /// The code carries the node.
    Carries,
    /// The code places the node.
    Places,
    /// The code tests the node.
    Tests,
}

impl CodeRoleName {
    fn role(self) -> CodeRole {
        todo!()
    }
}

/// `tie`'s role where none is given.
const fn default_role() -> CodeRoleName {
    todo!()
}

/// The words of a `tie`: one row, or the file of rows.
#[derive(Clone, Debug, clap::Args, Serialize, Deserialize, FieldsSchema)]
pub(crate) struct TieArgs {
    /// The node.
    #[arg(required_unless_present = "from")]
    node: Option<NodeName>,
    /// The code file, as `code_ties` reads it.
    #[arg(required_unless_present = "from")]
    file: Option<NamedCodeFile>,
    /// One item of the file.
    item: Option<Cell>,
    /// What the code does for the node.
    #[arg(long, value_enum, default_value_t = default_role())]
    #[serde(default = "default_role")]
    role: CodeRoleName,
    /// A file of rows, `-` for standard input: node, file, optional item and optional role, split by tabs.
    #[arg(long, value_name = "FILE", conflicts_with_all = ["node", "file", "item", "role"])]
    #[serde(skip)]
    from: Option<PathBuf>,
}

/// One row as its words name it.
#[derive(Debug)]
struct TieWords {
    node: NodeName,
    file: NamedCodeFile,
    item: Option<Cell>,
    role: CodeRoleName,
}

/// A line of a rows file: node, file, optional item and optional role, split by tabs.
impl std::str::FromStr for TieWords {
    type Err = BadRow;

    fn from_str(line: &str) -> Result<TieWords, BadRow> {
        todo!()
    }
}

/// A rows file's text.
struct RowsText(String);

impl Format for RowsText {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<RowsText, Fault> {
        todo!()
    }
}

/// Why one row is not written.
#[derive(Debug)]
pub(crate) enum BadRow {
    Cells,
    /// A line of a `confirm`'s list that is no node with an optional file and item.
    Listed,
    /// A line of a `confirm`'s list that records nothing.
    Unrecorded(NotRecorded),
    Word(Unparsed),
    Named(ProjectError),
    Fallen(Fallen),
    NoItem {
        item: Cell,
        file: String,
        near: Vec<String>,
    },
}

impl fmt::Display for BadRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// Why `tie` or `untie` changed nothing.
#[derive(Debug)]
pub(crate) enum TieRefused {
    Neither,
    NoRows,
    Row(BadRow),
    /// Each bad line of a rows file, by its number.
    Lines(Vec<(usize, BadRow)>),
    Unheld {
        node: String,
        file: String,
        item: Option<Cell>,
    },
    /// Why a `confirm` recorded nothing.
    Unrecorded(NotRecorded),
}

impl fmt::Display for TieRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// A code row by its names.
#[derive(Debug, Serialize)]
pub(crate) struct NamedRow {
    node: String,
    role: TieRole,
    file: String,
    item: Option<Cell>,
}

impl fmt::Display for NamedRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// A node whose `carries` rows name many files.
#[derive(Debug, Serialize)]
struct Crowded {
    node: String,
    files: usize,
}

/// What a `tie` or an `untie` did.
#[derive(Debug, Default, Serialize)]
pub(crate) struct TiesChanged {
    wrote: Vec<NamedRow>,
    already_there: Vec<NamedRow>,
    removed: Vec<NamedRow>,
    crowded: Vec<Crowded>,
}

impl fmt::Display for TiesChanged {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// What a change of the ties table did, with what to write; or why it changed nothing.
pub(crate) type Retied = Result<(TiesChanged, DesignWrites), TieRefused>;

impl ProjectAt<'_> {
    /// Adds the rows `asked` names, all of them or none.
    ///
    /// # Errors
    /// The rows file, or code a row names, does not read.
    pub(crate) fn tie_rows(&self, asked: &TieArgs) -> Result<Retied, ProjectError> {
        todo!()
    }

    /// Removes each code row of `node` to `file`, or only those of `item` where one is given.
    ///
    /// # Errors
    /// The confirmations do not read.
    pub(crate) fn untie_rows(
        &self,
        node: NodeKey,
        file: &FileAt,
        item: Option<&Cell>,
    ) -> Result<Retied, ProjectError> {
        todo!()
    }

    /// The node, place and row `words` name, a worker's row with no reason.
    fn row_of(&self, words: &TieWords) -> Result<(NodeKey, CodeAt, Tie), BadRow> {
        todo!()
    }

    /// Why the row at `at` fell, with the near item names where its file lacks its item.
    fn fallen_row(&self, at: &CodeAt, why: Fallen) -> Result<BadRow, ProjectError> {
        todo!()
    }

    fn named_row(&self, node: NodeKey, tie: &Tie, file: &FileAt) -> NamedRow {
        todo!()
    }

    /// `file` by its path in the repository, or as a row writes it where no deliverable's folder holds it.
    pub(crate) fn shown_file(&self, file: &FileAt) -> String {
        todo!()
    }

    /// The path of `file` in the repository, where a deliverable's folder holds it.
    pub(crate) fn file_path(&self, file: &FileAt) -> Option<RepoPath> {
        todo!()
    }
}

/// The text of the rows file at `path`.
pub(crate) fn rows_text(path: &Path) -> Result<String, ProjectError> {
    todo!()
}

/// The names of `names` nearest `item`: by edit distance, else those that share its last step.
fn near_names(item: &str, names: &[String]) -> Vec<String> {
    todo!()
}
