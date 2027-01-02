//! The two layouts of a repository, native, where the design is committed
//! with the code, and tooled, where it stays on a local design branch, and
//! the one place that turns a commit of one kind into another. The layout is
//! read once, by one rule, when the repository opens or starts. Each read
//! here asks what differs by layout: the view of a code commit, the code and
//! design commits a read commit lays, where work forked, what a host did not
//! land, the cause of a land, and the paths an override writes again.

use crate::account::Before;
use crate::error::GitResult as _;
use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use fair_base::{Fails as _, FolderPath, KeptFolder, RepoDir, RepoPath, TreeId};
use fair_lang::Design;

use crate::folder::NoBaseReason;
use crate::{
    Blamed, CodeCommit, CommitMessage, DesignCommit, DesignFinish, Diff, Laid, LineOf, Lined,
    Logged, NoBase, Old, OnLine, ProjectCommit, ProjectError, Repository, Unlanded, ViewCommit,
};

/// Tooled mode: the design stays local while the outputs go to a shared repository the person does not own.
pub(crate) mod tooled;

pub(crate) use tooled::{Finish, Local};

/// How the repository keeps the job's design.
#[derive(Clone, Debug)]
pub(crate) enum Layout {
    /// The design is committed with the code.
    Native,
    /// The design stays on the job's local design branch.
    Tooled(Local),
}

impl DesignFinish {}

/// The commit a read of a line starts from, the commits of `tip`'s line a
/// rewrite left behind, and whether `head` is behind `tip`.
fn side(
    repo: &Repository,
    tip: &CodeCommit,
    head: &CodeCommit,
) -> Result<(CodeCommit, Vec<Old>, bool), ProjectError> {
    if repo.is_ancestor(tip, head)? {
        return Ok((tip.clone(), Vec::new(), false));
    }
    if repo.is_ancestor(head, tip)? {
        return Ok((head.clone(), Vec::new(), true));
    }
    let Some(base) = repo.merge_base(tip, head)? else {
        return Ok((tip.clone(), Vec::new(), false));
    };
    let old = (repo.commits(Some(&base), tip)?.into_iter())
        .map(|logged| Old {
            subject: logged.message.subject().as_str().to_owned(),
            commit: logged.commit,
        })
        .collect();
    Ok((base, old, false))
}

/// Which of `commits` are unread: those with no host's cause, and none the
/// host's own lands made of `own`.
fn unread_of<K>(
    commits: Vec<Logged<ProjectCommit<K>>>,
    own: &BTreeSet<CodeCommit>,
    line: impl Fn(ProjectCommit<K>) -> OnLine,
) -> Vec<Logged<OnLine>> {
    (commits.into_iter())
        .filter(|logged| !logged.message.host_made())
        .filter(|logged| !own.iter().any(|code| code.id() == logged.commit.id()))
        .map(|logged| Logged {
            commit: line(logged.commit),
            author: logged.author,
            merge: logged.merge,
            message: logged.message,
        })
        .collect()
}

impl Repository {
    /// The view of the code commit `code`: natively itself, in tooled mode it with the job's design.
    ///
    /// # Errors
    /// When git fails.
    pub fn read_of(&self, code: &CodeCommit) -> Result<ViewCommit, ProjectError> {
        match &self.layout {
            Layout::Native => Ok(ProjectCommit::of(code.id().clone())),
            Layout::Tooled(local) => local.view_of(&self.reader.git, code),
        }
    }

    /// The code commit and the design commit the view `read` lays: natively `read` itself, as both.
    ///
    /// # Errors
    /// When git fails, or in tooled mode `read` is a saved id that is no view.
    pub fn laid(&self, read: &ViewCommit) -> Result<Laid, ProjectError> {
        match &self.layout {
            Layout::Native => Ok(Laid {
                code: ProjectCommit::of(read.id().clone()),
                design: ProjectCommit::of(read.id().clone()),
            }),
            Layout::Tooled(_) => Local::split(&self.reader.git, read),
        }
    }

