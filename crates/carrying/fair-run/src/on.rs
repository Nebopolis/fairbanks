use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fair_base::{
    Digest, Fails as _, Files as _, NodeKey, NodePath, ObjectId, RepoDir, RepoEntry, RepoPath,
    TreeId,
};
use fair_form::{Format as _, Toml};
use fair_lang::{CheckName, DeclaredCheck};
use fair_layer::engine::StageKey;
use fair_project::{LocalFiles, ReadCommit, Repository, Snapshot, ViewCommit};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::call::{CallKind, Called, CheckTarget};
use crate::error::RunFault;
use crate::pool::Included;
use crate::{CheckCall, CheckId, CheckResult, RunError};

/// Task context that shapes how a worker's `check` call resolves against its workspace tree.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkerCheckContext {
    /// The task's own deliverable, when the caller is a worker holding a task.
    pub own_deliverable: Option<NodeKey>,
    /// Other deliverables that hold the task's own outputs, such as the crate whose tests an accepted-tests writer writes. Its shorthand checks run on the first Cargo package of them when its own deliverable is not a Cargo package.
    pub writes_in: Vec<NodeKey>,
    /// True for compile-only stages (such as `skeleton`) whose own deliverable runs compile checks rather than full test or lint gates.
    pub compile_only_own: bool,
    /// True for pre-comment stages (such as `bodies`) whose own deliverable defers documentation lints on `cargo clippy` checks.
    pub defer_doc_lints: bool,
    /// Closed covered deliverables overlapped by the task's write grant (such as `bodies` after it closes before `adapters` runs).
    pub closed_covered: Vec<NodeKey>,
    /// Closed covered deliverables whose Cargo lint checks currently defer documentation lints in the active change.
    pub deferred_doc_deliverables: Vec<NodeKey>,
    /// Other deliverables overlapped by the task's write grant that still have open tasks (such as `bodies` waiting on `adapters`).
    pub open_covered: Vec<NodeKey>,
    /// Verification stages reachable for this task (its own runner stage, or verification stages covering its deliverable).
    pub verify_stages: Vec<StageKey>,
    /// True when the crate being checked still contains `todo!()` stubs under `src/`.
    pub has_todo_stubs: bool,
}

/// What a check runs on: a tree, as the read commit a slot stages as HEAD, on the view whose fork base it reads, from the checkout whose ignored files a declared check copies in, with the checks the tree declares, read once when it is made. Copies share the underlying data through an `Arc`, so asks on one tree clone no declarations. It is saved as its ids and those checks, and the digest of those files as they stood when it was made keys a declared check's result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckOn(Arc<CheckOnData>);

/// The declared checks a settle of a limited host runs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Settles {
    /// The deliverables whose checks it runs.
    keys: BTreeSet<NodeKey>,
    /// Whether it runs the checks no deliverable owns or is aimed at, which are the project's.
    project: bool,
}

impl Settles {
    /// Whether it runs `check`.
    fn runs(&self, check: &Declared) -> bool {
        let projects = check.of.is_none() && check.targets.is_empty();
        (self.project && projects) || self.keys.iter().any(|key| check.belongs(*key))
    }
}

/// The shared data of [`CheckOn`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct CheckOnData {
    dir: PathBuf,
    tree: TreeId,
    /// The commit its tree is, which a slot stages as HEAD.
    commit: ReadCommit,
    /// The view the commit stands on, which the fork base reads.
    on: ViewCommit,
    included: Digest,
    /// The tree is the commit's own, so the design check's findings are the commit's.
    own: bool,
    declared: DeclaredChecks,
    /// Built-in compile-only checks (`cargo check --all-targets`, lints silenced) keyed by deliverable for Cargo packages whose manifest exists in the tree.
    #[serde(default)]
    compiles: BTreeMap<NodeKey, Declared>,
    /// Built-in package-scoped strict rustdoc checks (`cargo doc --no-deps`, `RUSTDOCFLAGS="-D warnings"`) keyed by deliverable for Cargo packages whose manifest exists in the tree.
    #[serde(default)]
    docs: BTreeMap<NodeKey, Declared>,
    /// Built-in package-scoped doctest checks (`cargo test --doc`) keyed by deliverable for Cargo packages whose manifest exists in the tree.
    #[serde(default)]
    doctests: BTreeMap<NodeKey, Declared>,
    /// Direct Cargo path-dependency consumers of each Cargo package deliverable.
    #[serde(default)]
    consumers: BTreeMap<NodeKey, Vec<NodeKey>>,
    /// The entries its design declares ephemeral, which every stage copies in from the job's checkout.
    ephemeral: Vec<RepoEntry>,
    /// The tree its work started from, whose failing findings the design check of this one does not fail on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    since: Option<TreeId>,
    /// The checks a settle of it runs, every declared check where none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    settles: Option<Settles>,
}

impl Serialize for CheckOn {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for CheckOn {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        CheckOnData::deserialize(deserializer).map(|data| CheckOn(Arc::new(data)))
    }
}

/// The checks a tree declares, as read when its [`CheckOn`] was made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum DeclaredChecks {
    /// Each check it declares.
    Declared(Vec<Declared>),
    /// Its design does not read, so it declares no check, and its design check says why.
    Unread,
}

struct ReadChecks {
    declared: DeclaredChecks,
    compiles: BTreeMap<NodeKey, Declared>,
    docs: BTreeMap<NodeKey, Declared>,
    doctests: BTreeMap<NodeKey, Declared>,
    consumers: BTreeMap<NodeKey, Vec<NodeKey>>,
    ephemeral: Vec<RepoEntry>,
}

impl DeclaredChecks {
    /// The checks the design of `snapshot` declares, built-in Cargo compile, doc, and doctest checks for package deliverables, and the entries it declares ephemeral, read once; or that it does not read by the tree's fault, which declares none.
    fn of(snapshot: &Snapshot<'_>) -> Result<ReadChecks, RunError> {
        let design = match snapshot.design() {
            Ok(design) => design,
            Err(error) => {
                return if error.failure().of_the_files() {
                    Ok(ReadChecks {
                        declared: DeclaredChecks::Unread,
                        compiles: BTreeMap::new(),
                        docs: BTreeMap::new(),
                        doctests: BTreeMap::new(),
                        consumers: BTreeMap::new(),
                        ephemeral: Vec::new(),
                    })
                } else {
                    Err(error.into())
                };
            }
        };
        let deliverables = design.deliverables();
        let declared = (deliverables.checks().iter())
            .map(|check| Declared::of(check, deliverables))
            .collect();
        let CargoChecks {
            compiles,
            docs,
            doctests,
            consumers,
        } = cargo_checks_of(snapshot, deliverables)?;
        Ok(ReadChecks {
            declared: DeclaredChecks::Declared(declared),
            compiles,
            docs,
            doctests,
            consumers,
            ephemeral: deliverables.ephemeral_folders(),
        })
    }
}

/// Extracts relative path dependency directories declared inside Cargo dependency sections.
fn manifest_path_deps(text: &str) -> Vec<String> {
    let mut in_deps = false;
    let mut paths = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if let Some(section) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            let section = section.trim_matches(['[', ']', ' ']);
            in_deps = matches!(
                section,
                "dependencies" | "dev-dependencies" | "build-dependencies"
            ) || section.starts_with("dependencies.")
                || section.starts_with("dev-dependencies.")
                || section.starts_with("build-dependencies.")
                || section.contains(".dependencies")
                || section.contains(".dev-dependencies")
                || section.contains(".build-dependencies");
            continue;
        }
        if !in_deps {
            continue;
        }
        let mut rest = line;
        while let Some(idx) = rest.find("path") {
            let before = &rest[..idx];
            let valid_start = before
                .chars()
                .next_back()
                .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_' && c != '-');
            let after = &rest[idx + 4..];
            if valid_start
                && let Some(after_eq) = after.trim_start().strip_prefix('=')
                && let Some(after_q) = after_eq.trim_start().strip_prefix('"')
                && let Some(end_q) = after_q.find('"')
            {
                let rel = &after_q[..end_q];
                if !rel.is_empty() {
                    paths.push(rel.to_owned());
                }
                rest = &after_q[end_q + 1..];
            } else {
                rest = after;
            }
        }
    }
    paths
}

/// Resolves a relative Cargo path dependency from `base_dir` into a normalized repo-relative directory key.
fn resolve_dep_dir(base_dir: &str, rel: &str) -> Option<String> {
    let mut parts: Vec<&str> = base_dir
        .split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .collect();
    for seg in rel.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    Some(parts.join("/"))
}

/// Minimal `Cargo.toml` shape used to discover package/workspace doc and doctest targets.
#[derive(Default, Deserialize)]
struct CargoManifest {
    package: Option<CargoPackage>,
    lib: Option<CargoLib>,
    #[serde(default)]
    bin: Vec<CargoBin>,
    workspace: Option<CargoWorkspace>,
}

#[derive(Default, Deserialize)]
struct CargoPackage {
    name: Option<String>,
    autolib: Option<bool>,
    autobins: Option<bool>,
}

#[derive(Default, Deserialize)]
struct CargoLib {
    name: Option<String>,
    doctest: Option<bool>,
    doc: Option<bool>,
}

#[derive(Default, Deserialize)]
struct CargoBin {
    name: Option<String>,
    path: Option<String>,
    doc: Option<bool>,
}

#[derive(Default, Deserialize)]
struct CargoWorkspace {
    #[serde(default)]
    members: Vec<String>,
}

/// Discovered package metadata and rustdoc/doctest targets for one Cargo manifest directory.
struct ManifestTargets {
    pkg_name: Option<String>,
    doc_crates: Vec<String>,
    has_doctestable_lib: bool,
}

