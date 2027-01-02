//! Where each node a lift writes goes and what it is named: folders follow
//! workspaces and crates, one file per module, and each folder the lift
//! makes or adds to has its deliverable's line and a `use` of the folder of
//! each crate of the repository its package depends on, and of each outside
//! crate a node names a type of.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{CrateName, DesignPath, FolderPath, Name, RepoDir, RepoPath};
use fair_code::{CodeFiles, CodeIdent, CodeSurface, ItemKey, NameCase, SourceOrder};
use fair_lang::{
    CodeFolder, Covering, Deliverable, Design, FieldValue, Form, Grouping, KindField, KindOf,
    MadeLine, PlainFolder, Rule,
};

use crate::plan::{Plan, holds_value, package_dir};
use crate::scope::{LiftReach, module_of};
use crate::writer::{WriteAt, Writer, below_module, paths_module, wire_module};
use crate::{LiftError, LiftKinds, Unlifted};

/// The folders a lift writes into and the homes of its nodes.
pub(crate) struct Layout<'a> {
    design: &'a Design,
    surface: &'a CodeSurface,
    /// The kind of a code package, whose line each package's folder has.
    krate: KindOf<'a, CodeFolder, Covering>,
    /// The crate kind's field that says only ties read the crate.
    ties_only: &'static KindField,
    /// The kind of a workspace, whose line each workspace's folder has.
    workspace: KindOf<'a, PlainFolder, Grouping>,
    /// The folder of each package with a crate line, read or written.
    crates: BTreeMap<RepoDir, Crate>,
    /// The folder of each workspace with a workspace line, read or written.
    workspaces: BTreeMap<RepoDir, FolderPath>,
    /// Each planned item's home.
    homes: BTreeMap<ItemKey, Home>,
    /// The outside crates each package has imported.
    imported: BTreeSet<(RepoDir, CrateName)>,
}

/// A crate's folder, and whether the design declared it or the lift made
/// it.
#[derive(Clone)]
struct Crate {
    folder: FolderPath,
    /// For a folder the design declares: whether the lift has written the
    /// `use` lines it lacks.
    declared: Option<bool>,
}

/// Where a planned item's node is, and its name.
#[derive(Clone, Debug)]
pub(crate) struct Home {
    pub(crate) folder: FolderPath,
    /// The file of its node and how far in it stands: whether its folder exports it.
    pub(crate) node: WriteAt,
    pub(crate) name: Name,
    /// The record that stands for a value of a trait, beside its interface.
    pub(crate) value: Option<Name>,
}

