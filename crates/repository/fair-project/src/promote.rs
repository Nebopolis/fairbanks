//! `scratch promote`: named nodes of a scratch space taken into a project's
//! design, as text of the target's own, previewed or written.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fair_base::{
    DesignPath, FileWrites, FilesAs as _, FilesWrite as _, MemoryFiles, Name, NodeKey, RepoDir,
    RepoPath, Word as _,
};
use fair_form::{Format, Json};
use fair_git::Git;
use fair_lang::{Design, DesignText, Edit, NodeName, Taken, WrittenText};
use fair_ties::{
    CodeAt, CodeRole, ConfirmedTable, FileAt, Tie, TieRole, TieRows as _, TiedItem, TiesTable,
};
use serde::Deserialize;

use crate::error::GitResult as _;
use crate::folder::DesignWrites;
use crate::read::{DesignRead, Facts, Revision};
use crate::said::Overlay;
use crate::scratch::{CODE, ScratchRefused, Text, alias_of, text_of};
use crate::{Folder, Opening, ProjectAt, ProjectError, ProjectReach};

/// What to promote.
#[derive(Clone, Copy, Debug)]
pub struct Promoting<'a> {
    /// A folder of the scratch space.
    pub space: &'a Path,
    /// The nodes, each by its name in the space's design.
    pub nodes: &'a [NodeName],
    /// A folder of the project that takes them, whose design is `design` in it.
    pub into: &'a Path,
    /// The file that takes them, under the project's design folder.
    pub file: &'a str,
    /// Whether the project's working tree takes them; else nothing is written.
    pub write: bool,
}

/// What a promote does, which prints as its preview or as what it wrote.
#[expect(
    missing_debug_implementations,
    reason = "what an edit found prints, and has no other form"
)]
pub struct Promoted {
    /// Whether the project's check lets it be written, which an error it adds does not.
    pub stands: bool,
    written: bool,
    file: PathBuf,
    diff: String,
    said: Overlay,
    ties: Vec<String>,
    left_out: Vec<String>,
    outputs: Vec<String>,
}

impl fmt::Display for Promoted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let file = self.file.display();
        match (self.written, self.stands) {
            (true, _) => writeln!(f, "wrote {file}, and committed nothing")?,
            (false, true) => writeln!(f, "would write {file}; nothing is written without --write")?,
            (false, false) => writeln!(f, "would not write {file}: it adds an error")?,
        }
        writeln!(f, "{}", self.diff.trim_end())?;
        writeln!(f, "{}", self.said)?;
        writeln!(
            f,
            "these findings are the design's; `check design` there also checks its ties and its code"
        )?;
        for tie in &self.ties {
            writeln!(f, "brings tie {tie}")?;
        }
        for tie in &self.left_out {
            writeln!(f, "leaves out tie {tie}")?;
        }
        if self.outputs.is_empty() {
            writeln!(
                f,
                "a host working on all deliverables would then write nothing"
            )?;
        } else {
            writeln!(f, "a host working on all deliverables would then write:")?;
            for output in &self.outputs {
                writeln!(f, "  {output}")?;
            }
        }
        Ok(())
    }
}

/// `text` read as the form `F`, as a file of it is.
fn read_text<F: Format>(text: String) -> Result<F, ProjectError> {
    let path = fair_base::fixed!(RepoPath, "read");
    let unread = || crate::error::io(Path::new("read"), &std::io::ErrorKind::InvalidData.into());
    let mut writes = FileWrites::new();
    writes
        .write(path.clone(), &Text(text))
        .map_err(ProjectError::from)?;
    let files = MemoryFiles::new()
        .write_files(&writes)
        .map_err(ProjectError::from)?;
    let read = files.read_as::<F>(&path).map_err(|_| unread())?;
    match read.present() {
        Ok(Some(read)) => Ok(read),
        Ok(None) | Err(_) => Err(unread()),
    }
}

/// A design's map, as far as a promote reads it.
#[derive(Deserialize)]
struct Map {
    files: Vec<MapFile>,
    nodes: Vec<MapNode>,
}