/// Validates a Cargo crate or target identifier (ASCII alphanumeric, `-`, or `_`).
fn valid_cargo_name(name: &str) -> Option<&str> {
    (!name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
    .then_some(name)
}

/// Normalizes a Cargo package or target name to rustdoc's snake-case HTML directory name.
fn normalize_crate_name(name: &str) -> String {
    name.replace('-', "_")
}

/// Checks whether `path` is present in `snapshot`, ignoring file-fault read errors.
fn snapshot_has_file(snapshot: &Snapshot<'_>, path: &RepoPath) -> Result<bool, RunError> {
    match snapshot.file(path) {
        Ok(Some(_)) => Ok(true),
        Ok(None) => Ok(false),
        Err(error) if error.failure().of_the_files() => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// Inspects a single package `Cargo.toml` in `dir` for its package name, rustdoc crate output dirs,
/// and whether it has a doctestable library target.
fn inspect_package_targets(
    snapshot: &Snapshot<'_>,
    dir: &RepoDir,
    manifest: &CargoManifest,
) -> Result<ManifestTargets, RunError> {
    let Some(pkg) = &manifest.package else {
        return Ok(ManifestTargets {
            pkg_name: None,
            doc_crates: Vec::new(),
            has_doctestable_lib: false,
        });
    };
    let pkg_name = pkg
        .name
        .as_deref()
        .and_then(valid_cargo_name)
        .map(str::to_owned);
    let lib_rs = dir.join(&fair_base::fixed!(RepoPath, "src/lib.rs"));
    let has_lib = manifest.lib.is_some()
        || (pkg.autolib != Some(false) && snapshot_has_file(snapshot, &lib_rs)?);
    let has_doctestable_lib =
        has_lib && manifest.lib.as_ref().and_then(|l| l.doctest) != Some(false);

    let mut doc_crates = Vec::new();
    if has_lib
        && manifest.lib.as_ref().and_then(|l| l.doc) != Some(false)
        && let Some(name) = manifest
            .lib
            .as_ref()
            .and_then(|l| l.name.as_deref())
            .and_then(valid_cargo_name)
            .or(pkg_name.as_deref())
    {
        doc_crates.push(normalize_crate_name(name));
    }
    let mut explicit_bin_paths: BTreeSet<String> = BTreeSet::new();
    let mut explicit_bin_names: BTreeSet<String> = BTreeSet::new();
    for bin in &manifest.bin {
        if let Some(path) = bin.path.as_deref() {
            let normalized = path.trim().trim_start_matches("./");
            if !normalized.is_empty() {
                explicit_bin_paths.insert(normalized.to_owned());
            }
        }
        if let Some(name) = bin.name.as_deref().and_then(valid_cargo_name) {
            explicit_bin_names.insert(name.to_owned());
            explicit_bin_names.insert(normalize_crate_name(name));
            if bin.doc != Some(false) {
                doc_crates.push(normalize_crate_name(name));
            }
        }
    }
    if pkg.autobins != Some(false) {
        let main_rs = dir.join(&fair_base::fixed!(RepoPath, "src/main.rs"));
        if snapshot_has_file(snapshot, &main_rs)?
            && !explicit_bin_paths.contains("src/main.rs")
            && let Some(name) = pkg_name.as_deref()
            && !explicit_bin_names.contains(name)
            && !explicit_bin_names.contains(&normalize_crate_name(name))
        {
            doc_crates.push(normalize_crate_name(name));
        }
        let bin_dir = dir.below(&fair_base::fixed!(RepoDir, "src/bin"));
        let bin_prefix = bin_dir.to_string();
        match snapshot.paths(&bin_dir) {
            Ok(paths) => {
                for path in paths {
                    let Some(tail) = path.as_str().strip_prefix(&bin_prefix) else {
                        continue;
                    };
                    if let Some(stem) = tail.strip_suffix(".rs")
                        && !stem.contains('/')
                        && let Some(name) = valid_cargo_name(stem)
                    {
                        let rel_path = format!("src/bin/{stem}.rs");
                        if !explicit_bin_paths.contains(&rel_path)
                            && !explicit_bin_names.contains(name)
                            && !explicit_bin_names.contains(&normalize_crate_name(name))
                        {
                            doc_crates.push(normalize_crate_name(name));
                        }
                    } else if let Some(stem) = tail.strip_suffix("/main.rs")
                        && !stem.contains('/')
                        && let Some(name) = valid_cargo_name(stem)
                    {
                        let rel_path = format!("src/bin/{stem}/main.rs");
                        if !explicit_bin_paths.contains(&rel_path)
                            && !explicit_bin_names.contains(name)
                            && !explicit_bin_names.contains(&normalize_crate_name(name))
                        {
                            doc_crates.push(normalize_crate_name(name));
                        }
                    }
                }
            }
            Err(error) if error.failure().of_the_files() => {}
            Err(error) => return Err(fair_project::ProjectError::from(error).into()),
        }
    }
    doc_crates.sort();
    doc_crates.dedup();
    Ok(ManifestTargets {
        pkg_name,
        doc_crates,
        has_doctestable_lib,
    })
}

/// Resolves immediate workspace member directories under `dir` from `[workspace].members` entries.
fn workspace_member_dirs(
    snapshot: &Snapshot<'_>,
    dir: &RepoDir,
    members: &[String],
) -> Result<Vec<RepoDir>, RunError> {
    let cargo_toml = fair_base::fixed!(RepoPath, "Cargo.toml");
    let mut dirs = Vec::new();
    for raw in members {
        let trimmed = raw.trim().trim_start_matches("./").trim_end_matches('/');
        if trimmed.is_empty() {
            continue;
        }
        let glob_prefix = if trimmed == "*" {
            Some("")
        } else {
            trimmed.strip_suffix("/*")
        };
        if let Some(prefix) = glob_prefix {
            if prefix.contains(['*', '?', '[']) {
                continue;
            }
            let base = if prefix.is_empty() {
                dir.clone()
            } else if let Some(sub) = RepoDir::named(prefix) {
                dir.below(&sub)
            } else {
                continue;
            };
            let base_str = base.to_string();
            match snapshot.paths(&base) {
                Ok(paths) => {
                    for path in paths {
                        let Some(tail) = path.as_str().strip_prefix(&base_str) else {
                            continue;
                        };
                        if let Some(member) = tail.strip_suffix("/Cargo.toml")
                            && !member.contains('/')
                            && let Some(sub) = RepoDir::named(member)
                        {
                            dirs.push(base.below(&sub));
                        }
                    }
                }
                Err(error) if error.failure().of_the_files() => {}
                Err(error) => return Err(fair_project::ProjectError::from(error).into()),
            }
        } else if !trimmed.contains(['*', '?', '['])
            && let Some(sub) = RepoDir::named(trimmed)
        {
            let member_dir = dir.below(&sub);
            if snapshot_has_file(snapshot, &member_dir.join(&cargo_toml))? {
                dirs.push(member_dir);
            }
        }
    }
    dirs.sort();
    dirs.dedup();
    Ok(dirs)
}

/// Parses `manifest_text` for a deliverable at `dir` (supporting both package manifests and
/// virtual workspace manifests) to extract package name, rustdoc crate dirs, and doctest support.
fn inspect_manifest_targets(
    snapshot: &Snapshot<'_>,
    dir: &RepoDir,
    manifest_text: Option<&str>,
) -> Result<ManifestTargets, RunError> {
    let Some(text) = manifest_text else {
        return Ok(ManifestTargets {
            pkg_name: None,
            doc_crates: Vec::new(),
            has_doctestable_lib: false,
        });
    };
    let Ok(Toml(manifest)) = Toml::<CargoManifest>::read_bytes(text.as_bytes()) else {
        return Ok(ManifestTargets {
            pkg_name: None,
            doc_crates: Vec::new(),
            has_doctestable_lib: false,
        });
    };
    if manifest.package.is_some() {
        return inspect_package_targets(snapshot, dir, &manifest);
    }
    let Some(ws) = &manifest.workspace else {
        return Ok(ManifestTargets {
            pkg_name: None,
            doc_crates: Vec::new(),
            has_doctestable_lib: false,
        });
    };
    let cargo_toml = fair_base::fixed!(RepoPath, "Cargo.toml");
    let mut doc_crates = Vec::new();
    let mut has_doctestable_lib = false;
    for member_dir in workspace_member_dirs(snapshot, dir, &ws.members)? {
        let member_manifest = member_dir.join(&cargo_toml);
        let member_text = match snapshot.read_text(&member_manifest) {
            Ok(Some(t)) => t,
            Ok(None) => continue,
            Err(error) if error.failure().of_the_files() => continue,
            Err(error) => return Err(error.into()),
        };
        let Ok(Toml(parsed)) = Toml::<CargoManifest>::read_bytes(member_text.as_bytes()) else {
            continue;
        };
        let info = inspect_package_targets(snapshot, &member_dir, &parsed)?;
        has_doctestable_lib |= info.has_doctestable_lib;
        doc_crates.extend(info.doc_crates);
    }
    doc_crates.sort();
    doc_crates.dedup();
    Ok(ManifestTargets {
        pkg_name: None,
        doc_crates,
        has_doctestable_lib,
    })
}

/// Returns whether the Cargo manifest in `dir` has a doctestable library target (either a package
/// with a library target whose `doctest` is not disabled, or a virtual workspace with at least one
/// such member).
///
/// # Errors
/// When git fails reading the manifest or source tree.
pub fn cargo_has_doctest(snapshot: &Snapshot<'_>, dir: &RepoDir) -> Result<bool, RunError> {
    let manifest_path = dir.join(&fair_base::fixed!(RepoPath, "Cargo.toml"));
    let manifest_text = match snapshot.read_text(&manifest_path) {
        Ok(Some(text)) => text,
        Ok(None) => return Ok(false),
        Err(error) if error.failure().of_the_files() => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    Ok(inspect_manifest_targets(snapshot, dir, Some(&manifest_text))?.has_doctestable_lib)
}

/// Built-in Cargo compile/doc/doctest checks and direct consumer edges discovered from workspace manifests.
struct CargoChecks {
    compiles: BTreeMap<NodeKey, Declared>,
    docs: BTreeMap<NodeKey, Declared>,
    doctests: BTreeMap<NodeKey, Declared>,
    consumers: BTreeMap<NodeKey, Vec<NodeKey>>,
}

/// Builds the built-in compile, strict rustdoc, and doctest [`Declared`] checks for one Cargo deliverable.
fn deliverable_cargo_checks(
    key: NodeKey,
    manifest_dir: &str,
    manifest_path: &str,
    targets: &ManifestTargets,
) -> (Option<Declared>, Option<Declared>, Option<Declared>) {
    let pkg_name = targets.pkg_name.as_deref();
    let compile = format!("cargo_check_{key}")
        .parse::<CheckName>()
        .ok()
        .map(|name| Declared {
            name,
            program: "cargo".to_owned(),
            args: vec![
                "check".to_owned(),
                "--manifest-path".to_owned(),
                manifest_path.to_owned(),
                "--all-targets".to_owned(),
            ],
            of: Some(key),
            targets: Vec::new(),
            lint_relaxation: LintRelaxation::CapAll,
            rustdocflags: None,
            doc_scan: None,
        });
    let doc = format!("cargo_doc_{key}")
        .parse::<CheckName>()
        .ok()
        .map(|name| {
            let mut args = vec![
                "doc".to_owned(),
                "--manifest-path".to_owned(),
                manifest_path.to_owned(),
                "--no-deps".to_owned(),
            ];
            if let Some(pkg) = pkg_name {
                args.push("-p".to_owned());
                args.push(pkg.to_owned());
            }
            let doc_scan = (!targets.doc_crates.is_empty()).then(|| DocScan {
                manifest_dir: manifest_dir.to_owned(),
                crates: targets.doc_crates.clone(),
            });
            Declared {
                name,
                program: "cargo".to_owned(),
                args,
                of: Some(key),
                targets: Vec::new(),
                lint_relaxation: LintRelaxation::None,
                rustdocflags: Some("-D warnings".to_owned()),
                doc_scan,
            }
        });
    let doctest = targets
        .has_doctestable_lib
        .then(|| {
            format!("cargo_doctest_{key}")
                .parse::<CheckName>()
                .ok()
                .map(|name| {
                    let mut args = vec![
                        "test".to_owned(),
                        "--manifest-path".to_owned(),
                        manifest_path.to_owned(),
                        "--doc".to_owned(),
                    ];
                    if let Some(pkg) = pkg_name {
                        args.push("-p".to_owned());
                        args.push(pkg.to_owned());
                    }
                    Declared {
                        name,
                        program: "cargo".to_owned(),
                        args,
                        of: Some(key),
                        targets: Vec::new(),
                        lint_relaxation: LintRelaxation::None,
                        rustdocflags: None,
                        doc_scan: None,
                    }
                })
        })
        .flatten();
    (compile, doc, doctest)
}

/// Builds compile-only checks (`cargo check --manifest-path <dir>/Cargo.toml --all-targets`), strict rustdoc checks (`cargo doc --manifest-path <dir>/Cargo.toml --no-deps [-p <pkg>]`), and doctest checks (`cargo test --manifest-path <dir>/Cargo.toml --doc [-p <pkg>]`, only when a doctestable library target exists) for each deliverable directory that holds a `Cargo.toml`, along with the reverse direct path-dependency consumer map.
fn cargo_checks_of(
    snapshot: &Snapshot<'_>,
    deliverables: &fair_lang::Deliverables,
) -> Result<CargoChecks, RunError> {
    let cargo_toml = fair_base::fixed!(RepoPath, "Cargo.toml");
    let mut compiles = BTreeMap::new();
    let mut docs = BTreeMap::new();
    let mut doctests = BTreeMap::new();
    let mut dir_to_key: BTreeMap<String, NodeKey> = BTreeMap::new();
    let mut manifests: Vec<(NodeKey, String, String)> = Vec::new();
    for deliv in deliverables.iter() {
        let RepoEntry::Dir(dir) = deliv.entry() else {
            continue;
        };
        let norm_dir = dir.to_string();
        let norm_dir = norm_dir.trim_end_matches('/').to_owned();
        dir_to_key.insert(norm_dir.clone(), deliv.key);
        let manifest_path = dir.join(&cargo_toml);
        match snapshot.file(&manifest_path) {
            Ok(Some(_)) => {}
            Ok(None) => continue,
            Err(error) if error.failure().of_the_files() => continue,
            Err(error) => return Err(error.into()),
        }
        let manifest_text = match snapshot.read_text(&manifest_path) {
            Ok(text) => text,
            Err(error) if error.failure().of_the_files() => None,
            Err(error) => return Err(error.into()),
        };
        let targets = inspect_manifest_targets(snapshot, &dir, manifest_text.as_deref())?;
        if let Some(text) = manifest_text {
            manifests.push((deliv.key, norm_dir.clone(), text));
        }
        let (compile, doc, doctest) =
            deliverable_cargo_checks(deliv.key, &norm_dir, manifest_path.as_str(), &targets);
        if let Some(check) = compile {
            compiles.insert(deliv.key, check);
        }
        if let Some(check) = doc {
            docs.insert(deliv.key, check);
        }
        if let Some(check) = doctest {
            doctests.insert(deliv.key, check);
        }
    }
    let mut consumers: BTreeMap<NodeKey, Vec<NodeKey>> = BTreeMap::new();
    for (consumer_key, consumer_dir, text) in &manifests {
        for rel in manifest_path_deps(text) {
            if let Some(dep_dir) = resolve_dep_dir(consumer_dir, &rel)
                && let Some(&dep_key) = dir_to_key.get(&dep_dir)
                && dep_key != *consumer_key
            {
                let entry = consumers.entry(dep_key).or_default();
                if !entry.contains(consumer_key) {
                    entry.push(*consumer_key);
                }
            }
        }
    }
    for list in consumers.values_mut() {
        list.sort();
    }
    Ok(CargoChecks {
        compiles,
        docs,
        doctests,
        consumers,
    })
}

/// Returns direct Cargo path-dependency consumers of `deliverable` in `snapshot` with their `cargo_dep_<key>` check names.
///
/// # Errors
/// When git fails reading workspace manifests.
pub fn cargo_consumer_checks(
    snapshot: &Snapshot<'_>,
    deliverables: &fair_lang::Deliverables,
    deliverable: NodeKey,
) -> Result<Vec<(NodeKey, CheckName)>, RunError> {
    let CargoChecks {
        compiles,
        consumers,
        ..
    } = cargo_checks_of(snapshot, deliverables)?;
    Ok(consumers
        .get(&deliverable)
        .into_iter()
        .flatten()
        .filter_map(|&consumer| {
            if !compiles.contains_key(&consumer) {
                return None;
            }
            let name = format!("cargo_dep_{consumer}").parse::<CheckName>().ok()?;
            Some((consumer, name))
        })
        .collect())
}

/// The tree and the commit, which keep a result's checkout from gc.
impl fair_base::Parts<ObjectId> for CheckOn {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        each(self.0.tree.object());
        if let Some(since) = &self.0.since {
            each(since.object());
        }
        self.0.commit.parts(each);
        self.0.on.parts(each);
    }
}

impl CheckOn {
    /// `commit`'s own tree, from the job's checkout.
    ///
    /// # Errors
    /// When git or a read of the checkout's ignored files fails, or the tree's design does not read by the machine's fault.
    pub fn commit(repository: &Repository, commit: &ViewCommit) -> Result<CheckOn, RunError> {
        Self::of_tree(
            repository,
            (&ReadCommit::from(commit.clone()), commit),
            true,
        )
    }

    /// The tree of `built`, a commit the engine built on the view `on`, from the job's checkout. It is not `on`'s own files, so it is not `CheckOn::own`: the design check's run of it is keyed apart from the run of `on`'s own tree and is never the memo `design_of` answers for `on`.
    ///
    /// # Errors
    /// When git or a read of the checkout's ignored files fails, or the tree's design does not read by the machine's fault.
    pub fn over(
        repository: &Repository,
        built: &ReadCommit,
        on: &ViewCommit,
    ) -> Result<CheckOn, RunError> {
        Self::of_tree(repository, (built, on), false)
    }

    /// The tree of the commit `head`, standing on the view `on`, from the job's checkout.
    fn of_tree(
        repository: &Repository,
        (head, on): (&ReadCommit, &ViewCommit),
        own: bool,
    ) -> Result<CheckOn, RunError> {
        let checkout = repository.checkout();
        let snapshot = repository.at(head)?;
        let ReadChecks {
            declared,
            compiles,
            docs,
            doctests,
            consumers,
            ephemeral,
        } = DeclaredChecks::of(&snapshot)?;
        Ok(CheckOn(Arc::new(CheckOnData {
            tree: snapshot.tree().clone(),
            declared,
            compiles,
            docs,
            doctests,
            consumers,
            commit: head.clone(),
            on: on.clone(),
            included: Included::of(&checkout, &checkout, &ephemeral)?.digest,
            ephemeral,
            since: None,
            settles: None,
            dir: checkout.dir().to_path_buf(),
            own,
        })))
    }

    /// Re-bases this [`CheckOn`] onto `snapshot`'s tree (keeping the same commit, view, checkout, and included digest) when `accept` wrote derived files or merged earlier parallel results.
    ///
    /// # Errors
    /// When the tree's design fails to read by the machine's fault.
    pub fn with_tree(&self, snapshot: &Snapshot<'_>) -> Result<CheckOn, RunError> {
        if self.0.tree == *snapshot.tree() {
            return Ok(self.clone());
        }
        let ReadChecks {
            declared,
            compiles,
            docs,
            doctests,
            consumers,
            ephemeral,
        } = DeclaredChecks::of(snapshot)?;
        Ok(CheckOn(Arc::new(CheckOnData {
            dir: self.0.dir.clone(),
            tree: snapshot.tree().clone(),
            commit: self.0.commit.clone(),
            on: self.0.on.clone(),
            included: self.0.included,
            own: false,
            declared,
            compiles,
            docs,
            doctests,
            consumers,
            ephemeral,
            since: self.0.since.clone(),
            settles: self.0.settles.clone(),
        })))
    }

    /// This tree as the result of work on the design that started from `before`, so its design check fails only on what the work adds.
    #[must_use]
    pub fn since(&self, before: &Snapshot<'_>) -> CheckOn {
        CheckOn(Arc::new(CheckOnData {
            since: Some(before.tree().clone()),
            own: false,
            ..(*self.0).clone()
        }))
    }

    /// The files of the checkout at `dir` as they stand, committed or not, with the job's `local` files, on the read commit its HEAD is at.
    ///
    /// # Errors
    /// When no checkout of the repository is at `dir`, git fails, the checkout has no commit yet, or the tree's design does not read by the machine's fault.
    pub fn standing(
        repository: &Repository,
        dir: &Path,
        local: &LocalFiles,
    ) -> Result<CheckOn, RunError> {
        Self::of_checkout(repository, dir, local, None)
    }

    /// The files of a worker's checkout at `dir` as [`CheckOn::standing`] reads them, with the ids rows `fair_project::Snapshot::minted` writes for its nodes that lack one against the design of its task's `input`, as the land takes them.
    ///
    /// # Errors
    /// As [`CheckOn::standing`], and when git fails reading `input`.
    pub fn worker(
        repository: &Repository,
        dir: &Path,
        local: &LocalFiles,
        input: &ReadCommit,
    ) -> Result<CheckOn, RunError> {
        Self::of_checkout(repository, dir, local, Some(input))
    }

    /// The files of the checkout at `dir` as they stand, with the rows minted against `input`'s design where a task's input is given.
    fn of_checkout(
        repository: &Repository,
        dir: &Path,
        local: &LocalFiles,
        input: Option<&ReadCommit>,
    ) -> Result<CheckOn, RunError> {
        let worktree = repository.worktree(dir)?;
        let mut snapshot = worktree.standing(local)?;
        if let Some(input) = input {
            let input = repository.at(input)?;
            let since = match input.design() {
                Ok(design) => Some(design),
                Err(error) if error.failure().of_the_files() => None,
                Err(error) => return Err(error.into()),
            };
            if let Some(minted) = snapshot.minted(since)? {
                snapshot = minted;
            }
        }
        let ReadChecks {
            declared,
            compiles,
            docs,
            doctests,
            consumers,
            ephemeral,
        } = DeclaredChecks::of(&snapshot)?;
        let on = repository.head_of(&worktree)?;
        Ok(CheckOn(Arc::new(CheckOnData {
            tree: snapshot.tree().clone(),
            declared,
            compiles,
            docs,
            doctests,
            consumers,
            commit: ReadCommit::from(on.clone()),
            on,
            included: Included::of(&worktree, &repository.checkout(), &ephemeral)?.digest,
            ephemeral,
            since: None,
            settles: None,
            dir: worktree.dir().to_path_buf(),
            own: false,
        })))
    }

    /// This tree for a settle that runs the declared checks of the deliverables `keys` alone, and the project's own where `project`.
    #[must_use]
    pub fn settling(&self, keys: BTreeSet<NodeKey>, project: bool) -> CheckOn {
        CheckOn(Arc::new(CheckOnData {
            settles: Some(Settles { keys, project }),
            ..(*self.0).clone()
        }))
    }

    /// The design check, then each check the tree declares, of the deliverables it settles where it names some; the design check alone when the tree's design does not read, whose run then says why.
    #[must_use]
    pub fn checks(&self) -> Vec<CheckAsk> {
        let declared = match &self.0.declared {
            DeclaredChecks::Declared(declared) => declared.as_slice(),
            DeclaredChecks::Unread => &[],
        };
        let settled = |check: &&Declared| (self.0.settles.as_ref()).is_none_or(|by| by.runs(check));
        let declared = (declared.iter()).filter(settled).map(|check| {
            self.asking(Asked::Declared {
                declared: check.clone(),
                target: CheckTarget::default(),
            })
        });
        std::iter::once(self.design_check())
            .chain(declared)
            .collect()
    }

    /// Each check a call can name on this tree: those of [`CheckOn::checks`], then the docs and doctest checks of each Cargo package, which a settle runs too.
    #[must_use]
    pub fn named(&self) -> Vec<CheckAsk> {
        let packages = self.package_checks().map(|check| {
            self.asking(Asked::Declared {
                declared: check.clone(),
                target: CheckTarget::default(),
            })
        });
        self.checks().into_iter().chain(packages).collect()
    }

    /// The docs and doctest checks of the tree's Cargo packages.
    fn package_checks(&self) -> impl Iterator<Item = &Declared> {
        self.0.docs.values().chain(self.0.doctests.values())
    }

    /// The whole design check (`check design`) on this tree.
    #[must_use]
    pub fn design_check(&self) -> CheckAsk {
        self.asking(Asked::Design { scope: None })
    }

    /// The whole ask of each check the tree declares of `deliverable` (either declared inside its scope or a root-level check whose arguments target its shipped path); none when its design does not read.
    #[must_use]
    pub fn checks_of(&self, deliverable: NodeKey) -> Vec<CheckAsk> {
        let declared = match &self.0.declared {
            DeclaredChecks::Declared(declared) => declared.as_slice(),
            DeclaredChecks::Unread => &[],
        };
        (declared.iter())
            .filter(|check| check.belongs(deliverable))
            .map(|check| {
                self.asking(Asked::Declared {
                    declared: check.clone(),
                    target: CheckTarget::default(),
                })
            })
            .collect()
    }

    /// The compile-only check (`cargo check --manifest-path <dir>/Cargo.toml --all-targets`, lints silenced) for `deliverable` when it holds a `Cargo.toml`.
    #[must_use]
    pub fn compile_of(&self, deliverable: NodeKey) -> Option<CheckAsk> {
        self.0.compiles.get(&deliverable).map(|check| {
            self.asking(Asked::Declared {
                declared: check.clone(),
                target: CheckTarget::default(),
            })
        })
    }

    /// The strict package-scoped rustdoc check (`cargo doc --manifest-path <dir>/Cargo.toml --no-deps [-p <pkg>]` with `RUSTDOCFLAGS="-D warnings"` and unresolved `[<code>` HTML scan) for `deliverable` when it holds a `Cargo.toml`.
    #[must_use]
    pub fn doc_of(&self, deliverable: NodeKey) -> Option<CheckAsk> {
        self.0.docs.get(&deliverable).map(|check| {
            self.asking(Asked::Declared {
                declared: check.clone(),
                target: CheckTarget::default(),
            })
        })
    }

    /// The strict package-scoped doctest check (`cargo test --manifest-path <dir>/Cargo.toml --doc [-p <pkg>]`) for `deliverable` when it holds a `Cargo.toml`.
    #[must_use]
    pub fn doctest_of(&self, deliverable: NodeKey) -> Option<CheckAsk> {
        self.0.doctests.get(&deliverable).map(|check| {
            self.asking(Asked::Declared {
                declared: check.clone(),
                target: CheckTarget::default(),
            })
        })
    }

    /// All direct and transitive Cargo path-dependency consumers of `deliverable`.
    #[must_use]
    pub fn all_downstream_of(&self, deliverable: NodeKey) -> Vec<NodeKey> {
        let mut seen = std::collections::BTreeSet::new();
        let mut stack = vec![deliverable];
        while let Some(key) = stack.pop() {
            if let Some(direct) = self.0.consumers.get(&key) {
                for &consumer in direct {
                    if consumer != deliverable && seen.insert(consumer) {
                        stack.push(consumer);
                    }
                }
            }
        }
        seen.into_iter().collect()
    }

    /// Compile-only library/binary checks for direct Cargo path-dependency consumers of `deliverable`.
    /// Omits `--all-targets` so a downstream consumer's ununified workspace `[dev-dependencies]` cannot block an upstream crate.
    #[must_use]
    pub fn downstream_compiles_of(&self, deliverable: NodeKey) -> Vec<(NodeKey, CheckAsk)> {
        self.0
            .consumers
            .get(&deliverable)
            .into_iter()
            .flatten()
            .filter_map(|&consumer| {
                let mut check = self.0.compiles.get(&consumer)?.clone();
                if let Ok(name) = format!("cargo_dep_{consumer}").parse::<CheckName>() {
                    check.name = name;
                }
                check.args.retain(|arg| arg != "--all-targets");
                Some((
                    consumer,
                    self.asking(Asked::Declared {
                        declared: check,
                        target: CheckTarget::default(),
                    }),
                ))
            })
            .collect()
    }

    /// The ask of the run of `stage`'s programs on this tree: each program run in one staged slot, then their outputs judged by the stage's layer against the tree's design.
    #[must_use]
    pub fn run_of(&self, stage: StageKey) -> CheckAsk {
        self.asking(Asked::Run {
            stage,
            compile_only: false,
            target: CheckTarget::default(),
        })
    }

    /// Like [`CheckOn::run_of`], but marks host-judged verification programs as pre-implementation
    /// (`compile_only = true`) so test-first stages compile-check tests without expecting
    /// un-updated implementation code to pass runtime assertions yet.
    #[must_use]
    pub fn compile_run_of(&self, stage: StageKey) -> CheckAsk {
        self.asking(Asked::Run {
            stage,
            compile_only: true,
            target: CheckTarget::default(),
        })
    }

    /// Whether `result` answers any built-in compile or downstream consumer check on this tree.
    #[must_use]
    fn answers_compile(&self, result: &CheckResult) -> bool {
        if !result.is_relaxed() {
            return false;
        }
        for &deliv in self.0.compiles.keys() {
            if let Some(ask) = self.compile_of(deliv)
                && result.answers(&ask)
            {
                return true;
            }
            if let Some(ask) = self.dep_compile_of(deliv, CheckTarget::default())
                && result.answers(&ask)
            {
                return true;
            }
        }
        false
    }

    /// Whether `result` answers any whole check on this tree: the design check, any declared check (strict or doc-deferred), or any built-in compile, downstream consumer, rustdoc, or doctest check.
    #[must_use]
    pub fn answers_any(&self, result: &CheckResult) -> bool {
        if self.answers_compile(result) {
            return true;
        }
        if !result.is_relaxed() {
            for &deliv in self.0.docs.keys() {
                if let Some(ask) = self.doc_of(deliv)
                    && result.answers(&ask)
                {
                    return true;
                }
            }
            for &deliv in self.0.doctests.keys() {
                if let Some(ask) = self.doctest_of(deliv)
                    && result.answers(&ask)
                {
                    return true;
                }
            }
        }
        self.checks()
            .into_iter()
            .any(|ask| result.answers(&ask) || result.answers(&ask.deferring_docs()))
    }

    /// Compile-only library/binary check (`cargo_dep_<consumer>`) for one Cargo deliverable without `--all-targets`.
    fn dep_compile_of(&self, consumer: NodeKey, target: CheckTarget) -> Option<CheckAsk> {
        let mut check = self.0.compiles.get(&consumer)?.clone();
        if let Ok(name) = format!("cargo_dep_{consumer}").parse::<CheckName>() {
            check.name = name;
        }
        check.args.retain(|arg| arg != "--all-targets");
        Some(self.asking(Asked::Declared {
            declared: check,
            target,
        }))
    }

    /// Built-in crate test check (`cargo test --manifest-path <dir>/Cargo.toml`) for `deliverable`.
    fn test_of(
        &self,
        deliverable: NodeKey,
        lint_relaxation: LintRelaxation,
        target: CheckTarget,
    ) -> Option<CheckAsk> {
        let base = self.0.compiles.get(&deliverable)?;
        let manifest_path = base.args.get(2)?.clone();
        let name = format!("cargo_test_{deliverable}")
            .parse::<CheckName>()
            .ok()?;
        let declared = Declared {
            name,
            program: "cargo".to_owned(),
            args: vec![
                "test".to_owned(),
                "--manifest-path".to_owned(),
                manifest_path,
            ],
            of: Some(deliverable),
            targets: Vec::new(),
            lint_relaxation,
            rustdocflags: None,
            doc_scan: None,
        };
        Some(self.asking(Asked::Declared { declared, target }))
    }

    /// Picks the primary Cargo deliverable for a worker's shorthand `"compile"`, `"test"`, `"doc"`, or `"doctest"` check: its own, else one its outputs are in, else one its grant covers.
    fn primary_cargo_deliverable(&self, ctx: &WorkerCheckContext) -> Option<NodeKey> {
        if let Some(own) = ctx.own_deliverable
            && self.0.compiles.contains_key(&own)
        {
            return Some(own);
        }
        for &deliv in ctx
            .writes_in
            .iter()
            .chain(ctx.open_covered.iter())
            .chain(ctx.closed_covered.iter())
            .chain(ctx.deferred_doc_deliverables.iter())
        {
            if self.0.compiles.contains_key(&deliv) {
                return Some(deliv);
            }
        }
        if self.0.compiles.len() == 1 {
            return self.0.compiles.keys().next().copied();
        }
        None
    }

    /// Resolves a worker's `check` call against this tree and its task context:
    /// - `"compile"` (and `cargo_check_<id>`): lint-capped `cargo check --all-targets` on the crate, preserving `target`.
    /// - `"test"` (and `cargo_test_<id>`): `cargo test` on the crate (lint-capped while `todo!()` stubs or open covered tasks remain), preserving `target`.
    /// - `"doc"` (and `cargo_doc_<id>`): package-scoped strict `cargo doc --no-deps` (`RUSTDOCFLAGS="-D warnings"` plus rendered HTML `[<code>...</code>]` bracket scan) on the crate, preserving `target`.
    /// - `"doctest"` (and `cargo_doctest_<id>`): package-scoped `cargo test --doc` on the crate when it has a doctestable library target, preserving `target`.
    /// - `"verify"`: runs the reachable verification stage (`compile_run_of` while `todo!()` stubs or open covered tasks remain, else full `run_of`), preserving `target` filter words.
    /// - `cargo_dep_<id>`: lint-capped `cargo check` (without `--all-targets`) on any workspace Cargo consumer, preserving `target`.
    /// - Project-declared checks: routes checks of `own_deliverable` (when `compile_only_own`) or `open_covered` deliverables to `compile_of`, and defers doc lints on Cargo lint/gate/test checks of `own_deliverable` (when `defer_doc_lints` is true) or `deferred_doc_deliverables`, preserving `target`.
    ///
    /// # Errors
    /// The tree declares no such check, or its design does not read.
    pub fn ask_for_worker(
        &self,
        call: CheckCall,
        ctx: &WorkerCheckContext,
    ) -> Result<CheckAsk, RunError> {
        let (name, target) = match call.0 {
            CallKind::Design { scope } => return Ok(self.asking(Asked::Design { scope })),
            CallKind::Declared { name, target } => (name, target),
        };
        let declared = self.declared()?;
        if let Some(found) = declared.iter().find(|one| one.name == name) {
            return Ok(self.resolve_declared_for_worker(found, target, ctx));
        }
        if let Some(ask) = self.resolve_builtin_for_worker(&name, target, ctx) {
            return Ok(ask);
        }
        let names = self.worker_available_check_names(declared, ctx);
        Err(RunError(RunFault::NoSuchCheck(name, names)))
    }

    /// Resolves a project-declared check against a worker's task context (compile-only rerouting, open covered deliverables, and doc-lint deferral).
    fn resolve_declared_for_worker(
        &self,
        found: &Declared,
        target: CheckTarget,
        ctx: &WorkerCheckContext,
    ) -> CheckAsk {
        if ctx.compile_only_own
            && let Some(own) = ctx.own_deliverable
            && (found.of == Some(own) || found.targets.contains(&own))
            && let Some(base) = self.0.compiles.get(&own)
        {
            return self.asking(Asked::Declared {
                declared: base.clone(),
                target,
            });
        }
        for &deliv in &ctx.open_covered {
            let matches_deliv = found.of == Some(deliv) || found.targets.contains(&deliv);
            if matches_deliv && let Some(base) = self.0.compiles.get(&deliv) {
                if found.is_cargo_lint()
                    && let Some(stage) = ctx.verify_stages.first().cloned()
                {
                    return self.compile_run_of(stage);
                }
                return self.asking(Asked::Declared {
                    declared: base.clone(),
                    target,
                });
            }
        }
        let ask = self.asking(Asked::Declared {
            declared: found.clone(),
            target,
        });
        let matches_deliv = |deliv: NodeKey| {
            found.of == Some(deliv)
                || found.targets.contains(&deliv)
                || (found.of.is_none()
                    && found.targets.is_empty()
                    && self.0.compiles.contains_key(&deliv))
        };
        if (ctx.defer_doc_lints && ctx.own_deliverable.is_some_and(matches_deliv))
            || ctx
                .deferred_doc_deliverables
                .iter()
                .copied()
                .any(matches_deliv)
        {
            return ask.deferring_docs();
        }
        ask
    }

    /// Resolves built-in worker shorthand checks (`compile`, `test`, `doc`, `doctest`, `verify`, `cargo_check_*`, `cargo_doc_*`, `cargo_doctest_*`, `cargo_dep_*`, `cargo_test_*`).
    fn resolve_builtin_for_worker(
        &self,
        name: &CheckName,
        target: CheckTarget,
        ctx: &WorkerCheckContext,
    ) -> Option<CheckAsk> {
        let raw = name.to_string();
        let relaxed_tests = ctx.has_todo_stubs || !ctx.open_covered.is_empty();
        let test_relaxation_for = |deliv: NodeKey| {
            if relaxed_tests {
                LintRelaxation::CapAll
            } else if (ctx.defer_doc_lints && ctx.own_deliverable == Some(deliv))
                || ctx.deferred_doc_deliverables.contains(&deliv)
            {
                LintRelaxation::DeferDocs
            } else {
                LintRelaxation::None
            }
        };
        if raw == "compile" {
            let deliv = self.primary_cargo_deliverable(ctx)?;
            let base = self.0.compiles.get(&deliv)?;
            return Some(self.asking(Asked::Declared {
                declared: base.clone(),
                target,
            }));
        }
        if raw == "test" {
            let deliv = self.primary_cargo_deliverable(ctx)?;
            return self.test_of(deliv, test_relaxation_for(deliv), target);
        }
        if raw == "doc" {
            let deliv = self.primary_cargo_deliverable(ctx)?;
            let base = self.0.docs.get(&deliv)?;
            return Some(self.asking(Asked::Declared {
                declared: base.clone(),
                target,
            }));
        }
        if raw == "doctest" {
            let deliv = self.primary_cargo_deliverable(ctx)?;
            let base = self.0.doctests.get(&deliv)?;
            return Some(self.asking(Asked::Declared {
                declared: base.clone(),
                target,
            }));
        }
        if raw == "verify" {
            let stage = ctx.verify_stages.first().cloned()?;
            return Some(self.asking(Asked::Run {
                stage,
                compile_only: relaxed_tests,
                target,
            }));
        }
        if let Some(base) = self.0.compiles.values().find(|one| &one.name == name) {
            return Some(self.asking(Asked::Declared {
                declared: base.clone(),
                target,
            }));
        }
        if let Some(base) = self.0.docs.values().find(|one| &one.name == name) {
            return Some(self.asking(Asked::Declared {
                declared: base.clone(),
                target,
            }));
        }
        if let Some(base) = self.0.doctests.values().find(|one| &one.name == name) {
            return Some(self.asking(Asked::Declared {
                declared: base.clone(),
                target,
            }));
        }
        if raw.starts_with("cargo_dep_") {
            for &consumer in self.0.compiles.keys() {
                if format!("cargo_dep_{consumer}") == raw
                    && let Some(ask) = self.dep_compile_of(consumer, target.clone())
                {
                    return Some(ask);
                }
            }
        }
        if raw.starts_with("cargo_test_") {
            for &deliv in self.0.compiles.keys() {
                if format!("cargo_test_{deliv}") == raw
                    && let Some(ask) =
                        self.test_of(deliv, test_relaxation_for(deliv), target.clone())
                {
                    return Some(ask);
                }
            }
        }
        None
    }

    /// Names of checks available to a worker in `ctx`, for `NoSuchCheck` error hints.
    fn worker_available_check_names(
        &self,
        declared: &[Declared],
        ctx: &WorkerCheckContext,
    ) -> Vec<CheckName> {
        let mut names: Vec<CheckName> = declared.iter().map(|one| one.name.clone()).collect();
        if let Some(deliv) = self.primary_cargo_deliverable(ctx) {
            for builtin in ["compile", "test"] {
                if let Ok(check) = builtin.parse::<CheckName>()
                    && !names.contains(&check)
                {
                    names.push(check);
                }
            }
            if self.0.docs.contains_key(&deliv)
                && let Ok(check) = "doc".parse::<CheckName>()
                && !names.contains(&check)
            {
                names.push(check);
            }
            if self.0.doctests.contains_key(&deliv)
                && let Ok(check) = "doctest".parse::<CheckName>()
                && !names.contains(&check)
            {
                names.push(check);
            }
        }
        if !ctx.verify_stages.is_empty()
            && let Ok(check) = "verify".parse::<CheckName>()
            && !names.contains(&check)
        {
            names.push(check);
        }
        if let Some(own) = ctx.own_deliverable {
            for (consumer, _) in self.downstream_compiles_of(own) {
                if let Ok(check) = format!("cargo_dep_{consumer}").parse::<CheckName>()
                    && !names.contains(&check)
                {
                    names.push(check);
                }
            }
        }
        names
    }

    /// The ask of `call` on this tree: the design check with its scope, which its run resolves against the design it reads, or the check of [`CheckOn::named`] it names, with the call's target added to its arguments. A check the tree declares wins over one of a package.
    ///
    /// # Errors
    /// The tree has no such check, or its design does not read.
    pub fn ask(&self, call: CheckCall) -> Result<CheckAsk, RunError> {
        let (name, target) = match call.0 {
            CallKind::Design { scope } => return Ok(self.asking(Asked::Design { scope })),
            CallKind::Declared { name, target } => (name, target),
        };
        let declared = self.declared()?;
        let mut checks = declared.iter().chain(self.package_checks());
        let Some(found) = checks.find(|one| one.name == name) else {
            let names = declared.iter().map(|one| one.name.clone()).collect();
            return Err(RunError(RunFault::NoSuchCheck(name, names)));
        };
        Ok(self.asking(Asked::Declared {
            declared: found.clone(),
            target,
        }))
    }

    /// The checks the tree declares.
    pub(crate) fn declared(&self) -> Result<&[Declared], RunError> {
        match &self.0.declared {
            DeclaredChecks::Declared(declared) => Ok(declared),
            DeclaredChecks::Unread => Err(RunError(RunFault::Unread)),
        }
    }

    /// The ask `asked` on this tree.
    fn asking(&self, asked: Asked) -> CheckAsk {
        CheckAsk {
            on: self.clone(),
            asked,
        }
    }

    /// The digest of the tree, the read commit and the ignored files it stands on, which a result holds to say what it ran on.
    pub(crate) fn digest(&self) -> Digest {
        let mut key = format!(
            "{}\0{}\0{}\0{}",
            self.0.tree, self.0.commit, self.0.on, self.0.included
        );
        if let Some(since) = &self.0.since {
            key = format!("{key}\0{since}");
        }
        Digest::of(key.as_bytes())
    }

    /// The checkout whose ignored files a declared check copies in.
    pub(crate) fn dir(&self) -> &Path {
        &self.0.dir
    }

    /// The entries its design declares ephemeral.
    pub(crate) fn ephemeral(&self) -> &[RepoEntry] {
        &self.0.ephemeral
    }

    /// The tree.
    pub(crate) fn tree(&self) -> &TreeId {
        &self.0.tree
    }

    /// The tree its work started from, where its design check answers for what the work adds alone.
    pub(crate) fn before(&self) -> Option<&TreeId> {
        self.0.since.as_ref()
    }

    /// The view it stands on, which the fork base reads.
    pub(crate) fn on(&self) -> &ViewCommit {
        &self.0.on
    }

    /// The commit its tree is, which a slot stages as HEAD.
    pub(crate) fn head(&self) -> &ReadCommit {
        &self.0.commit
    }

    /// The digest of the ignored files a stage copies in, as they stood when it was made.
    pub(crate) fn included(&self) -> Digest {
        self.0.included
    }

    /// Whether the tree is its commit's own.
    pub(crate) fn own(&self) -> bool {
        self.0.own
    }
}

/// How a declared Cargo check relaxes lints during pre-settle stages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LintRelaxation {
    /// Enforces every configured lint strictly.
    #[default]
    None,
    /// Silences all rustc lints via `RUSTFLAGS="--cap-lints=allow"`.
    CapAll,
    /// Defers documentation lints (`fair_layer::DEFERRED_DOC_LINTS`) on Cargo lint/gate/test runs.
    DeferDocs,
}

impl LintRelaxation {
    /// Whether this relaxation weakens strict lint enforcement.
    pub(crate) const fn is_relaxed(self) -> bool {
        !matches!(self, LintRelaxation::None)
    }
}

/// Rendered rustdoc HTML targets to scan after `cargo doc --no-deps` exits 0.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct DocScan {
    /// Repo-relative directory holding the checked `Cargo.toml` (empty for a root manifest).
    pub(crate) manifest_dir: String,
    /// Sorted, deduplicated snake-case rustdoc output directory names under `<target>/doc/`.
    pub(crate) crates: Vec<String>,
}

/// A check as a tree declares it: its name, its program and its arguments, the deliverable it belongs to, and any deliverables a root-level check targets by shipped path.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(from = "SavedDeclared")]
pub(crate) struct Declared {
    pub(crate) name: CheckName,
    pub(crate) program: String,
    pub(crate) args: Vec<String>,
    pub(crate) of: Option<NodeKey>,
    #[serde(default)]
    pub(crate) targets: Vec<NodeKey>,
    /// How lints are relaxed when this check runs.
    #[serde(default)]
    pub(crate) lint_relaxation: LintRelaxation,
    /// Extra flags appended to `RUSTDOCFLAGS` when this check runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) rustdocflags: Option<String>,
    /// Rendered rustdoc HTML directories to scan for literal `[<code>...</code>]` links after `cargo doc` exits 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) doc_scan: Option<DocScan>,
}

/// Persisted wire shape of [`Declared`], migrating legacy `cap_lints: true` and `doc_crate` records.
#[derive(Deserialize)]
struct SavedDeclared {
    name: CheckName,
    program: String,
    args: Vec<String>,
    of: Option<NodeKey>,
    #[serde(default)]
    targets: Vec<NodeKey>,
    #[serde(default)]
    lint_relaxation: Option<LintRelaxation>,
    #[serde(default)]
    cap_lints: bool,
    #[serde(default)]
    rustdocflags: Option<String>,
    #[serde(default)]
    doc_scan: Option<DocScan>,
    #[serde(default)]
    doc_crate: Option<String>,
}

/// Extracts the repo-relative crate directory from `--manifest-path` when migrating legacy `doc_crate` records.
fn legacy_manifest_dir(args: &[String]) -> String {
    let mut iter = args.iter();
    let manifest = loop {
        let Some(arg) = iter.next() else {
            return String::new();
        };
        if arg == "--manifest-path" {
            let Some(next) = iter.next() else {
                return String::new();
            };
            break next.as_str();
        }
        if let Some(val) = arg.strip_prefix("--manifest-path=") {
            break val;
        }
    };
    let trimmed = manifest.trim_start_matches("./");
    if trimmed == "Cargo.toml" {
        String::new()
    } else {
        trimmed
            .strip_suffix("/Cargo.toml")
            .unwrap_or_default()
            .to_owned()
    }
}

impl From<SavedDeclared> for Declared {
    fn from(saved: SavedDeclared) -> Declared {
        let lint_relaxation = match (saved.lint_relaxation, saved.cap_lints) {
            (Some(relaxation), _) => relaxation,
            (None, true) => LintRelaxation::CapAll,
            (None, false) => LintRelaxation::None,
        };
        let doc_scan = saved.doc_scan.or_else(|| {
            saved.doc_crate.map(|doc_crate| DocScan {
                manifest_dir: legacy_manifest_dir(&saved.args),
                crates: vec![doc_crate],
            })
        });
        Declared {
            name: saved.name,
            program: saved.program,
            args: saved.args,
            of: saved.of,
            targets: saved.targets,
            lint_relaxation,
            rustdocflags: saved.rustdocflags,
            doc_scan,
        }
    }
}

/// Whether root-level check `check` (`check.of.is_none()`) has a path argument targeting `ship`.
fn root_check_targets_ship(check: &DeclaredCheck, ship: &str) -> bool {
    if ship.is_empty() || ship == "." {
        return false;
    }
    check.args.iter().any(|raw| {
        let candidate = if let Some((_, value)) = raw.split_once('=') {
            value
        } else if raw.starts_with('-') {
            return false;
        } else {
            raw.as_str()
        };
        let trimmed = candidate.trim_start_matches("./").trim_end_matches('/');
        let arg = trimmed.strip_suffix("/Cargo.toml").unwrap_or(trimmed);
        !arg.is_empty()
            && (ship == arg
                || ship.starts_with(&format!("{arg}/"))
                || arg.starts_with(&format!("{ship}/")))
    })
}

/// Names of declared checks in `deliverables` targeting `deliverable` (either explicitly via `of`
/// or as a root-level check whose arguments point at `deliverable`'s shipped path).
#[must_use]
pub fn declared_checks_for(
    deliverables: &fair_lang::Deliverables,
    deliverable: NodeKey,
) -> Vec<CheckName> {
    let ship = deliverables
        .get(&deliverable)
        .map_or_default(|d| match d.entry() {
            RepoEntry::Dir(dir) => dir.to_string().trim_end_matches('/').to_owned(),
            RepoEntry::File(path) => path.to_string(),
        });
    deliverables
        .checks()
        .iter()
        .filter(|check| {
            check.of == Some(deliverable)
                || (check.of.is_none() && root_check_targets_ship(check, &ship))
        })
        .map(|check| check.name.clone())
        .collect()
}

impl Declared {
    /// Whether it is a check of `deliverable`: declared inside its scope, or aimed at what it ships.
    fn belongs(&self, deliverable: NodeKey) -> bool {
        self.of == Some(deliverable) || self.targets.contains(&deliverable)
    }

    /// Builds a resolved check entry, mapping root-level checks (`of == None`) onto every deliverable whose shipped path falls under a path argument of the check.
    fn of(check: &DeclaredCheck, deliverables: &fair_lang::Deliverables) -> Declared {
        let mut targets = Vec::new();
        if check.of.is_none() {
            for deliv in deliverables.iter() {
                let raw_ship = match deliv.entry() {
                    RepoEntry::Dir(dir) => dir.to_string(),
                    RepoEntry::File(path) => path.to_string(),
                };
                let ship = raw_ship.trim_end_matches('/');
                if root_check_targets_ship(check, ship) {
                    targets.push(deliv.key);
                }
            }
        }
        Declared {
            name: check.name.clone(),
            program: check.program.clone(),
            args: check.args.clone(),
            of: check.of,
            targets,
            lint_relaxation: LintRelaxation::None,
            rustdocflags: None,
            doc_scan: None,
        }
    }

    /// Whether it builds in the shared target.
    pub(crate) fn builds(&self) -> bool {
        crate::rust::builds(&self.program, &self.args)
    }

    /// Whether it invokes `cargo clippy`.
    pub(crate) fn is_cargo_clippy(&self) -> bool {
        crate::rust::is_clippy(&self.program, &self.args)
    }

    /// Whether it invokes a Cargo lint check (`cargo clippy` or `cargo ... --lint`).
    pub(crate) fn is_cargo_lint(&self) -> bool {
        crate::rust::is_lint(&self.program, &self.args)
    }

    /// Whether it runs Cargo lints/tests where documentation lints can be deferred.
    pub(crate) fn can_defer_docs(&self) -> bool {
        crate::rust::can_defer_docs(&self.program, &self.args)
    }
}

/// One resolved check asked on a tree, internal to this crate.
#[derive(Clone, Debug)]
pub(crate) enum Asked {
    Design {
        scope: Option<NodePath>,
    },
    Declared {
        declared: Declared,
        target: CheckTarget,
    },
    Run {
        stage: StageKey,
        compile_only: bool,
        target: CheckTarget,
    },
}

/// A call asked on a tree, its declared check resolved once to the check the tree declares. Made by [`CheckOn`]'s ask methods.
#[derive(Clone, Debug)]
pub struct CheckAsk {
    pub(crate) on: CheckOn,
    pub(crate) asked: Asked,
}

/// The tree and the commit it is asked on.
impl fair_base::Parts<ObjectId> for CheckAsk {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        self.on.parts(each);
    }
}