    /// The view that lays `laid`'s code commit and design commit: natively, where both are of one line, the older of the two.
    ///
    /// # Errors
    /// When git fails.
    pub fn lay(&self, laid: Laid) -> Result<ViewCommit, ProjectError> {
        let git = &self.reader.git;
        match &self.layout {
            Layout::Native => {
                let (code, design) = (laid.code.id(), laid.design.id());
                let older = if git.is_ancestor(design, code).git()? {
                    design
                } else {
                    code
                };
                Ok(ProjectCommit::of(older.clone()))
            }
            Layout::Tooled(local) => local.view(git, laid),
        }
    }

    /// The tree of the code `read` holds, which keys what is read of its code alone, as an index: in tooled mode its code commit's tree, and natively its tree without the design folder and the shared folder.
    ///
    /// # Errors
    /// When git fails, or in tooled mode `read` is a saved id that is no view.
    pub fn code_tree(&self, read: &ViewCommit) -> Result<TreeId, ProjectError> {
        let git = &self.reader.git;
        match &self.layout {
            Layout::Tooled(_) => Ok(git.tree_of(self.laid(read)?.code.id()).git()?),
            Layout::Native => {
                let tree = git.tree_of(read.id()).git()?;
                let mut gone = Diff::new();
                for kept in KeptFolder::ALL {
                    gone.extend(
                        git.files(&tree, &kept.dir())
                            .git()?
                            .into_keys()
                            .map(|path| (path, None)),
                    );
                }
                Ok(git.write_tree(Some(&tree), &gone).git()?)
            }
        }
    }

    /// Where the work read at `read` forked from the default line, and in tooled mode the design from the design main, as a view.
    ///
    /// # Errors
    /// When git fails.
    pub fn fork(&self, read: &ViewCommit) -> Result<Option<ViewCommit>, ProjectError> {
        Ok(self.fork_status(read)?.ok())
    }

    /// The design kept in `folder` where `read` forked from the default line, or why there is no base design (no default branch, no shared history, or a design file at the fork that does not read by its files' fault).
    fn fork_base_in(
        &self,
        read: &ViewCommit,
        folder: &RepoDir,
    ) -> Result<Result<Design, NoBase>, ProjectError> {
        let fork = match self.fork_status(read)? {
            Ok(fork) => fork,
            Err(why) => return Ok(Err(why)),
        };
        let snapshot = self.at(&fork)?;
        let design = if *folder == RepoDir::from(&FolderPath::top()) {
            snapshot.design().cloned()
        } else {
            snapshot.design_in(folder)
        };
        match design {
            Ok(design) if design.has_version_mismatch() => {
                Ok(Err(NoBase(NoBaseReason::VersionMismatch)))
            }
            Ok(design) => Ok(Ok(design)),
            Err(error) if error.failure().of_the_files() => {
                Ok(Err(NoBase(NoBaseReason::Unread(error))))
            }
            Err(error) => Err(error),
        }
    }

    /// The design kept in `folder` where `read` forked from the default line, with its ties table, or why there is no base design.
    pub(crate) fn fork_before_in(
        &self,
        read: &ViewCommit,
        folder: &RepoDir,
    ) -> Result<Result<Before, NoBase>, ProjectError> {
        let fork = match self.fork_status(read)? {
            Ok(fork) => fork,
            Err(why) => return Ok(Err(why)),
        };
        Ok(match self.fork_base_in(read, folder)? {
            Ok(design) => Ok(Before {
                design,
                ties: self.at(&fork)?.ties_in(folder)?,
            }),
            Err(why) => Err(why),
        })
    }

