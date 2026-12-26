//! A scratch workspace: a copy of the workspace, so a patch, a build and a test write only into
//! the copy. It sits in a slot kept between runs, so the slot's build serves the next run of the
//! same crates.

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use fair_os::{
    Disk, End, FileLock, FileStream, Places, Processes, Run, Runner, Stop, WholeFile as _,
};

/// The slots one set of crates keeps: no more runs of it build at once.
const SLOTS: usize = 8;

/// How long a run waits on one slot before it tries the others again.
const SLOT_WAIT: Duration = Duration::from_secs(1);

/// The workspace a run copies: its top, the environment each of the run's cargo commands gets, what runs them, and what stops the run.
#[derive(Clone, Copy)]
pub struct Workspace<'a> {
    top: &'a Path,
    env: &'a [(String, String)],
    runner: &'a dyn Runner,
    stop: Option<&'a Stop>,
}

impl<'a> Workspace<'a> {
    /// The workspace at `top`, whose cargo commands get this process's own environment.
    #[must_use]
    pub fn at(top: &'a Path) -> Workspace<'a> {
        Workspace {
            top,
            env: &[],
            runner: &Processes,
            stop: None,
        }
    }

    /// The workspace with `env` set for each of its cargo commands, over this process's own. What
    /// a run sets itself, such as its target folder, wins over `env`.
    #[must_use]
    pub fn with_env(self, env: &'a [(String, String)]) -> Workspace<'a> {
        Workspace { env, ..self }
    }

    /// The workspace whose cargo commands `runner` runs.
    #[must_use]
    pub fn run_by(self, runner: &'a dyn Runner) -> Workspace<'a> {
        Workspace { runner, ..self }
    }

    /// The workspace whose runs end when `stop` stops, while they wait for a slot or build in one.
    #[must_use]
    pub fn stopped_by(self, stop: &'a Stop) -> Workspace<'a> {
        Workspace {
            stop: Some(stop),
            ..self
        }
    }

    /// The environment each of its cargo commands is given.
    pub(crate) fn env(self) -> &'a [(String, String)] {
        self.env
    }

    /// What runs each of its cargo commands.
    pub(crate) fn runner(self) -> &'a dyn Runner {
        self.runner
    }

    pub(crate) fn top(self) -> &'a Path {
        self.top
    }
}

/// The scratch workspace of one run, in a slot of its crates it holds until it is dropped. The
/// slot keeps its build, `target` beside the copy, for the next run from the same workspace: the
/// copy sits at the same path every run, so cargo rebuilds only what changed. A run from another
/// workspace starts the build over.
pub(crate) struct ScratchWorkspace<'a> {
    slot: PathBuf,
    root: PathBuf,
    env: &'a [(String, String)],
    runner: &'a dyn Runner,
    stop: Stop,
    _held: FileLock,
}

