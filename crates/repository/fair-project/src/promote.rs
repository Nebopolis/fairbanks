//! `scratch promote`: named nodes of a scratch space taken into a project's
//! design, as text of the target's own, previewed or written.
//!
//! The text is rewritten at the spans the design's map gives each name, and
//! the design it makes is then held to mean by each name what the space meant
//! by it.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fair_base::{
    DesignPath, FileWrites, FilesAs as _, FilesWrite as _, FolderPath, MemoryFiles, Name, NodeKey,
    PartKey, RepoDir, RepoPath, Word as _,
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
use crate::imports::{PlainText, read_plain};
use crate::read::{DesignRead, Facts, Revision};
use crate::said::Overlay;
use crate::scratch::{CODE, ScratchRefused, alias_of};
use crate::{Folder, Opening, ProjectAt, ProjectError, ProjectImport, ProjectReach};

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
    /// Whether the design check lets it be written, which an error it adds does not.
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
        .write(path.clone(), &PlainText(text))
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

/// `design` with a key for each node that has no row yet, where it takes them.
fn keyed(design: &Design) -> Option<Design> {
    design.keyed_whole(None).ok().flatten()
}

/// A design's map, as far as a promote reads it.
#[derive(Deserialize)]
struct Map {
    files: Vec<MapFile>,
    nodes: Vec<MapNode>,
    /// Where each node lies in `nodes`, by its key.
    #[serde(skip)]
    by_key: BTreeMap<String, usize>,
    /// Where each node lies in `nodes`, by its name.
    #[serde(skip)]
    by_name: BTreeMap<String, usize>,
    /// Where each node at the top of a file and each node under it lie in `nodes`, by the top node's key, as the file orders them.
    #[serde(skip)]
    by_top: BTreeMap<String, Vec<usize>>,
}

#[derive(Deserialize)]
struct MapFile {
    path: String,
    text: String,
    names: Vec<MapName>,
}

/// A name written in a file: the node it names, or the path of what the language or an import declares.
#[derive(Deserialize)]
struct MapName {
    start: usize,
    end: usize,
    node: Option<String>,
    std: Option<String>,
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
    section: Option<String>,
}

impl Map {
    /// The map of `design`, read back from the form it is written in.
    fn of(design: &Design) -> Result<Map, ProjectError> {
        let keyed = keyed(design);
        let design = keyed.as_ref().unwrap_or(design);
        let json = Json(design.map(None)).pretty().map_err(|_| {
            crate::error::io(Path::new("map"), &std::io::ErrorKind::InvalidData.into())
        })?;
        let Json(mut map) = read_text::<Json<Map>>(json)?;
        map.index();
        Ok(map)
    }

    /// Orders the names of each file and finds each node once, since a promote asks for a node once for each name of the design.
    fn index(&mut self) {
        for file in &mut self.files {
            file.names.sort_by_key(|name| name.start);
        }
        let nodes = self.nodes.iter().enumerate();
        self.by_key = nodes
            .clone()
            .map(|(at, node)| (node.key.clone(), at))
            .collect();
        self.by_name = nodes.map(|(at, node)| (node.name.clone(), at)).collect();
        let mut by_top: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (at, node) in self.nodes.iter().enumerate() {
            by_top
                .entry(self.top(node).key.clone())
                .or_default()
                .push(at);
        }
        for under in by_top.values_mut() {
            under.sort_by_key(|at| (self.nodes.get(*at)).map(|node| (node.start, node.end)));
        }
        self.by_top = by_top;
    }