impl<'a> Layout<'a> {
    /// A layout of nothing yet over `design`, whose kinds of crate and
    /// workspace are `kinds`.
    ///
    /// # Errors
    /// Where the design is read over no such kinds.
    pub(crate) fn new(
        design: &'a Design,
        surface: &'a CodeSurface,
        kinds: LiftKinds,
    ) -> Result<Layout<'a>, LiftError> {
        let read = design.std().kinds();
        let (Some(krate), Some(workspace)) =
            (read.declared(kinds.krate), read.declared(kinds.workspace))
        else {
            return Err(Unlifted::NoKinds.into());
        };
        Ok(Layout {
            design,
            surface,
            krate,
            ties_only: kinds.ties_only,
            workspace,
            crates: BTreeMap::new(),
            workspaces: BTreeMap::new(),
            homes: BTreeMap::new(),
            imported: BTreeSet::new(),
        })
    }

    /// The home of the planned item `key`.
    pub(crate) fn home(&self, key: &ItemKey) -> Option<&Home> {
        self.homes.get(key)
    }

    /// Whether the lift writes a node of `key`.
    pub(crate) fn placed(&self, key: &ItemKey) -> bool {
        self.homes.contains_key(key)
    }

    /// Gives each planned item its folder, file and name, types and
    /// functions in the order of the code, then the members of each.
    pub(crate) fn place(&mut self, code: &CodeFiles, plan: &Plan, writer: &mut Writer) {
        // The surface is placed before the inside, so its nodes take the names a lift of the surface alone gives them.
        let mut order: Vec<(LiftReach, bool, RepoDir, RepoPath, SourceOrder, ItemKey)> = Vec::new();
        for (key, reach) in plan.items() {
            let Some(dir) = package_dir(self.surface, key.path()) else {
                continue;
            };
            let start = code
                .item(key)
                .map_or_else(SourceOrder::default, fair_code::CodeItem::source_order);
            order.push((
                reach,
                plan.owner(key).is_some(),
                dir,
                key.path().clone(),
                start,
                key.clone(),
            ));
        }
        order.sort();
        // Every folder first, so no node takes the name of a top folder a
        // later reference starts from.
        for (_, _, dir, _, _, _) in &order {
            self.crate_folder(dir, writer);
        }
        for (reach, _, dir, _, _, key) in order {
            let Some(item) = code.item(&key) else {
                continue;
            };
            let folder = self.crate_folder(&dir, writer);
            let file = module_file(&folder, &dir, key.path());
            let module = module_of(&dir, key.path())
                .snake_joined()
                .map(|ident| ident.to_string());
            let prefix = module.as_deref();
            let case = item.kind().case().unwrap_or(NameCase::Snake);
            let wanted = match (item.name(), plan.owner(&key)) {
                (Some(rust), Some(owner)) => {
                    let own = NameCase::Snake.ident(rust).to_string();
                    let owner = self
                        .homes
                        .get(&owner.ty)
                        .map(|home| home.name.to_string())
                        .or_else(|| {
                            owner
                                .ty
                                .symbol()
                                .name()
                                .map(|name| NameCase::Snake.ident(name).to_string())
                        });
                    vec![owner.map_or(own.clone(), |owner| format!("{owner}_{own}"))]
                }
                (Some(rust), None) => candidates(rust, case, prefix, reach),
                (None, _) => Vec::new(),
            };
            // A trait's value record takes its snake name, and its interface the next.
            let value = holds_value(item).then(|| writer.fresh(&folder, &wanted));
            let name = writer.fresh(&folder, &wanted);
            self.homes.insert(
                key,
                Home {
                    folder,
                    node: WriteAt { file, reach },
                    name,
                    value,
                },
            );
        }
    }

    /// The folder of the package in `dir`, with its crate line, its
    /// workspace's and those of the crates it depends on: the folder a
    /// deliverable of the design declares for it, or one the lift makes.
    pub(crate) fn crate_folder(&mut self, dir: &RepoDir, writer: &mut Writer) -> FolderPath {
        if let Some(held) = self.crates.get(dir) {
            return held.folder.clone();
        }
        if let Some(declared) = self.declared(dir, self.krate) {
            let carried = !declared.truth(self.ties_only);
            let folder = declared.folder.clone();
            if carried {
                writer.carry(folder.clone());
            }
            let below = below_module();
            let wire = wire_module();
            let paths = paths_module();
            for (used, _) in self.design.imports(&folder).into_iter().flatten() {
                // The writer keeps these modules' names free itself.
                if used != below && used != wire && used != paths {
                    writer.take(&folder, used.name());
                }
            }
            // An outside crate's import may come later, so no node takes its name.
            for dep in self
                .surface
                .package(dir)
                .iter()
                .flat_map(|package| &package.elsewhere)
            {
                writer.take(&folder, outside_path(dep).name());
            }
            self.crates.insert(
                dir.clone(),
                Crate {
                    folder: folder.clone(),
                    declared: Some(false),
                },
            );
            return folder;
        }
        let package = self.surface.package(dir);
        let parent = match package
            .and_then(|package| package.workspace.as_ref())
            .cloned()
        {
            Some(workspace) => self.workspace_folder(&workspace, writer),
            None => FolderPath::top(),
        };
        if let Some(held) = self.crates.get(dir) {
            return held.folder.clone();
        }
        let wanted = package
            .and_then(|package| NameCase::Snake.of_word(&package.name))
            .or_else(|| NameCase::Snake.of_word(dir))
            .map_or_default(|ident| ident.to_string());
        let name = writer.fresh(&parent, &[wanted]);
        let folder = FolderPath::of(parent.names().iter().cloned().chain([name.clone()]));
        writer.hold_folder(&folder);
        self.crates.insert(
            dir.clone(),
            Crate {
                folder: folder.clone(),
                declared: None,
            },
        );
        let file = DesignPath::of(&folder, &name);
        let ties_only = [(self.ties_only, FieldValue::bool(true))];
        let home = self.design.files().home();
        writer.line(&file, self.krate.line(home, dir, &ties_only));
        for used in self.uses(dir, &folder, writer) {
            writer.line(&file, MadeLine::import(used));
        }
        folder
    }

    /// Notes that the lift adds to the crate folder of the package in `dir`,
    /// so a folder the design declares gains the `use` lines it lacks.
    pub(crate) fn receives(&mut self, dir: &RepoDir, writer: &mut Writer) {
        let folder = self.crate_folder(dir, writer);
        let Some(held) = self.crates.get_mut(dir) else {
            return;
        };
        if held.declared != Some(false) {
            return;
        }
        held.declared = Some(true);
        let imported: BTreeSet<FolderPath> = (self.design.imports(&folder).into_iter())
            .flat_map(BTreeMap::into_keys)
            .collect();
        let file = DesignPath::of(&folder, &folder.name());
        for used in self.uses(dir, &folder, writer) {
            if !imported.contains(&used) {
                writer.line(&file, MadeLine::import(used));
            }
        }
    }

    /// The folders of the crates the package in `dir` depends on, each with
    /// its crate line, the name each `use` of them brings into `folder`
    /// held there. A crate outside the repository has a folder only where a node names a
    /// type of it, which [`Layout::uses_outside`] imports.
    fn uses(&mut self, dir: &RepoDir, folder: &FolderPath, writer: &mut Writer) -> Vec<FolderPath> {
        let Some(package) = self.surface.package(dir) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (_, dep) in &package.by_path {
            if self.surface.package(dep).is_some() {
                out.push(self.crate_folder(dep, writer));
            }
        }
        // An outside crate's name is held now, so no node takes it before its import comes.
        let outside = package.elsewhere.iter().map(outside_path);
        for used in out.iter().cloned().chain(outside) {
            writer.take(folder, used.name());
        }
        out
    }

    /// Imports the folder of the outside crate `krate` into the crate folder of the package in
    /// `dir`, once, where that package depends on it.
    pub(crate) fn uses_outside(&mut self, dir: &RepoDir, krate: &CrateName, writer: &mut Writer) {
        let Some(package) = self.surface.package(dir) else {
            return;
        };
        if !package.elsewhere.iter().any(|dep| dep == krate)
            || !self.imported.insert((dir.clone(), krate.clone()))
        {
            return;
        }
        let folder = self.crate_folder(dir, writer);
        let used = outside_folder(krate, writer);
        let held = (self.design.imports(&folder).into_iter())
            .flat_map(BTreeMap::into_keys)
            .any(|imported| imported == used);
        if !held {
            let file = DesignPath::of(&folder, &folder.name());
            writer.line(&file, MadeLine::import(used));
        }
    }

    /// The folder of the workspace in `dir`, with its line naming every
    /// member public, each member with its crate line.
    fn workspace_folder(&mut self, dir: &RepoDir, writer: &mut Writer) -> FolderPath {
        if let Some(folder) = self.workspaces.get(dir) {
            return folder.clone();
        }
        if let Some(declared) = self.declared(dir, self.workspace) {
            let folder = declared.folder.clone();
            self.workspaces.insert(dir.clone(), folder.clone());
            return folder;
        }
        let top = FolderPath::top();
        let (folder, stem) = if dir.name().is_none() {
            (top, fair_base::fixed!(Name, "workspace"))
        } else {
            let wanted = NameCase::Snake
                .of_word(dir)
                .map_or_default(|ident| ident.to_string());
            let name = writer.fresh(&top, &[wanted]);
            (FolderPath::of([name.clone()]), name)
        };
        writer.hold_folder(&folder);
        self.workspaces.insert(dir.clone(), folder.clone());
        let mut public = Vec::new();
        let members = self.surface.members(dir).map(<[RepoDir]>::to_vec);
        for member in members.into_iter().flatten() {
            if self.surface.package(&member).is_none() {
                continue;
            }
            let member = self.crate_folder(&member, writer);
            if member.names().len() == folder.names().len() + 1
                && member.names().starts_with(folder.names())
            {
                public.push(member.name());
            }
        }
        public.sort();
        writer.line(
            &DesignPath::of(&folder, &stem),
            self.workspace.line(self.design.files().home(), dir, public),
        );
        folder
    }

    /// The deliverable of `kind` the design declares at `dir`.
    fn declared<F: Form<Ships = RepoDir>, R: Rule>(
        &self,
        dir: &RepoDir,
        kind: KindOf<'_, F, R>,
    ) -> Option<&'a Deliverable> {
        (self.design.deliverables().of(kind.decl()))
            .find(|one| one.ships() == dir)
            .map(|one| one.deliverable())
    }
}