#[derive(Deserialize)]
struct MapFile {
    path: String,
    text: String,
    names: Vec<MapName>,
}

#[derive(Deserialize)]
struct MapName {
    start: usize,
    end: usize,
    node: Option<String>,
    #[serde(default)]
    declares: bool,
}

#[derive(Deserialize)]
struct MapNode {
    key: String,
    name: String,
    kind: String,
    file: String,
    start: usize,
    end: usize,
    parent: Option<String>,
}

impl Map {
    /// The map of `design`, read back from the form it is written in.
    fn of(design: &Design) -> Result<Map, ProjectError> {
        let json = Json(design.map(None)).pretty().map_err(|_| {
            crate::error::io(Path::new("map"), &std::io::ErrorKind::InvalidData.into())
        })?;
        let Json(map) = read_text(json)?;
        Ok(map)
    }

    fn node(&self, key: &str) -> Option<&MapNode> {
        self.nodes.iter().find(|node| node.key == key)
    }

    /// The node at the top of a file that `node` is, or is under.
    fn top<'m>(&'m self, mut node: &'m MapNode) -> &'m MapNode {
        while let Some(parent) = node.parent.as_deref().and_then(|key| self.node(key)) {
            if parent.kind == "section" {
                break;
            }
            node = parent;
        }
        node
    }
}

/// The folder of the design file `file` as a name states it, such as `jobs.runners`.
fn folder_of(file: &str) -> String {
    file.rsplit_once('/')
        .map_or_default(|(folder, _)| folder.replace('/', "."))
}

/// Which bytes of `text` lie in a text literal.
fn in_literals(text: &str) -> Vec<bool> {
    let (mut inside, mut escaped) = (false, false);
    (text.bytes())
        .map(|byte| {
            let was = inside;
            match byte {
                _ if escaped => escaped = false,
                b'\\' if inside => escaped = true,
                b'"' => inside = !inside,
                _ => {}
            }
            was || inside
        })
        .collect()
}

/// Whether `byte` is part of a word.
fn of_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Where `text` writes `sought` outside a literal, no word or dot before it.
fn written_at(text: &str, sought: &str) -> Vec<usize> {
    let literal = in_literals(text);
    let bytes = text.as_bytes();
    (text.match_indices(sought))
        .map(|(at, _)| at)
        .filter(|at| !literal.get(*at).copied().unwrap_or_default())
        .filter(|at| {
            let before = at.checked_sub(1).and_then(|before| bytes.get(before));
            before.is_none_or(|byte| !of_word(*byte) && *byte != b'.')
        })
        .collect()
}

/// Whether `text` uses the word `word` as the head of a name.
fn names_word(text: &str, word: &str) -> bool {
    (written_at(text, word).into_iter()).any(|at| {
        let after = text.as_bytes().get(at + word.len());
        after.is_none_or(|byte| !of_word(*byte))
    })
}

/// One `use` statement: its path, what it brings in braces, and the lines it covers.
#[derive(Clone, Debug)]
struct Use {
    path: String,
    items: Option<Vec<String>>,
    lines: Range<usize>,
}

impl Use {
    /// Each `use` statement of `text`.
    fn all(text: &str) -> Vec<Use> {
        let mut uses = Vec::new();
        let mut lines = text.lines().enumerate();
        while let Some((first, line)) = lines.next() {
            let Some(rest) = line.strip_prefix("use ") else {
                continue;
            };
            let mut whole = rest.to_owned();
            let mut last = first;
            while whole.contains('{') && !whole.contains('}') {
                let Some((at, more)) = lines.next() else {
                    break;
                };
                whole.push(' ');
                whole.push_str(more.trim());
                last = at;
            }
            let (path, items) = match whole.split_once('{') {
                Some((path, items)) => {
                    let items = items.split('}').next().unwrap_or_default();
                    let items = (items.split(','))
                        .map(|item| item.trim().to_owned())
                        .filter(|item| !item.is_empty())
                        .collect();
                    (path, Some(items))
                }
                None => (whole.as_str(), None),
            };
            uses.push(Use {
                path: path.trim().to_owned(),
                items,
                lines: first..last + 1,
            });
        }
        uses
    }

