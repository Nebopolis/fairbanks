//! Pinned cross-project world-contract imports (`[imports.<name>]` in `design/meta/settings.toml`).
//!
//! Reads ONLY the `world/` contract `.fair` files from each imported project's
//! `design/` directory after verifying an exact language version match on the
//! imported `project.fair`. Never imports `overview` or `detail` folders.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use fair_base::{DesignFile, Name, RepoPath};
use fair_form::{Fault, Format, Raw};
use fair_lang::LanguageVersion;
use fair_os::Disk;

use crate::{ProjectError, ProjectFailed, SettingFault, WorldImport};

/// Plain UTF-8 text format for reading imported `.fair` files through `fair_os::Disk`.
struct PlainText(String);

impl Format for PlainText {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<PlainText, Fault> {
        Ok(PlainText(raw.text()?.to_owned()))
    }
}

/// Parses the `# fair MAJOR.MINOR` version header on line 1 of `project.fair`, if present.
fn project_version(text: &str) -> Result<LanguageVersion, String> {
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

fn read_plain(path: &Path) -> Result<Option<String>, ProjectError> {
    let text = Disk::read::<PlainText>(path)
        .map_err(|err| crate::error::io(path, &err))?
        .present()
        .map_err(|fault| {
            settings_err(SettingFault::Unread {
                said: fair_base::CitedText::from(&fault),
            })
        })?;
    Ok(text.map(|PlainText(s)| s))
}

/// Loads every pinned `[imports.<alias>]` world contract relative to `design_dir`.
///
/// Each imported project's `project.fair` must exact-match the pinned `version`,
/// and only `.fair` files under its `world/` directory are read and mounted as
/// `extra.<alias>`.
///
/// # Errors
/// Returns [`ProjectError`] when an imported project's `project.fair` is missing,
/// declares a different version than pinned, or contains no `world/` `.fair` files.
pub(crate) fn load_world_imports(
    design_dir: &Path,
    imports: &BTreeMap<Name, WorldImport>,
) -> Result<Vec<(Name, Arc<str>)>, ProjectError> {
    let mut loaded = Vec::with_capacity(imports.len());
    for (alias, import) in imports {
        loaded.push((alias.clone(), load_one(design_dir, alias, import)?));
    }
    Ok(loaded)
}

fn load_one(
    design_dir: &Path,
    alias: &Name,
    import: &WorldImport,
) -> Result<Arc<str>, ProjectError> {
    let target = if import.path.is_absolute() {
        import.path.clone()
    } else {
        design_dir.join(&import.path)
    };
    let root_file = target.join("project.fair");
    let Some(root_text) = read_plain(&root_file)? else {
        return Err(settings_err(SettingFault::ImportVersionMismatch {
            alias: alias.clone(),
            expected: import.version,
            found: format!("no `project.fair` at `{}`", root_file.display()),
        }));
    };

    match project_version(&root_text) {
        Ok(actual) if actual == import.version => {}
        Ok(actual) => {
            return Err(settings_err(SettingFault::ImportVersionMismatch {
                alias: alias.clone(),
                expected: import.version,
                found: format!("`# fair {actual}`"),
            }));
        }
        Err(found) => {
            return Err(settings_err(SettingFault::ImportVersionMismatch {
                alias: alias.clone(),
                expected: import.version,
                found,
            }));
        }
    }

    let world_dir = target.join("world");
    let listed = match Disk::files_under(&world_dir, |_| false) {
        Ok(files) => files,
        Err(err) if err.io_kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(err) => return Err(ProjectError::from(err)),
    };
    let mut world_files: Vec<_> = listed
        .into_iter()
        .filter(|rel| rel.extension().is_some_and(|ext| ext == "fair"))
        .collect();
    world_files.sort();

    if world_files.is_empty() {
        return Err(settings_err(SettingFault::ImportNoWorld {
            alias: alias.clone(),
            path: target,
        }));
    }

    let mut combined = String::from("# fair\n");
    for rel in world_files {
        let Some(text) = read_plain(&world_dir.join(rel))? else {
            continue;
        };
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("# fair") || trimmed.starts_with("via level ") {
                continue;
            }
            combined.push_str(line);
            combined.push('\n');
        }
    }
    Ok(Arc::from(combined))
}
