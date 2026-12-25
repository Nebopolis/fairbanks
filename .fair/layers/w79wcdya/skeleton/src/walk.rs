//! A checkout's files walked as gix's directory walk lists them, for one of
//! the reads this crate makes, each a case of one closed enum that fixes its
//! ignore rules and what it lists: the untracked files, the ignored files a
//! pattern file names, and the files the index does not hold.

use gix::dir::walk::{Action, Delegate, EmissionMode};
use gix::dir::{EntryRef, entry};
use gix::worktree::stack::state::ignore::Source;

use crate::checkout::io;
use crate::store::{failed, spelt};
use crate::{Git, GitError, PathRule};
use fair_base::RepoPath;

/// One of the reads of a checkout's files this crate makes.
#[derive(Clone, Copy)]
pub(crate) enum Walk<'a> {
    /// The untracked files the rules name, under the repository's own ignore files and the user's global one, leaving out the caller's folders.
    Untracked(&'a [PathRule]),
    /// The ignored files that the patterns in a file of the checkout name, each file under an ignored folder among them.
    IgnoredBy(&'a RepoPath),
    /// Every file the rules name that the index does not hold, whatever an ignore rule says.
    OutsideIndex(&'a [PathRule]),
}

impl<'a> Walk<'a> {
    /// Whether the walk lists a file of `status`.
    fn lists(self, status: entry::Status) -> bool {
        todo!()
    }

    /// The rules that name what it lists; the ignored files of a pattern file are the whole checkout's.
    fn rules(self) -> &'a [PathRule] {
        todo!()
    }
}

/// What a walk lists of what it is shown: the files of one read.
struct Listed<'a> {
    walk: Walk<'a>,
    paths: Vec<RepoPath>,
}

impl Delegate for Listed<'_> {
    fn emit(&mut self, entry: EntryRef<'_>, _: Option<entry::Status>) -> Action {
        todo!()
    }

    fn can_recurse(
        &mut self,
        entry: EntryRef<'_>,
        for_deletion: Option<gix::dir::walk::ForDeletionMode>,
        worktree_root_is_repository: bool,
    ) -> bool {
        todo!()
    }
}

/// The user's global ignore file, if there is one: `core.excludesFile`, else git's under the user's config folder.
fn global_file(repo: &gix::Repository) -> Option<std::path::PathBuf> {
    todo!()
}

/// The patterns of the ignore file at `path`, read by gix, anchored at `root` when given; `None` when there is no file.
fn ignore_file(
    path: &std::path::Path,
    root: Option<&std::path::Path>,
    parse: gix::ignore::search::Ignore,
) -> std::io::Result<Option<gix::glob::search::pattern::List<gix::ignore::search::Ignore>>> {
    todo!()
}

/// The search of `rules` as `repo` reads their pathspecs, each from the checkout's top.
fn search(repo: &gix::Repository, rules: &[PathRule]) -> Result<gix::pathspec::Search, GitError> {
    todo!()
}

impl Git {
    /// The files of this checkout that `walk` lists, in path order.
    pub(crate) fn walk(
        &self,
        repo: &gix::Repository,
        walk: Walk<'_>,
    ) -> Result<Vec<RepoPath>, GitError> {
        todo!()
    }
}
