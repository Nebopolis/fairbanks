//! The revision reads of the crate's bulk operations grow no faster than their rows.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use fair_base::{Files, NodeKey, Rename, RepoDir, RepoPath, ShortHash, Sink, TiedNode, Unreadable};
use fair_code::CodeFiles;
use fair_form::Format as _;
use fair_ties::{
    CodeAt, CodeDeliverable, CodeRole, CommitSpan, FileAt, Moves, Recorder, Tie, TieRows as _,
    TiedParts, TiesAt, TiesEditing, TiesTable,
};

type Check = Result<(), &'static str>;
// What a run produced, none when it produced nothing.
type Work = Box<dyn FnOnce() -> usize>;

const DELIVERABLE: &str = "bbbbbbb1";
const MANIFEST: &str = "[package]\nname = \"x\"\nversion = \"0.1.0\"\n";
const ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
const SMALL: usize = 250;
const LARGE: usize = 2000;
const SLACK: u64 = 64;

fn key(text: &str) -> Result<NodeKey, &'static str> {
    text.parse().map_err(|_| "a node key")
}

fn path(text: &str) -> Result<RepoPath, &'static str> {
    text.parse().map_err(|_| "a repository path")
}

fn node_text(i: usize) -> String {
    let mut left = i + 1;
    let mut text = String::new();
    for _ in 0..8 {
        text.push(char::from(ALPHABET[left % 32]));
        left /= 32;
    }
    text
}

fn line(node: &str, role: &str, file: &str, item: &str, tail: &str) -> String {
    format!("{node}\t{DELIVERABLE}:{file}\t{item}\t{role}\t{tail}")
}

fn table_of(lines: &[String]) -> Result<TiesTable, &'static str> {
    let mut text = String::from("# fair-ties 2\n");
    for each in lines {
        text.push_str(each);
        text.push('\n');
    }
    TiesTable::read_bytes(text.as_bytes()).map_err(|_| "a table that reads")
}

// Each node holds a carries row and a tests row, both of its one item.
fn rows_of(n: usize, dir: &str, tail: &str) -> Vec<String> {
    let mut rows = Vec::new();
    for i in 0..n {
        let node = node_text(i);
        let file = format!("{dir}f{i}.rs");
        let item = format!("f{i}");
        rows.push(line(&node, "carries", &file, &item, tail));
        rows.push(line(&node, "tests", &file, &item, tail));
    }
    rows
}

// A revision that counts each question put to it, which is the work of an operation that
// reads code, and does not depend on the machine's load.
struct Counting {
    files: BTreeMap<RepoPath, String>,
    asked: Arc<AtomicU64>,
}

impl Files for Counting {
    fn open(&self, at: &RepoPath, into: &mut Sink<'_>) -> Result<bool, Unreadable> {
        self.asked.fetch_add(1, Ordering::Relaxed);
        self.files.open(at, into)
    }

    fn paths(&self, dir: &RepoDir) -> Result<Vec<RepoPath>, Unreadable> {
        self.asked.fetch_add(1, Ordering::Relaxed);
        self.files.paths(dir)
    }

    fn is_file(&self, at: &RepoPath) -> Result<bool, Unreadable> {
        self.asked.fetch_add(1, Ordering::Relaxed);
        self.files.is_file(at)
    }

    fn is_dir(&self, dir: &RepoDir) -> Result<bool, Unreadable> {
        self.asked.fetch_add(1, Ordering::Relaxed);
        self.files.is_dir(dir)
    }
}

// The revision reads of one run of the work `setup` builds over `n` rows, less its setup's own.
fn reads_of(
    n: usize,
    setup: &impl Fn(usize, &Arc<AtomicU64>) -> Result<Work, &'static str>,
) -> Result<u64, &'static str> {
    let asked = Arc::new(AtomicU64::new(0));
    let work = setup(n, &asked)?;
    let before = asked.load(Ordering::Relaxed);
    if work() == 0 {
        return Err("the work produced nothing");
    }
    Ok(asked.load(Ordering::Relaxed) - before)
}

fn assert_reads_scale(
    what: &str,
    setup: impl Fn(usize, &Arc<AtomicU64>) -> Result<Work, &'static str>,
) -> Check {
    let small = reads_of(SMALL, &setup)?;
    let large = reads_of(LARGE, &setup)?;
    let times = u64::try_from(LARGE / SMALL).unwrap_or(u64::MAX);
    assert!(small > 0, "{what}: no revision reads were counted");
    assert!(
        large <= times * small + SLACK,
        "{what}: {LARGE} rows made {large} revision calls against {small} for {SMALL}"
    );
    Ok(())
}

#[expect(
    clippy::disallowed_methods,
    reason = "a test owns the revision it reads"
)]
fn reading_of(files: BTreeMap<RepoPath, String>, asked: &Arc<AtomicU64>) -> CodeFiles {
    let shared: Arc<dyn Files + Send + Sync> = Arc::new(Counting {
        files,
        asked: Arc::clone(asked),
    });
    CodeFiles::new(shared)
}

struct World {
    reading: CodeFiles,
    table: TiesTable,
    nodes: BTreeMap<NodeKey, TiedNode>,
    deliverables: Vec<CodeDeliverable>,
    pages: BTreeMap<NodeKey, RepoPath>,
    unplaced: BTreeSet<NodeKey>,
}

