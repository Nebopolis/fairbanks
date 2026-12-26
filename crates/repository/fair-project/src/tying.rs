//! The design tool's writes of the ties table: code rows named by node, file and item, added all or none, or removed, and what the tool prints of each.

use std::collections::{BTreeMap, BTreeSet};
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
        match self {
            CodeRoleName::Carries => CodeRole::CARRIES,
            CodeRoleName::Places => CodeRole::PLACES,
            CodeRoleName::Tests => CodeRole::TESTS,
        }
    }
}

/// `tie`'s role where none is given.
const fn default_role() -> CodeRoleName {
    CodeRoleName::Carries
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
        let cells: Vec<&str> = line.split('\t').map(str::trim).collect();
        let &[node, file, ref rest @ ..] = cells.as_slice() else {
            return Err(BadRow::Cells);
        };
        if rest.len() > 2 {
            return Err(BadRow::Cells);
        }
        let item = match rest.first().copied() {
            None | Some("") => None,
            Some(item) => Some(item.parse().map_err(BadRow::Word)?),
        };
        let role = match rest.get(1).copied() {
            None | Some("") => default_role(),
            Some(role) => CodeRoleName::from_str(role, false)
                .map_err(|_| BadRow::Word(Unparsed::new("code role", role)))?,
        };
        Ok(TieWords {
            node: node.parse().map_err(BadRow::Word)?,
            file: file.parse().map_err(BadRow::Word)?,
            item,
            role,
        })
    }
}

/// A rows file's text.
struct RowsText(String);

