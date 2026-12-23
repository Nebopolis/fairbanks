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
pub(crate) const LIB: &str = "pub fn alpha() {}\n\npub fn beta() {}\n\npub fn gamma() {}\n";

pub(crate) fn key(text: &str) -> Result<NodeKey, &'static str> {
    todo!()
}

pub(crate) fn cell(text: &str) -> Result<Cell, &'static str> {
    todo!()
}

pub(crate) fn rel(text: &str) -> Result<InDeliverable, &'static str> {
    todo!()
}

pub(crate) fn path(text: &str) -> Result<RepoPath, &'static str> {
    todo!()
}

pub(crate) fn dir(text: &str) -> Result<RepoDir, &'static str> {
    todo!()
}

pub(crate) fn lib_path() -> Result<RepoPath, &'static str> {
    todo!()
}

pub(crate) fn at(file: &str, item: Option<&str>) -> Result<CodeAt, &'static str> {
    todo!()
}

pub(crate) fn carries(node: &str, file: &str, item: Option<&str>) -> Result<Tie, &'static str> {
    todo!()
}

pub(crate) fn whole(node: &str, file: &str) -> Result<Tie, &'static str> {
    todo!()
}

pub(crate) fn line(node: &str, role: &str, file: &str, item: &str, tail: &str) -> String {
    todo!()
}

pub(crate) fn host(node: &str, role: &str, file: &str, item: &str) -> String {
    todo!()
}

pub(crate) fn table_text_of(lines: &[String]) -> String {
    todo!()
}

pub(crate) fn table_of(lines: &[String]) -> Result<TiesTable, &'static str> {
    todo!()
}

pub(crate) fn render(table: &TiesTable) -> String {
    todo!()
}

pub(crate) fn rows_now(editing: &TiesEditing<'_>) -> Vec<Tie> {
    todo!()
}

pub(crate) fn sorted_rows(lines: &[String]) -> Result<Vec<Tie>, &'static str> {
    todo!()
}

pub(crate) fn standing_side(
    merged: TiesMerged,
    side: MergeSide,
) -> Result<TiesTable, &'static str> {
    todo!()
}

pub(crate) fn has_line(text: &str, wanted: &str) -> bool {
    todo!()
}

pub(crate) fn nine_nodes() -> Vec<String> {
    todo!()
}

pub(crate) fn files() -> Vec<(&'static str, String)> {
    todo!()
}

pub(crate) fn standing_lines() -> Vec<String> {
    todo!()
}

pub(crate) fn with_manifest(extra: &[(&'static str, &str)]) -> Vec<(&'static str, String)> {
    todo!()
}

pub(crate) struct Counting {
    pub(crate) files: BTreeMap<RepoPath, String>,
    pub(crate) calls: Arc<AtomicUsize>,
}

impl Files for Counting {
    fn open(&self, path: &RepoPath, into: &mut Sink<'_>) -> Result<bool, Unreadable> {
        todo!()
    }

    fn is_file(&self, path: &RepoPath) -> Result<bool, Unreadable> {
        todo!()
    }

    fn is_dir(&self, dir: &RepoDir) -> Result<bool, Unreadable> {
        todo!()
    }

    fn paths(&self, dir: &RepoDir) -> Result<Vec<RepoPath>, Unreadable> {
        todo!()
    }
}

pub(crate) struct FailOnPath {
    pub(crate) files: BTreeMap<RepoPath, String>,
    pub(crate) broken: RepoPath,
    pub(crate) of_the_files: bool,
}

impl Files for FailOnPath {
    fn open(&self, at: &RepoPath, into: &mut Sink<'_>) -> Result<bool, Unreadable> {
        todo!()
    }

    fn is_file(&self, at: &RepoPath) -> Result<bool, Unreadable> {
        todo!()
    }

    fn is_dir(&self, d: &RepoDir) -> Result<bool, Unreadable> {
        todo!()
    }

    fn paths(&self, d: &RepoDir) -> Result<Vec<RepoPath>, Unreadable> {
        todo!()
    }
}

pub(crate) struct FaultyFiles {
    pub(crate) of_the_files: bool,
}

impl Files for FaultyFiles {
    fn open(&self, path: &RepoPath, _: &mut Sink<'_>) -> Result<bool, Unreadable> {
        todo!()
    }

    fn is_file(&self, _: &RepoPath) -> Result<bool, Unreadable> {
        todo!()
    }

    fn is_dir(&self, _: &RepoDir) -> Result<bool, Unreadable> {
        todo!()
    }

    fn paths(&self, _: &RepoDir) -> Result<Vec<RepoPath>, Unreadable> {
        todo!()
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "a test owns the revision it reads"
)]
pub(crate) fn reading_of(
    files: &BTreeMap<RepoPath, String>,
    calls: &Arc<AtomicUsize>,
) -> CodeFiles {
    todo!()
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
        todo!()
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "a test of the ties builds the parts of the revision it owns"
    )]
    pub(crate) fn parts(&self) -> TiedParts<'_> {
        todo!()
    }

    pub(crate) fn read(&self) -> Result<TiesAt, &'static str> {
        todo!()
    }
}

pub(crate) fn standing() -> Result<World, &'static str> {
    todo!()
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
    todo!()
}

pub(crate) fn follow(
    prior: &[(&str, String)],
    after: &[(&str, String)],
    lines: &[String],
    renames: &[(&str, &str)],
    changed: &[&str],
) -> Result<Followed, &'static str> {
    todo!()
}

pub(crate) fn long_fn(name: &str, seed: usize) -> String {
    todo!()
}
