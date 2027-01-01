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
use fair_form::{Fault, Format, Print, Printer, Raw};
use fair_lang::{Design, DesignFiles, FindingCites, FindingWords, LanguageVersion, Std};
use fair_os::{Disk, WorkingTree};

use crate::settings::SettingsFile;
use crate::{ProjectCode, ProjectError, ProjectFailed, ProjectImport, SettingFault, Settings};

/// Plain UTF-8 text, as this crate reads a file whole, such as an imported `project.fair`, and writes one.
pub(crate) struct PlainText(pub(crate) String);

impl Format for PlainText {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<PlainText, Fault> {
        Ok(PlainText(raw.text()?.to_owned()))
    }
}

impl Print for PlainText {
    fn print(&self, out: &mut Printer<'_>) -> std::io::Result<()> {
        out.text(&self.0);
        Ok(())
    }
}

/// Parses the `# fair MAJOR.MINOR` version header on line 1 of `project.fair`, if present.
pub(crate) fn project_version(text: &str) -> Result<LanguageVersion, String> {
    let first = text.lines().next().unwrap_or("").trim();
    let Some(rest) = first.strip_prefix("# fair") else {
        return Err(format!("`{first}` (missing `# fair MAJOR.MINOR`)"));
    };
    let ver = rest.trim();
    if ver.is_empty() {
        return Err("`# fair` with no version".to_owned());
    }
    ver.parse::<LanguageVersion>()
        .map_err(|()| format!("`{first}`"))
}

fn settings_err(why: SettingFault) -> ProjectError {
    ProjectError(ProjectFailed::Settings {
        file: RepoPath::from(&DesignFile::Settings),
        line: None,
        why: Box::new(why),
    })
}

pub(crate) fn read_plain(path: &Path) -> Result<Option<String>, ProjectError> {
    let text = Disk::read::<PlainText>(path)
        .map_err(|err| crate::error::io(path, &err))?
        .present()
        .map_err(|fault| {
            settings_err(SettingFault::Unread {
                said: CitedText::from(&fault),
            })
        })?;
    Ok(text.map(|PlainText(s)| s))
}

/// The canonical path of `path`, or `path` itself where nothing is there.
fn canonical(path: &Path) -> Result<PathBuf, ProjectError> {
    let resolved = Disk::resolved(path)?;
    Ok(resolved.map_or_else(|| path.to_path_buf(), |dir| dir.to_path_buf()))
}

/// Refuses the project at `dir` where its `project.fair` does not declare the version `import` pins.
fn pinned(alias: &Name, import: &ProjectImport, dir: &Path) -> Result<(), ProjectError> {
    let root = dir.join("project.fair");
    let found = match read_plain(&root)? {
        None => format!("no `project.fair` at `{}`", root.display()),
        Some(text) => match project_version(&text) {
            Ok(actual) if actual == import.version => return Ok(()),
            Ok(actual) => format!("`# fair {actual}`"),
            Err(found) => found,
        },
    };
    Err(settings_err(SettingFault::ImportVersionMismatch {
        alias: alias.clone(),
        expected: import.version,
        found,
    }))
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
        let mut read = Imports::default();
        let top = canonical(design_dir)?;
        read.follow(imports, std, &mut vec![top])?;
        Ok(read)
    }

    /// Reads what the last folder of `within` imports, each folder of which imports the next.
    fn follow(
        &mut self,
        imports: &BTreeMap<Name, ProjectImport>,
        std: &Std,
        within: &mut Vec<PathBuf>,
    ) -> Result<(), ProjectError> {
        for (alias, import) in imports {
            let from = within.last().map_or(Path::new(""), PathBuf::as_path);
            let dir = canonical(&from.join(&import.path))?;
            pinned(alias, import, &dir)?;
            if within.contains(&dir) {
                let alias = alias.clone();
                return Err(settings_err(SettingFault::ImportCycle { alias }));
            }
            let clash = (self.0.iter())
                .find(|(name, held)| (*name == alias) != (held.dir == dir))
                .map(|(name, held)| SettingFault::ImportClash {
                    alias: alias.clone(),
                    path: dir.clone(),
                    held: name.clone(),
                    held_path: held.dir.clone(),
                });
            if let Some(clash) = clash {
                return Err(settings_err(clash));
            }
            if self.0.contains_key(alias) {
                continue;
            }
            let top = RepoDir::from(&FolderPath::top());
            let tree = WorkingTree::mounted(None, top.clone(), dir.clone());
            let files = DesignFiles::read_from(&tree, &top)?;
            let settings = tree.read_as::<SettingsFile>(&RepoPath::from(&DesignFile::Settings))?;
            let settings = Settings::read(settings, std.kinds())?;
            within.push(dir.clone());
            self.follow(&settings.imports, std, within)?;
            within.pop();
            let imports = settings.imports.into_keys().collect();
            self.0.insert(
                alias.clone(),
                Imported {
                    dir,
                    files,
                    imports,
                },
            );
        }
        Ok(())
    }

    /// The files of every project, by its name.
    pub(crate) fn files(&self) -> impl Iterator<Item = (&Name, &DesignFiles)> {
        self.0.iter().map(|(name, one)| (name, &one.files))
    }

    /// The names of the projects `of` imports, and of those they import.
    fn below(&self, of: &Imported) -> BTreeSet<&Name> {
        let mut found = BTreeSet::new();
        let mut ahead: Vec<&Name> = of.imports.iter().collect();
        while let Some(name) = ahead.pop() {
            if let Some((name, one)) = self.0.get_key_value(name)
                && found.insert(name)
            {
                ahead.extend(&one.imports);
            }
        }
        found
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
        let mut read = BTreeMap::new();
        for (name, one) in &self.0 {
            let below = self.below(one);
            let std = std.with_imports(self.files().filter(|(name, _)| below.contains(name)))?;
            read.insert(name, Design::load(&std, one.files.clone()));
        }
        let mut found = Vec::new();
        for (name, project) in &read {
            let named: BTreeSet<NodePath> = std::iter::once(design)
                .chain(read.values())
                .flat_map(|reader| reader.rests_on(name))
                .collect();
            match project.findings_on(&named) {
                Ok(on) => found.extend(
                    (on.iter())
                        .filter(|one| one.severity().fails())
                        .map(|one| broken(name, &one.to_string())),
                ),
                Err(why) => found.push(broken(name, &why.to_string())),
            }
        }
        Ok(found)
    }
}

/// The finding that what the design rests on in the project `name` does not stand, as `why` says.
fn broken(name: &Name, why: &str) -> StatedFinding<FindingCites> {
    let at = StatedAt::At(Located::whole(DesignFile::Settings));
    let subject = StatedSubject::row(RowKey::of(&ImportKey(name, why)));
    let text: FindingWords = fair_base::said!(
        CitedText::new()
            .text("the design rests on a part of the import `")
            .text(name.as_str())
            .text("` that does not stand: ")
            .text(why)
    );
    StatedFinding::new(ProjectCode::Import.declared(), at, subject, text)
}

/// The row subject of `project.import`: the project, and what does not stand in it.
struct ImportKey<'a>(&'a Name, &'a str);

impl Word for ImportKey<'_> {
    fn word(&self) -> impl fmt::Display + '_ {
        fmt::from_fn(move |f| write!(f, "{}:{}", self.0, self.1))
    }
}