impl Format for RowsText {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<RowsText, Fault> {
        Ok(RowsText(raw.text()?.to_owned()))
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
        match self {
            BadRow::Cells => f.write_str(
                "a row is a node, a file, an optional item and an optional role, split by tabs",
            ),
            BadRow::Listed => f.write_str(
                "a line is a node, an optional file and an optional item, split by tabs",
            ),
            BadRow::Unrecorded(why) => why.fmt(f),
            BadRow::Word(why) => why.fmt(f),
            BadRow::Named(why) => why.fmt(f),
            BadRow::Fallen(why) => why.fmt(f),
            BadRow::NoItem { item, file, near } => {
                write!(f, "`{file}` has no item `{item}`")?;
                if near.is_empty() {
                    f.write_str(", and no item of a near name")
                } else {
                    write!(f, "; near: {}", near.join(", "))
                }
            }
        }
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
        match self {
            TieRefused::Neither => {
                f.write_str("give a node and a file, or --from FILE; nothing was written")
            }
            TieRefused::NoRows => f.write_str("the input holds no row, so nothing was written"),
            TieRefused::Row(why) => write!(f, "{why}\nnothing was written"),
            TieRefused::Lines(lines) => {
                let (count, end) = (lines.len(), if lines.len() == 1 { "" } else { "s" });
                write!(f, "refused: {count} bad line{end}, and nothing was written")?;
                lines
                    .iter()
                    .try_for_each(|(line, why)| write!(f, "\nline {line}: {why}"))
            }
            TieRefused::Unheld { node, file, item } => {
                write!(f, "no row ties `{node}` to `{file}`")?;
                if let Some(item) = item {
                    write!(f, " `{item}`")?;
                }
                f.write_str(", so nothing was removed")
            }
            TieRefused::Unrecorded(why) => write!(f, "{why}, so nothing was recorded"),
        }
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
        write!(f, "{} {} {}", self.node, self.role.word(), self.file)?;
        match &self.item {
            Some(item) => write!(f, " {item}"),
            None => Ok(()),
        }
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
        for row in &self.wrote {
            writeln!(f, "wrote {row}")?;
        }
        for row in &self.already_there {
            writeln!(f, "already there, so not written: {row}")?;
        }
        for row in &self.removed {
            writeln!(f, "removed {row}")?;
        }
        for Crowded { node, files } in &self.crowded {
            writeln!(
                f,
                "warning: {node} has carries rows to {files} files; a tie says that a change of the node needs a change of that item"
            )?;
        }
        Ok(())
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
        let rows: Vec<(usize, Result<TieWords, BadRow>)> =
            match (&asked.from, &asked.node, &asked.file) {
                (Some(path), _, _) => (rows_text(path)?.lines().enumerate())
                    .filter(|(_, line)| !line.trim().is_empty())
                    .map(|(at, line)| (at + 1, line.parse()))
                    .collect(),
                (None, Some(node), Some(file)) => vec![(
                    1,
                    Ok(TieWords {
                        node: node.clone(),
                        file: file.clone(),
                        item: asked.item.clone(),
                        role: asked.role,
                    }),
                )],
                (None, _, _) => return Ok(Err(TieRefused::Neither)),
            };
        if rows.is_empty() {
            return Ok(Err(TieRefused::NoRows));
        }
        let mut editing = self.editing();
        let mut changed = TiesChanged::default();
        let mut written: BTreeSet<NodeKey> = BTreeSet::new();
        let mut bad = Vec::new();
        let mut new_items = BTreeSet::new();
        for (line, words) in rows {
            let (node, at, tie) = match words.and_then(|words| self.row_of(&words)) {
                Ok(read) => read,
                Err(why) => {
                    bad.push((line, why));
                    continue;
                }
            };
            let held = (editing.of_node(node)).any(|(held, _)| held.node_link() == tie.node_link());
            let named = self.named_row(node, &tie, &at.file);
            let item = TiedItem::of(&tie);
            // A row already there is only checked, so its recorder and reason stay.
            let stands = if held {
                self.editing().tie(tie)?
            } else {
                editing.tie(tie)?
            };
            match stands {
                Ok(()) if held => changed.already_there.push(named),
                Ok(()) => {
                    written.insert(node);
                    new_items.extend(item);
                    changed.wrote.push(named);
                }
                Err(why) => bad.push((line, self.fallen_row(&at, why)?)),
            }
        }
        if !bad.is_empty() {
            return Ok(Err(match (&asked.from, bad.pop()) {
                (None, Some((_, why))) => TieRefused::Row(why),
                (_, last) => {
                    bad.extend(last);
                    TieRefused::Lines(bad)
                }
            }));
        }
        let carries = TieRole::code(CodeRole::CARRIES);
        for node in written {
            let files: BTreeSet<&FileAt> = (editing.of_node(node))
                .filter(|(tie, _)| tie.role() == carries)
                .filter_map(|(tie, _)| tie.file())
                .collect();
            if files.len() > MOST_FILES {
                changed.crowded.push(Crowded {
                    node: self.design().shown(node).to_string(),
                    files: files.len(),
                });
            }
        }
        editing.restamp_same(&BTreeMap::new(), self.ties);
        let table = editing.table();
        let confirmed = self.reconfirmed(table.as_ref().unwrap_or(self.ties), &new_items)?;
        Ok(Ok((changed, DesignWrites::of_tables(table, confirmed))))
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
        let code = [CodeRole::CARRIES, CodeRole::PLACES, CodeRole::TESTS].map(TieRole::code);
        let held: Vec<&Tie> = (self.ties().of_node(node))
            .map(|(tie, _)| tie)
            .filter(|tie| code.contains(&tie.role()) && tie.file() == Some(file))
            .filter(|tie| item.is_none_or(|item| tie.item() == Some(item)))
            .collect();
        if held.is_empty() {
            return Ok(Err(TieRefused::Unheld {
                node: self.design().shown(node).to_string(),
                file: self.shown_file(file),
                item: item.cloned(),
            }));
        }
        let mut editing = self.editing();
        let mut changed = TiesChanged::default();
        for tie in held {
            if editing.untie(tie) {
                changed.removed.push(self.named_row(node, tie, file));
            }
        }
        let table = editing.table();
        let confirmed = self.reconfirmed(table.as_ref().unwrap_or(self.ties), &BTreeSet::new())?;
        Ok(Ok((changed, DesignWrites::of_tables(table, confirmed))))
    }

