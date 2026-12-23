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
    todo!()
}

fn path(text: &str) -> Result<RepoPath, &'static str> {
    todo!()
}

fn node_text(i: usize) -> String {
    todo!()
}

fn line(node: &str, role: &str, file: &str, item: &str, tail: &str) -> String {
    todo!()
}

fn table_of(lines: &[String]) -> Result<TiesTable, &'static str> {
    todo!()
}

// Each node holds a carries row and a tests row, both of its one item.
fn rows_of(n: usize, dir: &str, tail: &str) -> Vec<String> {
    todo!()
}

// A revision that counts each question put to it, which is the work of an operation that
// reads code, and does not depend on the machine's load.
struct Counting {
    files: BTreeMap<RepoPath, String>,
    asked: Arc<AtomicU64>,
}

impl Files for Counting {
    fn open(&self, at: &RepoPath, into: &mut Sink<'_>) -> Result<bool, Unreadable> {
        todo!()
    }

    fn paths(&self, dir: &RepoDir) -> Result<Vec<RepoPath>, Unreadable> {
        todo!()
    }

    fn is_file(&self, at: &RepoPath) -> Result<bool, Unreadable> {
        todo!()
    }

    fn is_dir(&self, dir: &RepoDir) -> Result<bool, Unreadable> {
        todo!()
    }
}

// The revision reads of one run of the work `setup` builds over `n` rows, less its setup's own.
fn reads_of(
    n: usize,
    setup: &impl Fn(usize, &Arc<AtomicU64>) -> Result<Work, &'static str>,
) -> Result<u64, &'static str> {
    todo!()
}

fn assert_reads_scale(
    what: &str,
    setup: impl Fn(usize, &Arc<AtomicU64>) -> Result<Work, &'static str>,
) -> Check {
    todo!()
}

#[expect(
    clippy::disallowed_methods,
    reason = "a test owns the revision it reads"
)]
fn reading_of(files: BTreeMap<RepoPath, String>, asked: &Arc<AtomicU64>) -> CodeFiles {
    todo!()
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
        todo!()
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "a test of the ties builds the parts of the revision it owns"
    )]
    fn parts(&self) -> TiedParts<'_> {
        todo!()
    }
}

fn standing(n: usize, asked: &Arc<AtomicU64>) -> Result<World, &'static str> {
    todo!()
}

struct Renamed {
    prior: World,
    after: World,
    renames: Vec<Rename>,
    changed: Vec<RepoPath>,
}

fn renamed(n: usize, asked: &Arc<AtomicU64>) -> Result<Renamed, &'static str> {
    todo!()
}

#[test]
fn reading_a_revision_with_rows_of_each_node_scales_sub_quadratically() -> Check {
    todo!()
}

#[test]
fn opening_an_edit_over_a_revision_scales_sub_quadratically() -> Check {
    todo!()
}

#[test]
fn restamping_the_rows_of_every_node_scales_sub_quadratically() -> Check {
    todo!()
}

#[test]
fn following_a_commit_that_renamed_every_file_scales_sub_quadratically() -> Check {
    todo!()
}

#[test]
fn applying_the_moves_of_every_row_scales_sub_quadratically() -> Check {
    todo!()
}
