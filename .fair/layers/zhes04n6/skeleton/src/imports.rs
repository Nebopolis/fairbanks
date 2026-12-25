//! The projects a design imports (`[imports.<name>]` in the design's `meta/settings.toml`):
//! each read whole from its design folder, with the projects it imports in
//! turn, and checked on the parts the design rests on.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use fair_base::{
    CitedText, DesignFile, FilesAs as _, FolderPath, Located, Name, NodePath, RepoDir, RepoPath,
    RowKey, StatedAt, StatedFinding, StatedSubject, Word,
};
use fair_form::{Fault, Format, Raw};
use fair_lang::{Design, DesignFiles, FindingCites, FindingWords, LanguageVersion, Std};
use fair_os::{Disk, WorkingTree};

use crate::settings::SettingsFile;
use crate::{ProjectCode, ProjectError, ProjectFailed, ProjectImport, SettingFault, Settings};

/// Plain UTF-8 text format for reading an imported `project.fair` through `fair_os::Disk`.
struct PlainText(String);

impl Format for PlainText {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<PlainText, Fault> {
        todo!()
    }
}

/// Parses the `# fair MAJOR.MINOR` version header on line 1 of `project.fair`, if present.
fn project_version(text: &str) -> Result<LanguageVersion, String> {
    todo!()
}

fn settings_err(why: SettingFault) -> ProjectError {
    todo!()
}

fn read_plain(path: &Path) -> Result<Option<String>, ProjectError> {
    todo!()
}

/// The canonical path of `path`, or `path` itself where nothing is there.
fn canonical(path: &Path) -> Result<PathBuf, ProjectError> {
    todo!()
}

/// Refuses the project at `dir` where its `project.fair` does not declare the version `import` pins.
fn pinned(alias: &Name, import: &ProjectImport, dir: &Path) -> Result<(), ProjectError> {
    todo!()
}

/// One imported project.
#[derive(Debug)]
struct Imported {
    /// Its design folder, made canonical.
    dir: PathBuf,
    files: DesignFiles,
    /// The projects it imports itself.
    imports: BTreeSet<Name>,
}

/// Each project a design imports, or that one of those imports, by the one name it has among them all.
#[derive(Debug, Default)]
pub(crate) struct Imports(BTreeMap<Name, Imported>);

impl Imports {
    /// Reads each project `imports` names for the design at `design_dir`, against the kinds `std` was loaded over.
    ///
    /// # Errors
    /// A project does not read or declares another version than its import pins, two projects share a name, one project has two names, or projects import each other in a cycle.
    pub(crate) fn read(
        design_dir: &Path,
        imports: &BTreeMap<Name, ProjectImport>,
        std: &Std,
    ) -> Result<Imports, ProjectError> {
        todo!()
    }

    /// Reads what the last folder of `within` imports, each folder of which imports the next.
    fn follow(
        &mut self,
        imports: &BTreeMap<Name, ProjectImport>,
        std: &Std,
        within: &mut Vec<PathBuf>,
    ) -> Result<(), ProjectError> {
        todo!()
    }

    /// The files of every project, by its name.
    pub(crate) fn files(&self) -> impl Iterator<Item = (&Name, &DesignFiles)> {
        todo!()
    }

    /// The names of the projects `of` imports, and of those they import.
    fn below(&self, of: &Imported) -> BTreeSet<&Name> {
        todo!()
    }

    /// A `project.import` error for each failing finding in an imported project on a node that `design` or another of the projects names, or on what that node reads. Each project is read over `std` with the projects it imports.
    ///
    /// # Errors
    /// A project does not read over the projects it imports.
    pub(crate) fn findings(
        &self,
        design: &Design,
        std: &Std,
    ) -> Result<Vec<StatedFinding<FindingCites>>, ProjectError> {
        todo!()
    }
}

/// The finding that what the design rests on in the project `name` does not stand, as `why` says.
fn broken(name: &Name, why: &str) -> StatedFinding<FindingCites> {
    todo!()
}

/// The row subject of `project.import`: the project, and what does not stand in it.
struct ImportKey<'a>(&'a Name, &'a str);

impl Word for ImportKey<'_> {
    fn word(&self) -> impl fmt::Display + '_ {
        todo!()
    }
}
