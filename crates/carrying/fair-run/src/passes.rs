//! The passes of declared checks that the hosts of one clone share, kept in its common git directory beside the shared build target. A pass that is lost costs one run of its check.

use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

use fair_base::{Digest, TreeId};
use fair_os::{Disk, Processes, Run, Runner as _, WholeFile as _};
use fair_project::Repository;
use serde::{Deserialize, Serialize};

use crate::call::CheckTarget;
use crate::on::Declared;
use crate::{CheckResult, RunError};

/// The folder of the passes in the common git directory.
const PASSES: &str = "fair-passes";
/// How many passes of one check are kept, since jobs whose code differs pass in turn.
const KEPT: usize = 8;
/// How long a pass stands. A check can read what no tree holds, such as a tool of the machine or a list of advisories.
const STANDS_FOR: Duration = Duration::from_hours(24);
/// The longest the toolchain takes to name itself.
const NAMED_WITHIN: Duration = Duration::from_secs(30);

/// A run of a declared check that passed on a commit's own tree: that tree, the ignored files it ran on, when it ended, the Rust toolchain of the machine then, and what it gave.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Passed {
    pub(crate) tree: TreeId,
    pub(crate) included: Option<Digest>,
    at: SystemTime,
    toolchain: String,
    pub(crate) result: CheckResult,
}

/// The passes of one check with its target, the newest last, as its file holds them.
#[derive(Serialize, Deserialize)]
struct Kept {
    check: Declared,
    target: CheckTarget,
    passes: Vec<Passed>,
}

/// The passes the hosts of a clone share.
pub(crate) struct Passes {
    dir: PathBuf,
    /// Where the toolchain is asked, since a checkout can choose its own.
    checkout: PathBuf,
    toolchain: OnceLock<String>,
}

impl Passes {
    /// The passes of `repository`'s clone.
    pub(crate) fn of(repository: &Repository) -> Passes {
        Passes {
            dir: repository.common_dir().join(PASSES),
            checkout: repository.root().to_path_buf(),
            toolchain: OnceLock::new(),
        }
    }

    /// The passes of `check` with `target` that stand, the newest first.
    pub(crate) fn standing(&self, check: &Declared, target: &CheckTarget) -> Vec<Passed> {
        let mut passes = self.kept(check, target);
        passes.retain(|passed| {
            passed.at.elapsed().is_ok_and(|age| age < STANDS_FOR)
                && passed.toolchain == self.toolchain()
        });
        passes.reverse();
        passes
    }

    /// Keeps that `check` with `target` passed now on `tree` with the ignored files `included`, and gave `result`.
    ///
    /// # Errors
    /// When the file is not written.
    pub(crate) fn add(
        &self,
        (check, target): (&Declared, &CheckTarget),
        (tree, included): (&TreeId, Option<Digest>),
        result: &CheckResult,
    ) -> Result<(), RunError> {
        let mut passes = self.kept(check, target);
        passes.push(Passed {
            tree: tree.clone(),
            included,
            at: SystemTime::now(),
            toolchain: self.toolchain().to_owned(),
            result: result.clone().cut(),
        });
        let over = passes.len().saturating_sub(KEPT);
        passes.drain(..over);
        Disk::make_dir(&self.dir)?;
        let kept = Kept {
            check: check.clone(),
            target: target.clone(),
            passes,
        };
        Ok(self.file(check, target).as_path().write_record(&kept)?)
    }

    /// Each pass of `check` with `target` its file holds, the newest last.
    fn kept(&self, check: &Declared, target: &CheckTarget) -> Vec<Passed> {
        (self.file(check, target).as_path())
            .read_record::<Kept>()
            .ok()
            .flatten()
            .filter(|kept| kept.check == *check && kept.target == *target)
            .map_or_else(Vec::new, |kept| kept.passes)
    }

    /// The file that holds the passes of `check` with `target`.
    fn file(&self, check: &Declared, target: &CheckTarget) -> PathBuf {
        let asked = Digest::of(format!("{check:?} {target:?}").as_bytes());
        self.dir.join(format!("{}-{asked}", check.name))
    }

    /// What the Rust toolchain of the checkout says it is; nothing where the machine has none.
    fn toolchain(&self) -> &str {
        self.toolchain.get_or_init(|| {
            let mut rustc = Command::new("rustc");
            rustc.arg("-vV").current_dir(&self.checkout);
            (Processes.wait(Run::new(rustc, NAMED_WITHIN)))
                .map_or_else(|_| String::new(), |end| end.printed().out().to_string())
        })
    }
}