impl CheckAsk {
    /// The check it asks.
    #[must_use]
    pub fn check(&self) -> CheckId {
        match &self.asked {
            Asked::Design { .. } => CheckId::DESIGN,
            Asked::Declared { declared, .. } => CheckId::declared(declared.name.clone()),
            Asked::Run { stage, .. } => CheckId::run(stage.clone()),
        }
    }

    /// The command of a declared check or of one of a package, with its own words.
    #[must_use]
    pub fn command(&self) -> Option<String> {
        match &self.asked {
            Asked::Declared { declared, .. } => {
                let program = std::iter::once(declared.program.as_str());
                let words = program.chain(declared.args.iter().map(String::as_str));
                Some(words.collect::<Vec<_>>().join(" "))
            }
            Asked::Design { .. } | Asked::Run { .. } => None,
        }
    }

    /// Defers documentation lints when this ask is a strict Cargo lint or test check. Returns all other asks unchanged.
    #[must_use]
    pub fn deferring_docs(mut self) -> CheckAsk {
        if let Asked::Declared { declared, .. } = &mut self.asked
            && declared.lint_relaxation == LintRelaxation::None
            && declared.can_defer_docs()
        {
            declared.lint_relaxation = LintRelaxation::DeferDocs;
        }
        self
    }

    /// What whoever waits on it hears when the host that runs it is gone.
    #[must_use]
    pub fn lost(&self) -> CheckResult {
        let said = fair_base::said!("the host ended before the check did");
        CheckResult::none_for(self, fair_base::NoVerdict::Unheard, Some(said))
    }

