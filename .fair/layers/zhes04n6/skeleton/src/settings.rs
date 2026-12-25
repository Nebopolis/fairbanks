//! The tool's own settings, the design's `meta/settings.toml`, read typed at the
//! edge: every key is one of the settings, every value of its type, and a
//! layer is one of the kinds in use. What does not read is refused at its
//! line. The scratch branch's default, `fair/scratch`, is written here alone.

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::PathBuf;

use fair_base::{BranchName, DesignFile, FileOf, ModelName, Name, RepoPath, Unparsed};
use fair_form::{Fault, Format, Raw, Toml};
use fair_lang::{Kinds, LanguageVersion};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use toml::Spanned;

use crate::{Mode, ProjectError, ProjectFailed, ProjectImport, SettingFault, Settings};

/// The branch a host commits on when HEAD is on a default branch and the settings name none.
const SCRATCH: &str = "fair/scratch";

/// One `[imports.<name>]` entry as written in the design's `meta/settings.toml`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportEntry {
    path: Spanned<String>,
    version: Spanned<String>,
}

/// The file as it is written.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub(crate) struct File {
    mode: Option<Mode>,
    scratch_branch: Option<Spanned<String>>,
    model_reader: Option<Spanned<String>>,
    #[serde(default)]
    models: BTreeMap<Spanned<String>, Spanned<String>>,
    #[serde(default)]
    imports: BTreeMap<Spanned<String>, ImportEntry>,
}

/// The settings file, read through its TOML form: the one read of the design's `meta/settings.toml`.
pub(crate) type SettingsFile = LinedToml<File>;

/// A TOML file of this crate's read into `T`, with where each of its lines starts, so a refusal at one of its values names the value's line.
pub(crate) struct LinedToml<T> {
    value: T,
    starts: Vec<usize>,
}

/// Why a TOML file does not read as its type, in the reader's words, at its line where the reader names one.
#[derive(Debug)]
pub(crate) struct Unlined {
    line: Option<usize>,
    said: fair_base::CitedText<fair_base::Uncited>,
}

impl From<Fault> for Unlined {
    fn from(fault: Fault) -> Unlined {
        todo!()
    }
}

impl Unlined {
    /// The refusal of the file `file` it is.
    pub(crate) fn refused(self, file: RepoPath) -> ProjectError {
        todo!()
    }

    /// The refusal of an out-of-repo user settings file at `path`.
    pub(crate) fn refused_path(self, path: PathBuf) -> ProjectError {
        todo!()
    }
}

impl<T: DeserializeOwned> Format for LinedToml<T> {
    type Fault = Unlined;

    fn read(raw: Raw<'_>) -> Result<LinedToml<T>, Unlined> {
        todo!()
    }
}

impl<T: Default> LinedToml<T> {
    /// The value of no file, as an empty file reads.
    fn absent() -> LinedToml<T> {
        todo!()
    }
}

impl<T> LinedToml<T> {
    /// The value, and the line of each span of it.
    pub(crate) fn parts(self) -> (T, impl Fn(Option<Range<usize>>) -> Option<usize>) {
        todo!()
    }
}

/// The line, from 1, that the reader's span `at` starts on, of a file whose lines start at `starts`.
fn line_of(starts: &[usize], at: Option<Range<usize>>) -> Option<usize> {
    todo!()
}

impl Settings {
    /// The settings a design's file `read` states, or the defaults where the design holds no file; a layer is read against the layers of `kinds`.
    ///
    /// # Errors
    /// [`ProjectError::Settings`] at the line of an unknown key, a value of another type, a branch name git does not take, or a layer no kind in `kinds` gives.
    pub(crate) fn read(
        read: FileOf<SettingsFile>,
        kinds: &Kinds,
    ) -> Result<Settings, ProjectError> {
        todo!()
    }
}
