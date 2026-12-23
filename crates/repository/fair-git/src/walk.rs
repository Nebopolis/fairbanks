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
        match self {
            Walk::Untracked(_) => status == entry::Status::Untracked,
            Walk::IgnoredBy(_) => matches!(status, entry::Status::Ignored(_)),
            Walk::OutsideIndex(_) => {
                matches!(status, entry::Status::Untracked | entry::Status::Ignored(_))
            }
        }
    }

    /// The rules that name what it lists; the ignored files of a pattern file are the whole checkout's.
    fn rules(self) -> &'a [PathRule] {
        match self {
            Walk::Untracked(rules) | Walk::OutsideIndex(rules) => rules,
            Walk::IgnoredBy(_) => &[],
        }
    }
}

/// What a walk lists of what it is shown: the files of one read.
struct Listed<'a> {
    walk: Walk<'a>,
    paths: Vec<RepoPath>,
}

impl Delegate for Listed<'_> {
    fn emit(&mut self, entry: EntryRef<'_>, _: Option<entry::Status>) -> Action {
        let file = matches!(
            entry.disk_kind,
            Some(entry::Kind::File | entry::Kind::Symlink)
        );
        if file
            && self.walk.lists(entry.status)
            && let Some(path) = spelt(entry.rela_path.as_ref())
        {
            self.paths.push(path);
        }
        Action::Continue(())
    }

    fn can_recurse(
        &mut self,
        entry: EntryRef<'_>,
        for_deletion: Option<gix::dir::walk::ForDeletionMode>,
        worktree_root_is_repository: bool,
    ) -> bool {
        // Each file under an ignored folder is listed, so the walk enters it.
        let into_ignored = !matches!(self.walk, Walk::Untracked(_))
            && matches!(entry.status, entry::Status::Ignored(_))
            && entry.disk_kind == Some(entry::Kind::Directory);
        into_ignored
            || entry.status.can_recurse(
                entry.disk_kind,
                entry.pathspec_match,
                for_deletion,
                worktree_root_is_repository,
            )
    }
}

/// The user's global ignore file, if there is one: `core.excludesFile`, else git's under the user's config folder.
fn global_file(repo: &gix::Repository) -> Option<std::path::PathBuf> {
    let configured = repo
        .config_snapshot()
        .trusted_path("core.excludesFile")
        .ok()
        .flatten();
    configured.or_else(|| {
        gix::path::env::xdg_config("ignore", &mut |name| {
            (fair_os::Env::read::<std::path::PathBuf>(name)
                .present()
                .ok()
                .flatten())
            .map(std::path::PathBuf::into_os_string)
        })
    })
}

/// The patterns of the ignore file at `path`, read by gix, anchored at `root` when given; `None` when there is no file.
fn ignore_file(
    path: &std::path::Path,
    root: Option<&std::path::Path>,
    parse: gix::ignore::search::Ignore,
) -> std::io::Result<Option<gix::glob::search::pattern::List<gix::ignore::search::Ignore>>> {
    let mut buf = Vec::new();
    gix::glob::search::pattern::List::from_file(path, root, true, &mut buf, parse)
}

/// The search of `rules` as `repo` reads their pathspecs, each from the checkout's top.
fn search(repo: &gix::Repository, rules: &[PathRule]) -> Result<gix::pathspec::Search, GitError> {
    let defaults = repo
        .pathspec_defaults()
        .map_err(failed("read the pathspec defaults"))?;
    let patterns = (rules.iter())
        .map(|rule| gix::pathspec::parse(rule.pathspec().as_bytes(), defaults))
        .collect::<Result<Vec<_>, _>>()
        .map_err(failed("read a pathspec"))?;
    let root = repo.workdir().unwrap_or(repo.git_dir());
    gix::pathspec::Search::from_specs(patterns, None, root).map_err(failed("read a pathspec"))
}

impl Git {
    /// The files of this checkout that `walk` lists, in path order.
    pub(crate) fn walk(
        &self,
        repo: &gix::Repository,
        walk: Walk<'_>,
    ) -> Result<Vec<RepoPath>, GitError> {
        let rules = walk.rules();
        // No pathspec would name every file, so a read that names none lists none.
        if rules.is_empty() && !matches!(walk, Walk::IgnoredBy(_)) {
            return Ok(Vec::new());
        }
        let parse = gix::ignore::search::Ignore::default();
        let (given, globals, source) = match walk {
            Walk::Untracked(_) => {
                // The lines the exclude file hides these folders by.
                let leaves_out = (self.caller.leaves_out.iter())
                    .map(|folder| crate::PathRule::dir(folder.clone()).exclude_line());
                let given = gix::ignore::Search::from_overrides(leaves_out, parse);
                let mut globals = gix::ignore::Search::default();
                if let Some(file) = global_file(repo)
                    && let Ok(Some(patterns)) = ignore_file(&file, None, parse)
                {
                    globals.patterns.push(patterns);
                }
                (given, globals, Source::WorktreeThenIdMappingIfNotSkipped)
            }
            Walk::IgnoredBy(file) => {
                let mut given = gix::ignore::Search::default();
                let at = self.root.join(file.as_str());
                match ignore_file(&at, Some(&self.root), parse) {
                    Ok(patterns) => given.patterns.extend(patterns),
                    Err(err) => return Err(io(&at, &err)),
                }
                (given, gix::ignore::Search::default(), Source::IdMapping)
            }
            Walk::OutsideIndex(_) => (
                gix::ignore::Search::default(),
                gix::ignore::Search::default(),
                Source::IdMapping,
            ),
        };
        let ignore = gix::worktree::stack::state::Ignore::new(given, globals, None, source, parse);
        let case = if repo.config_snapshot().boolean("core.ignoreCase") == Some(true) {
            gix::glob::pattern::Case::Fold
        } else {
            gix::glob::pattern::Case::Sensitive
        };
        let state = gix::worktree::stack::State::IgnoreStack(ignore);
        let mut excludes =
            gix::worktree::Stack::new(self.root.to_path_buf(), state, case, Vec::new(), Vec::new());
        let index = repo.index_or_empty().map_err(failed("read the index"))?;
        let mut pathspec = search(repo, rules)?;
        let git_dir = self.git_dir();
        let mut options = gix::dir::walk::Options::from(
            repo.dirwalk_options()
                .map_err(failed("walk the checkout"))?,
        );
        options.emit_untracked = EmissionMode::Matching;
        options.emit_ignored =
            (!matches!(walk, Walk::Untracked(_))).then_some(EmissionMode::Matching);
        options.emit_pruned = false;
        options.emit_tracked = false;
        options.recurse_repositories = false;
        let context = gix::dir::walk::Context {
            should_interrupt: None,
            git_dir_realpath: &git_dir,
            current_dir: &self.root,
            index: &index,
            ignore_case_index_lookup: None,
            pathspec: &mut pathspec,
            pathspec_attributes: &mut |_, _, _, _| false,
            excludes: Some(&mut excludes),
            objects: &repo.objects,
            explicit_traversal_root: None,
        };
        let mut listed = Listed {
            walk,
            paths: Vec::new(),
        };
        gix::dir::walk(&self.root, context, options, &mut listed)
            .map_err(failed("walk the checkout"))?;
        listed.paths.sort();
        listed.paths.dedup();
        Ok(listed.paths)
    }
}
