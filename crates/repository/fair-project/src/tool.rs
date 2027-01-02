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
use fair_ties::{CodeAt, FileAt, TieRows as _};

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
        let before = cmd.get_subcommands().count();
        let mut cmd = EditOp::augment_subcommands(cmd);
        let preview = clap::Arg::new(PREVIEW)
            .long(PREVIEW)
            .action(clap::ArgAction::SetTrue)
            .help("Print the edit's diff and write nothing");
        let names: Vec<String> = cmd
            .get_subcommands()
            .skip(before)
            .map(|sub| sub.get_name().to_owned())
            .collect();
        for name in names {
            cmd = cmd.mut_subcommand(&name, |sub| sub.arg(preview.clone()));
        }
        cmd
    }

    fn augment_subcommands_for_update(cmd: clap::Command) -> clap::Command {
        EditCall::augment_subcommands(cmd)
    }

    fn has_subcommand(name: &str) -> bool {
        EditOp::has_subcommand(name)
    }
}

impl FromArgMatches for EditCall {
    fn from_arg_matches(matches: &ArgMatches) -> Result<EditCall, clap::Error> {
        let preview = matches
            .subcommand()
            .is_some_and(|(_, sub)| sub.get_flag(PREVIEW));
        let edit = EditOp::from_arg_matches(matches)?;
        Ok(EditCall { edit, preview })
    }

    fn update_from_arg_matches(&mut self, matches: &ArgMatches) -> Result<(), clap::Error> {
        *self = EditCall::from_arg_matches(matches)?;
        Ok(())
    }
}

/// A design scope named on the command line or over MCP: a dot `.` for the design folder itself, or a dot-separated node or folder path.
#[derive(Clone, Debug, PartialEq, Eq, fair_base::SavedWord, fair_base::TextSchema)]
pub(crate) struct NamedScope(Option<NodePath>);

impl std::str::FromStr for NamedScope {
    type Err = fair_base::Unparsed;

    fn from_str(text: &str) -> Result<NamedScope, fair_base::Unparsed> {
        NodePath::scope(text.trim())
            .map(NamedScope)
            .map_err(|_| fair_base::Unparsed::new("design scope", text))
    }
}

impl fair_base::Word for NamedScope {
    fn word(&self) -> impl std::fmt::Display + '_ {
        std::fmt::from_fn(move |f| match &self.0 {
            None => f.write_str("."),
            Some(path) => std::fmt::Display::fmt(path, f),
        })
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
        if let Ok(file) = text.parse::<FileAt>() {
            return Ok(NamedCodeFile(CodeFileName::Row(file)));
        }
        if let Some((folder, path)) = text.split_once(':') {
            let folder = folder
                .parse::<NamedScope>()
                .map_err(|_| fair_base::Unparsed::new("code file", text))?;
            let path = path
                .parse::<InDeliverable>()
                .map_err(|_| fair_base::Unparsed::new("code file", text))?;
            return Ok(NamedCodeFile(CodeFileName::Folder { folder, path }));
        }
        text.parse::<RepoPath>()
            .map(|path| NamedCodeFile(CodeFileName::Path(path)))
            .map_err(|_| fair_base::Unparsed::new("code file", text))
    }
}

impl fair_base::Word for NamedCodeFile {
    fn word(&self) -> impl std::fmt::Display + '_ {
        std::fmt::from_fn(move |f| match &self.0 {
            CodeFileName::Row(file) => std::fmt::Display::fmt(file, f),
            CodeFileName::Folder { folder, path } => write!(f, "{folder}:{path}"),
            CodeFileName::Path(path) => std::fmt::Display::fmt(path, f),
        })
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
        match self.0 {
            RowChoice::Fresh => None,
            RowChoice::Key(key) => Some(key),
        }
    }
}

impl std::fmt::Debug for SettleRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SettleRow({self})")
    }
}

impl std::str::FromStr for SettleRow {
    type Err = fair_base::Unparsed;