impl<'a> ScratchWorkspace<'a> {
    /// Mirrors `workspace` in a slot of `crates`, folders relative to it, under the temp folder,
    /// so what a run writes beside its crates stays in the slot. Each of `crates` is copied anew,
    /// and the rest is written only where the slot's last copy differs. A crate at the
    /// workspace's top copies the whole workspace anew.
    pub(crate) fn new(
        workspace: Workspace<'a>,
        crates: &BTreeSet<PathBuf>,
    ) -> Result<ScratchWorkspace<'a>, String> {
        let (env, runner) = (workspace.env, workspace.runner);
        let crates = (crates.iter())
            .map(|krate| {
                below(krate).ok_or_else(|| {
                    format!(
                        "the crate folder `{}` is not a folder under the workspace",
                        krate.display()
                    )
                })
            })
            .collect::<Result<BTreeSet<_>, _>>()?;
        let named: Vec<String> = crates
            .iter()
            .map(|krate| krate.display().to_string())
            .collect();
        let pool = Places::user_temp_dir("fair-accept")
            .map_err(|err| err.to_string())?
            .join(fair_base::Digest::of(named.join("\n").as_bytes()).to_string());
        make_dir(&pool)?;
        let stop = workspace.stop.cloned().unwrap_or_default();
        let (slot, held) = take_slot(&pool, &stop)?;
        let root = slot.join("workspace");
        let workspace = Disk::real(workspace.top);
        let source = slot.join("source");
        let from = workspace.display().to_string();
        let built_from = source.as_path().read_record::<String>().ok().flatten();
        if built_from.as_deref() != Some(from.as_str()) {
            Disk::remove_dir(&slot.join("target")).map_err(|err| err.to_string())?;
            Disk::remove_dir(&slot.join("caches")).map_err(|err| err.to_string())?;
            make_dir(&slot)?;
            (source.as_path().write_record(&from)).map_err(|err| err.to_string())?;
        }
        if crates.iter().any(|krate| krate.as_os_str().is_empty()) {
            clear(&root)?;
            copy_tree(&workspace, &root)?;
        } else {
            mirror(&workspace, &root, Path::new(""), &crates)?;
        }
        Ok(ScratchWorkspace {
            slot,
            root,
            env,
            runner,
            stop,
            _held: held,
        })
    }

    /// The copy's top, which stands for the workspace's.
    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    /// A cargo command with the workspace's environment.
    pub(crate) fn cargo(&self) -> Command {
        cargo_with(self.env)
    }

    /// Runs `command` to `bound`, or until the run is stopped; why it did not start, if it did not.
    pub(crate) fn wait(&self, command: Command, bound: Duration) -> Result<End, String> {
        self.runner
            .wait(Run::new(command, bound).stopped_by(&self.stop))
            .map_err(|err| format!("cargo did not start: {err}"))
    }

    /// The value the workspace is given for `key`, the last where it is given several.
    pub(crate) fn env(&self, key: &str) -> Option<&str> {
        (self.env.iter().rev())
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    /// The slot's own folder beside the copy, for its build and its patch.
    pub(crate) fn beside(&self, name: &str) -> PathBuf {
        self.slot.join(name)
    }

    /// A secondary build cache folder inside this slot, invalidated alongside `target` when
    /// another workspace takes the slot.
    pub(crate) fn cache_dir(&self, name: &str) -> PathBuf {
        self.slot.join("caches").join(name)
    }
}

/// A cargo command with `env` over this process's own environment: the one way this crate makes one.
pub(crate) fn cargo_with(env: &[(String, String)]) -> Command {
    let mut command = Command::new("cargo");
    command.envs(env.iter().map(|(key, value)| (key, value)));
    command
}

/// The first slot of `pool` no other run holds, and its lock; waits while every slot is held, until `stop` stops.
fn take_slot(pool: &Path, stop: &Stop) -> Result<(PathBuf, FileLock), String> {
    let lock = |at: usize, wait: Duration| {
        FileLock::take(&pool.join(format!("{at}.lock")), wait).map_err(|err| err.to_string())
    };
    let mut round = 0;
    loop {
        if stop.stopped() {
            return Err("the run was stopped before it had a place to build in".to_owned());
        }
        for at in 0..SLOTS {
            if let Some(held) = lock(at, Duration::ZERO)? {
                return Ok((pool.join(at.to_string()), held));
            }
        }
        let at = round % SLOTS;
        if let Some(held) = lock(at, SLOT_WAIT)? {
            return Ok((pool.join(at.to_string()), held));
        }
        round += 1;
    }
}

