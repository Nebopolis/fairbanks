//! A patch's application to a scratch workspace, once its scope allows each file it changes.

use std::io::Write as _;
use std::process::Command;
use std::time::Duration;

use fair_base::RepoPath;
use fair_form::{Print, Printer};
use fair_os::{Disk, Processes, Run, Runner as _};

use crate::copy::ScratchWorkspace;
use crate::scope::Code;
use crate::{Patch, Scope};

/// The bound of one of git's reads or writes of a patch.
const GIT_BOUND: Duration = Duration::from_secs(60);

/// A patch's diff, printed as it is written to git's standard input.
struct Diff<'p>(&'p str);

impl Print for Diff<'_> {
    fn print(&self, out: &mut Printer<'_>) -> std::io::Result<()> {
        out.write_all(self.0.as_bytes())
    }
}

/// Why a patch was not applied.
pub(crate) enum Refused {
    /// It leaves its scopes' files or touches a test.
    OutOfScope(String),
    /// It does not apply to the workspace.
    Unapplied(String),
    /// Git did not end by itself, which says nothing of the patch.
    Unanswered(String),
}

/// Applies `patch` to `workspace` once one of `scopes` allows each file it changes, a file it
/// renames among them, and refuses it when it changed a source file's test code.
pub(crate) fn apply(
    workspace: &ScratchWorkspace<'_>,
    patch: &Patch,
    scopes: &[Scope],
) -> Result<(), Refused> {
    let listed = |args: &[&str]| {
        let listed = git(workspace, args, &patch.diff)?;
        changed_paths(&listed).map_err(Refused::OutOfScope)
    };
    let paths = listed(&["apply", "--numstat", "-z"])?;
    if paths.is_empty() {
        return Err(Refused::Unapplied("the patch changes no file".to_owned()));
    }
    // Git lists a rename and a copy under the new name, and in reverse under the old one.
    let mut sources = listed(&["apply", "--numstat", "-z", "-R"])?;
    sources.retain(|path| !paths.contains(path));
    let before = Code::at(workspace.root());
    if let Some(reason) = paths.iter().find_map(|path| before.refuses(scopes, path)) {
        return Err(Refused::OutOfScope(reason));
    }
    let kept: Vec<_> = (sources.iter())
        .map(|path| (path, before.refuses(scopes, path)))
        .collect();
    let tests: Vec<_> = paths.iter().map(|path| before.test_code(path)).collect();
    git(workspace, &["apply"], &patch.diff)?;
    for (path, refusal) in kept {
        // A copy leaves its source there.
        if let Some(reason) = refusal
            && !Disk::is_file(&workspace.root().join(path.as_str()))
        {
            return Err(Refused::OutOfScope(reason));
        }
    }
    let after = Code::at(workspace.root());
    for (path, test) in paths.iter().zip(tests) {
        if after.test_code(path) != test {
            return Err(Refused::OutOfScope(format!(
                "`{}`: the patch changes test code",
                path.as_str()
            )));
        }
    }
    Ok(())
}

/// Runs git with `args` on `diff` in the workspace's copy, which git reads as a folder of no
/// repository; what git printed when it succeeds.
fn git(workspace: &ScratchWorkspace<'_>, args: &[&str], diff: &str) -> Result<String, Refused> {
    let mut command = Command::new("git");
    command
        .args(args)
        .current_dir(workspace.root())
        .env("GIT_CEILING_DIRECTORIES", workspace.beside(""));
    let unstarted =
        |err: fair_os::OsError| Refused::Unanswered(format!("git did not start: {err}"));
    let run = Run::new(command, GIT_BOUND)
        .stdin(&Diff(diff))
        .map_err(unstarted)?;
    let end = Processes.wait(run).map_err(unstarted)?;
    if !end.by().exited_with_code() {
        return Err(Refused::Unanswered(format!("git {}", end.by())));
    }
    if !end.succeeded() {
        return Err(Refused::Unapplied(format!(
            "the patch does not apply: {}",
            end.printed().err()
        )));
    }
    Ok(end.printed().out().to_string())
}

/// The files `git apply --numstat -z` lists.
fn changed_paths(listed: &str) -> Result<Vec<RepoPath>, String> {
    let mut fields = listed.split('\0').filter(|field| !field.is_empty());
    let mut paths = Vec::new();
    while let Some(field) = fields.next() {
        let mut columns = field.splitn(3, '\t');
        let (Some(_), Some(_), Some(path)) = (columns.next(), columns.next(), columns.next())
        else {
            return Err(format!("git listed `{field}`, which is no file it changes"));
        };
        let named: Vec<&str> = if path.is_empty() {
            fields.by_ref().take(2).collect()
        } else {
            vec![path]
        };
        for path in named {
            paths.push(
                path.parse()
                    .map_err(|_| format!("`{path}` is no path in the workspace"))?,
            );
        }
    }
    Ok(paths)
}