    /// The statement as fmt spells it.
    fn line(path: &str, items: Option<&[String]>) -> String {
        match items {
            Some(items) => format!("use {path} {{ {} }}", items.join(", ")),
            None => format!("use {path}"),
        }
    }
}

/// `text` with a `use` line of `path` for `items`, joined to the one it has.
fn with_use(text: &str, path: &str, items: Option<&BTreeSet<String>>) -> String {
    let uses = Use::all(text);
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let held = (uses.iter()).find(|one| one.path == path && one.items.is_some() == items.is_some());
    match (held, items) {
        (Some(_), None) => {}
        (Some(held), Some(items)) => {
            let mut all = held.items.clone().unwrap_or_default();
            let new: Vec<String> = (items.iter())
                .filter(|item| !all.contains(item))
                .cloned()
                .collect();
            if !new.is_empty() {
                all.extend(new);
                lines.splice(held.lines.clone(), [Use::line(path, Some(&all))]);
            }
        }
        (None, items) => {
            let items: Option<Vec<String>> = items.map(|items| items.iter().cloned().collect());
            let after = uses.last().map_or(1, |last| last.lines.end);
            lines.insert(after.min(lines.len()), Use::line(path, items.as_deref()));
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// What the moved nodes are as text of the target's own: their texts, the `use` lines they need, and what keeps them from moving.
#[derive(Default)]
struct Moving {
    texts: Vec<String>,
    /// Each path a `use` line brings from, whether in braces, and what.
    uses: BTreeMap<(String, bool), BTreeSet<String>>,
    /// Each node of the space they name that is not moved.
    unnamed: BTreeSet<String>,
    /// Each import they use.
    imports: BTreeSet<String>,
}

impl Moving {
    /// The target's file, which holds `held`, with the `use` lines and the moved nodes added.
    fn into_file(self, held: Option<String>) -> String {
        let mut text = held.unwrap_or_else(|| "# fair\n".to_owned());
        for ((path, braced), items) in &self.uses {
            text = with_use(&text, path, braced.then_some(items));
        }
        format!("{}\n\n{}\n", text.trim_end(), self.texts.join("\n\n"))
    }

    /// Takes the node `node` of `map`, which moves with `moved` into the folder `folder` of the project whose import in the space is `own`.
    fn take(&mut self, map: &Map, node: &MapNode, moved: &BTreeSet<&str>, own: &str, folder: &str) {
        let Some(file) = map.files.iter().find(|file| file.path == node.file) else {
            return;
        };
        let Some(original) = file.text.get(node.start..node.end) else {
            return;
        };
        let mut cut: Vec<Range<usize>> = Vec::new();
        for name in &file.names {
            if name.declares || name.start < node.start || name.end > node.end {
                continue;
            }
            let Some(named) = name.node.as_deref().and_then(|key| map.node(key)) else {
                continue;
            };
            let top = map.top(named);
            if !moved.contains(top.key.as_str()) {
                self.unnamed.insert(top.name.clone());
                continue;
            }
            // A name written with its folder in the space is bare where it goes.
            let theirs = folder_of(&top.file);
            let qualifier = format!("{theirs}.");
            let at = name.start - node.start;
            let before = original.get(..at).unwrap_or_default();
            if !theirs.is_empty() && before.ends_with(&qualifier) {
                cut.push(at - qualifier.len()..at);
            }
        }
        let prefix = format!("extra.{own}.");
        let within = format!("{folder}.");
        for at in written_at(original, &prefix) {
            let mut end = at + prefix.len();
            if !folder.is_empty()
                && original
                    .get(end..)
                    .is_some_and(|rest| rest.starts_with(&within))
            {
                end += within.len();
            }
            cut.push(at..end);
        }
        for at in written_at(original, "extra.") {
            let rest = original.get(at + "extra.".len()..).unwrap_or_default();
            let other: String = rest.chars().take_while(|c| of_word(*c as u8)).collect();
            if other != own {
                self.imports.insert(other);
            }
        }
        cut.sort_by_key(|range| range.start);
        let mut text = String::new();
        let mut from = 0;
        for range in cut {
            if range.start >= from {
                text.push_str(original.get(from..range.start).unwrap_or_default());
                from = range.end;
            }
        }
        text.push_str(original.get(from..).unwrap_or_default());
        self.texts.push(text.trim_end().to_owned());
        for one in Use::all(&file.text) {
            self.bring(&one, original, own, folder);
        }
    }

    /// The `use` line of the target that the line `one` of the space becomes for a node whose text is `text`, where it names something `one` brings.
    fn bring(&mut self, one: &Use, text: &str, own: &str, folder: &str) {
        let used: Option<BTreeSet<String>> = if let Some(items) = &one.items {
            let bound =
                |item: &&String| names_word(text, item.split_whitespace().last().unwrap_or(item));
            let used: BTreeSet<String> = items.iter().filter(bound).cloned().collect();
            if used.is_empty() {
                return;
            }
            Some(used)
        } else {
            let bound = one.path.rsplit('.').next().unwrap_or(&one.path);
            if !names_word(text, bound) {
                return;
            }
            None
        };
        let mut steps = one.path.split('.');
        let path = match (steps.next(), steps.next()) {
            (Some("std"), _) => one.path.clone(),
            (Some("extra"), Some(alias)) if alias == own => {
                let theirs = steps.collect::<Vec<_>>().join(".");
                // The target's top folder has no `use` line, so the check says what this leaves unnamed below it.
                if theirs == folder || theirs.is_empty() {
                    return;
                }
                theirs
            }
            (Some("extra"), Some(alias)) => {
                self.imports.insert(alias.to_owned());
                one.path.clone()
            }
            // A folder of the space: what it brings is moved too, or is refused by its name.
            _ => return,
        };
        match used {
            Some(used) => self.uses.entry((path, true)).or_default().extend(used),
            None => {
                self.uses.entry((path, false)).or_default();
            }
        }
    }
}

/// The nodes `words` names in `design`, each at the top of a file, once.
fn named<'m>(
    map: &'m Map,
    design: &Design,
    words: &[NodeName],
) -> Result<Vec<&'m MapNode>, ScratchRefused> {
    let mut named: Vec<&MapNode> = Vec::new();
    for name in words {
        let node = (design.resolve(name).ok()).and_then(|key| map.node(&key.to_string()));
        let Some(node) = node else {
            return Err(ScratchRefused::NoNode(name.to_string()));
        };
        if map.top(node).key != node.key || matches!(node.kind.as_str(), "section" | "via") {
            return Err(ScratchRefused::NotTopLevel(name.to_string()));
        }
        if !named.iter().any(|held| held.key == node.key) {
            named.push(node);
        }
    }
    Ok(named)
}

/// Each moved node's name in the space, with its name in the folder `folder` of `target`, which holds none of them yet.
fn renamed(
    named: &[&MapNode],
    folder: &str,
    target: &Design,
) -> Result<Vec<(String, String)>, ScratchRefused> {
    let mut renamed: Vec<(String, String)> = Vec::new();
    for node in named {
        let theirs = folder_of(&node.file);
        let bare = (node.name.strip_prefix(&format!("{theirs}."))).unwrap_or(&node.name);
        let new = match folder {
            "" => bare.to_owned(),
            folder => format!("{folder}.{bare}"),
        };
        let taken = renamed.iter().any(|(_, held)| *held == new)
            || new
                .parse::<NodeName>()
                .is_ok_and(|name| target.resolve(&name).is_ok());
        if taken {
            return Err(ScratchRefused::NameTaken(new));
        }
        renamed.push((node.name.clone(), new));
    }
    Ok(renamed)
}

/// Each node that moves, with what is under it, by its key in the space and its name in the target.
fn under(map: &Map, design: &Design, renamed: &[(String, String)]) -> Vec<(NodeKey, String)> {
    (map.nodes.iter())
        .filter_map(|node| {
            let top = map.top(node);
            let (old, new) = renamed.iter().find(|(old, _)| *old == top.name)?;
            let rest = node.name.strip_prefix(old.as_str())?;
            let key = design.resolve(&node.name.parse::<NodeName>().ok()?).ok()?;
            Some((key, format!("{new}{rest}")))
        })
        .collect()
}

/// The ties a promote brings, those it leaves out, the code files they name, and the tables they change.
struct Brought {
    ties: Vec<String>,
    left_out: Vec<String>,
    files: BTreeSet<RepoPath>,
    table: Option<TiesTable>,
    confirmed: Option<ConfirmedTable>,
}

/// Each tie of the space's nodes `under` into the codebase `codebase`, as a tie of the deliverable of `at` that holds its file, on the node's new name in `after`.
fn bring_ties(
    scratch: &ProjectAt<'_>,
    at: &ProjectAt<'_>,
    under: &[(NodeKey, String)],
    after: &Design,
    codebase: &str,
) -> Result<Brought, ProjectError> {
    let mut editing = at.editing();
    let (mut ties, mut left_out) = (Vec::new(), Vec::new());
    let mut items = BTreeSet::new();
    let mut files = BTreeSet::new();
    let within = RepoDir::named(&format!("{CODE}/{codebase}"));
    for (key, new) in under {
        let node = (new.parse::<NodeName>().ok()).and_then(|name| after.resolve(&name).ok());
        for (tie, link) in scratch.ties().of_node(*key) {
            let Some(theirs) = tie.file() else { continue };
            let path = (scratch.file_path(theirs))
                .zip(within.as_ref())
                .and_then(|(path, dir)| dir.holds(&path)?.as_str().parse::<RepoPath>().ok());
            let Some(path) = path else {
                left_out.push(format!(
                    "{new} {link}: its file lies outside {CODE}/{codebase}"
                ));
                continue;
            };
            let (Some(node), Some(file)) = (node, FileAt::of(at.code, &path)) else {
                left_out.push(format!(
                    "{new} {link}: no deliverable of the project holds {path}"
                ));
                continue;
            };
            let role = tie.role();
            let code = [CodeRole::CARRIES, CodeRole::PLACES, CodeRole::TESTS];
            let code = code.into_iter().find(|code| TieRole::code(*code) == role);
            let item = tie.item().cloned();
            let shown = match &item {
                Some(item) => format!("{new} {} {path} {}", role.word(), item.as_str()),
                None => format!("{new} {} {path}", role.word()),
            };
            let (place, recorder) = (CodeAt { file, item }, tie.recorder());
            let row = match code {
                Some(code) => Tie::code(node, code, place, recorder, tie.reason().cloned()),
                None => Tie::verifies(node, place, recorder, tie.reason().cloned()),
            };
            let item = TiedItem::of(&row);
            match editing.tie(row)? {
                Ok(()) => {
                    ties.push(shown);
                    items.extend(item);
                    files.insert(path);
                }
                Err(why) => left_out.push(format!("{shown}: {why}")),
            }
        }
    }
    editing.restamp_same(&BTreeMap::new(), at.ties());
    let table = editing.table();
    let confirmed = at.reconfirmed(table.as_ref().unwrap_or(at.ties()), &items)?;
    Ok(Brought {
        ties,
        left_out,
        files,
        table,
        confirmed,
    })
}

/// The two designs of a promote: the space at `root`, and the project that is its codebase `codebase`.
struct Between {
    root: PathBuf,
    codebase: String,
    scratch: Folder,
    target: Folder,
}

/// What an edit of the target carries with it.
struct Carried {
    brought: Brought,
    reach: ProjectReach,
    outputs: Vec<String>,
}

/// The ties `edit` of the project `target` brings from `scratch` for its nodes `under`, what it reaches, and what a host would then write.
fn carried(
    target: &Folder,
    scratch: &ProjectAt<'_>,
    under: &[(NodeKey, String)],
    edit: &Edit,
    codebase: &str,
    folder: &str,
) -> Result<Carried, ProjectError> {
    let held = target.at()?;
    let read = DesignRead::of(&target.language, edit.files().clone());
    let facts = Facts::new(Arc::clone(&target.files) as Revision);
    let after = facts.at((&target.language, &read), held.settings, held.ties());
    let brought = bring_ties(scratch, &after, under, edit.after(), codebase)?;
    // A fresh reading: one keeps what it found of the ties it read.
    let facts = Facts::new(Arc::clone(&target.files) as Revision);
    let ties = brought.table.as_ref().unwrap_or(held.ties());
    let after = facts.at((&target.language, &read), held.settings, ties);
    let reach = after.reach(held.design(), edit.after());
    let mut files = brought.files.clone();
    files.extend((reach.files.iter()).filter_map(|file| after.file_path(file)));
    let mut outputs = outputs(edit.after(), &reach, folder);
    outputs.extend(files.iter().map(|path| format!("the code in {path}")));
    Ok(Carried {
        brought,
        reach,
        outputs,
    })
}

impl Opening {
    /// The codebase of the space at `root` that is the repository of the checkout at `into`.
    fn codebase_of(
        &self,
        root: &Path,
        into: &Path,
    ) -> Result<Result<String, ScratchRefused>, ProjectError> {
        let git = Git::open(into, self.caller().clone()).git()?;
        let Some(theirs) = git.landed().git()? else {
            return Ok(Err(ScratchRefused::Unborn(into.to_path_buf())));
        };
        let modules = fair_git::submodules(root, self.caller()).git()?;
        let found = (modules.into_iter())
            .filter(|module| module.address == theirs.address)
            .find_map(|module| Some(module.path.as_str().strip_prefix("code/")?.to_owned()));
        Ok(found.ok_or(ScratchRefused::AnotherRepository(theirs.address)))
    }

    /// The space that holds `space` and the project at `into`, both read whole.
    fn between(
        &self,
        space: &Path,
        into: &Path,
    ) -> Result<Result<Between, ScratchRefused>, ProjectError> {
        let found = fair_checkout::Checkout::found(space)
            .map_err(|why| ProjectError::from_git(why.into()))?;
        let Some(found) = found else {
            return Ok(Err(ScratchRefused::NoSpace(space.to_path_buf())));
        };
        let root = found.root().to_path_buf();
        let codebase = match self.codebase_of(&root, into)? {
            Ok(codebase) => codebase,
            Err(why) => return Ok(Err(why)),
        };
        let scratch = Folder::read(&root.join("design"), self)?;
        let target = Folder::read(&into.join("design"), self)?;
        for folder in [&scratch, &target] {
            if let Some(unread) = folder.left_out()?.into_iter().next() {
                return Ok(Err(ScratchRefused::Unread(unread)));
            }
        }
        Ok(Ok(Between {
            root,
            codebase,
            scratch,
            target,
        }))
    }

    /// Takes the nodes `asked` names from its scratch space into its file of the project at its checkout, and says what that does; without `write` it changes nothing.
    ///
    /// # Errors
    /// When git or a file fails, or either design does not read.
    pub fn promote(
        &self,
        asked: Promoting<'_>,
    ) -> Result<Result<Promoted, ScratchRefused>, ProjectError> {
        let Promoting {
            space,
            nodes,
            into,
            file,
            write,
        } = asked;
        let Ok(file) = file.parse::<DesignPath>() else {
            return Ok(Err(ScratchRefused::NoFile(file.to_owned())));
        };
        if nodes.is_empty() {
            return Ok(Err(ScratchRefused::NoNodes));
        }
        let Between {
            root,
            codebase,
            scratch,
            target,
        } = match self.between(space, into)? {
            Ok(between) => between,
            Err(why) => return Ok(Err(why)),
        };
        let scratch_at = scratch.at()?;
        let design = scratch_at.design();
        let keyed = design.keyed_whole(None).ok().flatten();
        let design = keyed.as_ref().unwrap_or(design);
        let map = Map::of(design)?;
        let named = match named(&map, design, nodes) {
            Ok(named) => named,
            Err(why) => return Ok(Err(why)),
        };
        let folder = folder_of(&file.to_string());
        let code = root.join(CODE).join(&codebase).join("design");
        let own = (scratch_at.settings.imports.iter())
            .find(|(_, import)| import.path == code)
            .map_or_else(|| alias_of(&codebase), |(alias, _)| alias.clone());
        let moved: BTreeSet<&str> = named.iter().map(|node| node.key.as_str()).collect();
        let mut moving = Moving::default();
        for node in &named {
            moving.take(&map, node, &moved, own.as_str(), &folder);
        }
        if !moving.unnamed.is_empty() {
            return Ok(Err(ScratchRefused::Unnamed(
                moving.unnamed.into_iter().collect(),
            )));
        }
        let target_at = target.at()?;
        let missing: Vec<String> = (moving.imports.iter())
            .filter(|alias| {
                !(target_at.settings.imports.keys()).any(|held| held.as_str() == *alias)
            })
            .cloned()
            .collect();
        if !missing.is_empty() {
            return Ok(Err(ScratchRefused::NoImport(missing)));
        }
        let renamed = match renamed(&named, &folder, target_at.design()) {
            Ok(renamed) => renamed,
            Err(why) => return Ok(Err(why)),
        };
        let on_disk = into.join("design").join(file.to_string());
        let text = moving.into_file(text_of(&on_disk)?);
        let edit = match taken(target_at.design(), &file, text)? {
            Ok(edit) => edit,
            Err(why) => return Ok(Err(ScratchRefused::Untaken(why))),
        };

        let under = under(&map, design, &renamed);
        let Carried {
            brought,
            reach,
            outputs,
        } = carried(&target, &scratch_at, &under, &edit, &codebase, &folder)?;
        let Brought {
            ties,
            left_out,
            table,
            confirmed,
            files: _,
        } = brought;
        let said = Overlay::of_edit(&edit, reach);
        let stands = edit.checked();
        if write && stands {
            target.write(&DesignWrites::from(edit.change().clone()))?;
            target.write(&DesignWrites::of_tables(table, confirmed))?;
        }
        Ok(Ok(Promoted {
            stands,
            written: write && stands,
            file: on_disk,
            diff: edit.diff().to_owned(),
            said,
            ties,
            left_out,
            outputs,
        }))
    }
}

/// The edit of `design` that writes `text` as its file `file`, or why the language does not take it.
fn taken(
    design: &Design,
    file: &DesignPath,
    text: String,
) -> Result<Result<Edit, String>, ProjectError> {
    let read = read_text::<DesignText>(text.clone())?;
    let mut written = WrittenText::default();
    written.fair(file.clone(), Some(read));
    Ok(match design.taken(&written)? {
        Taken::Edit(edit) => Ok(edit),
        Taken::Refused(_) => Err(text),
    })
}

/// Each deliverable of `design` that a layer writes and that holds the folder `folder` or a node `reach` found.
fn outputs(design: &Design, reach: &ProjectReach, folder: &str) -> Vec<String> {
    let found: BTreeSet<NodeKey> = (reach.design.nodes.iter()).map(|node| node.key).collect();
    let mut folders: BTreeSet<fair_base::FolderPath> = (design.parts().iter())
        .filter(|part| part.as_node().is_some_and(|node| found.contains(&node.key)))
        .map(|part| part.file.folder().clone())
        .collect();
    if let Ok(path) = folder.replace('.', "/").parse::<fair_base::FolderPath>() {
        folders.insert(path);
    }
    let ties_only = fair_base::fixed!(Name, "ties_only");
    (design.deliverables().iter())
        .filter(|one| one.kind.to_string() != "design" && !one.truth_of(&ties_only))
        .filter(|one| folders.iter().any(|folder| one.holds(folder)))
        .map(|one| {
            let entry = one.entry().to_string();
            let entry = if entry.is_empty() {
                ".".to_owned()
            } else {
                entry
            };
            format!("{} {entry}", one.kind)
        })
        .collect()
}
