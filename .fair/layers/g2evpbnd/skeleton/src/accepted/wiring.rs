//! The `accepted_wiring` layer: each source file that defines a private item targeted by an
//! `Inline` intent in a crate's `plan.tsv` declares one `#[cfg(test)] mod accepted_tests;` module
//! once an inline test file holds a test, whose listing lists each intent's file. A scratch copy
//! is wired the same way before the host runs a writer's tests.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use fair_base::{Digest, Files, FilesAs as _, RepoDir, RepoEntry, RepoPath};
use fair_code::{CodeFiles, InPackage, TestModule};
use fair_lang::{Covering, DeliverableOf, LayerName, PlainFolder};
use fair_layer::{
    BriefText, Direction, Layer, LayerError, LayerFacts, Over, RunsTasks, StepName, Steps,
    TaskOver, Transform, Transforming, UnitKey, Units, Writing,
};
use fair_os::{Disk, WholeFile as _};
use fair_rust_tests::ACCEPTED_MODULE;

use crate::suite::PlainText;
use crate::target::code_folders;

/// The layer's name.
const WIRING: LayerName = fair_base::fixed!(LayerName, "accepted_wiring");

pub(crate) struct Wiring(LayerFacts);

impl Wiring {
    pub(crate) fn new() -> Self {
        todo!()
    }
}

/// The unit that wires the inline tests of the module whose source is `source`.
fn wiring_unit(source: &RepoPath) -> UnitKey {
    todo!()
}

/// One module's wiring: its source file's declaration of its `accepted_tests` module, that
/// module's file, and the file of each inline intent in it.
pub(crate) struct Wired {
    unit: UnitKey,
    source: RepoPath,
    listing: RepoPath,
    /// The folder of its inline intent files.
    folder: RepoDir,
    /// Each file the listing declares, one per inline intent with tests.
    files: BTreeSet<RepoPath>,
    /// Files left in its folder for intents no longer in the plan.
    gone: BTreeSet<RepoPath>,
}

impl Wired {
    fn of(dir: &RepoDir, source: RepoPath, listing: RepoPath) -> Option<Wired> {
        todo!()
    }

    fn listing_text(&self) -> String {
        todo!()
    }

    fn owed(&self, over: &Over<'_>) -> Result<Vec<(RepoPath, Option<String>)>, LayerError> {
        todo!()
    }
}

/// The first line of a module's listing of its inline intent files.
const LISTING_HEAD: &str =
    "//! Accepted inline tests of this module, one file per planned inline intent.\n";

fn listed(file: &RepoPath) -> String {
    todo!()
}

fn declaring(text: &str) -> String {
    todo!()
}

fn written(reading: &CodeFiles, files: &dyn Files, file: &RepoPath) -> Result<bool, LayerError> {
    todo!()
}

/// Wires each inline file of `inlines` that holds a test in `files` inside the scratch copy at
/// `copy`, so `cargo test` compiles and discovers inline tests before `Wiring` lands them.
pub(super) fn wire_copy<'i>(
    reading: &CodeFiles,
    files: &dyn Files,
    inlines: impl IntoIterator<Item = &'i super::Inline>,
    copy: &std::path::Path,
) -> Result<(), LayerError> {
    todo!()
}

fn wired_of<'t>(task: &'t TaskOver<'_, Vec<Wired>>) -> impl Iterator<Item = &'t Wired> {
    todo!()
}

impl Layer for Wiring {
    type Shape = Vec<Wired>;
    type Form = PlainFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        todo!()
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, PlainFolder, Covering>,
    ) -> Result<Vec<Wired>, LayerError> {
        todo!()
    }

    fn units(&self, _: &Over<'_>, shape: &Vec<Wired>, units: &mut Units) {
        todo!()
    }

    fn steps(&self, direction: Direction) -> Steps<'_, Vec<Wired>> {
        todo!()
    }

    fn brief(&self, task: &TaskOver<'_, Vec<Wired>>) -> Result<BriefText, LayerError> {
        todo!()
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<Vec<Wired>>> {
        todo!()
    }
}

impl RunsTasks<Vec<Wired>> for Wiring {
    fn no_question(&self, task: &TaskOver<'_, Vec<Wired>>) -> Result<bool, LayerError> {
        todo!()
    }
}

impl Transform<Vec<Wired>> for Wiring {
    fn name(&self) -> StepName {
        todo!()
    }

    fn run(
        &self,
        task: &TaskOver<'_, Vec<Wired>>,
        out: &mut Writing<'_, Transforming>,
    ) -> Result<(), LayerError> {
        todo!()
    }
}
