//! The in-memory time of the crate's bulk operations grows no faster than their rows, and
//! opening an edit for one tie asks a revision no more as its rows grow.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use fair_base::{Files, NodeKey, Rename, RepoDir, RepoPath, ShortHash, Sink, TiedNode, Unreadable};
use fair_code::CodeFiles;
use fair_form::Format as _;
use fair_ties::{
    CodeAt, CodeDeliverable, CodeRole, CommitSpan, FileAt, Moves, Recorder, Tie, TieRows as _,
    TiedParts, TiesAt, TiesEditing, TiesTable,
};

type Check = Result<(), &'static str>;

const DELIVERABLE: &str = "bbbbbbb1";
const MANIFEST: &str = "[package]\nname = \"x\"\nversion = \"0.1.0\"\n";
const ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
const SMALL: usize = 250;
const LARGE: usize = 2000;
const HUGE: usize = 4000;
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

// A revision that counts each question put to it, which does not depend on the machine's load.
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
        for i in 0..n {
            files.insert(
                path(&format!("crates/x/{dir}f{i}.rs"))?,
                format!("pub fn f{i}() {{}}\n"),
            );
        }
        World::holding(files, n, lines, asked)
    }

    fn holding(
        mut files: BTreeMap<RepoPath, String>,
        n: usize,
        lines: &[String],
        asked: &Arc<AtomicU64>,
    ) -> Result<World, &'static str> {
        files.insert(path("crates/x/Cargo.toml")?, MANIFEST.to_owned());
        let mut nodes = BTreeMap::new();
        for i in 0..n {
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

// The least time of a few runs after a first one that reads the files, so it holds only the
// work done in memory. Each run times its own operation, apart from what it sets up.
fn least_time(
    mut run: impl FnMut() -> Result<Duration, &'static str>,
) -> Result<Duration, &'static str> {
    run()?;
    let mut least = Duration::MAX;
    for _ in 0..3 {
        least = least.min(run()?);
    }
    Ok(least)
}

fn assert_time_scales(what: &str, time: impl Fn(usize) -> Result<Duration, &'static str>) -> Check {
    let times = u32::try_from(HUGE / SMALL).unwrap_or(u32::MAX);
    // Three times linear growth absorbs cache effects and load; quadratic growth is far past it.
    assert_time_within(what, (SMALL, HUGE), times * 3, time)
}

fn assert_time_within(
    what: &str,
    (few, many): (usize, usize),
    factor: u32,
    time: impl Fn(usize) -> Result<Duration, &'static str>,
) -> Check {
    let small = time(few)?;
    let large = time(many)?;
    assert!(
        large <= small * factor,
        "{what}: size {many} took {large:?} against {small:?} for {few}"
    );
    Ok(())
}

#[test]
fn reading_a_revision_with_rows_of_each_node_scales_sub_quadratically() -> Check {
    assert_time_scales("TiesAt::read", |n| {
        let world = standing(n, &Arc::default())?;
        let first = key(&node_text(0))?;
        least_time(|| {
            let start = Instant::now();
            let read = TiesAt::read(world.parts());
            let took = start.elapsed();
            if read.is_ok_and(|ties| ties.of_node(first).count() == 2) {
                Ok(took)
            } else {
                Err("a read that holds the rows of a node")
            }
        })
    })
}

// The revision calls of opening an edit over `n` nodes and putting one tie in it. The rows'
// files are outside `src/`, since reading a file there scans all of `src/` for macros.
fn calls_of_one_tie(n: usize) -> Result<u64, &'static str> {
    let asked = Arc::new(AtomicU64::new(0));
    let mut files = BTreeMap::new();
    for i in 0..n {
        files.insert(
            path(&format!("crates/x/more/f{i}.rs"))?,
            format!("pub fn f{i}() {{}}\n"),
        );
    }
    files.insert(path("crates/x/src/one.rs")?, "pub fn one() {}\n".to_owned());
    let world = World::holding(files, n, &rows_of(n, "more/", "host"), &asked)?;
    let at = CodeAt {
        file: FileAt {
            deliverable: key(DELIVERABLE)?,
            path: "src/one.rs".parse().map_err(|_| "a path")?,
        },
        item: Some("one".parse().map_err(|_| "a cell")?),
    };
    let fresh = Tie::code(
        key(&node_text(0))?,
        CodeRole::CARRIES,
        at,
        Recorder::Worker,
        None,
    );
    let before = asked.load(Ordering::Relaxed);
    let mut editing = TiesEditing::over(world.parts());
    if !matches!(editing.tie(fresh), Ok(Ok(()))) || editing.table().is_none() {
        return Err("a tie that is put");
    }
    Ok(asked.load(Ordering::Relaxed) - before)
}