/// `path`, a folder under the workspace, with its `.` steps left out: empty for the workspace's
/// top; none where it is not relative or steps up.
pub(crate) fn below(path: &Path) -> Option<PathBuf> {
    let mut plain = PathBuf::new();
    for step in path.components() {
        match step {
            Component::Normal(step) => plain.push(step),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(plain)
}

/// Whether the folder at `path` is left out of a copy: git's own, or a crate's build output.
fn left_out(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name == ".git")
        || (path.file_name().is_some_and(|name| name == "target")
            && path
                .parent()
                .is_some_and(|crate_dir| Disk::is_file(&crate_dir.join("Cargo.toml"))))
}

/// Makes the folder `to` hold what `from`, at `at` under the workspace, holds: each of `crates`
/// copied anew, so cargo builds it again, and any other file written only where it differs, so
/// what cargo built of it stays good.
fn mirror(from: &Path, to: &Path, at: &Path, crates: &BTreeSet<PathBuf>) -> Result<(), String> {
    if link_at(to)?.is_some() || !Disk::is_folder(to) {
        clear(to)?;
    }
    make_dir(to)?;
    let mut entries = list(from)?;
    entries.retain(|entry| !(Disk::is_folder(entry.path()) && left_out(entry.path())));
    for held in list(to)? {
        if !entries.iter().any(|entry| entry.name() == held.name()) {
            clear(held.path())?;
        }
    }
    for entry in &entries {
        let path = entry.path();
        let below = at.join(entry.name());
        let dest = to.join(entry.name());
        if crates.contains(&below) {
            clear(&dest)?;
            copy_tree(path, &dest)?;
        } else if let Some(target) = link_at(path)? {
            clear(&dest)?;
            Disk::link(&dest, &target).map_err(|err| err.to_string())?;
        } else if Disk::is_folder(path) {
            mirror(path, &dest, &below, crates)?;
        } else if Disk::is_file(path) && !is_same_file(path, &dest)? {
            clear(&dest)?;
            copy_file(path, &dest)?;
        }
    }
    Ok(())
}

/// Where the link at `path` leads; none where no link is there.
fn link_at(path: &Path) -> Result<Option<PathBuf>, String> {
    let facts = Disk::facts(path).map_err(|err| err.to_string())?;
    Ok((facts.as_ref().and_then(fair_os::Facts::target)).map(Path::to_path_buf))
}

/// Removes what is at `path`, a link and not what it leads to.
fn clear(path: &Path) -> Result<(), String> {
    if link_at(path)?.is_none() && Disk::is_folder(path) {
        Disk::remove_dir(path).map_err(|err| err.to_string())
    } else {
        Disk::remove_file(path).map_err(|err| err.to_string())
    }
}

/// Whether a file at `copy` holds what the one at `path` holds, under the same mode.
fn is_same_file(path: &Path, copy: &Path) -> Result<bool, String> {
    if link_at(copy)?.is_some() || !Disk::is_file(copy) {
        return Ok(false);
    }
    let facts = |at: &Path| {
        let facts = Disk::facts(at).map_err(|err| err.to_string())?;
        Ok::<_, String>(facts.map(|facts| (facts.len(), facts.mode())))
    };
    let digest = |at: &Path| {
        let read = Disk::read::<fair_base::Digest>(at).map_err(|err| err.to_string())?;
        Ok::<_, String>(read.present().ok().flatten())
    };
    Ok(facts(path)? == facts(copy)? && digest(path)? == digest(copy)?)
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    make_dir(to)?;
    for entry in list(from)? {
        let path = entry.path();
        let dest = to.join(entry.name());
        if let Some(target) = link_at(path)? {
            Disk::link(&dest, &target).map_err(|err| err.to_string())?;
        } else if Disk::is_folder(path) {
            if !left_out(path) {
                copy_tree(path, &dest)?;
            }
        } else {
            copy_file(path, &dest)?;
        }
    }
    Ok(())
}

fn copy_file(from: &Path, to: &Path) -> Result<(), String> {
    let facts = Disk::facts(from).map_err(|err| err.to_string())?;
    let mut stream = FileStream::open(from)
        .map_err(|err| format!("`{}` does not read: {err}", from.display()))?;
    to.copy_whole(&mut stream).map_err(|err| err.to_string())?;
    if let Some(facts) = facts {
        Disk::set_mode(to, facts.mode()).map_err(|err| err.to_string())?;
    }
    Ok(())
}

fn make_dir(path: &Path) -> Result<(), String> {
    Disk::make_dir(path).map_err(|err| err.to_string())
}

fn list(path: &Path) -> Result<Vec<fair_os::Entry>, String> {
    Disk::list(path)
        .map_err(|err| err.to_string())?
        .ok_or_else(|| format!("`{}` is no folder", path.display()))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    use fair_form::Whole;
    use fair_os::{Disk, Scratch, Stop, WholeFile as _};

    use super::{ScratchWorkspace, Workspace};

    /// A workspace holding the crate `name`, a manifest alone.
    fn workspace(name: &str) -> Scratch {
        let workspace = Scratch::new().expect("a folder");
        let krate = workspace.path().join(name);
        Disk::make_dir(&krate.join("src")).expect("the crate's folder");
        let manifest = format!("[package]\nname = \"{name}\"\n");
        (krate.join("Cargo.toml").write_whole(&Whole(manifest))).expect("a manifest");
        workspace
    }

    /// A crate's name no other run of these tests takes, so no other run holds its slots.
    fn unique(workspace: &Path) -> String {
        let name = workspace.display().to_string();
        format!(
            "slot{}",
            name.replace(|c: char| !c.is_ascii_alphanumeric(), "")
        )
    }

    /// Writes a stand-in for a build into the slot of `run`.
    fn build(run: &ScratchWorkspace) -> PathBuf {
        let target = run.beside("target");
        Disk::make_dir(&target).expect("the build's folder");
        (target
            .join("built")
            .write_whole(&Whole("built\n".to_owned())))
        .expect("a build");
        target
    }

    #[test]
    fn a_run_of_the_same_crates_finds_the_last_ones_build_in_its_slot_and_two_at_once_hold_two() {
        let name = unique(Scratch::new().expect("a folder").path());
        let workspace = workspace(&name);
        let crates = BTreeSet::from([PathBuf::from(&name)]);
        let first =
            ScratchWorkspace::new(Workspace::at(workspace.path()), &crates).expect("a slot");
        let target = build(&first);
        let beside =
            ScratchWorkspace::new(Workspace::at(workspace.path()), &crates).expect("another slot");
        assert_ne!(beside.beside("target"), target);
        drop((first, beside));
        let next = ScratchWorkspace::new(Workspace::at(workspace.path()), &crates)
            .expect("the slot again");
        assert_eq!(next.beside("target"), target);
        assert!(Disk::is_file(&target.join("built")));
        assert!(Disk::is_file(&next.root().join(&name).join("Cargo.toml")));
    }

    #[test]
    fn a_run_that_waits_for_a_slot_ends_when_it_is_stopped() {
        let name = unique(Scratch::new().expect("a folder").path());
        let workspace = workspace(&name);
        let crates = BTreeSet::from([PathBuf::from(&name)]);
        let at = Workspace::at(workspace.path());
        let _held: Vec<ScratchWorkspace> = (0..super::SLOTS)
            .map(|_| ScratchWorkspace::new(at, &crates).expect("a slot"))
            .collect();
        let stop = Stop::default();
        std::thread::scope(|scope| {
            let waits = scope.spawn(|| ScratchWorkspace::new(at.stopped_by(&stop), &crates).err());
            std::thread::sleep(std::time::Duration::from_millis(100));
            assert!(!waits.is_finished());
            stop.stop();
            let why = waits.join().expect("the wait ended");
            assert!(why.is_some_and(|why| why.contains("stopped")));
        });
    }

    #[test]
    fn a_run_from_another_workspace_starts_its_slots_build_over() {
        let name = unique(Scratch::new().expect("a folder").path());
        let crates = BTreeSet::from([PathBuf::from(&name)]);
        let one = workspace(&name);
        let first = ScratchWorkspace::new(Workspace::at(one.path()), &crates).expect("a slot");
        let target = build(&first);
        let extra = first.cache_dir("llvm-cov-target");
        Disk::make_dir(&extra).expect("cache dir");
        extra
            .join("cached")
            .write_whole(&Whole("cached\n".to_owned()))
            .expect("cache marker");
        drop(first);

        let same = ScratchWorkspace::new(Workspace::at(one.path()), &crates)
            .expect("reuses same workspace");
        assert!(Disk::is_file(
            &same.cache_dir("llvm-cov-target").join("cached")
        ));
        drop(same);

        let other = workspace(&name);
        let next =
            ScratchWorkspace::new(Workspace::at(other.path()), &crates).expect("the slot again");
        assert_eq!(next.beside("target"), target);
        assert!(!Disk::is_file(&target.join("built")));
        assert!(!Disk::is_file(&extra.join("cached")));
    }
}
