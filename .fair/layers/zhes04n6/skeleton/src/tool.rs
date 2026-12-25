//! The design tool's operations read into typed values: the words of an op
//! read once over the project's design, and how the command line reads a
//! compare's candidates, one run of words, each edit after the first behind
//! `--or`, each read as [`EditOp`] reads it; and the place a finding's words
//! name, read once where they are given.

use std::collections::BTreeSet;
use std::num::{NonZeroU64, NonZeroUsize};
use std::path::{Path, PathBuf};

use clap::builder::{PossibleValuesParser, TypedValueParser};
use clap::{ArgMatches, Args, FromArgMatches, Parser, Subcommand};
use fair_base::{
    Cell, FolderPath, InDeliverable, NamedPath, NodeKey, NodePath, Outlined, PartKey, RepoPath,
};
use fair_lang::{
    CodeFolder, Design, EditRequest, Exports, FindingWords, Listed, NodeName, ProverLimits, Query,
    Region, TopicWord, View,
};
use fair_ties::{CodeAt, FileAt};

use crate::account::Before;
use crate::tying::Retied;
use crate::{
    Asked, Candidates, DesignWrites, EditOp, Folder, NamedPlace, Opening, Overlay, ProjectAnswer,
    ProjectAt, ProjectError, ProjectFailed, ProjectQuery, ToolCall, ToolOp, ToolRefused, ToolSaid,
    ViewName, Wanted,
};

/// An edit operation on the design, with an optional preview flag.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, fair_base::FieldsSchema)]
pub(crate) struct EditCall {
    /// The edit.
    #[serde(flatten)]
    pub(crate) edit: EditOp,
    /// Show the diff and findings without writing any file.
    #[serde(default)]
    pub(crate) preview: bool,
}

/// The CLI flag that runs an edit without writing any file.
const PREVIEW: &str = "preview";

impl Subcommand for EditCall {
    fn augment_subcommands(cmd: clap::Command) -> clap::Command {
        todo!()
    }

    fn augment_subcommands_for_update(cmd: clap::Command) -> clap::Command {
        todo!()
    }

    fn has_subcommand(name: &str) -> bool {
        todo!()
    }
}

impl FromArgMatches for EditCall {
    fn from_arg_matches(matches: &ArgMatches) -> Result<EditCall, clap::Error> {
        todo!()
    }

    fn update_from_arg_matches(&mut self, matches: &ArgMatches) -> Result<(), clap::Error> {
        todo!()
    }
}

/// A design scope named on the command line or over MCP: a dot `.` for the design folder itself, or a dot-separated node or folder path.
#[derive(Clone, Debug, PartialEq, Eq, fair_base::SavedWord, fair_base::TextSchema)]
pub(crate) struct NamedScope(Option<NodePath>);

impl std::str::FromStr for NamedScope {
    type Err = fair_base::Unparsed;

    fn from_str(text: &str) -> Result<NamedScope, fair_base::Unparsed> {
        todo!()
    }
}

impl fair_base::Word for NamedScope {
    fn word(&self) -> impl std::fmt::Display + '_ {
        todo!()
    }
}

/// How a caller names a code file of a deliverable.
#[derive(Clone, Debug, PartialEq, Eq)]
enum CodeFileName {
    Row(FileAt),
    Folder {
        folder: NamedScope,
        path: InDeliverable,
    },
    Path(RepoPath),
}

/// A code file named on the command line or over MCP: as a tie row writes it, as `FOLDER:PATH`, or by its repository path.
#[derive(Clone, Debug, PartialEq, Eq, fair_base::SavedWord, fair_base::TextSchema)]
pub(crate) struct NamedCodeFile(CodeFileName);

impl std::str::FromStr for NamedCodeFile {
    type Err = fair_base::Unparsed;

    fn from_str(text: &str) -> Result<NamedCodeFile, fair_base::Unparsed> {
        todo!()
    }
}

impl fair_base::Word for NamedCodeFile {
    fn word(&self) -> impl std::fmt::Display + '_ {
        todo!()
    }
}

/// Which row a `settle` edit targets.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RowChoice {
    Fresh,
    Key(NodeKey),
}

/// The target row for a `settle` edit: an existing key in `meta/ids.tsv`, or `fresh` to mint a new row.
#[derive(Clone, Copy, PartialEq, Eq, fair_base::SavedWord, fair_base::TextSchema)]
pub(crate) struct SettleRow(RowChoice);

impl SettleRow {
    /// The existing key to pair with, or `None` for `fresh`.
    fn key(self) -> Option<NodeKey> {
        todo!()
    }
}

