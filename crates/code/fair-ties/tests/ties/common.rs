//! Shared fixtures and test helpers for the `fair-ties` public-API suite.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use fair_base::{
    Cell, Failure, Files, InDeliverable, NodeKey, Rename, RepoDir, RepoPath, ShortHash, Sink,
    TiedNode, Unreadable,
};
use fair_code::CodeFiles;
use fair_form::{Format as _, Whole};
use fair_ties::{
    CodeAt, CodeDeliverable, CodeRole, CommitSpan, FileAt, MergeSide, Moves, Recorder, Tie,
    TieRows as _, TiedParts, TiesAt, TiesEditing, TiesMerged, TiesTable,
};

pub(crate) type Check = Result<(), &'static str>;

pub(crate) const HEADER: &str = "# fair-ties 2";
pub(crate) const DELIVERABLE: &str = "bbbbbbb1";
pub(crate) const MANIFEST: &str = "[package]\nname = \"x\"\nversion = \"0.1.0\"\n";
const LIB: &str = "pub fn alpha() {}\n\npub fn beta() {}\n\npub fn gamma() {}\n";

pub(crate) fn key(text: &str) -> Result<NodeKey, &'static str> {
    text.parse().map_err(|_| "a node key")
}

pub(crate) fn cell(text: &str) -> Result<Cell, &'static str> {
    text.parse().map_err(|_| "a cell")
}

pub(crate) fn rel(text: &str) -> Result<InDeliverable, &'static str> {
    text.parse().map_err(|_| "a path in a deliverable")
}

pub(crate) fn path(text: &str) -> Result<RepoPath, &'static str> {
    text.parse().map_err(|_| "a repository path")
}

pub(crate) fn dir(text: &str) -> Result<RepoDir, &'static str> {
    text.parse().map_err(|_| "a repository directory")
}

pub(crate) fn lib_path() -> Result<RepoPath, &'static str> {
    path("crates/x/src/lib.rs")
}

pub(crate) fn at(file: &str, item: Option<&str>) -> Result<CodeAt, &'static str> {
    Ok(CodeAt {
        file: FileAt {
            deliverable: key(DELIVERABLE)?,
            path: rel(file)?,
        },
        item: item.map(cell).transpose()?,
    })
}

pub(crate) fn carries(node: &str, file: &str, item: Option<&str>) -> Result<Tie, &'static str> {
    Ok(Tie::code(
        key(node)?,
        CodeRole::CARRIES,
        at(file, item)?,
        Recorder::Host,
        None,
    ))
}

pub(crate) fn whole(node: &str, file: &str) -> Result<Tie, &'static str> {
    carries(node, file, None)
}

pub(crate) fn line(node: &str, role: &str, file: &str, item: &str, tail: &str) -> String {
    format!("{node}\t{DELIVERABLE}:{file}\t{item}\t{role}\t{tail}")
}

pub(crate) fn host(node: &str, role: &str, file: &str, item: &str) -> String {
    line(node, role, file, item, "host")
}

pub(crate) fn table_text_of(lines: &[String]) -> String {
    let mut text = format!("{HEADER}\n");
    for each in lines {
        text.push_str(each);
        text.push('\n');
    }
    text
}

pub(crate) fn table_of(lines: &[String]) -> Result<TiesTable, &'static str> {
    TiesTable::read_bytes(table_text_of(lines).as_bytes()).map_err(|_| "a table that reads")
}

pub(crate) fn render(table: &TiesTable) -> String {
    Whole::printed(table).0
}

pub(crate) fn rows_now(editing: &TiesEditing<'_>) -> Vec<Tie> {
    editing.rows().cloned().collect()
}

pub(crate) fn sorted_rows(lines: &[String]) -> Result<Vec<Tie>, &'static str> {
    let mut rows: Vec<Tie> = table_of(lines)?.rows().cloned().collect();
    rows.sort();
    Ok(rows)
}

pub(crate) fn standing_side(
    merged: TiesMerged,
    side: MergeSide,
) -> Result<TiesTable, &'static str> {
    merged.standing(side).ok_or("a standing table")
}

pub(crate) fn has_line(text: &str, wanted: &str) -> bool {
    text.lines().any(|line| line == wanted)
}