#[test]
fn opening_an_edit_for_one_tie_asks_no_more_as_rows_grow() -> Check {
    let small = calls_of_one_tie(SMALL)?;
    let large = calls_of_one_tie(LARGE)?;
    assert!(small > 0, "no revision calls were counted");
    assert!(
        large <= small + SLACK,
        "{LARGE} nodes made {large} revision calls against {small} for {SMALL}"
    );
    Ok(())
}

#[test]
fn restamping_the_rows_of_every_node_scales_sub_quadratically() -> Check {
    assert_time_scales("TiesEditing::restamp", |n| {
        let world = standing(n, &Arc::default())?;
        let agreed = BTreeMap::new();
        least_time(|| {
            let mut editing = TiesEditing::over(world.parts());
            let start = Instant::now();
            let moved = editing.restamp(&agreed);
            let took = start.elapsed();
            if matches!(moved, Ok(true)) && editing.table().is_some() {
                Ok(took)
            } else {
                Err("a restamp that moves a row")
            }
        })
    })
}

#[test]
fn following_a_commit_that_renamed_every_file_scales_sub_quadratically() -> Check {
    assert_time_scales("CommitSpan::follow", |n| {
        let Renamed {
            prior,
            after,
            renames,
            changed,
        } = renamed(n, &Arc::default())?;
        let span = CommitSpan::new(prior.parts(), after.parts(), &renames, &changed);
        least_time(|| {
            let start = Instant::now();
            let moves = span.follow();
            let took = start.elapsed();
            if moves.is_ok_and(|moves| moves.moved_pairs().count() == 2 * n) {
                Ok(took)
            } else {
                Err("every row moves")
            }
        })
    })
}

// A revision of `n` files under `dir`, each a type of its own with a method `new`.
fn methods(
    n: usize,
    dir: &str,
    value: u32,
    lines: &[String],
    asked: &Arc<AtomicU64>,
) -> Result<World, &'static str> {
    let mut files = BTreeMap::new();
    for i in 0..n {
        files.insert(
            path(&format!("crates/x/{dir}f{i}.rs"))?,
            format!("pub struct T{i};\nimpl T{i} {{ pub fn new() -> u32 {{ {value} }} }}\n"),
        );
    }
    World::holding(files, n, lines, asked)
}

// The time of following `n` methods that left their files and changed.
fn follow_time(n: usize) -> Result<Duration, &'static str> {
    let asked = Arc::default();
    let mut lines = Vec::new();
    let mut changed = Vec::new();
    for i in 0..n {
        let node = node_text(i);
        let file = format!("src/old/f{i}.rs");
        let item = format!("T{i}::new");
        lines.push(line(&node, "carries", &file, &item, "host"));
        lines.push(line(&node, "tests", &file, &item, "host"));
        changed.push(path(&format!("crates/x/{file}"))?);
        changed.push(path(&format!("crates/x/src/new/f{i}.rs"))?);
    }
    let prior = methods(n, "src/old/", 1, &lines, &asked)?;
    let after = methods(n, "src/new/", 2, &lines, &asked)?;
    let span = CommitSpan::new(prior.parts(), after.parts(), &[], &changed);
    least_time(|| {
        let start = Instant::now();
        let moves = span.follow();
        let took = start.elapsed();
        if moves.is_ok_and(|moves| moves.moved_pairs().count() == 2 * n) {
            Ok(took)
        } else {
            Err("every row moves")
        }
    })
}

#[test]
fn following_moved_methods_of_one_name_scales_sub_quadratically() -> Check {
    assert_time_scales("CommitSpan::follow of moved methods", follow_time)
}

// A function of more than 20 tokens, most of them names that `stem` sets apart.
fn long_function(name: &str, stem: &str, first: &str) -> String {
    let mut terms = first.to_owned();
    for term in 1..16 {
        terms.extend([", ", stem, "_", &term.to_string()]);
    }
    format!("pub fn {name}() {{ let _ = ({terms}); }}\n")
}