    fn from_str(text: &str) -> Result<SettleRow, fair_base::Unparsed> {
        let trimmed = text.trim();
        if trimmed == "fresh" {
            return Ok(SettleRow(RowChoice::Fresh));
        }
        let key = trimmed.strip_prefix(NodeKey::MARK).unwrap_or(trimmed);
        key.parse::<NodeKey>()
            .map(|key| SettleRow(RowChoice::Key(key)))
            .map_err(|_| fair_base::Unparsed::new("row key in meta/ids.tsv or `fresh`", text))
    }
}

impl fair_base::Word for SettleRow {
    fn word(&self) -> impl std::fmt::Display + '_ {
        std::fmt::from_fn(move |f| match self.0 {
            RowChoice::Fresh => f.write_str("fresh"),
            RowChoice::Key(key) => std::fmt::Display::fmt(&key, f),
        })
    }
}

impl std::fmt::Debug for ToolCall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.op, f)
    }
}

impl schemars::JsonSchema for ToolCall {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        ToolOp::schema_name()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        ToolOp::json_schema(generator)
    }
}

impl Subcommand for ToolCall {
    fn augment_subcommands(cmd: clap::Command) -> clap::Command {
        ToolOp::augment_subcommands(cmd)
    }

    fn augment_subcommands_for_update(cmd: clap::Command) -> clap::Command {
        ToolOp::augment_subcommands_for_update(cmd)
    }

    fn has_subcommand(name: &str) -> bool {
        ToolOp::has_subcommand(name)
    }
}

impl FromArgMatches for ToolCall {
    fn from_arg_matches(matches: &ArgMatches) -> Result<ToolCall, clap::Error> {
        ToolOp::from_arg_matches(matches).map(|op| ToolCall { op })
    }

    fn update_from_arg_matches(&mut self, matches: &ArgMatches) -> Result<(), clap::Error> {
        self.op.update_from_arg_matches(matches)
    }
}

/// Builds [`ProverLimits`] from optional CLI/MCP limit overrides.
const fn prover_limits(
    work_limit: Option<NonZeroU64>,
    timeline_limit: Option<NonZeroUsize>,
) -> ProverLimits {
    let limits = ProverLimits::defaults();
    let limits = match work_limit {
        Some(budget) => limits.with_work_budget(budget),
        None => limits,
    };
    match timeline_limit {
        Some(points) => limits.with_timeline_points(points),
        None => limits,
    }
}

/// The refusal of `words`, which name no `wanted`.
pub(crate) fn no_such(text: &str, wanted: Wanted) -> ProjectError {
    ProjectError(ProjectFailed::NoSuch {
        words: text.to_owned(),
        wanted,
    })
}