pub(crate) fn nine_nodes() -> Vec<String> {
    (1..=9).map(|n| format!("aaaaaaa{n}")).collect()
}

pub(crate) fn files() -> Vec<(&'static str, String)> {
    vec![
        ("crates/x/Cargo.toml", MANIFEST.to_owned()),
        ("crates/x/src/lib.rs", LIB.to_owned()),
        (
            "crates/x/src/other.rs",
            "pub fn elsewhere() {}\n".to_owned(),
        ),
        ("docs/c.md", "# Intro\n\ntext\n".to_owned()),
    ]
}

fn standing_lines() -> Vec<String> {
    vec![
        host("aaaaaaa1", "carries", "src/lib.rs", "alpha"),
        host("aaaaaaa2", "carries", "src/lib.rs", "gone_fn"),
        host("aaaaaaa3", "carries", "src/missing.rs", ""),
        host("aaaaaaa4", "verifies", "src/lib.rs", "beta"),
        "aaaaaaa6\tcccccccc:Intro\t\tpage\thost".to_owned(),
    ]
}

pub(crate) fn with_manifest(extra: &[(&'static str, &str)]) -> Vec<(&'static str, String)> {
    let mut all = vec![("crates/x/Cargo.toml", MANIFEST.to_owned())];
    all.extend(extra.iter().map(|(name, text)| (*name, (*text).to_owned())));
    all
}

struct Counting {
    files: BTreeMap<RepoPath, String>,
    calls: Arc<AtomicUsize>,
}

impl Files for Counting {
    fn open(&self, path: &RepoPath, into: &mut Sink<'_>) -> Result<bool, Unreadable> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        self.files.open(path, into)
    }

    fn is_file(&self, path: &RepoPath) -> Result<bool, Unreadable> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        self.files.is_file(path)
    }

    fn is_dir(&self, dir: &RepoDir) -> Result<bool, Unreadable> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        self.files.is_dir(dir)
    }

    fn paths(&self, dir: &RepoDir) -> Result<Vec<RepoPath>, Unreadable> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        self.files.paths(dir)
    }
}

pub(crate) struct FailOnPath {
    pub(crate) files: BTreeMap<RepoPath, String>,
    pub(crate) broken: RepoPath,
    pub(crate) of_the_files: bool,
}

impl Files for FailOnPath {
    fn open(&self, at: &RepoPath, into: &mut Sink<'_>) -> Result<bool, Unreadable> {
        if *at == self.broken {
            let reason = fair_base::said!("simulated path fault");
            return if self.of_the_files {
                Err(Unreadable::undecodable(at, reason))
            } else {
                Err(Unreadable::unread(at, Failure::IO, reason))
            };
        }
        self.files.open(at, into)
    }

    fn is_file(&self, at: &RepoPath) -> Result<bool, Unreadable> {
        self.files.is_file(at)
    }

    fn is_dir(&self, d: &RepoDir) -> Result<bool, Unreadable> {
        self.files.is_dir(d)
    }

    fn paths(&self, d: &RepoDir) -> Result<Vec<RepoPath>, Unreadable> {
        self.files.paths(d)
    }
}

pub(crate) struct FaultyFiles {
    pub(crate) of_the_files: bool,
}

impl Files for FaultyFiles {
    fn open(&self, path: &RepoPath, _: &mut Sink<'_>) -> Result<bool, Unreadable> {
        let reason = fair_base::said!("simulated read fault");
        if self.of_the_files {
            Err(Unreadable::undecodable(path, reason))
        } else {
            Err(Unreadable::unread(path, Failure::IO, reason))
        }
    }

    fn is_file(&self, _: &RepoPath) -> Result<bool, Unreadable> {
        Ok(false)
    }

    fn is_dir(&self, _: &RepoDir) -> Result<bool, Unreadable> {
        Ok(false)
    }

    fn paths(&self, _: &RepoDir) -> Result<Vec<RepoPath>, Unreadable> {
        Ok(Vec::new())
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "a test owns the revision it reads"
)]
fn reading_of(files: &BTreeMap<RepoPath, String>, calls: &Arc<AtomicUsize>) -> CodeFiles {
    let shared: Arc<dyn Files + Send + Sync> = Arc::new(Counting {
        files: files.clone(),
        calls: Arc::clone(calls),
    });
    CodeFiles::new(shared)
}