// The time of following `n` items whose name now holds the code of another item, and whose own
// code went, edited, to a new name. Each is scored against the new items, and the code now under
// its name against the items that lost theirs.
fn similarity_time(n: usize) -> Result<Duration, &'static str> {
    let asked = Arc::default();
    let mut lines = Vec::new();
    let mut changed = Vec::new();
    let mut before = BTreeMap::new();
    let mut after = BTreeMap::new();
    for i in 0..n {
        let node = node_text(i);
        let file = format!("src/f{i}.rs");
        let item = format!("keep{i}");
        lines.push(line(&node, "carries", &file, &item, "host"));
        lines.push(line(&node, "tests", &file, &item, "host"));
        let at = path(&format!("crates/x/{file}"))?;
        let (x, y) = (format!("x{i}"), format!("y{i}"));
        before.insert(
            at.clone(),
            long_function(&item, &x, &format!("{x}_0"))
                + &long_function(&format!("gone{i}"), &y, &format!("{y}_0")),
        );
        after.insert(
            at.clone(),
            long_function(&item, &y, &format!("{y}_0"))
                + &long_function(&format!("moved{i}"), &x, &format!("z{i}")),
        );
        changed.push(at);
    }
    let prior = World::holding(before, n, &lines, &asked)?;
    let after = World::holding(after, n, &lines, &asked)?;
    let span = CommitSpan::new(prior.parts(), after.parts(), &[], &changed);
    least_time(|| {
        let start = Instant::now();
        let moves = span.follow();
        let took = start.elapsed();
        if moves.is_ok_and(|moves| moves.moved_pairs().count() == 2 * n) {
            Ok(took)
        } else {
            Err("every row follows its code to the new name")
        }
    })
}

// Matching by likeness is pairwise: each lost item may be like any new one of its kind and size.
// So the bound is quadratic, with three times that to absorb load.
#[test]
fn following_renamed_and_edited_items_scales_no_worse_than_their_pairs() -> Check {
    const FEW: usize = 50;
    const MANY: usize = 400;
    let times = u32::try_from(MANY / FEW).unwrap_or(u32::MAX);
    assert_time_within(
        "CommitSpan::follow by likeness",
        (FEW, MANY),
        times * times * 3,
        similarity_time,
    )
}

#[test]
fn asking_what_is_unshown_in_every_file_scales_sub_quadratically() -> Check {
    assert_time_scales("TiesAt::unshown", |n| {
        let mut world = standing(n, &Arc::default())?;
        let stamped = {
            let mut editing = TiesEditing::over(world.parts());
            if !matches!(editing.restamp(&BTreeMap::new()), Ok(true)) {
                return Err("a restamp that moves a row");
            }
            editing.table().ok_or("a stamped table")?
        };
        world.table = stamped;
        // Every node changes after its stamp, so every row lags.
        for node in world.nodes.values_mut() {
            node.fingerprint = ShortHash::of("changed");
        }
        let ties = TiesAt::read(world.parts()).map_err(|_| "a revision that reads")?;
        let deliverable = key(DELIVERABLE)?;
        let files = (0..n)
            .map(|i| format!("src/f{i}.rs").parse())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "a path")?;
        least_time(|| {
            let start = Instant::now();
            let found: usize = (files.iter())
                .map(|file| ties.unshown(deliverable, file).len())
                .sum();
            let took = start.elapsed();
            if found == n {
                Ok(took)
            } else {
                Err("one unshown node in each file")
            }
        })
    })
}

#[test]
fn applying_the_moves_of_every_row_scales_sub_quadratically() -> Check {
    assert_time_scales("TiesEditing::move_rows", |n| {
        let Renamed {
            prior,
            after,
            renames,
            changed,
        } = renamed(n, &Arc::default())?;
        let moves: Moves = CommitSpan::new(prior.parts(), after.parts(), &renames, &changed)
            .follow()
            .map_err(|_| "a commit that follows")?;
        // The edit reads a revision of its own, apart from the one the follow read.
        let edited = renamed(n, &Arc::default())?.after;
        least_time(|| {
            let mut editing = TiesEditing::over(edited.parts());
            let start = Instant::now();
            let applied = editing.move_rows(&moves);
            let took = start.elapsed();
            if applied.is_ok() && editing.table().is_some_and(|t| t.rows().count() == 2 * n) {
                Ok(took)
            } else {
                Err("every row is kept and moved")
            }
        })
    })
}