impl ProjectAt<'_> {
    /// What `op`'s words ask, read once over the design: each node, folder and file a name or a path of it, so a word that names nothing is refused here.
    ///
    /// # Errors
    /// [`ProjectError::NoSuch`] where a word names no node, folder or file of the project.
    fn read(&self, op: &ToolOp, opening: &Opening) -> Result<Asked, ProjectError> {
        let design = |query: Query| Asked::Read(ProjectQuery::Design(query));
        Ok(match op {
            ToolOp::Show { node } => design(Query::Show(self.node(node)?)),
            ToolOp::Refs { node } => design(Query::Refs(self.node(node)?)),
            ToolOp::Grants { component } => design(Query::Grants(self.node(component)?)),
            ToolOp::Explain {
                rule,
                work_limit,
                timeline_limit,
            } => design(Query::Explain {
                rule: self.node(rule)?,
                limits: prover_limits(*work_limit, *timeline_limit),
            }),
            ToolOp::Profile {
                filter,
                top,
                all,
                undecided,
                min_ms,
                work_limit,
                timeline_limit,
            } => design(Query::Profile {
                filter: filter.clone(),
                top: *top,
                all: *all,
                undecided: *undecided,
                min_ms: *min_ms,
                limits: prover_limits(*work_limit, *timeline_limit),
            }),
            ToolOp::Interface { folder } => design(Query::Interface {
                folders: vec![self.folder(folder)?],
                shown: Exports::Heads,
            }),
            ToolOp::Shape { scope, list } => design(Query::Shape {
                region: self.region_of(scope.as_ref())?,
                list: *list,
            }),
            ToolOp::Untyped { list } => design(Query::Untyped { list: *list }),
            ToolOp::Costs { scope } => Asked::Costs(self.region_of(scope.as_ref())?),
            ToolOp::Diff { after } => design(Query::Diff(load_design(after, opening)?)),
            ToolOp::Same { base } => Asked::Same(base.clone()),
            ToolOp::Poke { words } => Asked::Poke(words.clone()),
            ToolOp::Open => design(Query::Open),
            ToolOp::Ties { node } => Asked::Read(ProjectQuery::Ties(self.key(node)?)),
            ToolOp::Facts { node } => Asked::Read(ProjectQuery::Facts(self.key(node)?)),
            ToolOp::Trace { node } => Asked::Read(ProjectQuery::Trace(self.key(node)?)),
            ToolOp::CodeTies { file, item } => {
                Asked::Read(ProjectQuery::CodeTies(self.code_at(file, item.as_ref())?))
            }
            ToolOp::Tie { words } => Asked::Tie(words.clone()),
            ToolOp::Confirm { words } => Asked::Confirm(words.clone()),
            ToolOp::Stale => Asked::Stale,
            ToolOp::Untie { node, file, item } => self.untie(node, file, item.as_ref())?,
            ToolOp::Render { names, view, code } => {
                let view = match view {
                    ViewName::Design => View::Design,
                    ViewName::Annotated => View::Annotated,
                    ViewName::Tile => View::Tile,
                    ViewName::Doc => return self.outline(names, code.as_ref()),
                };
                self.render(names, view, code.as_ref())?
            }
            ToolOp::Review { names, base, code } => {
                let folder = Folder::read(base, opening)?;
                let before = folder.at()?;
                let view = View::Review {
                    before: before.design().clone(),
                    notes: before.notes(),
                };
                self.render(names, view, code.as_ref())?
            }
            ToolOp::RenderInterface { folders } => design(Query::Interface {
                folders: (folders.iter().map(|folder| self.folder(folder)))
                    .collect::<Result<_, _>>()?,
                shown: Exports::View,
            }),
            ToolOp::Reach { edit, base } => Asked::Reach {
                edit: edit.as_ref().map(|edit| self.edit(edit)).transpose()?,
                base: base.clone(),
            },
            ToolOp::Compare { candidates } => Asked::Compare(
                (candidates.0.iter())
                    .map(|edit| self.edit(edit))
                    .collect::<Result<_, _>>()?,
            ),
            ToolOp::Reference { topic } => Asked::Reference(topic.clone()),
            ToolOp::Edit(EditCall { edit, preview }) => Asked::Edit {
                request: self.edit(edit)?,
                preview: *preview,
            },
        })
    }

    /// The node `name` names, refused where it names none.
    fn node(&self, name: &NodeName) -> Result<NodeName, ProjectError> {
        self.design
            .resolve(name)
            .map_err(|_| no_such(&name.to_string(), Wanted::Node))?;
        Ok(name.clone())
    }

    /// The key of the node `name` names, for the project's own reads, which resolve nothing again.
    pub(crate) fn key(&self, name: &NodeName) -> Result<NodeKey, ProjectError> {
        self.design
            .resolve(name)
            .map_err(|_| no_such(&name.to_string(), Wanted::Node))
    }

    /// The folder `scope` names.
    fn folder(&self, scope: &NamedScope) -> Result<FolderPath, ProjectError> {
        let words = scope.to_string();
        (self.design.folder(&words)).map_err(|_| no_such(&words, Wanted::Folder))
    }

    /// The region `scope` names, or `None` for a dot, the top folder, which here is the whole design.
    fn region(&self, scope: &NamedScope) -> Result<Option<Region>, ProjectError> {
        let words = scope.to_string();
        let region = (self.design.region(&words)).map_err(|_| no_such(&words, Wanted::Region))?;
        Ok((!region.is_whole()).then_some(region))
    }

    /// The region `scope` names, or `None` for the whole design, which no scope names too.
    fn region_of(&self, scope: Option<&NamedScope>) -> Result<Option<Region>, ProjectError> {
        scope.map_or(Ok(None), |scope| self.region(scope))
    }

    /// The file of a deliverable whose places are code files that `file`
    /// names: as a row writes it, by a folder that declares the deliverable
    /// before its path, or by its path in the repository. A file neither the
    /// tree holds nor a row names is refused.
    pub(crate) fn file_at(&self, file: &NamedCodeFile) -> Result<FileAt, ProjectError> {
        let none = || no_such(&file.to_string(), Wanted::CodeFile);
        let at = match &file.0 {
            CodeFileName::Row(file) => file.clone(),
            CodeFileName::Folder { folder, path } => {
                let found = self
                    .folder(folder)
                    .ok()
                    .and_then(|folder| self.design.deliverables().on::<CodeFolder>(&folder))
                    .or_else(|| {
                        let name: NodeName = folder.to_string().parse().ok()?;
                        let key = self.design.resolve(&name).ok()?;
                        self.design.deliverables().shipping_key::<CodeFolder>(&key)
                    });
                found
                    .map(|deliverable| FileAt {
                        deliverable: *deliverable.key(),
                        path: path.clone(),
                    })
                    .ok_or_else(none)?
            }
            CodeFileName::Path(path) => FileAt::of(self.code, path).ok_or_else(none)?,
        };
        let whole = CodeAt {
            file: at,
            item: None,
        };
        if self.holds(&whole)? {
            Ok(whole.file)
        } else {
            Err(none())
        }
    }

    /// The item `item` of the code file `file` names, or the whole file.
    fn code_at(&self, file: &NamedCodeFile, item: Option<&Cell>) -> Result<CodeAt, ProjectError> {
        let at = CodeAt {
            file: self.file_at(file)?,
            item: item.cloned(),
        };
        match item {
            Some(item) if !self.holds(&at)? => Err(no_such(&item.to_string(), Wanted::CodeItem)),
            _ => Ok(at),
        }
    }

    /// Whether `at` is code the tree holds, or that a row of the ties table names.
    fn holds(&self, at: &CodeAt) -> Result<bool, ProjectError> {
        let deliverable = (self.code.iter()).find(|code| code.key == at.file.deliverable);
        let Some(path) = deliverable.map(|code| at.file.path.under(&code.dir)) else {
            return Ok(false);
        };
        let is_there = match &at.item {
            None => self.files().is_file(&path)?,
            Some(item) => (self.reading.read(&path)?).is_some_and(|file| file.find(item).is_some()),
        };
        Ok(is_there || self.ties_in(&at.file)?.of_code(at).next().is_some())
    }

    /// The key of a node the design no longer holds, by which rows of the ties table still name it.
    fn gone_key(&self, name: &NodeName) -> Option<NodeKey> {
        let words = name.to_string();
        let key = words.strip_prefix(NodeKey::MARK).unwrap_or(&words);
        let key = key.parse::<NodeKey>().ok()?;
        self.ties.of_node(key).next().map(|_| key)
    }

    /// The code rows to remove, their node and file named by the tree or by a row, since a fallen row's node or item is gone.
    fn untie(
        &self,
        node: &NodeName,
        file: &NamedCodeFile,
        item: Option<&Cell>,
    ) -> Result<Asked, ProjectError> {
        let node = match self.key(node) {
            Ok(key) => key,
            Err(why) => self.gone_key(node).ok_or(why)?,
        };
        Ok(Asked::Untie {
            node,
            file: self.file_at(file)?,
            item: item.cloned(),
        })
    }

    /// A render of `names` for the reader `view`, with the nodes tied to the code file `code`.
    fn render(
        &self,
        names: &[NodeName],
        view: View,
        code: Option<&NamedCodeFile>,
    ) -> Result<Asked, ProjectError> {
        Ok(Asked::Read(match code {
            Some(file) => ProjectQuery::RenderCode {
                nodes: (names.iter().map(|name| self.key(name))).collect::<Result<_, _>>()?,
                view,
                file: self.file_at(file)?,
            },
            None => ProjectQuery::Design(Query::Render {
                nodes: (names.iter().map(|name| self.node(name))).collect::<Result<_, _>>()?,
                view,
            }),
        }))
    }

    /// The parts the doc view of `names` asks the outlines for: the folder a name names, else its node, then each node tied to the code file `code`.
    fn outline(
        &self,
        names: &[NodeName],
        code: Option<&NamedCodeFile>,
    ) -> Result<Asked, ProjectError> {
        let mut parts = Vec::new();
        for name in names {
            let words = name.to_string();
            let part = match self.design.folder(&words) {
                Ok(folder) => PartKey::Folder(folder),
                Err(_) => PartKey::Section(
                    (self.design.resolve(name)).map_err(|_| no_such(&words, Wanted::Region))?,
                ),
            };
            parts.push((part, words));
        }
        if let Some(file) = code {
            let whole = CodeAt {
                file: self.file_at(file)?,
                item: None,
            };
            for tie in self.code_rows(&whole)? {
                let part = PartKey::Section(tie.row.node.key);
                if !parts.iter().any(|(asked, _)| *asked == part) {
                    parts.push((
                        part,
                        self.design.shown(tie.row.node.key).cited().to_string(),
                    ));
                }
            }
        }
        Ok(Asked::Outline(parts))
    }

    /// The edit `op` asks for.
    fn edit(&self, op: &EditOp) -> Result<EditRequest, ProjectError> {
        Ok(match op {
            EditOp::Resolve { node, value } => EditRequest::Resolve {
                hole: self.node(node)?,
                value: value.clone(),
            },
            EditOp::Set { node, value } => EditRequest::Set {
                node: self.node(node)?,
                value: value.clone(),
            },
            EditOp::Rename { node, to } => EditRequest::Rename {
                node: self.node(node)?,
                to: to.clone(),
            },
            EditOp::Move { node, to } => EditRequest::Move {
                node: self.node(node)?,
                to: to.clone(),
            },
            EditOp::SplitFile { section, to } => EditRequest::SplitFile {
                section: self.node(section)?,
                to: to.clone(),
            },
            EditOp::SplitAt { section, at, name } => EditRequest::SplitAt {
                section: self.node(section)?,
                at: self.node(at)?,
                name: name.clone(),
            },
            EditOp::MergeFiles { from, into } => EditRequest::MergeFiles {
                from: from.clone(),
                into: into.clone(),
            },
            EditOp::MergeSections { from, into } => EditRequest::MergeSections {
                from: self.node(from)?,
                into: self.node(into)?,
            },
            EditOp::Export { node } => EditRequest::Export(self.node(node)?),
            EditOp::Unexport { node } => EditRequest::Unexport(self.node(node)?),
            EditOp::Add { node, member } => EditRequest::Add {
                node: self.node(node)?,
                member: member.clone(),
            },
            EditOp::Settle { node, row } => {
                let (file, line) = self.design.doubted(node)?;
                EditRequest::Settle {
                    file,
                    line,
                    row: row.key(),
                }
            }
        })
    }
}