    /// Whether this ask runs in relaxed mode (`CapAll` or `DeferDocs` for declared checks, `compile_only` for stage runs).
    pub(crate) fn relaxed(&self) -> bool {
        match &self.asked {
            Asked::Design { .. } => false,
            Asked::Declared { declared, .. } => declared.lint_relaxation.is_relaxed(),
            Asked::Run { compile_only, .. } => *compile_only,
        }
    }

    /// The folder or node a design check is narrowed to; none for the whole one and for any other ask.
    pub(crate) fn scope(&self) -> Option<&NodePath> {
        match &self.asked {
            Asked::Design { scope } => scope.as_ref(),
            Asked::Declared { .. } | Asked::Run { .. } => None,
        }
    }

    /// The call it answers, its declared check named again, which its result holds.
    pub(crate) fn call(&self) -> Called {
        match &self.asked {
            Asked::Design { scope } => CheckCall::design(scope.clone()).into(),
            Asked::Declared { declared, target } => {
                CheckCall::declared(declared.name.clone(), target.clone()).into()
            }
            Asked::Run { stage, target, .. } => {
                if target.is_empty() {
                    Called::Run(stage.clone())
                } else {
                    Called::RunTargeted {
                        stage: stage.clone(),
                        target: target.clone(),
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::fmt::Write as _;
    use std::process::Command;
    use std::time::Duration;

    use fair_form::{Json, Whole};
    use fair_layer::engine::InUse;
    use fair_os::{Disk, Processes, Run, Runner as _, Scratch, WholeFile as _};
    use fair_project::{GitCaller, Identity, Opening};

    #[test]
    fn checks_shares_declarations_across_two_hundred_asks_without_cloning_them() {
        let scratch = Scratch::new().unwrap();
        let dir = scratch.path();
        let mut design = String::from("# fair 1.0\n");
        for i in 0..200 {
            let _ = writeln!(
                design,
                "deliver.check c_{i:03} {{ program = \"check-{i:03}\", args = [\"--arg\"] }}"
            );
        }
        let design_path = dir.join("design/project.fair");
        Disk::make_dir(design_path.parent().unwrap()).unwrap();
        design_path.write_whole(&Whole(design)).unwrap();

        let git = |args: &[&str]| {
            let mut cmd = Command::new("git");
            cmd.arg("-C").arg(dir).args(args);
            for (k, v) in [("NAME", "Ann"), ("EMAIL", "ann@example.com")] {
                cmd.env(format!("GIT_AUTHOR_{k}"), v);
                cmd.env(format!("GIT_COMMITTER_{k}"), v);
            }
            let end = Processes
                .wait(Run::new(cmd, Duration::from_secs(30)))
                .unwrap();
            assert!(end.succeeded(), "git {args:?}: {}", end.printed().err());
        };
        git(&["init", "--quiet", "-b", "main"]);
        git(&["add", "--all"]);
        git(&["commit", "--quiet", "-m", "Start"]);

        let in_use = InUse::new(Vec::new(), Vec::new(), &[], &[]).unwrap();
        let caller = GitCaller {
            mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_RUN_TEST"),
            identity: fair_base::fixed!(Identity, "Ann <ann@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_secs(30),
        };
        let opening = Opening::over(in_use.language().clone(), caller).unwrap();
        let repo = Repository::open(dir, &opening).unwrap();
        let head = repo.head().unwrap();
        let on = CheckOn::commit(&repo, &head).unwrap();

        let asks = on.checks();
        assert_eq!(asks.len(), 201);
        assert_eq!(
            std::mem::size_of::<CheckOn>(),
            std::mem::size_of::<Arc<CheckOnData>>()
        );
        for ask in &asks {
            assert!(Arc::ptr_eq(&ask.on.0, &on.0));
        }
        assert_eq!(Arc::strong_count(&on.0), 202);

        // Serialized form round-trips identically through Arc.
        let saved = serde_json::to_string(&on).unwrap();
        let loaded = Json::<CheckOn>::read_bytes(saved.as_bytes()).unwrap().0;
        assert_eq!(loaded, on);
    }

    fn init_check_repo(dir: &std::path::Path, files: &[(&str, &str)], opening: &Opening) {
        for (rel, body) in files {
            let p = dir.join(rel);
            Disk::make_dir(p.parent().unwrap()).unwrap();
            p.write_whole(&Whole((*body).to_owned())).unwrap();
        }
        let design_dir = dir.join("design");
        fair_project::Folder::read(&design_dir, opening)
            .unwrap()
            .normalized()
            .unwrap()
            .write(&design_dir)
            .unwrap();
        for args in [
            &["init", "--quiet", "-b", "main"][..],
            &["add", "--all"][..],
            &["commit", "--quiet", "-m", "Start"][..],
        ] {
            let mut cmd = Command::new("git");
            cmd.arg("-C").arg(dir).args(args);
            for (k, v) in [("NAME", "Ann"), ("EMAIL", "ann@example.com")] {
                cmd.env(format!("GIT_AUTHOR_{k}"), v)
                    .env(format!("GIT_COMMITTER_{k}"), v);
            }
            let end = Processes
                .wait(Run::new(cmd, Duration::from_secs(30)))
                .unwrap();
            assert!(end.succeeded(), "git {args:?}: {}", end.printed().err());
        }
    }

    #[test]
    fn root_declared_checks_match_deliverables_under_their_path_argument() {
        use fair_base::Name;
        use fair_lang::{Covering, KindDecl, KindName, PlainFolder};
        use fair_layer::TargetKind;

        static PKG: KindDecl<PlainFolder, Covering> = KindDecl {
            name: fair_base::fixed!(KindName, "pkg"),
            about: "test package deliverable",
            fields: &[],
            scope: Covering,
            form: PlainFolder,
            codes: &[],
        };

        let scratch = Scratch::new().unwrap();
        let dir = scratch.path();
        let files = [
            (
                "design/project.fair",
                "# fair 1.0\n\
                 deliver.check workspace_fmt { program = \"cargo\", args = [\"fmt\", \"--check\"] }\n\
                 deliver.check code_lint { program = \"cargo\", args = [\"clippy\", \"--manifest-path\", \"crates/code/Cargo.toml\", \"--workspace\", \"--all-targets\", \"--\", \"-D\", \"warnings\"] }\n\
                 deliver.check code_test { program = \"cargo\", args = [\"test\", \"--manifest-path\", \"crates/code/Cargo.toml\", \"--workspace\"] }\n\
                 deliver.check sessions_lint { program = \"cargo\", args = [\"clippy\", \"--manifest-path=crates/sessions/Cargo.toml\", \"--workspace\", \"--all-targets\"] }\n",
            ),
            (
                "design/ties/ties.fair",
                "# fair\nvia deliver.pkg { path = \"../crates/code/fair-ties\" }\npub enum role = carries | tests\n",
            ),
            (
                "design/mcp/mcp.fair",
                "# fair\nvia deliver.pkg { path = \"../crates/sessions/fair-mcp\" }\npub enum mode = serve | feed\n",
            ),
        ];
        let kind = TargetKind {
            decl: &PKG,
            layers: Vec::new(),
            rows: Vec::new(),
            indexer: None,
            kept: fair_base::fixed!(Name, "pkg"),
        }
        .into_any();
        let in_use = InUse::new(vec![kind], Vec::new(), &[], &[]).unwrap();
        let caller = GitCaller {
            mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_RUN_TEST"),
            identity: fair_base::fixed!(Identity, "Ann <ann@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_secs(30),
        };
        let opening = Opening::over(in_use.language().clone(), caller).unwrap();
        init_check_repo(dir, &files, &opening);

        let repo = Repository::open(dir, &opening).unwrap();
        let head = repo.head().unwrap();
        let snap = repo.at(&ReadCommit::from(head.clone())).unwrap();
        let design = snap.design().unwrap();
        let deliv_key = |suffix: &str| {
            design
                .deliverables()
                .iter()
                .find(|d| match d.entry() {
                    RepoEntry::Dir(d) => d.to_string().trim_end_matches('/').ends_with(suffix),
                    RepoEntry::File(p) => p.to_string().ends_with(suffix),
                })
                .expect("deliverable")
                .key
        };
        let on = CheckOn::commit(&repo, &head).unwrap();
        let names = |key: NodeKey| -> Vec<String> {
            on.checks_of(key)
                .into_iter()
                .filter_map(|ask| ask.check().declared_name().map(ToString::to_string))
                .collect()
        };
        assert_eq!(
            names(deliv_key("crates/code/fair-ties")),
            vec!["code_lint", "code_test"]
        );
        assert_eq!(
            names(deliv_key("crates/sessions/fair-mcp")),
            vec!["sessions_lint"]
        );
    }

    #[test]
    fn manifest_path_deps_extracts_direct_path_dependencies() {
        let manifest = r#"
[package]
name = "fair-project"
path = "not-a-dep"

[dependencies]
fair-ties = { path = "../../code/fair-ties" }
serde = { workspace = true }

[dev-dependencies]
fair-code = { path = "../../code/fair-code", features = ["fixtures"] }

[target.'cfg(unix)'.dependencies.fair-os]
path = "../../foundation/fair-os"
"#;
        assert_eq!(
            manifest_path_deps(manifest),
            vec![
                "../../code/fair-ties",
                "../../code/fair-code",
                "../../foundation/fair-os",
            ]
        );
        assert_eq!(
            resolve_dep_dir("crates/repository/fair-project", "../../code/fair-ties").as_deref(),
            Some("crates/code/fair-ties")
        );
        assert_eq!(
            resolve_dep_dir("crates/code/fair-ties", "../../../outside").as_deref(),
            Some("outside")
        );
        assert_eq!(
            resolve_dep_dir("crates/code/fair-ties", "../../../../outside"),
            None
        );
    }

    #[test]
    fn a_settle_of_some_deliverables_runs_their_declared_checks_alone() {
        let (_scratch, on, ties, _) = worker_check_fixture();
        let settled = on.settling(BTreeSet::from([ties]), false);
        let mut expected = vec![settled.design_check()];
        expected.extend(settled.checks_of(ties));
        let ids = |asks: Vec<CheckAsk>| asks.iter().map(CheckAsk::check).collect::<Vec<_>>();
        assert_eq!(ids(settled.checks()), ids(expected.clone()));
        assert!(on.checks().len() > expected.len());
        let projects = on.settling(BTreeSet::from([ties]), true);
        assert!(projects.checks().len() > expected.len());
    }

    fn worker_check_fixture() -> (Scratch, CheckOn, NodeKey, NodeKey) {
        use fair_base::Name;
        use fair_lang::{Covering, KindDecl, KindName, PlainFolder};
        use fair_layer::TargetKind;

        static PKG: KindDecl<PlainFolder, Covering> = KindDecl {
            name: fair_base::fixed!(KindName, "pkg"),
            about: "test package deliverable",
            fields: &[],
            scope: Covering,
            form: PlainFolder,
            codes: &[],
        };

        let scratch = Scratch::new().unwrap();
        let dir = scratch.path();
        let files = [
            (
                "design/project.fair",
                "# fair 1.0\n\
                 deliver.check code_lint { program = \"cargo\", args = [\"clippy\", \"--manifest-path\", \"crates/code/fair-ties/Cargo.toml\"] }\n\
                 deliver.check workspace_lint { program = \"cargo\", args = [\"clippy\", \"--workspace\", \"--all-targets\", \"--\", \"-D\", \"warnings\"] }\n\
                 deliver.check xtask_lint { program = \"cargo\", args = [\"xtask\", \"check\", \"--lint\", \"crates/code\"] }\n\
                 deliver.check repo_rules { program = \"cargo\", args = [\"xtask\", \"repo\"] }\n",
            ),
            (
                "design/ties/ties.fair",
                "# fair\nvia deliver.pkg { path = \"../crates/code/fair-ties\" }\npub enum role = carries | tests\n",
            ),
            (
                "design/consumer/consumer.fair",
                "# fair\nvia deliver.pkg { path = \"../crates/repo/consumer\" }\npub enum state = ok\n",
            ),
            (
                "crates/code/fair-ties/Cargo.toml",
                "[package]\nname = \"fair-ties\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("crates/code/fair-ties/src/lib.rs", "pub fn f() {}\n"),
            (
                "crates/repo/consumer/Cargo.toml",
                "[package]\nname = \"consumer\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                 [dependencies]\nfair-ties = { path = \"../../code/fair-ties\" }\n",
            ),
            ("crates/repo/consumer/src/lib.rs", "pub fn g() {}\n"),
        ];
        let kind = TargetKind {
            decl: &PKG,
            layers: Vec::new(),
            rows: Vec::new(),
            indexer: None,
            kept: fair_base::fixed!(Name, "pkg"),
        }
        .into_any();
        let in_use = InUse::new(vec![kind], Vec::new(), &[], &[]).unwrap();
        let caller = GitCaller {
            mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_RUN_TEST"),
            identity: fair_base::fixed!(Identity, "Ann <ann@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_secs(30),
        };
        let opening = Opening::over(in_use.language().clone(), caller).unwrap();
        init_check_repo(dir, &files, &opening);

        let repo = Repository::open(dir, &opening).unwrap();
        let head = repo.head().unwrap();
        let snap = repo.at(&ReadCommit::from(head.clone())).unwrap();
        let design = snap.design().unwrap();
        let deliv_key = |suffix: &str| {
            design
                .deliverables()
                .iter()
                .find(|d| match d.entry() {
                    RepoEntry::Dir(d) => d.to_string().trim_end_matches('/').ends_with(suffix),
                    RepoEntry::File(p) => p.to_string().ends_with(suffix),
                })
                .expect("deliverable")
                .key
        };
        let ties = deliv_key("crates/code/fair-ties");
        let consumer = deliv_key("crates/repo/consumer");
        let on = CheckOn::commit(&repo, &head).unwrap();
        (scratch, on, ties, consumer)
    }

    #[test]
    fn ask_for_worker_resolves_skeleton_compile_and_dep_checks() {
        let (_scratch, on, ties, consumer) = worker_check_fixture();
        let skel_ctx = WorkerCheckContext {
            own_deliverable: Some(ties),
            writes_in: Vec::new(),
            compile_only_own: true,
            defer_doc_lints: false,
            deferred_doc_deliverables: Vec::new(),
            open_covered: Vec::new(),
            closed_covered: Vec::new(),
            verify_stages: Vec::new(),
            has_todo_stubs: true,
        };
        let compile_ask = on
            .ask_for_worker(
                CheckCall::read("compile", vec!["--lib".to_owned()]).unwrap(),
                &skel_ctx,
            )
            .unwrap();
        assert!(compile_ask.relaxed());
        assert_eq!(
            compile_ask.check().to_string(),
            format!("cargo_check_{ties}")
        );
        let Asked::Declared { declared, target } = &compile_ask.asked else {
            panic!("expected declared ask");
        };
        assert_eq!(declared.args[0], "check");
        assert_eq!(declared.lint_relaxation, LintRelaxation::CapAll);
        assert_eq!(target.words(), &["--lib"]);

        let dep_ask = on
            .ask_for_worker(
                CheckCall::read(&format!("cargo_dep_{consumer}"), vec!["--lib".to_owned()])
                    .unwrap(),
                &skel_ctx,
            )
            .unwrap();
        let Asked::Declared { declared, target } = &dep_ask.asked else {
            panic!("expected declared dep ask");
        };
        assert_eq!(declared.name.to_string(), format!("cargo_dep_{consumer}"));
        assert!(!declared.args.iter().any(|a| a == "--all-targets"));
        assert_eq!(declared.lint_relaxation, LintRelaxation::CapAll);
        assert_eq!(target.words(), &["--lib"]);

        let lint_on_skel = on
            .ask_for_worker(CheckCall::read("code_lint", Vec::new()).unwrap(), &skel_ctx)
            .unwrap();
        assert_eq!(
            lint_on_skel.check().to_string(),
            format!("cargo_check_{ties}")
        );
    }

    #[test]
    fn ask_for_worker_resolves_bodies_test_and_verify_with_relaxed_isolation() {
        use fair_lang::LayerName;

        let (_scratch, on, ties, _consumer) = worker_check_fixture();
        let verify_stage = StageKey {
            deliverable: ties,
            layer: fair_base::fixed!(LayerName, "adapters"),
        };
        let bodies_wip_ctx = WorkerCheckContext {
            own_deliverable: Some(ties),
            writes_in: Vec::new(),
            compile_only_own: false,
            defer_doc_lints: false,
            deferred_doc_deliverables: Vec::new(),
            open_covered: Vec::new(),
            closed_covered: Vec::new(),
            verify_stages: vec![verify_stage],
            has_todo_stubs: true,
        };
        let test_wip = on
            .ask_for_worker(
                CheckCall::read("test", vec!["--lib".to_owned(), "merge".to_owned()]).unwrap(),
                &bodies_wip_ctx,
            )
            .unwrap();
        assert!(test_wip.relaxed());
        let Asked::Declared { declared, target } = &test_wip.asked else {
            panic!("expected declared test ask");
        };
        assert_eq!(declared.args[0], "test");
        assert_eq!(declared.lint_relaxation, LintRelaxation::CapAll);
        assert_eq!(target.words(), &["--lib", "merge"]);

        let verify_wip = on
            .ask_for_worker(
                CheckCall::read("verify", Vec::new()).unwrap(),
                &bodies_wip_ctx,
            )
            .unwrap();
        assert!(verify_wip.relaxed());
        assert!(matches!(
            verify_wip.asked,
            Asked::Run {
                compile_only: true,
                ..
            }
        ));

        let bodies_done_ctx = WorkerCheckContext {
            has_todo_stubs: false,
            ..bodies_wip_ctx
        };
        let test_done = on
            .ask_for_worker(
                CheckCall::read("test", vec!["--lib".to_owned(), "merge".to_owned()]).unwrap(),
                &bodies_done_ctx,
            )
            .unwrap();
        assert!(!test_done.relaxed());
        let verify_done = on
            .ask_for_worker(
                CheckCall::read("verify", Vec::new()).unwrap(),
                &bodies_done_ctx,
            )
            .unwrap();
        assert!(!verify_done.relaxed());
        assert!(matches!(
            verify_done.asked,
            Asked::Run {
                compile_only: false,
                ..
            }
        ));

        let relaxed_res = CheckResult::of(
            (test_wip.call(), Some(on.digest())),
            fair_base::CheckEnd::Passed,
            crate::check::Shown::Printed(String::new()),
            BTreeMap::new(),
        )
        .with_relaxed(true);
        assert!(relaxed_res.answers(&test_wip));
        assert!(
            !relaxed_res.answers(&test_done),
            "relaxed in-progress check must never satisfy strict ask"
        );
    }

    #[test]
    fn ask_for_worker_forwards_verify_target_words_without_answering_full_verify() {
        use fair_lang::LayerName;

        let (_scratch, on, ties, _consumer) = worker_check_fixture();
        let verify_stage = StageKey {
            deliverable: ties,
            layer: fair_base::fixed!(LayerName, "adapters"),
        };
        let bodies_done_ctx = WorkerCheckContext {
            own_deliverable: Some(ties),
            writes_in: Vec::new(),
            compile_only_own: false,
            defer_doc_lints: false,
            deferred_doc_deliverables: Vec::new(),
            open_covered: Vec::new(),
            closed_covered: Vec::new(),
            verify_stages: vec![verify_stage],
            has_todo_stubs: false,
        };
        let verify_done = on
            .ask_for_worker(
                CheckCall::read("verify", Vec::new()).unwrap(),
                &bodies_done_ctx,
            )
            .unwrap();
        let verify_targeted = on
            .ask_for_worker(
                CheckCall::read("verify", vec!["op_parse_ties".to_owned()]).unwrap(),
                &bodies_done_ctx,
            )
            .unwrap();
        assert!(!verify_targeted.relaxed());
        assert!(matches!(
            &verify_targeted.asked,
            Asked::Run {
                compile_only: false,
                target,
                ..
            } if target.words() == ["op_parse_ties"]
        ));
        let targeted_res = CheckResult::of(
            (verify_targeted.call(), Some(on.digest())),
            fair_base::CheckEnd::Passed,
            crate::check::Shown::Printed(String::new()),
            BTreeMap::new(),
        );
        assert!(!targeted_res.whole());
        assert!(!targeted_res.runs_on(&on));
        assert!(targeted_res.answers(&verify_targeted));
        assert!(
            !targeted_res.answers(&verify_done),
            "targeted verify run must never satisfy a full stage verification ask"
        );
        let failed_targeted = CheckResult::of(
            (verify_targeted.call(), Some(on.digest())),
            fair_base::CheckEnd::Failed,
            crate::check::Shown::Printed("targeted failure".to_owned()),
            BTreeMap::new(),
        );
        let failing =
            CheckResult::failing(std::slice::from_ref(&failed_targeted), |_| true, |_| false);
        assert_eq!(failing.refusals().len(), 0);
        assert_eq!(failing.unowned_refusals().len(), 0);
        assert!(failed_targeted.missing_coverage().is_none());
    }

    #[test]
    fn ask_for_worker_resolves_adapters_code_lint_to_test_clippy() {
        use fair_lang::LayerName;

        let (_scratch, on, ties, _consumer) = worker_check_fixture();
        let verify_stage = StageKey {
            deliverable: ties,
            layer: fair_base::fixed!(LayerName, "adapters"),
        };
        let adapters_ctx = WorkerCheckContext {
            own_deliverable: None,
            writes_in: Vec::new(),
            compile_only_own: false,
            defer_doc_lints: false,
            deferred_doc_deliverables: Vec::new(),
            open_covered: vec![ties],
            closed_covered: Vec::new(),
            verify_stages: vec![verify_stage],
            has_todo_stubs: true,
        };
        for check_name in ["code_lint", "xtask_lint"] {
            let adapters_lint = on
                .ask_for_worker(
                    CheckCall::read(check_name, Vec::new()).unwrap(),
                    &adapters_ctx,
                )
                .unwrap();
            assert!(adapters_lint.relaxed());
            assert!(
                matches!(
                    adapters_lint.asked,
                    Asked::Run {
                        compile_only: true,
                        ..
                    }
                ),
                "expected Stage 4 lint check `{check_name}` to route to compile_only verify stage"
            );
        }
    }

    #[test]
    fn deferring_docs_relaxes_clippy_asks_and_worker_context_only() {
        let (_scratch, on, ties, _consumer) = worker_check_fixture();

        let strict_clippy = on
            .ask(CheckCall::read("code_lint", Vec::new()).unwrap())
            .unwrap();
        assert!(!strict_clippy.relaxed());
        let deferred_clippy = strict_clippy.clone().deferring_docs();
        assert!(deferred_clippy.relaxed());
        let Asked::Declared { declared, .. } = &deferred_clippy.asked else {
            panic!("expected declared ask");
        };
        assert_eq!(declared.lint_relaxation, LintRelaxation::DeferDocs);

        // Custom `--lint` checks defer docs too; non-lint checks and CapAll compile checks stay unchanged.
        let custom_lint = on
            .ask(CheckCall::read("xtask_lint", Vec::new()).unwrap())
            .unwrap()
            .deferring_docs();
        assert!(custom_lint.relaxed(), "xtask_lint should defer doc lints");
        let Asked::Declared { declared, .. } = &custom_lint.asked else {
            panic!("expected declared ask");
        };
        assert_eq!(declared.lint_relaxation, LintRelaxation::DeferDocs);
        let repo_rules = on
            .ask(CheckCall::read("repo_rules", Vec::new()).unwrap())
            .unwrap()
            .deferring_docs();
        assert!(!repo_rules.relaxed());
        let compile = on.compile_of(ties).unwrap().deferring_docs();
        let Asked::Declared { declared, .. } = &compile.asked else {
            panic!("expected declared compile ask");
        };
        assert_eq!(declared.lint_relaxation, LintRelaxation::CapAll);
        assert!(!on.design_check().deferring_docs().relaxed());

        // A doc-relaxed result answers the deferred ask and never answers the strict ask.
        let deferred_res = CheckResult::of(
            (deferred_clippy.call(), Some(on.digest())),
            fair_base::CheckEnd::Passed,
            crate::check::Shown::Printed(String::new()),
            BTreeMap::new(),
        )
        .with_relaxed(true);
        assert!(deferred_res.answers(&deferred_clippy));
        assert!(!deferred_res.answers(&strict_clippy));
    }

    #[test]
    fn worker_context_defer_doc_lints_relaxes_own_lint_gate_and_test_only() {
        let (_scratch, on, ties, consumer) = worker_check_fixture();

        // Worker context with defer_doc_lints relaxes own clippy, custom `--lint`, and test checks only.
        let defer_ctx = WorkerCheckContext {
            own_deliverable: Some(ties),
            writes_in: Vec::new(),
            compile_only_own: false,
            defer_doc_lints: true,
            deferred_doc_deliverables: Vec::new(),
            open_covered: Vec::new(),
            closed_covered: Vec::new(),
            verify_stages: Vec::new(),
            has_todo_stubs: false,
        };
        let worker_clippy = on
            .ask_for_worker(
                CheckCall::read("code_lint", vec!["--lib".to_owned()]).unwrap(),
                &defer_ctx,
            )
            .unwrap();
        assert!(worker_clippy.relaxed());
        let Asked::Declared { declared, target } = &worker_clippy.asked else {
            panic!("expected declared ask");
        };
        assert_eq!(declared.lint_relaxation, LintRelaxation::DeferDocs);
        assert_eq!(target.words(), &["--lib"]);

        let worker_xtask = on
            .ask_for_worker(
                CheckCall::read("xtask_lint", Vec::new()).unwrap(),
                &defer_ctx,
            )
            .unwrap();
        assert!(worker_xtask.relaxed());
        let worker_rules = on
            .ask_for_worker(
                CheckCall::read("repo_rules", Vec::new()).unwrap(),
                &defer_ctx,
            )
            .unwrap();
        assert!(!worker_rules.relaxed());

        let worker_test = on
            .ask_for_worker(CheckCall::read("test", Vec::new()).unwrap(), &defer_ctx)
            .unwrap();
        assert!(worker_test.relaxed());
        let Asked::Declared { declared, .. } = &worker_test.asked else {
            panic!("expected declared test ask");
        };
        assert_eq!(declared.lint_relaxation, LintRelaxation::DeferDocs);

        let other_ctx = WorkerCheckContext {
            own_deliverable: Some(consumer),
            writes_in: Vec::new(),
            compile_only_own: false,
            defer_doc_lints: true,
            deferred_doc_deliverables: Vec::new(),
            open_covered: Vec::new(),
            closed_covered: Vec::new(),
            verify_stages: Vec::new(),
            has_todo_stubs: false,
        };
        let other_clippy = on
            .ask_for_worker(
                CheckCall::read("code_lint", Vec::new()).unwrap(),
                &other_ctx,
            )
            .unwrap();
        assert!(!other_clippy.relaxed());
    }

    #[test]
    fn deferred_doc_deliverables_relaxes_covered_clippy_checks() {
        let (_scratch, on, ties, consumer) = worker_check_fixture();
        let covered_ctx = WorkerCheckContext {
            own_deliverable: Some(consumer),
            writes_in: Vec::new(),
            compile_only_own: false,
            defer_doc_lints: false,
            deferred_doc_deliverables: vec![ties],
            open_covered: Vec::new(),
            closed_covered: Vec::new(),
            verify_stages: Vec::new(),
            has_todo_stubs: false,
        };
        let covered_clippy = on
            .ask_for_worker(
                CheckCall::read("code_lint", Vec::new()).unwrap(),
                &covered_ctx,
            )
            .unwrap();
        assert!(covered_clippy.relaxed());
        let Asked::Declared { declared, .. } = &covered_clippy.asked else {
            panic!("expected declared ask");
        };
        assert_eq!(declared.lint_relaxation, LintRelaxation::DeferDocs);
        let covered_xtask = on
            .ask_for_worker(
                CheckCall::read("xtask_lint", Vec::new()).unwrap(),
                &covered_ctx,
            )
            .unwrap();
        assert!(covered_xtask.relaxed());
        let covered_rules = on
            .ask_for_worker(
                CheckCall::read("repo_rules", Vec::new()).unwrap(),
                &covered_ctx,
            )
            .unwrap();
        assert!(!covered_rules.relaxed());
    }

    #[test]
    fn doc_of_builds_strict_package_scoped_rustdoc_and_resolves_for_worker() {
        let pkg_name = |raw: &str| {
            Toml::<CargoManifest>::read_bytes(raw.as_bytes())
                .ok()
                .and_then(|t| t.0.package)
                .and_then(|p| p.name)
        };
        assert_eq!(
            pkg_name(
                "[[bin]]\nname = \"tool\"\n[package] # comment\nversion = \"0.1.0\"\nname = \"fair-ties\" # inline\n"
            )
            .as_deref(),
            Some("fair-ties")
        );
        assert_eq!(pkg_name("[package.metadata]\nname = \"ignored\"\n"), None);
        assert_eq!(pkg_name("[workspace]\nmembers = [\"a\"]\n"), None);

        let (_scratch, on, ties, _consumer) = worker_check_fixture();
        let doc_ask = on.doc_of(ties).expect("doc_of for cargo package");
        assert!(!doc_ask.relaxed());
        assert_eq!(doc_ask.check().to_string(), format!("cargo_doc_{ties}"));
        let Asked::Declared { declared, .. } = &doc_ask.asked else {
            panic!("expected declared doc ask");
        };
        assert_eq!(declared.program, "cargo");
        assert_eq!(
            declared.args,
            vec![
                "doc",
                "--manifest-path",
                "crates/code/fair-ties/Cargo.toml",
                "--no-deps",
                "-p",
                "fair-ties",
            ]
        );
        assert_eq!(declared.lint_relaxation, LintRelaxation::None);
        assert_eq!(declared.rustdocflags.as_deref(), Some("-D warnings"));

        let ctx = WorkerCheckContext {
            own_deliverable: Some(ties),
            writes_in: Vec::new(),
            compile_only_own: false,
            defer_doc_lints: false,
            deferred_doc_deliverables: Vec::new(),
            open_covered: Vec::new(),
            closed_covered: Vec::new(),
            verify_stages: Vec::new(),
            has_todo_stubs: false,
        };
        let by_short = on
            .ask_for_worker(
                CheckCall::read("doc", vec!["--document-private-items".to_owned()]).unwrap(),
                &ctx,
            )
            .unwrap();
        assert!(!by_short.relaxed());
        assert_eq!(by_short.check().to_string(), format!("cargo_doc_{ties}"));
        let Asked::Declared { declared, target } = &by_short.asked else {
            panic!("expected declared doc ask");
        };
        assert_eq!(declared.rustdocflags.as_deref(), Some("-D warnings"));
        assert_eq!(target.words(), &["--document-private-items"]);

        let by_id = on
            .ask_for_worker(
                CheckCall::read(&format!("cargo_doc_{ties}"), Vec::new()).unwrap(),
                &ctx,
            )
            .unwrap();
        assert_eq!(by_id.check().to_string(), format!("cargo_doc_{ties}"));
    }

    #[test]
    fn a_call_names_each_check_a_settle_runs() {
        let (_scratch, on, ties, consumer) = worker_check_fixture();
        let mut settled = on.checks();
        for deliverable in [ties, consumer] {
            settled.extend(on.doc_of(deliverable));
            settled.extend(on.doctest_of(deliverable));
        }
        assert_eq!(settled.len(), 1 + 4 + 2 * 2);
        let named = on.named();
        assert_eq!(named.len(), settled.len());
        for ask in &settled {
            assert!(named.iter().any(|one| one.call() == ask.call()));
            let call = CheckCall::read(&ask.check().to_string(), Vec::new()).unwrap();
            assert_eq!(on.ask(call).unwrap().command(), ask.command());
        }
        let doc = on.doc_of(ties).unwrap();
        assert_eq!(
            doc.command().as_deref(),
            Some(
                "cargo doc --manifest-path crates/code/fair-ties/Cargo.toml --no-deps -p fair-ties"
            )
        );
        assert_eq!(on.design_check().command(), None);
    }

    #[test]
    fn doc_of_omits_package_flag_for_virtual_workspace_manifest() {
        use fair_base::Name;
        use fair_lang::{Covering, KindDecl, KindName, PlainFolder};
        use fair_layer::TargetKind;

        static WS: KindDecl<PlainFolder, Covering> = KindDecl {
            name: fair_base::fixed!(KindName, "ws"),
            about: "virtual workspace",
            fields: &[],
            scope: Covering,
            form: PlainFolder,
            codes: &[],
        };

        let ws_scratch = Scratch::new().unwrap();
        let ws_files = [
            ("design/project.fair", "# fair 1.0\n"),
            (
                "design/ws/ws.fair",
                "# fair\nvia deliver.ws { path = \"../crates/ws\" }\npub enum tag = a\n",
            ),
            ("crates/ws/Cargo.toml", "[workspace]\nmembers = []\n"),
        ];
        let kind = TargetKind {
            decl: &WS,
            layers: Vec::new(),
            rows: Vec::new(),
            indexer: None,
            kept: fair_base::fixed!(Name, "ws"),
        }
        .into_any();
        let in_use = InUse::new(vec![kind], Vec::new(), &[], &[]).unwrap();
        let caller = GitCaller {
            mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_RUN_TEST"),
            identity: fair_base::fixed!(Identity, "Ann <ann@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_secs(30),
        };
        let opening = Opening::over(in_use.language().clone(), caller).unwrap();
        init_check_repo(ws_scratch.path(), &ws_files, &opening);
        let repo = Repository::open(ws_scratch.path(), &opening).unwrap();
        let head = repo.head().unwrap();
        let snap = repo.at(&ReadCommit::from(head.clone())).unwrap();
        let ws_key = snap
            .design()
            .unwrap()
            .deliverables()
            .iter()
            .next()
            .unwrap()
            .key;
        let ws_on = CheckOn::commit(&repo, &head).unwrap();
        let ws_doc = ws_on.doc_of(ws_key).expect("doc_of for virtual workspace");
        let Asked::Declared { declared, .. } = &ws_doc.asked else {
            panic!("expected declared doc ask");
        };
        assert_eq!(
            declared.args,
            vec![
                "doc",
                "--manifest-path",
                "crates/ws/Cargo.toml",
                "--no-deps"
            ]
        );
        assert_eq!(declared.rustdocflags.as_deref(), Some("-D warnings"));
    }

    #[test]
    fn defer_doc_lints_covers_unscoped_root_clippy_checks_for_cargo_deliverables() {
        let (_scratch, on, ties, consumer) = worker_check_fixture();
        let defer_ctx = WorkerCheckContext {
            own_deliverable: Some(ties),
            writes_in: Vec::new(),
            compile_only_own: false,
            defer_doc_lints: true,
            deferred_doc_deliverables: Vec::new(),
            open_covered: Vec::new(),
            closed_covered: Vec::new(),
            verify_stages: Vec::new(),
            has_todo_stubs: false,
        };
        let ws_lint = on
            .ask_for_worker(
                CheckCall::read("workspace_lint", Vec::new()).unwrap(),
                &defer_ctx,
            )
            .unwrap();
        assert!(ws_lint.relaxed());
        let Asked::Declared { declared, .. } = &ws_lint.asked else {
            panic!("expected declared ask");
        };
        assert_eq!(declared.lint_relaxation, LintRelaxation::DeferDocs);

        // Checks scoped strictly to another deliverable stay strict even when defer_doc_lints is true.
        let consumer_ctx = WorkerCheckContext {
            own_deliverable: Some(consumer),
            ..defer_ctx
        };
        let ties_only_lint = on
            .ask_for_worker(
                CheckCall::read("code_lint", Vec::new()).unwrap(),
                &consumer_ctx,
            )
            .unwrap();
        assert!(!ties_only_lint.relaxed());
    }

    #[test]
    fn legacy_cap_lints_json_decodes_to_cap_all_and_answers_compile() {
        let (_scratch, on, ties, _consumer) = worker_check_fixture();
        let current = serde_json::to_string(&on).unwrap();
        assert!(!current.contains("cap_lints"));
        let legacy = current.replace("\"lint_relaxation\":\"cap_all\"", "\"cap_lints\":true");
        assert!(legacy.contains("\"cap_lints\":true"));

        let loaded = Json::<CheckOn>::read_bytes(legacy.as_bytes()).unwrap().0;
        let compile_ask = loaded.compile_of(ties).expect("compile_of after reload");
        assert!(compile_ask.relaxed());
        let Asked::Declared { declared, .. } = &compile_ask.asked else {
            panic!("expected declared compile ask");
        };
        assert_eq!(declared.lint_relaxation, LintRelaxation::CapAll);

        let compile_res = CheckResult::of(
            (compile_ask.call(), Some(loaded.digest())),
            fair_base::CheckEnd::Passed,
            crate::check::Shown::Printed(String::new()),
            BTreeMap::new(),
        )
        .with_relaxed(true);
        assert!(loaded.answers_compile(&compile_res));
        assert!(loaded.answers_any(&compile_res));

        let resaved = serde_json::to_string(&loaded).unwrap();
        assert!(!resaved.contains("cap_lints"));
        assert!(resaved.contains("\"lint_relaxation\":\"cap_all\""));
    }

    #[test]
    fn answers_any_keeps_whole_doc_and_deferred_clippy_results() {
        let (_scratch, on, ties, _consumer) = worker_check_fixture();
        let doc_ask = on.doc_of(ties).expect("doc_of");
        let doc_res = CheckResult::of(
            (doc_ask.call(), Some(on.digest())),
            fair_base::CheckEnd::Passed,
            crate::check::Shown::Printed(String::new()),
            BTreeMap::new(),
        );
        assert!(on.answers_any(&doc_res));

        let deferred_clippy = on
            .ask(CheckCall::read("code_lint", Vec::new()).unwrap())
            .unwrap()
            .deferring_docs();
        let deferred_res = CheckResult::of(
            (deferred_clippy.call(), Some(on.digest())),
            fair_base::CheckEnd::Passed,
            crate::check::Shown::Printed(String::new()),
            BTreeMap::new(),
        )
        .with_relaxed(true);
        assert!(on.answers_any(&deferred_res));

        // Non-deferrable declared checks falsely marked relaxed are not accepted.
        let rules_ask = on
            .ask(CheckCall::read("repo_rules", Vec::new()).unwrap())
            .unwrap();
        let fake_relaxed_rules = CheckResult::of(
            (rules_ask.call(), Some(on.digest())),
            fair_base::CheckEnd::Passed,
            crate::check::Shown::Printed(String::new()),
            BTreeMap::new(),
        )
        .with_relaxed(true);
        assert!(!on.answers_any(&fake_relaxed_rules));

        // Targeted (non-whole) deferred clippy results are not accepted.
        let targeted = on
            .ask(CheckCall::read("code_lint", vec!["--lib".to_owned()]).unwrap())
            .unwrap()
            .deferring_docs();
        let targeted_res = CheckResult::of(
            (targeted.call(), Some(on.digest())),
            fair_base::CheckEnd::Passed,
            crate::check::Shown::Printed(String::new()),
            BTreeMap::new(),
        )
        .with_relaxed(true);
        assert!(!on.answers_any(&targeted_res));
    }

    #[test]
    fn doctest_of_and_doc_crate_resolve_for_worker_and_answers_any() {
        let (_scratch, on, ties, _consumer) = worker_check_fixture();

        let doc_ask = on.doc_of(ties).expect("doc_of for package crate");
        let Asked::Declared {
            declared: doc_decl, ..
        } = &doc_ask.asked
        else {
            panic!("expected declared doc ask");
        };
        let doc_scan = doc_decl.doc_scan.as_ref().expect("doc_scan");
        assert_eq!(doc_scan.manifest_dir, "crates/code/fair-ties");
        assert_eq!(doc_scan.crates, vec!["fair_ties".to_owned()]);

        let doctest_ask = on.doctest_of(ties).expect("doctest_of for package crate");
        assert!(!doctest_ask.relaxed());
        let Asked::Declared {
            declared: dt_decl, ..
        } = &doctest_ask.asked
        else {
            panic!("expected declared doctest ask");
        };
        assert_eq!(dt_decl.name.to_string(), format!("cargo_doctest_{ties}"));
        assert_eq!(
            dt_decl.args,
            vec![
                "test",
                "--manifest-path",
                "crates/code/fair-ties/Cargo.toml",
                "--doc",
                "-p",
                "fair-ties"
            ]
        );
        assert_eq!(dt_decl.lint_relaxation, LintRelaxation::None);

        let ctx = WorkerCheckContext {
            own_deliverable: Some(ties),
            writes_in: Vec::new(),
            compile_only_own: false,
            defer_doc_lints: false,
            deferred_doc_deliverables: Vec::new(),
            open_covered: Vec::new(),
            closed_covered: Vec::new(),
            verify_stages: Vec::new(),
            has_todo_stubs: false,
        };
        let short = on
            .ask_for_worker(
                CheckCall::read("doctest", vec!["--quiet".to_owned()]).unwrap(),
                &ctx,
            )
            .unwrap();
        let Asked::Declared {
            declared: short_decl,
            target: short_target,
        } = &short.asked
        else {
            panic!("expected declared doctest ask for shorthand");
        };
        assert_eq!(short_decl.name, dt_decl.name);
        assert_eq!(short_target.words(), &["--quiet"]);

        let by_name = on
            .ask_for_worker(
                CheckCall::read(&format!("cargo_doctest_{ties}"), Vec::new()).unwrap(),
                &ctx,
            )
            .unwrap();
        assert_eq!(by_name.check().to_string(), format!("cargo_doctest_{ties}"));

        let available = on.worker_available_check_names(on.declared().unwrap(), &ctx);
        assert!(
            available.iter().any(|n| n.to_string() == "doc"),
            "{available:?}"
        );
        assert!(
            available.iter().any(|n| n.to_string() == "doctest"),
            "{available:?}"
        );

        let dt_res = CheckResult::of(
            (doctest_ask.call(), Some(on.digest())),
            fair_base::CheckEnd::Passed,
            crate::check::Shown::Printed(String::new()),
            BTreeMap::new(),
        );
        assert!(on.answers_any(&dt_res));
        let fake_relaxed = dt_res.with_relaxed(true);
        assert!(!on.answers_any(&fake_relaxed));
    }

    #[test]
    fn closed_covered_resolves_worker_shorthands_in_multi_crate_repo() {
        let (_scratch, on, ties, _consumer) = worker_check_fixture();
        // Multi-crate fixture (`ties` and `consumer`), non-Cargo own deliverable (`None`),
        // covered crate already closed (so `open_covered` and `deferred_doc_deliverables` are empty).
        let ctx = WorkerCheckContext {
            own_deliverable: None,
            writes_in: Vec::new(),
            compile_only_own: false,
            defer_doc_lints: false,
            deferred_doc_deliverables: Vec::new(),
            open_covered: Vec::new(),
            closed_covered: vec![ties],
            verify_stages: Vec::new(),
            has_todo_stubs: false,
        };
        for (short, prefix) in [
            ("compile", "cargo_check_"),
            ("test", "cargo_test_"),
            ("doc", "cargo_doc_"),
            ("doctest", "cargo_doctest_"),
        ] {
            let ask = on
                .ask_for_worker(CheckCall::read(short, Vec::new()).unwrap(), &ctx)
                .unwrap_or_else(|err| {
                    panic!("expected `{short}` to resolve via closed_covered: {err}")
                });
            assert_eq!(ask.check().to_string(), format!("{prefix}{ties}"));
        }
    }

    #[test]
    fn declared_checks_for_matches_split_and_equals_manifest_paths() {
        use fair_base::Name;
        use fair_lang::{Covering, KindDecl, KindName, PlainFolder};
        use fair_layer::TargetKind;

        static PKG: KindDecl<PlainFolder, Covering> = KindDecl {
            name: fair_base::fixed!(KindName, "pkg"),
            about: "test package deliverable",
            fields: &[],
            scope: Covering,
            form: PlainFolder,
            codes: &[],
        };

        let scratch = Scratch::new().unwrap();
        let files = [
            (
                "design/project.fair",
                "# fair 1.0\n\
                 deliver.check split_flag { program = \"cargo\", args = [\"clippy\", \"--manifest-path\", \"crates/pkg/Cargo.toml\"] }\n\
                 deliver.check eq_flag { program = \"cargo\", args = [\"clippy\", \"--manifest-path=crates/pkg/Cargo.toml\"] }\n\
                 deliver.check dir_arg { program = \"cargo\", args = [\"xtask\", \"check\", \"crates\"] }\n\
                 deliver.check other_pkg { program = \"cargo\", args = [\"clippy\", \"--manifest-path=crates/other/Cargo.toml\"] }\n",
            ),
            (
                "design/pkg/pkg.fair",
                "# fair\nvia deliver.pkg { path = \"../crates/pkg\" }\npub enum tag = a\n",
            ),
        ];
        let kind = TargetKind {
            decl: &PKG,
            layers: Vec::new(),
            rows: Vec::new(),
            indexer: None,
            kept: fair_base::fixed!(Name, "pkg"),
        }
        .into_any();
        let in_use = InUse::new(vec![kind], Vec::new(), &[], &[]).unwrap();
        let caller = GitCaller {
            mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_RUN_TEST"),
            identity: fair_base::fixed!(Identity, "Ann <ann@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_secs(30),
        };
        let opening = Opening::over(in_use.language().clone(), caller).unwrap();
        init_check_repo(scratch.path(), &files, &opening);
        let repo = Repository::open(scratch.path(), &opening).unwrap();
        let head = repo.head().unwrap();
        let snap = repo.at(&ReadCommit::from(head)).unwrap();
        let design = snap.design().unwrap();
        let deliv = design.deliverables().iter().next().unwrap();
        let matched: Vec<String> = declared_checks_for(design.deliverables(), deliv.key)
            .into_iter()
            .map(|c| c.to_string())
            .collect();
        assert_eq!(matched, vec!["split_flag", "eq_flag", "dir_arg"]);
    }

    fn setup_manifest_targets_repo() -> (Scratch, Repository, fair_project::ViewCommit) {
        use fair_base::Name;
        use fair_lang::{CodeFolder, Covering, KindDecl, KindName};
        use fair_layer::TargetKind;

        static CODE_DECL: KindDecl<CodeFolder, Covering> = KindDecl {
            name: fair_base::fixed!(KindName, "code"),
            about: "test crate",
            fields: &[],
            scope: Covering,
            form: CodeFolder,
            codes: &[],
        };

        let scratch = Scratch::new().unwrap();
        let files = [
            ("design/project.fair", "# fair 1.0\n"),
            (
                "design/binonly/binonly.fair",
                "# fair\nvia deliver.code { path = \"../crates/bin-only\" }\n",
            ),
            (
                "crates/bin-only/Cargo.toml",
                "[package]\nname = \"bin-only\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("crates/bin-only/src/main.rs", "fn main() {}\n"),
            (
                "design/nodoctest/nodoctest.fair",
                "# fair\nvia deliver.code { path = \"../crates/no-doctest\" }\n",
            ),
            (
                "crates/no-doctest/Cargo.toml",
                "[package]\nname = \"no-doctest\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[lib]\ndoctest = false\n",
            ),
            ("crates/no-doctest/src/lib.rs", "pub fn f() {}\n"),
            (
                "design/customlib/customlib.fair",
                "# fair\nvia deliver.code { path = \"../crates/custom-pkg\" }\n",
            ),
            (
                "crates/custom-pkg/Cargo.toml",
                "[package]\nname = \"custom-pkg\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[lib]\nname = \"custom_lib\"\n",
            ),
            ("crates/custom-pkg/src/lib.rs", "pub fn g() {}\n"),
            ("crates/custom-pkg/src/bin/extra-cli.rs", "fn main() {}\n"),
            (
                "design/wsroot/wsroot.fair",
                "# fair\nvia deliver.code { path = \"../crates/ws-root\" }\n",
            ),
            (
                "crates/ws-root/Cargo.toml",
                "[workspace]\nmembers = [\"crates/*\", \"solo\"]\n",
            ),
            (
                "crates/ws-root/crates/member-lib/Cargo.toml",
                "[package]\nname = \"member-lib\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            (
                "crates/ws-root/crates/member-lib/src/lib.rs",
                "pub fn a() {}\n",
            ),
            (
                "crates/ws-root/solo/Cargo.toml",
                "[package]\nname = \"solo-bin\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("crates/ws-root/solo/src/main.rs", "fn main() {}\n"),
            (
                "design/binoverride/binoverride.fair",
                "# fair\nvia deliver.code { path = \"../crates/bin-override\" }\n",
            ),
            (
                "crates/bin-override/Cargo.toml",
                "[package]\nname = \"orig-pkg\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[[bin]]\nname = \"renamed-cli\"\npath = \"src/main.rs\"\n\n[[bin]]\nname = \"helper\"\ndoc = false\n",
            ),
            ("crates/bin-override/src/main.rs", "fn main() {}\n"),
            ("crates/bin-override/src/bin/helper.rs", "fn main() {}\n"),
            ("crates/bin-override/src/bin/visible.rs", "fn main() {}\n"),
        ];
        let kind = TargetKind {
            decl: &CODE_DECL,
            layers: Vec::new(),
            rows: Vec::new(),
            indexer: None,
            kept: fair_base::fixed!(Name, "layers"),
        }
        .into_any();
        let in_use = InUse::new(vec![kind], Vec::new(), &[], &[]).unwrap();
        let caller = GitCaller {
            mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_RUN_TEST"),
            identity: fair_base::fixed!(Identity, "Ann <ann@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_secs(30),
        };
        let opening = Opening::over(in_use.language().clone(), caller).unwrap();
        init_check_repo(scratch.path(), &files, &opening);
        let repo = Repository::open(scratch.path(), &opening).unwrap();
        let head = repo.head().unwrap();
        (scratch, repo, head)
    }

    #[test]
    fn manifest_parsing_handles_bin_only_doctest_false_and_custom_lib() {
        use fair_project::ReadCommit;

        let (_scratch, repo, head) = setup_manifest_targets_repo();
        let snap = repo.at(&ReadCommit::from(head.clone())).unwrap();
        let design = snap.design().unwrap();
        let key_for = |suffix: &str| {
            design
                .deliverables()
                .iter()
                .find(|d| {
                    d.entry()
                        .to_string()
                        .trim_end_matches('/')
                        .ends_with(suffix)
                })
                .expect("deliverable")
                .key
        };
        let bin_only = key_for("crates/bin-only");
        let no_doctest = key_for("crates/no-doctest");
        let custom_pkg = key_for("crates/custom-pkg");
        let ws_root = key_for("crates/ws-root");
        let bin_override = key_for("crates/bin-override");
        let on = CheckOn::commit(&repo, &head).unwrap();

        // 1. Binary-only crate: doc_of exists, doctest_of is None, cargo_has_doctest is false.
        let bin_doc = on.doc_of(bin_only).expect("bin-only doc_of");
        let Asked::Declared {
            declared: bin_decl, ..
        } = &bin_doc.asked
        else {
            panic!("expected declared doc ask");
        };
        assert_eq!(
            bin_decl.doc_scan,
            Some(DocScan {
                manifest_dir: "crates/bin-only".to_owned(),
                crates: vec!["bin_only".to_owned()],
            })
        );
        assert!(on.doctest_of(bin_only).is_none());
        assert!(!cargo_has_doctest(&snap, &fair_base::fixed!(RepoDir, "crates/bin-only")).unwrap());

        // 2. [lib] doctest = false: doc_of exists, doctest_of is None.
        assert!(on.doc_of(no_doctest).is_some());
        assert!(on.doctest_of(no_doctest).is_none());
        assert!(
            !cargo_has_doctest(&snap, &fair_base::fixed!(RepoDir, "crates/no-doctest")).unwrap()
        );

        // 3. Custom [lib] name = "custom_lib" + autobin src/bin/extra-cli.rs.
        let custom_doc = on.doc_of(custom_pkg).expect("custom-pkg doc_of");
        let Asked::Declared {
            declared: custom_decl,
            ..
        } = &custom_doc.asked
        else {
            panic!("expected declared custom doc ask");
        };
        assert_eq!(
            custom_decl.doc_scan,
            Some(DocScan {
                manifest_dir: "crates/custom-pkg".to_owned(),
                crates: vec!["custom_lib".to_owned(), "extra_cli".to_owned()],
            })
        );
        assert!(on.doctest_of(custom_pkg).is_some());
        assert!(
            cargo_has_doctest(&snap, &fair_base::fixed!(RepoDir, "crates/custom-pkg")).unwrap()
        );

        // 4. Virtual workspace: resolves members via RepoDir::named for both globs and direct paths.
        let ws_doc = on.doc_of(ws_root).expect("ws-root doc_of");
        let Asked::Declared {
            declared: ws_decl, ..
        } = &ws_doc.asked
        else {
            panic!("expected declared ws doc ask");
        };
        assert_eq!(
            ws_decl.doc_scan,
            Some(DocScan {
                manifest_dir: "crates/ws-root".to_owned(),
                crates: vec!["member_lib".to_owned(), "solo_bin".to_owned()],
            })
        );
        assert!(on.doctest_of(ws_root).is_some());
        assert!(cargo_has_doctest(&snap, &fair_base::fixed!(RepoDir, "crates/ws-root")).unwrap());

        // 5. Explicit [[bin]] overrides (path = src/main.rs, doc = false) suppress phantom autobins.
        let ov_doc = on.doc_of(bin_override).expect("bin-override doc_of");
        let Asked::Declared {
            declared: ov_decl, ..
        } = &ov_doc.asked
        else {
            panic!("expected declared bin-override doc ask");
        };
        assert_eq!(
            ov_decl.doc_scan,
            Some(DocScan {
                manifest_dir: "crates/bin-override".to_owned(),
                crates: vec!["renamed_cli".to_owned(), "visible".to_owned()],
            })
        );
        assert!(on.doctest_of(bin_override).is_none());
    }

    #[test]
    fn legacy_doc_crate_migrates_into_doc_scan() {
        let legacy_json = r#"{"name":"cargo_doc_k","program":"cargo","args":["doc","--manifest-path","crates/demo/Cargo.toml","--no-deps","-p","demo-crate"],"of":null,"doc_crate":"demo_crate"}"#;
        let migrated: Declared = Json::<Declared>::read_bytes(legacy_json.as_bytes())
            .unwrap()
            .0;
        assert_eq!(
            migrated.doc_scan,
            Some(DocScan {
                manifest_dir: "crates/demo".to_owned(),
                crates: vec!["demo_crate".to_owned()],
            })
        );
    }
}
