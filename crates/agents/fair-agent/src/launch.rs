//! What a caller asks a runtime to start: the session's name, access,
//! tools, model and first prompt.

use std::path::{Path, PathBuf};

use fair_base::{All as _, Is, ModelName, facts};
use serde::{Deserialize, Serialize};

use crate::SessionName;

/// What a session may do: one of the kinds of session a caller launches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Is, Serialize, Deserialize)]
#[is(facts = AccessFacts)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    /// Edits files and runs read-only git in a worktree of its own, and hears lines between turns.
    EditsWorktree,
    /// Reads files and runs read-only git in a worktree of its own, and hears lines between turns.
    ReadsWorktree,
    /// Edits files in the caller's checkout, runs no git, and hears lines between turns.
    EditsCheckout,
    /// Reads a checkout the caller made and the directory its launch names, runs read-only git, and hears nothing.
    ReadsCheckout,
}

/// What each kind of session may do.
#[facts(of = Access)]
pub(crate) trait AccessFacts: Is<Access> {
    /// It edits and writes files.
    const WRITES: bool;
    /// It runs the read-only git subcommands of [`GitRead`], with any write of a file denied.
    const GIT: bool;
    /// It works in a worktree of its own, which [`crate::Sessions::place`] says who makes.
    const WORKTREE: bool;
    /// It hears the lines the caller puts on its feed between turns.
    const HEARS: bool;
    /// Its file tools read only its checkout and the directory its launch names, where any other's read any file.
    const CONFINED: bool;
}

impl AccessFacts for access::EditsWorktree {
    const WRITES: bool = true;
    const GIT: bool = true;
    const WORKTREE: bool = true;
    const HEARS: bool = true;
    const CONFINED: bool = false;
}

impl AccessFacts for access::ReadsWorktree {
    const WRITES: bool = false;
    const GIT: bool = true;
    const WORKTREE: bool = true;
    const HEARS: bool = true;
    const CONFINED: bool = false;
}

impl AccessFacts for access::EditsCheckout {
    const WRITES: bool = true;
    const GIT: bool = false;
    const WORKTREE: bool = false;
    const HEARS: bool = true;
    const CONFINED: bool = false;
}

impl AccessFacts for access::ReadsCheckout {
    const WRITES: bool = false;
    const GIT: bool = true;
    const WORKTREE: bool = false;
    const HEARS: bool = false;
    const CONFINED: bool = true;
}

/// A git subcommand a session that runs read-only git may run: the one list a runtime allows and a caller names to its sessions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Is)]
#[is(facts = GitReadFacts)]
pub enum GitRead {
    /// `git log`.
    Log,
    /// `git show`.
    Show,
    /// `git diff`.
    Diff,
    /// `git blame`.
    Blame,
    /// `git ls-tree`.
    LsTree,
    /// `git merge-base`.
    MergeBase,
}

/// What git states of each read-only subcommand.
#[facts(of = GitRead)]
pub(crate) trait GitReadFacts: Is<GitRead> {
    /// Its word on git's command line.
    const WORD: &'static str;
    /// It writes the file its `--output` names, which a session that runs read-only git may not.
    const WRITES_OUTPUT: bool;
}

impl GitReadFacts for git_read::Log {
    const WORD: &'static str = "log";
    const WRITES_OUTPUT: bool = true;
}

impl GitReadFacts for git_read::Show {
    const WORD: &'static str = "show";
    const WRITES_OUTPUT: bool = true;
}

impl GitReadFacts for git_read::Diff {
    const WORD: &'static str = "diff";
    const WRITES_OUTPUT: bool = true;
}

impl GitReadFacts for git_read::Blame {
    const WORD: &'static str = "blame";
    // Its usage does not list the option, and it opens the file all the same.
    const WRITES_OUTPUT: bool = true;
}

impl GitReadFacts for git_read::LsTree {
    const WORD: &'static str = "ls-tree";
    const WRITES_OUTPUT: bool = false;
}

impl GitReadFacts for git_read::MergeBase {
    const WORD: &'static str = "merge-base";
    const WRITES_OUTPUT: bool = false;
}

impl GitRead {
    /// Every read-only subcommand, in order.
    #[must_use]
    pub fn all() -> &'static [GitRead] {
        GitRead::ALL
    }
}

/// What a session that runs read-only git may run: each subcommand of [`GitRead`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GitAllowed;

impl std::fmt::Display for GitAllowed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("You may run only read-only git, ")?;
        for (at, git) in GitRead::all().iter().enumerate() {
            let gap = if at == 0 { "" } else { ", " };
            write!(f, "{gap}`git {}`", git.word())?;
        }
        f.write_str(".")
    }
}

// The agent contract's words of what a session may run.
fair_base::typed_text!(GitAllowed);

/// A tool of the caller's tool server that a launched session may call: a value of the caller's own typed set of tools, spelled by a runtime's command line or an external slot listing.
pub trait McpTool: std::fmt::Debug + Send + Sync {
    /// The word the tool server lists it by, as the runtime's command line names it beside the server's name.
    fn word(&self) -> &'static str;
}

/// What a caller asks a runtime to start. Where the session works is the answer of the launcher that starts it.
#[derive(Clone, Debug)]
pub struct Launch {
    name: SessionName,
    access: Access,
    tools: Vec<&'static dyn McpTool>,
    reads: Option<PathBuf>,
    model: Option<ModelName>,
    project_instructions: bool,
}

impl Launch {
    /// The session `name` of `access`, which may call the tool server's `tools`, reads the optional directory `reads` beside its checkout, and runs `model` or with none the runtime's default. It loads project-level instruction files by default and starts on the contract's one first prompt, which holds no data: what the session is told comes from its start hook and its tools.
    #[must_use]
    pub fn new(
        name: SessionName,
        access: Access,
        tools: Vec<&'static dyn McpTool>,
        reads: Option<PathBuf>,
        model: Option<ModelName>,
    ) -> Launch {
        Launch {
            name,
            access,
            tools,
            reads,
            model,
            project_instructions: true,
        }
    }

    /// Omits project-level instruction files (such as `CLAUDE.md`) for this session.
    #[must_use]
    pub fn without_project_instructions(mut self) -> Launch {
        self.project_instructions = false;
        self
    }

    /// The session's launch name, which the runtime hands to every process of the session from its first, as [`crate::SessionSide::name`], and which a worktree the runtime makes goes by.
    #[must_use]
    pub fn name(&self) -> &SessionName {
        &self.name
    }

    /// What the session may do.
    #[must_use]
    pub fn access(&self) -> Access {
        self.access
    }

    /// The tools of the tool server it may call.
    #[must_use]
    pub fn tools(&self) -> &[&'static dyn McpTool] {
        &self.tools
    }

    /// The directory it reads beside its checkout.
    #[must_use]
    pub fn reads(&self) -> Option<&Path> {
        self.reads.as_deref()
    }

    /// The model it runs; `None` runs the runtime's default.
    #[must_use]
    pub fn model(&self) -> Option<&ModelName> {
        self.model.as_ref()
    }

    /// Whether this session loads project-level instruction files.
    #[must_use]
    pub fn project_instructions(&self) -> bool {
        self.project_instructions
    }

    /// The first prompt, the same for every launch.
    #[must_use]
    pub fn prompt(&self) -> &'static str {
        "Follow your session start instructions."
    }
}