impl Opening {
    /// The language reference on `topic`, or the index when `topic` is `None`, as this opening's std was loaded.
    #[must_use]
    pub fn reference(&self, topic: Option<&TopicWord>) -> ToolSaid {
        let std = self.std();
        match std.topic(topic) {
            Ok(topic) => ToolSaid::reference(std.reference(&topic)),
            Err(why) => ToolRefused::from(why).into(),
        }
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
        let said = self.said_of_read(opening, call, may_write, outlines)?;
        Ok(said.without(self.left_out()?))
    }

    /// Each file of the design that does not parse, which every read of the design leaves out.
    ///
    /// # Errors
    /// When the design's settings or ties table do not read.
    pub fn left_out(&self) -> Result<Vec<PathBuf>, ProjectError> {
        let at = self.at()?;
        let unread = at.design().unread().iter();
        Ok(unread.map(|file| self.dir.join(file.to_string())).collect())
    }

    /// The answer over the files that parse.
    fn said_of_read(
        &self,
        opening: &Opening,
        call: &ToolCall,
        may_write: bool,
        outlines: &dyn Outlines,
    ) -> Result<ToolSaid, ProjectError> {
        let at = self.at()?;
        let asked = match at.read(&call.op, opening) {
            Ok(asked) => asked,
            Err(why) => return Ok(ToolRefused::from(why).into()),
        };
        let design = at.design().clone();
        let reached = |request: &EditRequest| match design.edit(request) {
            Ok(edit) => {
                let reach = at.reach(&design, edit.after());
                ToolSaid::reached(Overlay::of_edit(&edit, reach))
            }
            Err(why) => ToolRefused::from(why).into(),
        };
        let retied = |retied: Retied| -> Result<ToolSaid, ProjectError> {
            Ok(match retied {
                Ok((changed, writes)) => {
                    if !writes.is_empty() {
                        self.write(&writes)?;
                    }
                    ToolSaid::tied(changed)
                }
                Err(why) => ToolRefused::untied(why).into(),
            })
        };
        Ok(match asked {
            Asked::Read(query) => read_answer(&at, &query),
            Asked::Tie(_) | Asked::Untie { .. } | Asked::Confirm(_) if !may_write => {
                ToolRefused::NO_TIES.into()
            }
            Asked::Tie(source) => retied(at.tie_rows(&source)?)?,
            Asked::Untie { node, file, item } => {
                retied(at.untie_rows(node, &file, item.as_ref())?)?
            }
            Asked::Confirm(words) => match at.confirm(&words)? {
                Ok((confirmed, table)) => {
                    self.write(&DesignWrites::of_tables(None, Some(table)))?;
                    ToolSaid::confirmed(confirmed)
                }
                Err(why) => ToolRefused::untied(why).into(),
            },
            Asked::Stale => match at.stale()? {
                Ok(stale) => ToolSaid::stale(stale),
                Err(why) => ToolRefused::uncompared(why).into(),
            },
            Asked::Edit { request, preview } => match design.edit(&request) {
                Ok(edit) => {
                    if !preview && !may_write {
                        return Ok(ToolRefused::NO_EDITS.into());
                    }
                    let write = edit.checked() && !preview;
                    if write {
                        self.write(&DesignWrites::from(edit.change().clone()))?;
                    }
                    ToolSaid::edited(edit.summary(), write.then(|| self.dir.clone()), preview)
                }
                Err(why) => ToolRefused::from(why).into(),
            },
            Asked::Reach {
                edit: Some(request),
                ..
            } => reached(&request),
            Asked::Same(base) => self.same(&at, base.as_deref(), opening)?,
            Asked::Poke(words) => self.poke(&at, &words, opening)?,
            Asked::Reach { edit: None, base } => {
                let before = match self.before(base.as_deref(), opening)? {
                    Ok(before) => before,
                    Err(why) => return Ok(ToolRefused::no_base(why).into()),
                };
                let before = before.design;
                let reach = at.reach(&before, &design);
                ToolSaid::reached(Overlay::of_designs(before.compared(&design), reach))
            }
            Asked::Compare(candidates) => ToolSaid::compared(
                (candidates.iter())
                    .map(|candidate| {
                        let edit = design.edit(candidate)?;
                        let reach = at.reach(&design, edit.after());
                        Ok(Overlay::of_edit(&edit, reach))
                    })
                    .collect(),
            ),
            Asked::Reference(topic) => opening.reference(topic.as_ref()),
            Asked::Costs(region) => ToolSaid::costs(design.costs(region.as_ref())),
            Asked::Outline(asked) => {
                let parts = asked.iter().map(|(part, _)| part.clone()).collect();
                match outlines.outlines(self, &parts) {
                    Ok(outlines) => {
                        let unstated = (asked.into_iter())
                            .filter(|(part, _)| !outlines.iter().any(|o| o.states.contains(part)))
                            .map(|(_, named)| named)
                            .collect();
                        let answer = ProjectAnswer::Outlines { outlines, unstated };
                        ToolSaid::read(answer, Vec::new())
                    }
                    Err(why) => ToolRefused::outline(why).into(),
                }
            }
        })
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
        Ok(match self.before(base, opening)? {
            Err(why) => ToolRefused::no_base(why).into(),
            Ok(before) => match at.design().sameness(&before.design) {
                Ok(nodes) => ToolSaid::same(at.same_said(&nodes, &before)?),
                Err(why) => ToolRefused::from(why).into(),
            },
        })
    }