    /// Where `read` forked from the default line, or why it has no fork base.
    pub(crate) fn fork_status(
        &self,
        read: &ViewCommit,
    ) -> Result<Result<ViewCommit, NoBase>, ProjectError> {
        let laid = self.laid(read)?;
        let git = &self.reader.git;
        let tips = self.defaults.tips(git).git()?;
        if tips.is_empty() {
            return Ok(Err(NoBase(NoBaseReason::NoDefaultBranch)));
        }
        let mut code = None;
        for tip in tips {
            if let Some(base) = git.merge_base(laid.code.id(), &tip.commit).git()? {
                code = Some(ProjectCommit::of(base));
                break;
            }
        }
        let Some(code) = code else {
            return Ok(Err(NoBase(NoBaseReason::NoHistory)));
        };
        match &self.layout {
            Layout::Native => Ok(Ok(ProjectCommit::of(code.id().clone()))),
            Layout::Tooled(local) => {
                let Some(main) = git.ref_commit(&tooled::DESIGN_MAIN).git()? else {
                    return Ok(Err(NoBase(NoBaseReason::NoDefaultBranch)));
                };
                let Some(design) = git.merge_base(laid.design.id(), &main).git()? else {
                    return Ok(Err(NoBase(NoBaseReason::NoHistory)));
                };
                let laid = Laid {
                    code,
                    design: ProjectCommit::of(design),
                };
                local.view(git, laid).map(Ok)
            }
        }
    }

    /// The commits after the read commit `tip` up to `head` that the host did not land, with what a rewrite left behind.
    ///
    /// # Errors
    /// When git fails.
    pub fn unread_since(
        &self,
        tip: &ViewCommit,
        head: &ViewCommit,
    ) -> Result<Unlanded, ProjectError> {
        self.unread_with(tip, head, &BTreeSet::new())
    }

    /// [`Repository::unread_since`], with each code commit that changed a file of `waiting` unread too where the design main describes it: it holds an edit that the host of that design left out.
    ///
    /// # Errors
    /// When git fails.
    pub fn unread_with(
        &self,
        tip: &ViewCommit,
        head: &ViewCommit,
        waiting: &BTreeSet<RepoPath>,
    ) -> Result<Unlanded, ProjectError> {
        let (from, to) = (self.laid(tip)?, self.laid(head)?);
        let (base, old, behind) = side(self, &from.code, &to.code)?;
        match &self.layout {
            Layout::Native => Ok(Unlanded {
                commits: unread_of(
                    self.commits(Some(&base), &to.code)?,
                    &BTreeSet::new(),
                    |commit| OnLine(LineOf::Code(commit)),
                ),
                old,
                design_ahead: false,
            }),
            Layout::Tooled(_) => {
                let logged = self.commits(Some(&from.design), &to.design)?;
                let mut own: BTreeSet<CodeCommit> = (logged.iter())
                    .flat_map(|one| one.message.landed().iter().cloned())
                    .collect();
                let code = self.commits(Some(&base), &to.code)?;
                let mut described = tooled::described(&self.reader.git)?;
                if !waiting.is_empty() {
                    for one in &code {
                        if described.contains(&one.commit)
                            && (self.paths_of(&one.commit)?.iter())
                                .any(|path| waiting.contains(path))
                        {
                            described.remove(&one.commit);
                        }
                    }
                }
                own.extend(described);
                let mut commits = unread_of(logged, &BTreeSet::new(), |commit| {
                    OnLine(LineOf::Design(commit))
                });
                commits.extend(unread_of(code, &own, |commit| OnLine(LineOf::Code(commit))));
                Ok(Unlanded {
                    commits,
                    old,
                    design_ahead: behind,
                })
            }
        }
    }

    /// The cause the land read as `read` names: natively its own, in tooled mode its design commit's.
    ///
    /// # Errors
    /// When git fails.
    #[cfg(test)]
    pub(crate) fn read_cause<R: FromStr>(
        &self,
        read: &ViewCommit,
    ) -> Result<Option<crate::Cause<R>>, ProjectError> {
        Ok(self.message(&self.laid(read)?.design)?.cause())
    }

    /// The design commit after `from`, or on the whole line when `None`, up to `to` that names `code` as the code its tooled land made, the newest first.
    fn land_of(
        &self,
        from: Option<&DesignCommit>,
        to: &DesignCommit,
        code: &CodeCommit,
    ) -> Result<Option<Logged<DesignCommit>>, ProjectError> {
        let logged = self.commits(from, to)?;
        Ok((logged.into_iter().rev()).find(|one| one.message.landed().contains(code)))
    }