impl World {
    fn new(
        n: usize,
        dir: &str,
        lines: &[String],
        asked: &Arc<AtomicU64>,
    ) -> Result<World, &'static str> {
        let mut files = BTreeMap::new();
        files.insert(path("crates/x/Cargo.toml")?, MANIFEST.to_owned());
        let mut nodes = BTreeMap::new();
        for i in 0..n {
            files.insert(
                path(&format!("crates/x/{dir}f{i}.rs"))?,
                format!("pub fn f{i}() {{}}\n"),
            );
            let node = node_text(i);
            nodes.insert(
                key(&node)?,
                TiedNode {
                    fingerprint: ShortHash::of(&node),
                    within: None,
                },
            );
        }
        let folder: RepoDir = "crates/x/".parse().map_err(|_| "a directory")?;
        Ok(World {
            reading: reading_of(files, asked),
            table: table_of(lines)?,
            nodes,
            deliverables: vec![CodeDeliverable {
                key: key(DELIVERABLE)?,
                dir: folder,
            }],
            pages: BTreeMap::new(),
            unplaced: BTreeSet::new(),
        })
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "a test of the ties builds the parts of the revision it owns"
    )]
    fn parts(&self) -> TiedParts<'_> {
        TiedParts::new(
            &self.table,
            &self.reading,
            &self.nodes,
            &self.deliverables,
            &self.pages,
            &self.unplaced,
        )
    }
}

fn standing(n: usize, asked: &Arc<AtomicU64>) -> Result<World, &'static str> {
    World::new(n, "src/", &rows_of(n, "src/", "host"), asked)
}

struct Renamed {
    prior: World,
    after: World,
    renames: Vec<Rename>,
    changed: Vec<RepoPath>,
}

fn renamed(n: usize, asked: &Arc<AtomicU64>) -> Result<Renamed, &'static str> {
    let lines = rows_of(n, "src/old/", "host");
    let mut renames = Vec::new();
    let mut changed = Vec::new();
    for i in 0..n {
        renames.push(Rename {
            from: path(&format!("crates/x/src/old/f{i}.rs"))?,
            to: path(&format!("crates/x/src/new/f{i}.rs"))?,
        });
        changed.push(path(&format!("crates/x/src/new/f{i}.rs"))?);
    }
    Ok(Renamed {
        prior: World::new(n, "src/old/", &lines, asked)?,
        after: World::new(n, "src/new/", &lines, asked)?,
        renames,
        changed,
    })
}

#[test]
fn reading_a_revision_with_rows_of_each_node_scales_sub_quadratically() -> Check {
    assert_reads_scale("TiesAt::read", |n, asked| {
        let world = standing(n, asked)?;
        let first = key(&node_text(0))?;
        Ok(Box::new(move || {
            let read = TiesAt::read(world.parts());
            usize::from(read.is_ok_and(|ties| ties.of_node(first).count() == 2))
        }))
    })
}

#[test]
fn opening_an_edit_over_a_revision_scales_sub_quadratically() -> Check {
    assert_reads_scale("TiesEditing::over", |n, asked| {
        let world = standing(n, asked)?;
        let at = CodeAt {
            file: FileAt {
                deliverable: key(DELIVERABLE)?,
                path: "src/f1.rs".parse().map_err(|_| "a path")?,
            },
            item: Some("f1".parse().map_err(|_| "a cell")?),
        };
        let fresh = Tie::code(
            key(&node_text(0))?,
            CodeRole::CARRIES,
            at,
            Recorder::Worker,
            None,
        );
        Ok(Box::new(move || {
            let mut editing = TiesEditing::over(world.parts());
            usize::from(matches!(editing.tie(fresh), Ok(Ok(()))) && editing.table().is_some())
        }))
    })
}

#[test]
fn restamping_the_rows_of_every_node_scales_sub_quadratically() -> Check {
    assert_reads_scale("TiesEditing::restamp", |n, asked| {
        let world = standing(n, asked)?;
        Ok(Box::new(move || {
            let mut editing = TiesEditing::over(world.parts());
            usize::from(
                matches!(editing.restamp(&BTreeMap::new()), Ok(true)) && editing.table().is_some(),
            )
        }))
    })
}

#[test]
fn following_a_commit_that_renamed_every_file_scales_sub_quadratically() -> Check {
    assert_reads_scale("CommitSpan::follow", |n, asked| {
        let Renamed {
            prior,
            after,
            renames,
            changed,
        } = renamed(n, asked)?;
        Ok(Box::new(move || {
            CommitSpan::new(prior.parts(), after.parts(), &renames, &changed)
                .follow()
                .map_or(0, |moves| {
                    let pairs = moves.moved_pairs().count();
                    if pairs == 2 * n { pairs } else { 0 }
                })
        }))
    })
}

#[test]
fn applying_the_moves_of_every_row_scales_sub_quadratically() -> Check {
    assert_reads_scale("TiesEditing::move_rows", |n, asked| {
        let Renamed {
            prior,
            after,
            renames,
            changed,
        } = renamed(n, asked)?;
        let moves: Moves = CommitSpan::new(prior.parts(), after.parts(), &renames, &changed)
            .follow()
            .map_err(|_| "a commit that follows")?;
        // The edit reads a revision of its own, since the follow's reading caches what it read.
        let edited = renamed(n, asked)?.after;
        Ok(Box::new(move || {
            let mut editing = TiesEditing::over(edited.parts());
            let kept = editing.move_rows(&moves).is_ok()
                && editing.table().is_some_and(|t| t.rows().count() == 2 * n);
            if kept { moves.moved_pairs().count() } else { 0 }
        }))
    })
}