    fn node(&self, key: &str) -> Option<&MapNode> {
        self.nodes.get(*self.by_key.get(key)?)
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

    /// The node named `name`.
    fn named(&self, name: &str) -> Option<&MapNode> {
        self.nodes.get(*self.by_name.get(name)?)
    }

    /// The node at the top of a file named `name`.
    fn top_named(&self, name: &str) -> Option<&MapNode> {
        (self.named(name)).filter(|node| self.top(node).key == node.key)
    }

    /// The node that the longest part of the dotted path `path` names.
    fn longest(&self, path: &str) -> Option<&MapNode> {
        std::iter::successors(Some(path), |path| Some(path.rsplit_once('.')?.0))
            .find_map(|path| self.named(path))
    }

    /// The nodes of the top node `top`, itself among them, as the file orders them.
    fn under(&self, top: &str) -> impl Iterator<Item = &MapNode> {
        let under = self.by_top.get(top).into_iter().flatten();
        under.filter_map(|at| self.nodes.get(*at))
    }

    /// The names written in the text of `node`, its declarations left out, as the file orders them.
    fn names_in(&self, node: &MapNode) -> impl Iterator<Item = &MapName> {
        let (start, end) = (node.start, node.end);
        let names = (self.files.iter())
            .find(|file| file.path == node.file)
            .map_or_default(|file| file.names.as_slice());
        let first = names.partition_point(|name| name.start < start);
        (names.get(first..).into_iter().flatten())
            .take_while(move |name| name.start < end)
            .filter(move |name| !name.declares && name.end <= end)
    }

    /// What each name in `node` means, in order: a node by the name of its top node, else the path the language gives.
    fn meant(&self, node: &MapNode) -> Vec<String> {
        (self.names_in(node))
            .filter_map(|name| match (&name.node, &name.std) {
                (Some(key), _) => Some(self.top(self.node(key)?).name.clone()),
                (None, std) => std.clone(),
            })
            .collect()
    }
}

/// The folder of the design file `file` as a name states it, such as `jobs.runners`.
fn folder_of(file: &str) -> String {
    file.rsplit_once('/')
        .map_or_default(|(folder, _)| folder.replace('/', "."))
}

/// Where the dotted words written right before the byte `at` of `text` start, such as the `ideas.` before a name.
fn chain_start(text: &str, mut at: usize) -> usize {
    let of_word = |byte: &u8| byte.is_ascii_alphanumeric() || *byte == b'_';
    let bytes = text.as_bytes();
    while at >= 2 && bytes.get(at - 1) == Some(&b'.') {
        let word = (bytes.get(..at - 1)).map_or(0, |before| {
            before.iter().rev().take_while(|byte| of_word(byte)).count()
        });
        if word == 0 {
            break;
        }
        at -= word + 1;
    }
    at
}

/// Whether the words `chain` written before a name are a way to write the folder path `path`, such as `paint.` for `extra.colors.paint.`, and no other word before a dot, such as an input's.
fn qualifies(path: &str, chain: &str) -> bool {
    !chain.is_empty()
        && (path.strip_suffix(chain))
            .is_some_and(|before| before.is_empty() || before.ends_with('.'))
}

/// One `use` statement: its path and what it brings in braces.
#[derive(Clone, Debug)]
struct Use {
    path: String,
    items: Option<Vec<String>>,
    lines: Range<usize>,
}

impl Use {
    /// Each `use` statement of `text`, its comments left out.
    fn all(text: &str) -> Vec<Use> {
        let code = |line: &str| line.split('#').next().unwrap_or_default().trim().to_owned();
        let mut uses = Vec::new();
        let mut lines = text.lines().enumerate();
        while let Some((first, line)) = lines.next() {
            if !line.starts_with("use ") {
                continue;
            }
            let mut whole = code(line);
            let mut last = first;
            while whole.contains('{') && !whole.contains('}') {
                let Some((at, more)) = lines.next() else {
                    break;
                };
                whole.push(' ');
                whole.push_str(&code(more));
                last = at;
            }
            let whole = whole.strip_prefix("use ").unwrap_or_default();
            let (path, items) = match whole.split_once('{') {
                Some((path, items)) => {
                    let items = items.split('}').next().unwrap_or_default();
                    let items = (items.split(','))
                        .map(|item| item.trim().to_owned())
                        .filter(|item| !item.is_empty())
                        .collect();
                    (path, Some(items))
                }
                None => (whole, None),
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

/// Where the moved nodes go: the space's alias for the target's own design and the other imports it states, and the folder they move into.
struct Going<'a> {
    own: &'a str,
    others: BTreeSet<&'a str>,
    folder: &'a str,
    moved: &'a BTreeSet<&'a str>,
    /// The bare names that more than one folder would give the moved nodes' file.
    clashing: BTreeSet<String>,
}

/// The last word of the dotted name `name`.
fn bare(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// The bare names that the file `held`, once it holds the nodes `named`, would have from more than one folder: the landed names they use, their own, those the folder `folder` of `target` declares and those the file brings.
fn clashing(
    map: &Map,
    named: &[&MapNode],
    own: &str,
    folder: &str,
    target: &Map,
    held: &str,
) -> BTreeSet<String> {
    let own = format!("std.extra.{own}.");
    let mut from: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for node in named {
        (from.entry(bare(&node.name).to_owned()).or_default()).insert(folder.to_owned());
        let landed = (map.names_in(node))
            .filter_map(|name| name.std.as_deref()?.strip_prefix(&own))
            .filter_map(|rest| Some(target.top(target.longest(rest)?)));
        for top in landed {
            (from.entry(bare(&top.name).to_owned()).or_default()).insert(folder_of(&top.file));
        }
    }
    for (name, folders) in &mut from {
        let here = match folder {
            "" => name.clone(),
            folder => format!("{folder}.{name}"),
        };
        if target.top_named(&here).is_some() {
            folders.insert(folder.to_owned());
        }
    }
    for one in Use::all(held) {
        for item in one.items.into_iter().flatten() {
            let word = item.split_whitespace().last().unwrap_or(&item);
            if let Some(folders) = from.get_mut(word) {
                folders.insert(one.path.clone());
            }
        }
    }
    (from.into_iter())
        .filter_map(|(name, folders)| (folders.len() > 1).then_some(name))
        .collect()
}

/// What the moved nodes are as text of the target's own: their texts, the `use` lines they need, what their names mean, and what keeps them from moving.
#[derive(Default)]
struct Moving {
    texts: Vec<String>,
    /// Each path a `use` line brings from, whether in braces, and what.
    uses: BTreeMap<(String, bool), BTreeSet<String>>,
    /// What each moved node's names mean, in order, by the key of the node in the space.
    meant: BTreeMap<String, Vec<String>>,
    /// Each node of the space they name that is not moved.
    unnamed: BTreeSet<String>,
    /// Each import of the space they use that is not the target's own design.
    imports: BTreeSet<String>,
}

impl Moving {
    /// Takes the node `node` of `map`, which goes where `going` says, into `target`.
    fn take(&mut self, map: &Map, node: &MapNode, going: &Going<'_>, target: &Map) {
        let Some(file) = map.files.iter().find(|file| file.path == node.file) else {
            return;
        };
        let Some(original) = file.text.get(node.start..node.end) else {
            return;
        };
        let written: Vec<&MapName> = (file.names.iter())
            .filter(|name| name.start >= node.start && name.end <= node.end)
            .collect();
        let own = format!("std.extra.{}.", going.own);
        // What each stretch of the text is written as in the target.
        let mut edits: Vec<(Range<usize>, String)> = Vec::new();
        // The first word of each name of the language or another import.
        let mut heads: BTreeSet<&str> = BTreeSet::new();
        let mut meant = Vec::new();
        for name in written.iter().filter(|name| !name.declares) {
            let (start, end) = (name.start - node.start, name.end - node.start);
            let from = chain_start(original, start);
            // A member of a name already read, such as `color.red`.
            let is_head = !(written.iter())
                .any(|other| other.start >= node.start + from && other.start < name.start);
            let chain = original.get(from..start).unwrap_or_default();
            if let Some(key) = &name.node {
                let Some(named) = map.node(key) else { continue };
                let top = map.top(named);
                if going.moved.contains(top.key.as_str()) {
                    meant.push(top.key.clone());
                    // A name written with its folder in the space is bare where it goes.
                    if is_head && qualifies(&format!("{}.", folder_of(&top.file)), chain) {
                        edits.push((from..start, String::new()));
                    }
                } else {
                    self.unnamed.insert(top.name.clone());
                }
                continue;
            }
            let Some(path) = &name.std else { continue };
            if let Some(rest) = path.strip_prefix(&own) {
                let found = target.longest(rest).map(|found| target.top(found));
                meant.push(found.map_or_else(|| rest.to_owned(), |top| top.name.clone()));
                if !is_head {
                    continue;
                }
                let folder = found.map_or_default(|top| folder_of(&top.file));
                let space = match folder.as_str() {
                    "" => format!("extra.{}.", going.own),
                    folder => format!("extra.{}.{folder}.", going.own),
                };
                let names_top = found.is_some_and(|top| top.name == rest);
                let written_so = qualifies(&space, chain);
                if !(written_so || chain.is_empty() && names_top) {
                    continue;
                }
                // Bare with its `use` line, since a nearer name may be spelled as the folder; with its folder only where the bare name is from two.
                let word = bare(found.map_or(rest, |top| top.name.as_str()));
                let elsewhere = !folder.is_empty() && folder != going.folder;
                let clashes = elsewhere && going.clashing.contains(word);
                if elsewhere && !clashes {
                    (self.uses.entry((folder.clone(), true)).or_default()).insert(word.to_owned());
                }
                let qualifier = if clashes {
                    format!("{folder}.")
                } else {
                    String::new()
                };
                edits.push((from..start, qualifier));
                continue;
            }
            meant.push(path.clone());
            if let Some(alias) = (path.strip_prefix("std.extra."))
                .and_then(|rest| rest.split('.').next())
                .filter(|alias| going.others.contains(alias))
            {
                self.imports.insert(alias.to_owned());
            }
            if is_head {
                let chain = original.get(from..end).unwrap_or_default();
                heads.extend(chain.split('.').next());
            }
        }
        self.meant.insert(node.key.clone(), meant);
        edits.sort_by_key(|(range, _)| range.start);
        let mut text = String::new();
        let mut from = 0;
        for (range, new) in edits {
            if range.start >= from {
                text.push_str(original.get(from..range.start).unwrap_or_default());
                text.push_str(&new);
                from = range.end;
            }
        }
        text.push_str(original.get(from..).unwrap_or_default());
        self.texts.push(text.trim_end().to_owned());
        for one in Use::all(&file.text) {
            self.bring(&one, &heads, going);
        }
    }

    /// Keeps of the space's line `one`, of the language or another import, what brings one of the words `heads`.
    fn bring(&mut self, one: &Use, heads: &BTreeSet<&str>, going: &Going<'_>) {
        let mut steps = one.path.split('.');
        let kept = match (steps.next(), steps.next()) {
            (Some("std"), _) => true,
            (Some("extra"), Some(alias)) => alias != going.own,
            _ => false,
        };
        if !kept {
            return;
        }
        let Some(items) = &one.items else {
            let bound = one.path.rsplit('.').next().unwrap_or(&one.path);
            if heads.contains(bound) {
                self.uses.entry((one.path.clone(), false)).or_default();
            }
            return;
        };
        let used: Vec<String> = (items.iter())
            .filter(|item| heads.contains(item.split_whitespace().last().unwrap_or(item)))
            .cloned()
            .collect();
        if !used.is_empty() {
            (self.uses.entry((one.path.clone(), true)).or_default()).extend(used);
        }
    }

    /// Why the nodes cannot leave the space for a project with the imports `held`: a node of the space they name that stays, or an import it lacks.
    fn left_behind(&self, held: &BTreeSet<&str>) -> Option<ScratchRefused> {
        if !self.unnamed.is_empty() {
            return Some(ScratchRefused::Unnamed(
                self.unnamed.iter().cloned().collect(),
            ));
        }
        let missing: Vec<String> = (self.imports.iter())
            .filter(|alias| !held.contains(alias.as_str()))
            .cloned()
            .collect();
        (!missing.is_empty()).then_some(ScratchRefused::NoImport(missing))
    }

    /// The target's file, which holds `held`, with the `use` lines and the moved nodes added.
    fn file_text(&self, held: Option<String>) -> String {
        let mut text = held.unwrap_or_else(|| "# fair\n".to_owned());
        for ((path, braced), items) in &self.uses {
            text = with_use(&text, path, braced.then_some(items));
        }
        format!("{}\n\n{}\n", text.trim_end(), self.texts.join("\n\n"))
    }
}

/// The nodes `named` of the space, which imports `imports` and the project's own design as `own`, as text for the file of `target` in the folder `folder` that holds `held`.
fn moving(
    map: &Map,
    named: &[&MapNode],
    (own, imports): (&Name, &BTreeMap<Name, ProjectImport>),
    folder: &str,
    target: &Map,
    held: &str,
) -> Moving {
    let moved = named.iter().map(|node| node.key.as_str()).collect();
    let going = Going {
        clashing: clashing(map, named, own.as_str(), folder, target, held),
        own: own.as_str(),
        others: (imports.keys())
            .map(Name::as_str)
            .filter(|alias| *alias != own.as_str())
            .collect(),
        folder,
        moved: &moved,
    };
    let mut moving = Moving::default();
    for node in named {
        moving.take(map, node, &going, target);
    }
    moving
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

/// Each moved node's key in the space, with its name in the folder `folder` of `target`, which holds none of them yet.
fn renamed(
    named: &[&MapNode],
    folder: &str,
    target: &Map,
) -> Result<BTreeMap<String, String>, ScratchRefused> {
    let mut renamed = BTreeMap::new();
    let mut taken = BTreeSet::new();
    for node in named {
        let theirs = folder_of(&node.file);
        let bare = (node.name.strip_prefix(&format!("{theirs}."))).unwrap_or(&node.name);
        let new = match folder {
            "" => bare.to_owned(),
            folder => format!("{folder}.{bare}"),
        };
        if target.top_named(&new).is_some() || !taken.insert(new.clone()) {
            return Err(ScratchRefused::NameTaken(new));
        }
        renamed.insert(node.key.clone(), new);
    }
    Ok(renamed)
}

/// Each name that does not mean in the design `after` what it should: a moved node's what it meant in the space, and a node the target held what it meant before.
fn rebound(
    moving: &Moving,
    renamed: &BTreeMap<String, String>,
    before: &Map,
    after: &Map,
) -> Vec<String> {
    let mut found = Vec::new();
    for (key, new) in renamed {
        let Some(node) = after.top_named(new) else {
            continue;
        };
        let meant: Vec<String> = (moving.meant.get(key).into_iter().flatten())
            .map(|one| renamed.get(one).unwrap_or(one).clone())
            .collect();
        let now = after.meant(node);
        if now != meant {
            let first = (meant.iter().map(Some).chain([None]))
                .zip(now.iter().map(Some).chain([None]))
                .find(|(was, is)| was != is);
            let (was, is) = first.unwrap_or_default();
            let word = |one: Option<&String>| one.map_or("nothing", String::as_str).to_owned();
            found.push(format!("{new} ({} for {})", word(is), word(was)));
        }
    }
    // Each node the project held, by its name, since a node with no row has another key in each reading.
    for node in &before.nodes {
        if before.top(node).key != node.key || node.kind == "section" {
            continue;
        }
        let Some(kept) = after.top_named(&node.name) else {
            continue;
        };
        if kept.file != node.file {
            continue;
        }
        let mut now = after.meant(kept).into_iter();
        let kept_all = (before.meant(node).iter()).all(|was| now.any(|is| is == *was));
        if !kept_all {
            found.push(node.name.clone());
        }
    }
    found
}

/// The ties a promote brings, those it leaves out, the code files they name, and the tables they change.
struct Brought {
    ties: Vec<String>,
    left_out: Vec<String>,
    files: BTreeSet<RepoPath>,
    table: Option<TiesTable>,
    confirmed: Option<ConfirmedTable>,
}

/// A node that moves, or is under one: its key in the space, its key in the target and how it is shown.
struct Moved {
    was: NodeKey,
    is: NodeKey,
    shown: String,
}

/// Each node that moves, with what is under it, paired in the order the one text writes them.
fn moved(map: &Map, renamed: &BTreeMap<String, String>, after: &Map) -> Vec<Moved> {
    let mut moved = Vec::new();
    for (key, new) in renamed {
        let Some(top) = after.top_named(new) else {
            continue;
        };
        for (was, is) in map.under(key).zip(after.under(&top.key)) {
            let (Ok(was), Ok(key)) = (was.key.parse::<NodeKey>(), is.key.parse::<NodeKey>()) else {
                continue;
            };
            // A node with no name of its own is shown by its top node and its kind.
            let shown = if is.name == is.key {
                format!("{new} ({})", is.kind)
            } else {
                is.name.clone()
            };
            moved.push(Moved {
                was,
                is: key,
                shown,
            });
        }
    }
    moved
}

/// Each tie of the space's nodes `moved` into the codebase `codebase`, as a tie of the deliverable of `at` that holds its file.
fn bring_ties(
    scratch: &ProjectAt<'_>,
    at: &ProjectAt<'_>,
    moved: &[Moved],
    codebase: &str,
) -> Result<Brought, ProjectError> {
    let mut editing = at.editing();
    let (mut ties, mut left_out) = (Vec::new(), Vec::new());
    let mut items = BTreeSet::new();
    let mut files = BTreeSet::new();
    let within = RepoDir::named(&format!("{CODE}/{codebase}"));
    for Moved { was, is, shown } in moved {
        for (tie, link) in scratch.ties().of_node(*was) {
            let Some(theirs) = tie.file() else {
                left_out.push(format!("{shown} {link}: it names no file"));
                continue;
            };
            let path = (scratch.file_path(theirs))
                .zip(within.as_ref())
                .and_then(|(path, dir)| dir.holds(&path)?.as_str().parse::<RepoPath>().ok());
            let Some(path) = path else {
                left_out.push(format!(
                    "{shown} {link}: its file lies outside {CODE}/{codebase}"
                ));
                continue;
            };
            let Some(file) = FileAt::of(at.code, &path) else {
                left_out.push(format!(
                    "{shown} {link}: no deliverable of the project holds {path}"
                ));
                continue;
            };
            let role = tie.role();
            let code = [CodeRole::CARRIES, CodeRole::PLACES, CodeRole::TESTS];
            let code = code.into_iter().find(|code| TieRole::code(*code) == role);
            let item = tie.item().cloned();
            let line = match &item {
                Some(item) => format!("{shown} {} {path} {}", role.word(), item.as_str()),
                None => format!("{shown} {} {path}", role.word()),
            };
            let (place, recorder) = (CodeAt { file, item }, tie.recorder());
            let row = match code {
                Some(code) => Tie::code(*is, code, place, recorder, tie.reason().cloned()),
                None => Tie::verifies(*is, place, recorder, tie.reason().cloned()),
            };
            let item = TiedItem::of(&row);
            match editing.tie(row)? {
                Ok(()) => {
                    ties.push(line);
                    items.extend(item);
                    files.insert(path);
                }
                Err(why) => left_out.push(format!("{line}: {why}")),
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

/// The ties `edit` of the project `target` brings from `scratch` for its nodes `moved`, what it reaches, and what a host would then write.
fn carried(
    target: &Folder,
    scratch: &ProjectAt<'_>,
    moved: &[Moved],
    edit: &Edit,
    codebase: &str,
    after_map: &Map,
) -> Result<Carried, ProjectError> {
    let held = target.at()?;
    let read = DesignRead::of(&target.language, edit.files().clone());
    let facts = Facts::new(Arc::clone(&target.files) as Revision);
    let after = facts.at((&target.language, &read), held.settings, held.ties());
    let brought = bring_ties(scratch, &after, moved, codebase)?;
    // A fresh reading: one keeps what it found of the ties it read.
    let facts = Facts::new(Arc::clone(&target.files) as Revision);
    let ties = brought.table.as_ref().unwrap_or(held.ties());
    let after = facts.at((&target.language, &read), held.settings, ties);
    let reach = after.reach(held.design(), edit.after());
    let mut files = brought.files.clone();
    files.extend((reach.files.iter()).filter_map(|file| after.file_path(file)));
    let mut outputs = outputs(edit.after(), &reach, after_map);
    let ties_only = fair_base::fixed!(Name, "ties_only");
    let deliverables = edit.after().deliverables();
    let written = files.iter().filter(|path| {
        FileAt::of(after.code, path)
            .and_then(|file| deliverables.get(&file.deliverable))
            .is_some_and(|one| !one.truth_of(&ties_only))
    });
    outputs.extend(written.map(|path| format!("the code in {path}")));
    Ok(Carried {
        brought,
        reach,
        outputs,
    })
}

/// Each deliverable of `design` that a layer writes and that holds or covers a node `reach` found.
fn outputs(design: &Design, reach: &ProjectReach, map: &Map) -> Vec<String> {
    let found: BTreeSet<NodeKey> = (reach.design.nodes.iter()).map(|node| node.key).collect();
    let folders: BTreeSet<FolderPath> = (design.parts().iter())
        .filter(|part| part.as_node().is_some_and(|node| found.contains(&node.key)))
        .map(|part| part.file.folder().clone())
        .collect();
    // A page may name a node, or the section that holds it.
    let mut covered = BTreeSet::new();
    for key in &found {
        let mut node = map.node(&key.to_string());
        while let Some(one) = node {
            let keys = [Some(&one.key), one.section.as_ref()].into_iter().flatten();
            covered.extend(keys.filter_map(|key| key.parse().ok().map(PartKey::Section)));
            node = one.parent.as_deref().and_then(|key| map.node(key));
        }
    }
    let ties_only = fair_base::fixed!(Name, "ties_only");
    (design.deliverables().iter())
        // A workspace has no layer, and the design is what the promote writes.
        .filter(|one| !matches!(one.kind.to_string().as_str(), "design" | "workspace"))
        .filter(|one| !one.truth_of(&ties_only))
        .filter(|one| {
            folders.iter().any(|folder| one.holds(folder))
                || (one.covered()).is_some_and(|held| !held.parts().is_disjoint(&covered))
        })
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

/// The folder of the space that holds `dir`: its checkout, or where that is a codebase of it, the checkout around that.
fn space_of(dir: &Path) -> Result<Option<PathBuf>, ProjectError> {
    let found = |dir: &Path| {
        fair_checkout::Checkout::found(dir).map_err(|why| ProjectError::from_git(why.into()))
    };
    let Some(inner) = found(dir)? else {
        return Ok(None);
    };
    let inner = inner.root().to_path_buf();
    let code = inner.parent().filter(|code| code.ends_with(CODE));
    let around = code.and_then(Path::parent);
    match around {
        Some(around) if fair_os::Disk::is_file(&around.join("design/project.fair")) => {
            Ok(Some(around.to_path_buf()))
        }
        _ => Ok(Some(inner)),
    }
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
        let modules = fair_git::modules(root).git()?;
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
        let Some(root) = space_of(space)? else {
            return Ok(Err(ScratchRefused::NoSpace(space.to_path_buf())));
        };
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
        let keyed = keyed(scratch_at.design());
        let design = keyed.as_ref().unwrap_or_else(|| scratch_at.design());
        let map = Map::of(design)?;
        let named = match named(&map, design, nodes) {
            Ok(named) => named,
            Err(why) => return Ok(Err(why)),
        };
        let imports = &scratch_at.settings.imports;
        let own = own_alias(imports, &root, &codebase);
        let folder = folder_of(&file.to_string());
        let on_disk = into.join("design").join(file.to_string());
        let target_at = target.at()?;
        let before = Map::of(target_at.design())?;
        let held = read_plain(&on_disk)?;
        let texts = held.as_deref().unwrap_or_default();
        let moving = moving(&map, &named, (&own, imports), &folder, &before, texts);
        let imports = target_at
            .settings
            .imports
            .keys()
            .map(Name::as_str)
            .collect();
        if let Some(why) = moving.left_behind(&imports) {
            return Ok(Err(why));
        }
        let renamed = match renamed(&named, &folder, &before) {
            Ok(renamed) => renamed,
            Err(why) => return Ok(Err(why)),
        };
        let text = moving.file_text(held);
        let edit = match taken(target_at.design(), &file, text)? {
            Ok(edit) => edit,
            Err(why) => return Ok(Err(ScratchRefused::Untaken(why))),
        };
        let after = Map::of(edit.after())?;
        let stands = edit.checked();
        let written = write && stands;
        // A design with an error says so itself, and names that do not read mean nothing.
        if stands {
            let rebound = rebound(&moving, &renamed, &before, &after);
            if !rebound.is_empty() {
                return Ok(Err(ScratchRefused::Rebound(rebound)));
            }
        }
        let moved = moved(&map, &renamed, &after);
        let Carried {
            brought,
            reach,
            outputs,
        } = carried(&target, &scratch_at, &moved, &edit, &codebase, &after)?;
        let said = Overlay::of_edit(&edit, reach);
        if written {
            let writes = DesignWrites::of(edit.change().clone(), brought.table, brought.confirmed);
            target.write(&writes)?;
        }
        Ok(Ok(Promoted {
            stands,
            written,
            file: on_disk,
            diff: edit.diff().to_owned(),
            said,
            ties: brought.ties,
            left_out: brought.left_out,
            outputs,
        }))
    }
}

/// The alias the space at `root` imports the design of its codebase `codebase` by, among `imports`.
fn own_alias(imports: &BTreeMap<Name, ProjectImport>, root: &Path, codebase: &str) -> Name {
    let design = root.join(CODE).join(codebase).join("design");
    (imports.iter())
        .find(|(_, import)| import.path == design)
        .map_or_else(|| alias_of(codebase), |(alias, _)| alias.clone())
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