    /// The commit line `line` of the checkout's `path` comes from, a tooled local file blamed on the design branch, with the land that made it.
    ///
    /// # Errors
    /// When git cannot blame the line.
    pub fn blame<R: FromStr>(
        &self,
        path: &RepoPath,
        line: usize,
    ) -> Result<Blamed<R>, ProjectError> {
        let git = &self.reader.git;
        let head: CodeCommit = ProjectCommit::of(git.head().git()?.committed().git()?);
        let in_code = git
            .file_at(&git.tree_of(head.id()).git()?, path)
            .git()?
            .is_some();
        // A tooled job's local file is blamed on its design branch.
        let at = match &self.layout {
            Layout::Tooled(local) if !in_code => OnLine(LineOf::Design(local.design_head(git)?)),
            Layout::Tooled(_) | Layout::Native => OnLine(LineOf::Code(head)),
        };
        let blamed = git
            .blame_line::<crate::CommitText>(Lined::id(&at), path, line)
            .git()?;
        let commit = match at.0 {
            LineOf::Code(_) => OnLine(LineOf::Code(ProjectCommit::of(blamed.commit.clone()))),
            LineOf::Design(_) => OnLine(LineOf::Design(ProjectCommit::of(blamed.commit.clone()))),
        };
        let message = git.message::<CommitMessage>(&blamed.commit).git()?;
        let (landed, cause) = match (message.cause(), &commit.0, &self.layout) {
            (Some(cause), _, _) => (commit.clone(), Some(cause)),
            (None, LineOf::Code(code), Layout::Tooled(local)) => {
                match self.land_of(None, &local.design_head(git)?, code)? {
                    Some(land) => (OnLine(LineOf::Design(land.commit)), land.message.cause()),
                    None => (commit.clone(), None),
                }
            }
            (None, _, _) => (commit.clone(), None),
        };
        Ok(Blamed {
            commit,
            text: blamed.text,
            message,
            landed,
            cause,
        })
    }

    /// Where a job with no saved state stands in git: the newest landed point of the job's line, or `first` when no land is marked, advanced over the host's own commits that follow it, in order, up to the first a person made.
    ///
    /// # Errors
    /// When git fails.
    pub fn landed_point(&self, first: &ViewCommit) -> Result<ViewCommit, ProjectError> {
        let git = &self.reader.git;
        match &self.layout {
            Layout::Native => {
                let from = self.laid(first)?.code;
                let to = self.laid(&self.head()?)?.code;
                let line = self.commits(Some(&from), &to)?;
                match advanced(line, |logged| Some(logged.commit)) {
                    Some(code) => self.read_of(&code),
                    None => Ok(first.clone()),
                }
            }
            Layout::Tooled(local) => {
                let head = local.design_head(git)?;
                let mut views = BTreeMap::new();
                for view in self.marks()?.landed.into_values() {
                    views.insert(self.laid(&view)?.design.id().clone(), view);
                }
                let mut at = Some(head.id().clone());
                let mut tip = first.clone();
                while let Some(id) = at {
                    if let Some(view) = views.remove(&id) {
                        tip = view;
                        break;
                    }
                    at = git.parent(&id).git()?;
                }
                let from = self.laid(&tip)?.design;
                let line = self.commits(Some(&from), &head)?;
                let step = |logged: Logged<DesignCommit>| {
                    let code = logged.message.code().first()?.clone();
                    Some(Laid {
                        code,
                        design: logged.commit,
                    })
                };
                match advanced(line, step) {
                    Some(laid) => local.view(git, laid),
                    None => Ok(tip),
                }
            }
        }
    }
}

/// The last step of `line`, oldest first, that the host made, stopping at the first commit a person made or a step cannot be taken; none when no step is taken.
fn advanced<K, S>(
    line: Vec<Logged<ProjectCommit<K>>>,
    step: impl Fn(Logged<ProjectCommit<K>>) -> Option<S>,
) -> Option<S> {
    let mut last = None;
    for logged in line {
        if !logged.message.host_made() {
            break;
        }
        let Some(taken) = step(logged) else {
            break;
        };
        last = Some(taken);
    }
    last
}