    /// The design before a change, with its ties table: that of the folder `base`, or where the branch forked.
    pub(crate) fn before(
        &self,
        base: Option<&Path>,
        opening: &Opening,
    ) -> Result<Result<Before, crate::NoBase>, ProjectError> {
        match base {
            Some(base) => {
                let folder = Folder::read(base, opening)?;
                let at = folder.at()?;
                Ok(Ok(Before {
                    design: at.design().clone(),
                    ties: at.ties().clone(),
                }))
            }
            None => self.fork_before(opening),
        }
    }
}

/// A read's answer over `at`.
fn read_answer(at: &ProjectAt<'_>, query: &ProjectQuery) -> ToolSaid {
    match at.ask(query) {
        Ok(answer) => {
            let unfound = answer.unfound().to_vec();
            ToolSaid::read(answer, unfound)
        }
        Err(why) => ToolRefused::from(why).into(),
    }
}

/// Loads the design of another folder.
fn load_design(dir: &Path, opening: &Opening) -> Result<Design, ProjectError> {
    let folder = Folder::read(dir, opening)?;
    Ok(folder.at()?.design().clone())
}

/// The command line's reader of a shape's list: one of [`Listed::ALL`]'s words.
pub(crate) fn listed_words() -> impl TypedValueParser<Value = Listed> {
    let words: Vec<&'static str> = Listed::ALL.iter().map(|listed| listed.name()).collect();
    PossibleValuesParser::new(words).try_map(|word| word.parse::<Listed>())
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
        cmd.arg(
            clap::Arg::new(CANDIDATES)
                .value_name("EDIT [--or EDIT]...")
                .help("The candidate edits, each after the first behind --or")
                .required(true)
                .num_args(1..)
                .trailing_var_arg(true)
                .allow_hyphen_values(true),
        )
    }

    fn augment_args_for_update(cmd: clap::Command) -> clap::Command {
        Candidates::augment_args(cmd)
    }
}