impl std::fmt::Debug for SettleRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

impl std::str::FromStr for SettleRow {
    type Err = fair_base::Unparsed;

    fn from_str(text: &str) -> Result<SettleRow, fair_base::Unparsed> {
        todo!()
    }
}

impl fair_base::Word for SettleRow {
    fn word(&self) -> impl std::fmt::Display + '_ {
        todo!()
    }
}

impl std::fmt::Debug for ToolCall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

impl schemars::JsonSchema for ToolCall {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        todo!()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        todo!()
    }
}

impl Subcommand for ToolCall {
    fn augment_subcommands(cmd: clap::Command) -> clap::Command {
        todo!()
    }

    fn augment_subcommands_for_update(cmd: clap::Command) -> clap::Command {
        todo!()
    }

    fn has_subcommand(name: &str) -> bool {
        todo!()
    }
}

impl FromArgMatches for ToolCall {
    fn from_arg_matches(matches: &ArgMatches) -> Result<ToolCall, clap::Error> {
        todo!()
    }

    fn update_from_arg_matches(&mut self, matches: &ArgMatches) -> Result<(), clap::Error> {
        todo!()
    }
}

/// Builds [`ProverLimits`] from optional CLI/MCP limit overrides.
const fn prover_limits(
    work_limit: Option<NonZeroU64>,
    timeline_limit: Option<NonZeroUsize>,
) -> ProverLimits {
    todo!()
}

/// The refusal of `words`, which name no `wanted`.
fn no_such(text: &str, wanted: Wanted) -> ProjectError {
    todo!()
}

impl ProjectAt<'_> {
    /// What `op`'s words ask, read once over the design: each node, folder and file a name or a path of it, so a word that names nothing is refused here.
    ///
    /// # Errors
    /// [`ProjectError::NoSuch`] where a word names no node, folder or file of the project.
    fn read(&self, op: &ToolOp, opening: &Opening) -> Result<Asked, ProjectError> {
        todo!()
    }

    /// The node `name` names, refused where it names none.
    fn node(&self, name: &NodeName) -> Result<NodeName, ProjectError> {
        todo!()
    }

    /// The key of the node `name` names, for the project's own reads, which resolve nothing again.
    pub(crate) fn key(&self, name: &NodeName) -> Result<NodeKey, ProjectError> {
        todo!()
    }

    /// The folder `scope` names.
    fn folder(&self, scope: &NamedScope) -> Result<FolderPath, ProjectError> {
        todo!()
    }

    /// The region `scope` names, or `None` for a dot, the top folder, which here is the whole design.
    fn region(&self, scope: &NamedScope) -> Result<Option<Region>, ProjectError> {
        todo!()
    }

    /// The file of a deliverable whose places are code files that `file`
    /// names: as a row writes it, by a folder that declares the deliverable
    /// before its path, or by its path in the repository. A file neither the
    /// tree holds nor a row names is refused.
    pub(crate) fn file_at(&self, file: &NamedCodeFile) -> Result<FileAt, ProjectError> {
        todo!()
    }

    /// The item `item` of the code file `file` names, or the whole file.
    fn code_at(&self, file: &NamedCodeFile, item: Option<&Cell>) -> Result<CodeAt, ProjectError> {
        todo!()
    }

    /// Whether `at` is code the tree holds, or that a row of the ties table names.
    fn holds(&self, at: &CodeAt) -> Result<bool, ProjectError> {
        todo!()
    }

    /// The key of a node the design no longer holds, by which rows of the ties table still name it.
    fn gone_key(&self, name: &NodeName) -> Result<Option<NodeKey>, ProjectError> {
        todo!()
    }

    /// The code rows to remove, their node and file named by the tree or by a row, since a fallen row's node or item is gone.
    fn untie(
        &self,
        node: &NodeName,
        file: &NamedCodeFile,
        item: Option<&Cell>,
    ) -> Result<Asked, ProjectError> {
        todo!()
    }

    /// A render of `names` for the reader `view`, with the nodes tied to the code file `code`.
    fn render(
        &self,
        names: &[NodeName],
        view: View,
        code: Option<&NamedCodeFile>,
    ) -> Result<Asked, ProjectError> {
        todo!()
    }

    /// The parts the doc view of `names` asks the outlines for: the folder a name names, else its node, then each node tied to the code file `code`.
    fn outline(
        &self,
        names: &[NodeName],
        code: Option<&NamedCodeFile>,
    ) -> Result<Asked, ProjectError> {
        todo!()
    }

    /// The edit `op` asks for.
    fn edit(&self, op: &EditOp) -> Result<EditRequest, ProjectError> {
        todo!()
    }
}

