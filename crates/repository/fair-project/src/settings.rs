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
    tend_design: Option<bool>,
    checks_read_design: Option<bool>,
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
        Unlined {
            line: None,
            said: fair_base::CitedText::from(&fault),
        }
    }
}

impl Unlined {
    /// The refusal of the file `file` it is.
    pub(crate) fn refused(self, file: RepoPath) -> ProjectError {
        ProjectError(ProjectFailed::Settings {
            file,
            line: self.line,
            why: Box::new(SettingFault::Unread { said: self.said }),
        })
    }

    /// The refusal of an out-of-repo user settings file at `path`.
    pub(crate) fn refused_path(self, path: PathBuf) -> ProjectError {
        ProjectError(ProjectFailed::UserSettings {
            path,
            line: self.line,
            why: Box::new(SettingFault::Unread { said: self.said }),
        })
    }
}

impl<T: DeserializeOwned> Format for LinedToml<T> {
    type Fault = Unlined;

    fn read(raw: Raw<'_>) -> Result<LinedToml<T>, Unlined> {
        let text = raw.text()?;
        let starts = (std::iter::once(0))
            .chain(text.match_indices('\n').map(|(at, _)| at + 1))
            .collect();
        match Toml::<T>::read(raw) {
            Ok(Toml(value)) => Ok(LinedToml { value, starts }),
            Err(fault) => Err(Unlined {
                line: line_of(&starts, fault.span()),
                said: fair_base::CitedText::from(&fault.summary().to_string()),
            }),
        }
    }
}

impl<T: Default> LinedToml<T> {
    /// The value of no file, as an empty file reads.
    fn absent() -> LinedToml<T> {
        LinedToml {
            value: T::default(),
            starts: vec![0],
        }
    }
}

impl<T> LinedToml<T> {
    /// The value, and the line of each span of it.
    pub(crate) fn parts(self) -> (T, impl Fn(Option<Range<usize>>) -> Option<usize>) {
        let LinedToml { value, starts } = self;
        (value, move |at| line_of(&starts, at))
    }
}

/// The line, from 1, that the reader's span `at` starts on, of a file whose lines start at `starts`.
fn line_of(starts: &[usize], at: Option<Range<usize>>) -> Option<usize> {
    at.map(|span| starts.partition_point(|start| *start <= span.start))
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
        let path = RepoPath::from(&DesignFile::Settings);
        let lined = read
            .present()
            .map_err(|why| why.refused(path.clone()))?
            .unwrap_or_else(LinedToml::absent);
        let (file, line_at) = lined.parts();
        let refused = |at: Option<Range<usize>>, why: SettingFault| {
            ProjectError(ProjectFailed::Settings {
                file: path.clone(),
                line: line_at(at),
                why: Box::new(why),
            })
        };
        let model = |written: Option<Spanned<String>>| {
            written
                .map(|model| {
                    (model.get_ref().parse::<ModelName>())
                        .map_err(|_| refused(Some(model.span()), SettingFault::NoModel))
                })
                .transpose()
        };
        let scratch_branch = match file.scratch_branch {
            Some(name) => name.get_ref().parse::<BranchName>().map_err(|_| {
                let why = Unparsed::new("branch name git takes", name.get_ref());
                refused(Some(name.span()), SettingFault::NoBranch(why))
            })?,
            None => fair_base::fixed!(BranchName, SCRATCH),
        };
        let mut models = BTreeMap::new();
        for (layer, named) in file.models {
            let Some(known) = layer
                .get_ref()
                .parse::<Name>()
                .ok()
                .and_then(|name| kinds.layer(&name))
            else {
                let why = Unparsed::new("layer of the kinds in use", layer.get_ref());
                return Err(refused(Some(layer.span()), SettingFault::NoLayer(why)));
            };
            if let Some(named) = model(Some(named))? {
                models.insert(known.clone(), named);
            }
        }
        let mut imports = BTreeMap::new();
        for (alias, entry) in file.imports {
            let name = alias.get_ref().parse::<Name>().map_err(|_| {
                let why = Unparsed::new("valid `.fair` import name", alias.get_ref());
                refused(Some(alias.span()), SettingFault::NoImportName(why))
            })?;
            let raw_path = entry.path.get_ref().trim();
            if raw_path.is_empty() {
                return Err(refused(Some(entry.path.span()), SettingFault::NoImportPath));
            }
            let version = entry
                .version
                .get_ref()
                .parse::<LanguageVersion>()
                .map_err(|()| {
                    let why =
                        Unparsed::new("MAJOR.MINOR language version", entry.version.get_ref());
                    refused(
                        Some(entry.version.span()),
                        SettingFault::NoImportVersion(why),
                    )
                })?;
            imports.insert(
                name,
                ProjectImport {
                    path: PathBuf::from(raw_path),
                    version,
                },
            );
        }
        Ok(Settings {
            mode: file.mode.unwrap_or_default(),
            scratch_branch,
            models,
            tends_design: file.tend_design.unwrap_or_default(),
            checks_read_design: file.checks_read_design.unwrap_or(true),
            reader_model: model(file.model_reader)?,
            imports,
        })
    }
}