pub(crate) struct World {
    pub(crate) calls: Arc<AtomicUsize>,
    pub(crate) reading: CodeFiles,
    pub(crate) table: TiesTable,
    pub(crate) nodes: BTreeMap<NodeKey, TiedNode>,
    pub(crate) deliverables: Vec<CodeDeliverable>,
    pub(crate) pages: BTreeMap<NodeKey, RepoPath>,
    pub(crate) unplaced: BTreeSet<NodeKey>,
}

impl World {
    pub(crate) fn new(
        files: &[(&str, String)],
        lines: &[String],
        nodes: &[String],
    ) -> Result<World, &'static str> {
        let mut held = BTreeMap::new();
        for (name, text) in files {
            held.insert(path(name)?, text.clone());
        }
        let mut known = BTreeMap::new();
        for node in nodes {
            known.insert(
                key(node)?,
                TiedNode {
                    fingerprint: ShortHash::of(node),
                    within: None,
                },
            );
        }
        let mut pages = BTreeMap::new();
        pages.insert(key("cccccccc")?, path("docs/c.md")?);
        let calls = Arc::new(AtomicUsize::new(0));
        Ok(World {
            reading: reading_of(&held, &calls),
            calls,
            table: table_of(lines)?,
            nodes: known,
            deliverables: vec![CodeDeliverable {
                key: key(DELIVERABLE)?,
                dir: dir("crates/x/")?,
            }],
            pages,
            unplaced: BTreeSet::new(),
        })
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "a test of the ties builds the parts of the revision it owns"
    )]
    pub(crate) fn parts(&self) -> TiedParts<'_> {
        TiedParts::new(
            &self.table,
            &self.reading,
            &self.nodes,
            &self.deliverables,
            &self.pages,
            &self.unplaced,
        )
    }

    pub(crate) fn read(&self) -> Result<TiesAt, &'static str> {
        TiesAt::read(self.parts()).map_err(|_| "a revision that reads")
    }
}

pub(crate) fn standing() -> Result<World, &'static str> {
    World::new(&files(), &standing_lines(), &nine_nodes())
}

pub(crate) struct Followed {
    pub(crate) moved: Vec<(Tie, Tie)>,
    pub(crate) asked: Vec<Tie>,
    pub(crate) has_moved: bool,
}

pub(crate) fn moves_between(
    before: &World,
    later: &World,
    renames: &[(&str, &str)],
    changed: &[&str],
) -> Result<Moves, &'static str> {
    let renames: Vec<Rename> = renames
        .iter()
        .map(|(from, to)| {
            Ok(Rename {
                from: path(from)?,
                to: path(to)?,
            })
        })
        .collect::<Result<_, &'static str>>()?;
    let changed: Vec<RepoPath> = changed
        .iter()
        .map(|each| path(each))
        .collect::<Result<_, _>>()?;
    CommitSpan::new(before.parts(), later.parts(), &renames, &changed)
        .follow()
        .map_err(|_| "a commit that follows")
}

pub(crate) fn follow(
    prior: &[(&str, String)],
    after: &[(&str, String)],
    lines: &[String],
    renames: &[(&str, &str)],
    changed: &[&str],
) -> Result<Followed, &'static str> {
    let before = World::new(prior, lines, &nine_nodes())?;
    let later = World::new(after, lines, &nine_nodes())?;
    let moves = moves_between(&before, &later, renames, changed)?;
    Ok(Followed {
        has_moved: moves.has_moved(),
        moved: moves
            .moved_pairs()
            .map(|(was, now)| (was.clone(), now.clone()))
            .collect(),
        asked: moves.asked.clone(),
    })
}

pub(crate) fn long_fn(name: &str, seed: usize) -> String {
    format!(
        "pub fn {name}(x: u32) -> u32 {{\n    let a = x + {seed};\n    let b = a * {seed};\n    \
         let c = b - {seed};\n    a + b + c\n}}\n"
    )
}