impl FromArgMatches for Candidates {
    fn from_arg_matches(matches: &ArgMatches) -> Result<Candidates, clap::Error> {
        let words: Vec<&String> = matches.get_many(CANDIDATES).into_iter().flatten().collect();
        (words.split(|word| *word == OR))
            .map(|words| EditWords::try_parse_from(words).map(|w| w.edit))
            .collect::<Result<_, _>>()
            .map(Candidates)
    }

    fn update_from_arg_matches(&mut self, matches: &ArgMatches) -> Result<(), clap::Error> {
        *self = Candidates::from_arg_matches(matches)?;
        Ok(())
    }
}

/// Words read for a place: trimmed, and refused when nothing is left or the rows file would read them as a comment.
impl std::str::FromStr for NamedPlace {
    type Err = fair_base::Unparsed;

    fn from_str(words: &str) -> Result<NamedPlace, fair_base::Unparsed> {
        let words = words.trim();
        if words.is_empty() || words.starts_with(NamedPlace::COMMENT) {
            return Err(fair_base::Unparsed::new("place", words));
        }
        Ok(NamedPlace {
            words: words.to_owned(),
            node: words.parse().ok(),
            path: NamedPath::written(words).ok(),
        })
    }
}

/// The words as they were given, trimmed.
impl fair_base::Word for NamedPlace {
    fn word(&self) -> impl std::fmt::Display + '_ {
        self.words.as_str()
    }
}

impl NamedPlace {
    /// The node the words name, when they are a key, a path or a name of one.
    #[must_use]
    pub fn node(&self) -> Option<&NodeName> {
        self.node.as_ref()
    }

    /// The file or folder the words name, when they are a repository path.
    #[must_use]
    pub fn path(&self) -> Option<&NamedPath> {
        self.path.as_ref()
    }
}
