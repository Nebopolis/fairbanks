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
        let mut facts = LayerFacts::new(WIRING);
        facts.room = 1;
        Self(facts)
    }
}

/// The unit that wires the inline tests of the module whose source is `source`.
fn wiring_unit(source: &RepoPath) -> UnitKey {
    format!("wiring:{source}")
        .parse::<UnitKey>()
        .unwrap_or(fair_base::fixed!(UnitKey, "wiring"))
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
        let child = InPackage::within(dir, &listing)?.child_file(dir, ACCEPTED_MODULE)?;
        Some(Wired {
            unit: wiring_unit(&source),
            source,
            listing,
            folder: child.dir(),
            files: BTreeSet::new(),
            gone: BTreeSet::new(),
        })
    }

    fn listing_text(&self) -> String {
        let mut text = String::from(LISTING_HEAD);
        for file in &self.files {
            let _ = write!(text, "{}", listed(file));
        }
        text
    }

    fn owed(&self, over: &Over<'_>) -> Result<Vec<(RepoPath, Option<String>)>, LayerError> {
        let files = over.files();
        let mut owed = Vec::new();
        let declared = (over.reading().read(&self.source)?)
            .and_then(|read| Some(read.items()?.test_module(ACCEPTED_MODULE)));
        if let Some(TestModule::Absent) = declared
            && let Some(PlainText(text)) = files.read_as::<PlainText>(&self.source)?.present()?
        {
            owed.push((self.source.clone(), Some(declaring(&text))));
        }
        let listing = self.listing_text();
        let held = files.read_as::<PlainText>(&self.listing)?.present()?;
        if held.is_none_or(|held| held.0 != listing) {
            owed.push((self.listing.clone(), Some(listing)));
        }
        owed.extend(self.gone.iter().map(|file| (file.clone(), None)));
        Ok(owed)
    }
}

/// The first line of a module's listing of its inline intent files.
const LISTING_HEAD: &str =
    "//! Accepted inline tests of this module, one file per planned inline intent.\n";

fn listed(file: &RepoPath) -> String {
    format!("\nmod {};\n", file.file_name().trim_end_matches(".rs"))
}

fn declaring(text: &str) -> String {
    let gap = if text.ends_with('\n') { "\n" } else { "\n\n" };
    format!("{text}{gap}#[cfg(test)]\nmod {ACCEPTED_MODULE};\n")
}

fn written(reading: &CodeFiles, files: &dyn Files, file: &RepoPath) -> Result<bool, LayerError> {
    Ok(!super::tests_in(reading, files, file)?.is_empty())
}

/// Wires each inline file of `inlines` that holds a test in `files` inside the scratch copy at
/// `copy`, so `cargo test` compiles and discovers inline tests before `Wiring` lands them.
pub(super) fn wire_copy<'i>(
    reading: &CodeFiles,
    files: &dyn Files,
    inlines: impl IntoIterator<Item = &'i super::Inline>,
    copy: &std::path::Path,
) -> Result<(), LayerError> {
    let mut listings: BTreeMap<&RepoPath, String> = BTreeMap::new();
    let mut sources: BTreeSet<&RepoPath> = BTreeSet::new();
    for inline in inlines {
        if !written(reading, files, &inline.file)? {
            continue;
        }
        let listing = match listings.entry(&inline.listing) {
            std::collections::btree_map::Entry::Occupied(held) => held.into_mut(),
            std::collections::btree_map::Entry::Vacant(place) => {
                let held = files.read_as::<PlainText>(&inline.listing)?.present()?;
                place.insert(held.map_or_else(|| LISTING_HEAD.to_owned(), |held| held.0))
            }
        };
        let line = listed(&inline.file);
        if !listing.contains(line.trim()) {
            listing.push_str(&line);
        }
        sources.insert(&inline.source);
    }
    let mut wired: Vec<(&RepoPath, String)> = listings.into_iter().collect();
    for source in sources {
        let read = reading.read_in(source, files)?;
        let declared = (read.as_ref().and_then(fair_code::ReadFile::items))
            .map(|items| items.test_module(ACCEPTED_MODULE));
        if let Some(TestModule::Absent) = declared
            && let Some(PlainText(text)) = files.read_as::<PlainText>(source)?.present()?
        {
            wired.push((source, declaring(&text)));
        }
    }
    for (path, text) in wired {
        let at = copy.join(path.as_str());
        let fault = |error: fair_os::OsError| LayerError::malformed(path.clone(), error);
        if let Some(parent) = at.parent() {
            Disk::make_dir(parent).map_err(fault)?;
        }
        at.write_whole(&PlainText(text)).map_err(fault)?;
    }
    Ok(())
}