impl Opening {
    /// The language reference on `topic`, or the index when `topic` is `None`, as this opening's std was loaded.
    #[must_use]
    pub fn reference(&self, topic: Option<&TopicWord>) -> ToolSaid {
        todo!()
    }
}

/// The outlines the layers in use keep of a project's deliverables, which the design tool's doc view prints. The project, below the layers, cannot read them itself.
pub trait Outlines {
    /// Each outline of `folder` with a section that states one of `parts`: those sections as the land writes them.
    ///
    /// # Errors
    /// The folder or a layer does not read, in its words.
    fn outlines(
        &self,
        folder: &Folder,
        parts: &BTreeSet<PartKey>,
    ) -> Result<Vec<Outlined>, FindingWords>;
}

impl Folder {
    /// The answer to `call` over this design folder, the outlines read through `outlines`. An edit, a tie or an untie writes the folder only when `may_write`, and a preview writes nothing.
    ///
    /// # Errors
    /// When a file under the folder cannot be read or written.
    pub fn answer(
        &self,
        opening: &Opening,
        call: &ToolCall,
        may_write: bool,
        outlines: &dyn Outlines,
    ) -> Result<ToolSaid, ProjectError> {
        todo!()
    }

    /// Each file of the design that does not parse, which every read of the design leaves out.
    ///
    /// # Errors
    /// When the design's settings or ties table do not read.
    pub fn left_out(&self) -> Result<Vec<PathBuf>, ProjectError> {
        todo!()
    }

    /// The answer over the files that parse.
    fn said_of_read(
        &self,
        opening: &Opening,
        call: &ToolCall,
        may_write: bool,
        outlines: &dyn Outlines,
    ) -> Result<ToolSaid, ProjectError> {
        todo!()
    }
}

impl Folder {
    /// Which nodes the change to the design of `at` from the one before it left saying what they said, and what became of the code they carry.
    fn same(
        &self,
        at: &ProjectAt<'_>,
        base: Option<&Path>,
        opening: &Opening,
    ) -> Result<ToolSaid, ProjectError> {
        todo!()
    }

    /// The design before a change, with its ties table: that of the folder `base`, or where the branch forked.
    fn before(
        &self,
        base: Option<&Path>,
        opening: &Opening,
    ) -> Result<Result<Before, crate::NoBase>, ProjectError> {
        todo!()
    }
}

/// A read's answer over `at`.
fn read_answer(at: &ProjectAt<'_>, query: &ProjectQuery) -> ToolSaid {
    todo!()
}

/// Loads the design of another folder.
fn load_design(dir: &Path, opening: &Opening) -> Result<Design, ProjectError> {
    todo!()
}

/// The command line's reader of a shape's list: one of [`Listed::ALL`]'s words.
pub(crate) fn listed_words() -> impl TypedValueParser<Value = Listed> {
    todo!()
}

/// The words of one edit, as a compare reads each candidate.
#[derive(Parser)]
#[command(no_binary_name = true)]
struct EditWords {
    #[command(subcommand)]
    edit: EditOp,
}

/// The argument the candidates' words are given in.
const CANDIDATES: &str = "candidates";

/// The word between two candidates.
const OR: &str = "--or";

impl Args for Candidates {
    fn augment_args(cmd: clap::Command) -> clap::Command {
        todo!()
    }

    fn augment_args_for_update(cmd: clap::Command) -> clap::Command {
        todo!()
    }
}

impl FromArgMatches for Candidates {
    fn from_arg_matches(matches: &ArgMatches) -> Result<Candidates, clap::Error> {
        todo!()
    }

    fn update_from_arg_matches(&mut self, matches: &ArgMatches) -> Result<(), clap::Error> {
        todo!()
    }
}

/// Words read for a place: trimmed, and refused when nothing is left or the rows file would read them as a comment.
impl std::str::FromStr for NamedPlace {
    type Err = fair_base::Unparsed;

    fn from_str(words: &str) -> Result<NamedPlace, fair_base::Unparsed> {
        todo!()
    }
}

/// The words as they were given, trimmed.
impl fair_base::Word for NamedPlace {
    fn word(&self) -> impl std::fmt::Display + '_ {
        todo!()
    }
}

impl NamedPlace {
    /// The node the words name, when they are a key, a path or a name of one.
    #[must_use]
    pub fn node(&self) -> Option<&NodeName> {
        todo!()
    }

    /// The file or folder the words name, when they are a repository path.
    #[must_use]
    pub fn path(&self) -> Option<&NamedPath> {
        todo!()
    }
}