/// The folder of the outside crate `krate`, a folder under `outside` of
/// the design's top, its file made where it has none.
pub(crate) fn outside_folder(krate: &CrateName, writer: &mut Writer) -> FolderPath {
    let folder = outside_path(krate);
    writer.hold_folder(&folder);
    writer.touch(&DesignPath::of(&folder, &folder.name()));
    folder
}

/// Where the folder of the outside crate `krate` is, made or not.
fn outside_path(krate: &CrateName) -> FolderPath {
    let name = NameCase::Snake
        .of_word(krate)
        .and_then(|ident| ident.to_design_name())
        .unwrap_or(fair_base::fixed!(Name, "unnamed"));
    FolderPath::of([fair_base::fixed!(Name, "outside"), name])
}

/// The file of `folder` that holds the nodes of the module of the source
/// file `path` of the package in `dir`: the crate's own for its root.
pub(crate) fn module_file(folder: &FolderPath, dir: &RepoDir, path: &RepoPath) -> DesignPath {
    let stem = module_of(dir, path)
        .snake_joined()
        .and_then(|ident| ident.to_design_name())
        .unwrap_or_else(|| folder.name());
    DesignPath::of(folder, &stem)
}

/// The candidates for the design's name of the Rust name `rust` of a kind
/// written in `case`: its snake form where the case gives `rust` back from
/// it, then `rust` itself, then each with `prefix` before it.
/// A node of the reach `reach` takes the snake form with `prefix` before it ahead of `rust` itself where the reach says so.
pub(crate) fn candidates(
    rust: &CodeIdent,
    case: NameCase,
    prefix: Option<&str>,
    reach: LiftReach,
) -> Vec<String> {
    let snake: Vec<String> = case
        .to_name(rust)
        .map(|name| name.to_string())
        .into_iter()
        .collect();
    let raw = vec![rust.to_string()];
    let prefixed = |names: &[String]| -> Vec<String> {
        prefix.map_or_else(Vec::new, |prefix| {
            names
                .iter()
                .map(|name| format!("{prefix}_{name}"))
                .collect()
        })
    };
    let mut out = snake.clone();
    if reach.names_by_module_first() {
        out.extend(prefixed(&snake));
        out.extend(raw.clone());
        out.extend(prefixed(&raw));
    } else {
        out.extend(raw.clone());
        out.extend(prefixed(&snake));
        out.extend(prefixed(&raw));
    }
    out.dedup();
    out
}