fn wired_of<'t>(task: &'t TaskOver<'_, Vec<Wired>>) -> impl Iterator<Item = &'t Wired> {
    let units = task.facts().units;
    (task.shape().iter()).filter(move |wired| units.contains(&wired.unit))
}

impl Layer for Wiring {
    type Shape = Vec<Wired>;
    type Form = PlainFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        &self.0
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, PlainFolder, Covering>,
    ) -> Result<Vec<Wired>, LayerError> {
        let verify = own.deliverable();
        if !verify.truth(&fair_rust_tests::ACCEPTED_TESTS) {
            return Ok(Vec::new());
        }
        let design = over.design();
        let mut modules: BTreeMap<RepoPath, Wired> = BTreeMap::new();
        for (code, dir) in code_folders(design) {
            if !fair_rust_tests::covers(design, verify, code) {
                continue;
            }
            let folder = super::crate_folder(own.ships(), &dir);
            if let Some(plan) = super::read_plan(over.files(), &folder)? {
                for inline in super::plan_inlines(over, &dir, &plan)?
                    .resolved
                    .into_values()
                {
                    if !written(over.reading(), over.files(), &inline.file)? {
                        continue;
                    }
                    if let Some(wired) = modules.get_mut(&inline.source) {
                        wired.files.insert(inline.file);
                    } else if let Some(mut wired) =
                        Wired::of(&dir, inline.source.clone(), inline.listing)
                    {
                        wired.files.insert(inline.file);
                        modules.insert(inline.source, wired);
                    }
                }
            }
            let listing = format!("{ACCEPTED_MODULE}.rs");
            for path in over.files().paths(&dir)? {
                if path.file_name() != listing || !fair_rust_tests::accepted_file(&dir, &path) {
                    continue;
                }
                let declaring = (InPackage::within(&dir, &path))
                    .and_then(|place| place.declared_by(&dir))
                    .map_or_else(Vec::new, |(_, declaring)| declaring);
                for source in declaring {
                    if over.files().is_file(&source)? && !modules.contains_key(&source) {
                        modules.extend(Wired::of(&dir, source.clone(), path).map(|w| (source, w)));
                        break;
                    }
                }
            }
        }
        for wired in modules.values_mut() {
            let held = over.files().paths(&wired.folder)?;
            let rust = |path: &RepoPath| {
                path.dir() == wired.folder
                    && path.extension() == Some("rs")
                    && !wired.files.contains(path)
            };
            wired.gone = held.into_iter().filter(rust).collect();
        }
        Ok(modules.into_values().collect())
    }

    fn units(&self, _: &Over<'_>, shape: &Vec<Wired>, units: &mut Units) {
        for wired in shape {
            let unit = units.unit(wired.unit.clone());
            unit.write(RepoEntry::File(wired.listing.clone()));
            unit.grant(RepoEntry::File(wired.source.clone()));
            unit.grant(RepoEntry::Dir(wired.folder.clone()));
            unit.stale_on(&Digest::of(wired.listing_text().as_bytes()));
            for file in &wired.gone {
                unit.stale_on(file);
            }
        }
    }

    fn steps(&self, direction: Direction) -> Steps<'_, Vec<Wired>> {
        match direction {
            Direction::Carry | Direction::Finish => Steps::transform(self),
            Direction::Back | Direction::Import => Steps::none(),
        }
    }

    fn brief(&self, task: &TaskOver<'_, Vec<Wired>>) -> Result<BriefText, LayerError> {
        Ok(task.new_brief())
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<Vec<Wired>>> {
        Some(self)
    }
}

impl RunsTasks<Vec<Wired>> for Wiring {
    fn no_question(&self, task: &TaskOver<'_, Vec<Wired>>) -> Result<bool, LayerError> {
        for wired in wired_of(task) {
            if !wired.owed(task.over())?.is_empty() {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

impl Transform<Vec<Wired>> for Wiring {
    fn name(&self) -> StepName {
        fair_base::fixed!(StepName, "wire-inline-tests")
    }

    fn run(
        &self,
        task: &TaskOver<'_, Vec<Wired>>,
        out: &mut Writing<'_, Transforming>,
    ) -> Result<(), LayerError> {
        for wired in wired_of(task) {
            for (path, text) in wired.owed(task.over())? {
                match text {
                    Some(text) => out.write(path, &PlainText(text))?,
                    None => out.remove(path),
                }
            }
        }
        Ok(())
    }
}