    /// The node, place and row `words` name, a worker's row with no reason.
    fn row_of(&self, words: &TieWords) -> Result<(NodeKey, CodeAt, Tie), BadRow> {
        let node = self.key(&words.node).map_err(BadRow::Named)?;
        let file = self.file_at(&words.file).map_err(BadRow::Named)?;
        let at = CodeAt {
            file,
            item: words.item.clone(),
        };
        let tie = Tie::code(node, words.role.role(), at.clone(), Recorder::Worker, None);
        Ok((node, at, tie))
    }

    /// Why the row at `at` fell, with the near item names where its file lacks its item.
    fn fallen_row(&self, at: &CodeAt, why: Fallen) -> Result<BadRow, ProjectError> {
        let deliverable = (self.code.iter()).find(|code| code.key == at.file.deliverable);
        let (Some(item), Some(deliverable)) = (&at.item, deliverable) else {
            return Ok(BadRow::Fallen(why));
        };
        let Some(read) = self.reading().read(&at.file.path.under(&deliverable.dir))? else {
            return Ok(BadRow::Fallen(why));
        };
        if read.find(item).is_some() {
            return Ok(BadRow::Fallen(why));
        }
        let names: Vec<String> = (read.items().into_iter())
            .flat_map(CodeItems::every)
            .filter(|found| !found.macro_generated())
            .filter_map(|found| Some(found.symbol()?.word().to_string()))
            .collect();
        Ok(BadRow::NoItem {
            item: item.clone(),
            file: self.shown_file(&at.file),
            near: near_names(item.as_str(), &names),
        })
    }

    fn named_row(&self, node: NodeKey, tie: &Tie, file: &FileAt) -> NamedRow {
        NamedRow {
            node: self.design().shown(node).to_string(),
            role: tie.role(),
            file: self.shown_file(file),
            item: tie.item().cloned(),
        }
    }

    /// `file` by its path in the repository, or as a row writes it where no deliverable's folder holds it.
    pub(crate) fn shown_file(&self, file: &FileAt) -> String {
        (self.file_path(file)).map_or_else(|| file.word().to_string(), |path| path.to_string())
    }

    /// The path of `file` in the repository, where a deliverable's folder holds it.
    pub(crate) fn file_path(&self, file: &FileAt) -> Option<RepoPath> {
        let code = (self.code.iter()).find(|code| code.key == file.deliverable)?;
        Some(file.path.under(&code.dir))
    }
}

/// The text of the rows file at `path`.
pub(crate) fn rows_text(path: &Path) -> Result<String, ProjectError> {
    let read = if path.as_os_str() == STDIN {
        fair_os::Stdin::read::<RowsText>().map(Some)
    } else {
        Disk::read::<RowsText>(path).map(|held| held.present().transpose())
    };
    let missing = || io(path, &std::io::ErrorKind::NotFound.into());
    let text = read.map_err(|err| io(path, &err))?.ok_or_else(missing)?;
    text.map(|text| text.0)
        .map_err(|_| io(path, &std::io::ErrorKind::InvalidData.into()))
}

/// The names of `names` nearest `item`: by edit distance, else those that share its last step.
fn near_names(item: &str, names: &[String]) -> Vec<String> {
    let all: Vec<usize> = (0..names.len()).collect();
    let mut near = fair_base::closest(item, &all, |at| names.get(at).map_or("", String::as_str));
    if near.is_empty() {
        let last = |name: &str| name.rsplit("::").next().unwrap_or(name).to_lowercase();
        let wanted = last(item);
        near = (all.into_iter())
            .filter(|at| {
                names.get(*at).is_some_and(|name| {
                    let held = last(name);
                    held.contains(&wanted) || wanted.contains(&held)
                })
            })
            .collect();
    }
    (near.into_iter().take(NEAR))
        .filter_map(|at| Some(format!("`{}`", names.get(at)?)))
        .collect()
}
