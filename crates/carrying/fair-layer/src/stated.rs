use fair_base::{Cell, Files, InDeliverable, NamedPath, NodeKey, RepoDir};
use fair_lang::Design;
use fair_project::{StatedTie, StatedTies};
use fair_ties::{CodeRole, LinkFault, Place, Recorder, Tie, TieRole};

use crate::{LayerError, Over, RowRoles, StatedRow};

/// The node cell of a row that ties no node: code that carries nothing.
const NO_NODE: &str = ".";

/// A row its worker adds with a result as the worker writes it, before the one reader of a worker's rows reads it: its cells, which a layer reads in [`crate::Layer::refuses_first`].
#[derive(Clone, Copy, Debug)]
pub struct StatedCells<'a> {
    /// The node it names.
    pub node: &'a Cell,
    /// Its role.
    pub role: TieRole,
    /// The place it names, where it names one.
    pub place: Option<&'a Cell>,
    /// The item it names, where it names one.
    pub item: Option<&'a Cell>,
}

impl<'a> StatedCells<'a> {
    /// The cells of `tie`.
    pub(crate) fn of(tie: &'a StatedTie) -> Self {
        StatedCells {
            node: &tie.node,
            role: tie.role,
            place: tie.place.as_ref(),
            item: tie.item.as_ref(),
        }
    }
}

/// Why a worker's row does not read, worded for the worker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RowRefused {
    /// The row names a file, and the task's deliverable is one file.
    OneFile { node: Cell, file: InDeliverable },
    /// The row names a folder of the task's files.
    Folder { node: Cell, dir: InDeliverable },
    /// The row names a file the task's deliverable does not hold.
    NoFile { node: Cell, file: InDeliverable },
    /// The row names an item its file does not declare.
    NoItem {
        node: Cell,
        file: InDeliverable,
        item: Cell,
    },
    /// The row's role is one the task may not state.
    Role { node: Cell, role: TieRole },
    /// The row states a free-form `reason` on a role that does not allow one.
    UnexpectedReason { node: Cell, role: TieRole },
    /// The row's node cell names no node of the design.
    NoNode(Cell),
    /// The row's place is no place in the task's deliverable.
    NoPlace { node: Cell, place: Cell },
    /// The row does not read as a row of the ties.
    Unread { node: Cell, why: LinkFault },
    /// The `tests` row's reason does not read by the ties' one reader of it.
    TestReason {
        node: Cell,
        test: Cell,
        why: fair_ties::UnreadNames,
    },
}

// The worker's words of each refused row.
fair_base::words!(RowRefused: fair_lang::FindingCites {
    RowRefused::OneFile { node, file } => [
        "The row of ", text(node), " names the file `", text(file),
        "`, and your task's deliverable is one file, which holds no files to tie.",
    ],
    RowRefused::Folder { node, dir } => [
        "The row of ", text(node), " names the folder `", text(dir), "`. Name a file in it.",
    ],
    RowRefused::NoFile { node, file } => [
        "The row of ", text(node), " names `", text(file),
        "`, which is no file under your deliverable's folder. Use a path relative to the deliverable's folder, or role `none` if no file here carries the node.",
    ],
    RowRefused::NoItem { node, file, item } => [
        "The row of ", text(node), " names item `", text(item), "` in `", text(file),
        "`, which the file does not declare. Name an item the file declares (using `::` for Rust associated items), or omit `item` for a whole non-code file.",
    ],
    RowRefused::Role { node, role } => [
        "The row of ", text(node), " names the role `", text(role),
        "`, and your task may not state rows of that role.",
    ],
    RowRefused::UnexpectedReason { node, role } => [
        "The row of ", text(node), " states a `reason` on role `", text(role),
        "`. Omit `reason` on `carries` and `places` rows (`reason` is only for `tests` tags and `none` rows).",
    ],
    RowRefused::NoNode(name) => ["`", text(name), "` is no node of the design."],
    RowRefused::NoPlace { node, place } => [
        "The row of ", text(node), " names `", text(place), "`, which is no place in your task's deliverable.",
    ],
    RowRefused::Unread { node, why } => [
        "The row of ", text(node), " does not read: ", then(fair_base::OwnWords::words(why)), ".",
    ],
    RowRefused::TestReason { node, test, why } => [
        "The `tests` row of ", text(node), " to `", text(test), "`: ", text(why), ".",
    ],
});

/// Each row of `ties` read against the task's deliverable `over`, which ships `folder` or one file, and the result's `design` and `files`, its role one the worker of a layer whose roles are `roles` may state ([`RowRoles::may_state`]) and its file no folder of `files`, its item one its file declares under `copy`, the layer's own copy of the deliverable where it keeps one, else under `folder`: the rows added, then the rows that no longer hold; or each row refused. Added rows resolve node names against `design` so a carry-back edit that adds a new declaration can tie to it in the same commit; removed rows also fall back to `over`'s pre-edit design so removed declarations can be untied. The one reading of a worker's rows.
///
/// # Errors
/// `files` do not read.
pub(crate) fn read(
    ties: &StatedTies,
    over: &Over<'_>,
    design: &Design,
    folder: Option<&RepoDir>,
    copy: Option<&RepoDir>,
    roles: &RowRoles,
    files: &dyn Files,
) -> Result<Result<Vec<StatedRow>, Vec<RowRefused>>, LayerError> {
    let mut rows = Vec::new();
    let mut refused = Vec::new();
    let stated = (ties
        .add
        .iter()
        .map(|tie| (tie, true, StatedRow::holds as fn(Tie, usize) -> StatedRow)))
    .chain(
        ties.remove
            .iter()
            .map(|tie| (tie, false, StatedRow::gone as fn(Tie, usize) -> StatedRow)),
    );
    for (at, (tie, adding, made)) in stated.enumerate() {
        match read_tie(tie, over, design, adding, roles) {
            Ok(read) => {
                if let Some(file) = read.file() {
                    let target_folder = if file.deliverable == over.deliverable().key {
                        folder.cloned()
                    } else {
                        design
                            .deliverables()
                            .get(&file.deliverable)
                            .and_then(|d| match d.entry() {
                                fair_base::RepoEntry::Dir(dir) => Some(dir),
                                fair_base::RepoEntry::File(_) => None,
                            })
                    };
                    let Some(target_folder) = target_folder else {
                        refused.push(RowRefused::OneFile {
                            node: tie.node.clone(),
                            file: file.path.clone(),
                        });
                        continue;
                    };
                    if adding {
                        let base_folder = if file.deliverable == over.deliverable().key {
                            copy.unwrap_or(&target_folder)
                        } else {
                            &target_folder
                        };
                        let repo_path = file.path.under(base_folder);
                        let path = NamedPath::from(repo_path.clone());
                        if path.is_dir(files)? {
                            refused.push(RowRefused::Folder {
                                node: tie.node.clone(),
                                dir: file.path.clone(),
                            });
                            continue;
                        }
                        if TieRole::TIED.contains(&read.role()) {
                            match over.reading().read_in(&repo_path, files) {
                                Ok(None) => {
                                    refused.push(RowRefused::NoFile {
                                        node: tie.node.clone(),
                                        file: file.path.clone(),
                                    });
                                    continue;
                                }
                                Ok(Some(read_file)) => {
                                    if let Some(item) = read.item()
                                        && read_file.find(item).is_none()
                                    {
                                        refused.push(RowRefused::NoItem {
                                            node: tie.node.clone(),
                                            file: file.path.clone(),
                                            item: item.clone(),
                                        });
                                        continue;
                                    }
                                }
                                Err(why) if why.file().is_some() => {
                                    refused.push(RowRefused::NoFile {
                                        node: tie.node.clone(),
                                        file: file.path.clone(),
                                    });
                                    continue;
                                }
                                Err(why) => return Err(why.into()),
                            }
                        }
                    }
                }
                rows.push(made(read, at));
            }
            Err(why) => refused.push(why),
        }
    }
    Ok(if refused.is_empty() {
        Ok(rows)
    } else {
        Err(refused)
    })
}

fn resolve_node(design: &Design, name: &str) -> Option<NodeKey> {
    let parsed: fair_lang::NodeName = name.parse().ok()?;
    design.resolve(&parsed).ok()
}

/// The row `tie` states, of the task's deliverable `over` over `design`, recorded as the worker's; or why it does not read so. Its node is read by name against `design` (falling back to `over`, then to the key it spells, when removing a tie), its place in the deliverable as its role writes one, the rest by the ties' one reader of a row, [`Tie::of`], and an added `tests` row's reason by the ties' one reader of it, [`Tie::test_statements`].
fn read_tie(
    tie: &StatedTie,
    over: &Over<'_>,
    design: &Design,
    adding: bool,
    roles: &RowRoles,
) -> Result<Tie, RowRefused> {
    if !roles.may_state(tie.role) {
        return Err(RowRefused::Role {
            node: tie.node.clone(),
            role: tie.role,
        });
    }
    if adding
        && tie.reason.is_some()
        && (tie.role == TieRole::code(CodeRole::CARRIES)
            || tie.role == TieRole::code(CodeRole::PLACES))
    {
        return Err(RowRefused::UnexpectedReason {
            node: tie.node.clone(),
            role: tie.role,
        });
    }
    let node = match tie.node.as_str() {
        NO_NODE => None,
        name => {
            let gone = || {
                let key = name.strip_prefix(NodeKey::MARK).unwrap_or(name);
                resolve_node(over.design(), name).or_else(|| key.parse().ok())
            };
            let resolved = resolve_node(design, name).or_else(|| (!adding).then(gone).flatten());
            Some(resolved.ok_or_else(|| RowRefused::NoNode(tie.node.clone()))?)
        }
    };
    let target = match tie.place.as_ref() {
        Some(place) => {
            if let Some((deliv, rel)) =
                resolve_cross_deliverable_test_place(tie.role, place, over, design)
            {
                Some((deliv, Some(Place::File(rel))))
            } else {
                let read = Place::in_role(tie.role, place).ok_or_else(|| RowRefused::NoPlace {
                    node: tie.node.clone(),
                    place: place.clone(),
                })?;
                Some((over.deliverable().key, Some(read)))
            }
        }
        // A node's row of no code speaks for the task's deliverable, which the host names.
        None if node.is_some() && tie.role == TieRole::NONE => Some((over.deliverable().key, None)),
        None => None,
    };
    let read = Tie::of(
        node,
        tie.role,
        target,
        tie.item.clone(),
        Recorder::Worker,
        tie.reason.clone(),
    )
    .map_err(|why| RowRefused::Unread {
        node: tie.node.clone(),
        why,
    })?;
    if adding && let Err(why) = read.test_statements() {
        return Err(RowRefused::TestReason {
            node: tie.node.clone(),
            test: (tie.item.as_ref().or(tie.place.as_ref()))
                .cloned()
                .unwrap_or_else(|| tie.node.clone()),
            why,
        });
    }
    Ok(read)
}

/// When a non-code deliverable (such as `deliver.verify`) states a `tests` tie naming a repo-relative
/// path under a `deliver.code` crate (e.g. `crates/code/fair-ties/tests/ties.rs` or
/// `crates/code/fair-ties/src/follow.rs`), resolves it to `(code_deliverable_key, in_deliverable)`.
fn resolve_cross_deliverable_test_place(
    role: TieRole,
    place: &Cell,
    over: &Over<'_>,
    design: &Design,
) -> Option<(NodeKey, InDeliverable)> {
    if role != TieRole::code(CodeRole::TESTS) {
        return None;
    }
    let repo_path: fair_base::RepoPath = place.as_str().parse().ok()?;
    let code_kind = fair_base::fixed!(fair_lang::KindName, "code");
    let mut best: Option<(usize, NodeKey, InDeliverable)> = None;
    for deliv in design.deliverables().iter() {
        if deliv.kind != code_kind || deliv.key == over.deliverable().key {
            continue;
        }
        let fair_base::RepoEntry::Dir(dir) = deliv.entry() else {
            continue;
        };
        let Some(rel) = InDeliverable::within(&dir, &repo_path) else {
            continue;
        };
        let depth = dir.to_string().len();
        if best.as_ref().is_none_or(|(d, _, _)| depth > *d) {
            best = Some((depth, deliv.key, rel));
        }
    }
    best.map(|(_, key, rel)| (key, rel))
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use fair_base::{
        DesignFile, DesignPath, FileWrites, FilesWrite as _, InDeliverable, MemoryFiles, Name,
        RepoDir, RepoPath,
    };
    use fair_form::Whole;
    use fair_lang::{CodeFolder, Covering, Design, DesignFiles, KindDecl, KindName, LayerName};
    use fair_os::WholeFile as _;
    use fair_project::{Folder, GitCaller, Identity, Opening, StatedTie, StatedTies};
    use fair_ties::{CodeRole, TieRole};

    use super::{RowRefused, read};
    use crate::engine::sealed::CheckRuns;
    use crate::engine::{InUse, LayerOf};
    use crate::{
        BriefText, Direction, Layer, LayerError, LayerFacts, Over, RowRoles, Steps, TargetKind,
        TaskOver, Units,
    };

    static CRATE: KindDecl<CodeFolder, Covering> = KindDecl {
        name: fair_base::fixed!(KindName, "code"),
        about: "a crate",
        fields: &[],
        scope: Covering,
        form: CodeFolder,
        codes: &[],
    };

    /// Checks run in this process's own environment, each as a process of this machine.
    const PLAIN: CheckRuns<'static> = CheckRuns {
        env: &[],
        runner: &fair_os::Processes,
    };

    struct StubLayer(LayerFacts);

    impl Layer for StubLayer {
        type Shape = ();
        type Form = CodeFolder;
        type Rule = Covering;

        fn facts(&self) -> &LayerFacts {
            &self.0
        }

        fn shape(
            &self,
            _: &Over<'_>,
            _: fair_lang::DeliverableOf<'_, CodeFolder, Covering>,
        ) -> Result<(), LayerError> {
            Ok(())
        }

        fn units(&self, _: &Over<'_>, (): &(), _: &mut Units) {}

        fn steps(&self, _: Direction) -> Steps<'_, ()> {
            Steps::none()
        }

        fn brief(&self, task: &TaskOver<'_, ()>) -> Result<BriefText, LayerError> {
            Ok(task.new_brief())
        }
    }

    fn test_opening() -> Opening {
        let mut facts = LayerFacts::new(fair_base::fixed!(LayerName, "bodies"));
        facts.rows.states = TieRole::TIED.into();
        facts.rows.judges = TieRole::TIED.into();
        let layer: Box<dyn LayerOf<CodeFolder, Covering>> = Box::new(StubLayer(facts));
        let kind = TargetKind {
            decl: &CRATE,
            layers: vec![layer],
            rows: Vec::new(),
            indexer: None,
            kept: fair_base::fixed!(Name, "code"),
        }
        .into_any();
        let in_use = InUse::new(vec![kind], Vec::new(), &[], &[]).expect("kinds read");
        let caller = GitCaller {
            mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_STATED_TEST"),
            identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_mins(1),
        };
        Opening::over(in_use.language().clone(), caller).expect("std loads")
    }

    fn setup_folder(opening: &Opening) -> fair_os::Scratch {
        setup_folder_with(
            opening,
            "# fair\nvia deliver.code { path = \"../crates/pkg\" }\nfn ping(x: int) → int = x\n",
        )
    }

    fn setup_folder_with(opening: &Opening, fair: &str) -> fair_os::Scratch {
        let dir = fair_os::Scratch::new().expect("scratch");
        let design_dir = dir.path().join("design");
        fair_os::Disk::make_dir(&design_dir.join("meta")).expect("meta dir");
        Path::new(&design_dir.join("pub.fair"))
            .write_whole(&Whole(fair.to_owned()))
            .expect("write pub.fair");
        let path: DesignPath = "pub.fair".parse().expect("design path");
        let sources: DesignFiles = [(
            DesignFile::fair(path),
            <fair_lang::DesignText as fair_form::Format>::read_bytes(fair.as_bytes())
                .expect("design text"),
        )]
        .into_iter()
        .collect();
        let minted = Design::load(opening.std(), sources)
            .minted(None)
            .expect("mint");
        let ids = minted
            .files()
            .get(&fair_base::TextFile::Ids)
            .cloned()
            .flatten()
            .expect("ids");
        Path::new(&design_dir.join("meta/ids.tsv"))
            .write_whole(&ids)
            .expect("write ids");
        dir
    }

    fn folder_files() -> MemoryFiles {
        let mut writes = FileWrites::new();
        writes
            .write(
                "crates/pkg/src/mod.rs".parse::<RepoPath>().expect("path"),
                &Whole("pub fn ping() {}\n".to_owned()),
            )
            .expect("write");
        MemoryFiles::new().write_files(&writes).expect("files")
    }

    fn stated_tie(place: &str) -> StatedTie {
        StatedTie {
            node: "ping".parse().expect("cell"),
            role: TieRole::code(CodeRole::CARRIES),
            place: place.parse().ok(),
            item: None,
            reason: None,
        }
    }

    #[test]
    fn folder_refusal_names_in_deliverable_path_not_repo_top() {
        let opening = test_opening();
        let dir = setup_folder(&opening);
        let folder = Folder::read(&dir.path().join("design"), &opening).expect("folder");
        let at = folder.at().expect("at");
        let deliverable = at.design().deliverables().iter().next().expect("crate");
        let kept = RepoDir::named(".fair/code/pkg").expect("dir");
        let over = Over::new(&at, deliverable, &kept, &kept, crate::Found::none(), PLAIN);
        let crate_dir = RepoDir::named("crates/pkg").expect("crate dir");
        let allowed: std::collections::BTreeSet<TieRole> = [
            TieRole::code(CodeRole::CARRIES),
            TieRole::code(CodeRole::PLACES),
            TieRole::code(CodeRole::TESTS),
        ]
        .into_iter()
        .collect();
        let roles = RowRoles {
            judges: allowed.clone(),
            states: allowed,
            ..Default::default()
        };
        let files = folder_files();
        let ties = StatedTies {
            add: vec![stated_tie("src")],
            remove: Vec::new(),
        };
        let result = read(
            &ties,
            &over,
            at.design(),
            Some(&crate_dir),
            None,
            &roles,
            &files,
        )
        .expect("reads");
        let Err(refused) = result else {
            panic!("expected folder refusal");
        };
        assert_eq!(
            refused,
            vec![RowRefused::Folder {
                node: "ping".parse().expect("cell"),
                dir: "src".parse::<InDeliverable>().expect("in deliverable"),
            }]
        );
        let text = fair_base::Plainly(&refused[0]).to_string();
        assert!(text.contains("`src`"), "{text}");
        assert!(!text.contains("crates/pkg"), "{text}");
    }

    #[test]
    fn remove_row_naming_folder_is_read_not_refused() {
        let opening = test_opening();
        let dir = setup_folder(&opening);
        let folder = Folder::read(&dir.path().join("design"), &opening).expect("folder");
        let at = folder.at().expect("at");
        let deliverable = at.design().deliverables().iter().next().expect("crate");
        let kept = RepoDir::named(".fair/code/pkg").expect("dir");
        let over = Over::new(&at, deliverable, &kept, &kept, crate::Found::none(), PLAIN);
        let crate_dir = RepoDir::named("crates/pkg").expect("crate dir");
        let allowed: std::collections::BTreeSet<TieRole> = [
            TieRole::code(CodeRole::CARRIES),
            TieRole::code(CodeRole::PLACES),
            TieRole::code(CodeRole::TESTS),
        ]
        .into_iter()
        .collect();
        let roles = RowRoles {
            judges: allowed.clone(),
            states: allowed,
            ..Default::default()
        };
        let files = folder_files();
        let ties = StatedTies {
            add: Vec::new(),
            remove: vec![stated_tie("src")],
        };
        let result = read(
            &ties,
            &over,
            at.design(),
            Some(&crate_dir),
            None,
            &roles,
            &files,
        )
        .expect("reads");
        let Ok(rows) = result else {
            panic!("expected remove row naming a folder to be read: {result:?}");
        };
        assert_eq!(rows.len(), 1);
        assert!(rows[0].removes());
        assert_eq!(
            rows[0].tie().file().map(|file| file.path.to_string()),
            Some("src".to_owned())
        );
    }

    #[test]
    fn tied_row_validates_file_and_item_existence() {
        let opening = test_opening();
        let dir = setup_folder(&opening);
        let folder = Folder::read(&dir.path().join("design"), &opening).expect("folder");
        let at = folder.at().expect("at");
        let deliverable = at.design().deliverables().iter().next().expect("crate");
        let kept = RepoDir::named(".fair/code/pkg").expect("dir");
        let over = Over::new(&at, deliverable, &kept, &kept, crate::Found::none(), PLAIN);
        let crate_dir = RepoDir::named("crates/pkg").expect("crate dir");
        let allowed: std::collections::BTreeSet<TieRole> = [
            TieRole::code(CodeRole::CARRIES),
            TieRole::code(CodeRole::PLACES),
            TieRole::code(CodeRole::TESTS),
        ]
        .into_iter()
        .collect();
        let roles = RowRoles {
            judges: allowed.clone(),
            states: allowed,
            ..Default::default()
        };
        let files = folder_files();

        // Missing file (e.g. repo-relative path prefixed with crate folder) is refused.
        let missing_file = StatedTies {
            add: vec![stated_tie("crates/pkg/src/mod.rs")],
            remove: Vec::new(),
        };
        let Err(refused) = read(
            &missing_file,
            &over,
            at.design(),
            Some(&crate_dir),
            None,
            &roles,
            &files,
        )
        .expect("reads") else {
            panic!("expected NoFile refusal");
        };
        assert_eq!(
            refused,
            vec![RowRefused::NoFile {
                node: "ping".parse().expect("cell"),
                file: "crates/pkg/src/mod.rs"
                    .parse::<InDeliverable>()
                    .expect("in deliverable"),
            }]
        );

        // Missing item in an existing file is refused.
        let mut missing_item_tie = stated_tie("src/mod.rs");
        missing_item_tie.item = Some("nonexistent".parse().expect("cell"));
        let missing_item = StatedTies {
            add: vec![missing_item_tie],
            remove: Vec::new(),
        };
        let Err(refused) = read(
            &missing_item,
            &over,
            at.design(),
            Some(&crate_dir),
            None,
            &roles,
            &files,
        )
        .expect("reads") else {
            panic!("expected NoItem refusal");
        };
        assert_eq!(
            refused,
            vec![RowRefused::NoItem {
                node: "ping".parse().expect("cell"),
                file: "src/mod.rs"
                    .parse::<InDeliverable>()
                    .expect("in deliverable"),
                item: "nonexistent".parse().expect("cell"),
            }]
        );

        // Existing file and item are accepted.
        let mut valid_tie = stated_tie("src/mod.rs");
        valid_tie.item = Some("ping".parse().expect("cell"));
        let valid = StatedTies {
            add: vec![valid_tie],
            remove: Vec::new(),
        };
        let Ok(rows) = read(
            &valid,
            &over,
            at.design(),
            Some(&crate_dir),
            None,
            &roles,
            &files,
        )
        .expect("reads") else {
            panic!("expected valid tie to be accepted");
        };
        assert_eq!(rows.len(), 1);
    }

    #[test]
    fn a_row_of_a_layer_that_keeps_a_copy_names_an_item_of_the_copy() {
        let opening = test_opening();
        let dir = setup_folder(&opening);
        let folder = Folder::read(&dir.path().join("design"), &opening).expect("folder");
        let at = folder.at().expect("at");
        let deliverable = at.design().deliverables().iter().next().expect("crate");
        let kept = RepoDir::named(".fair/code/pkg").expect("dir");
        let over = Over::new(&at, deliverable, &kept, &kept, crate::Found::none(), PLAIN);
        let crate_dir = RepoDir::named("crates/pkg").expect("crate dir");
        let roles = RowRoles {
            writes: TieRole::TIED.into(),
            states: TieRole::TIED.into(),
            ..Default::default()
        };
        let mut writes = FileWrites::new();
        for (path, text) in [
            ("crates/pkg/src/mod.rs", "pub fn ping() {}\n"),
            (".fair/code/pkg/src/mod.rs", "pub fn pong() {}\n"),
        ] {
            writes
                .write(
                    path.parse::<RepoPath>().expect("path"),
                    &Whole(text.to_owned()),
                )
                .expect("write");
        }
        let files = MemoryFiles::new().write_files(&writes).expect("files");
        let stating = |item: &str| {
            let mut tie = stated_tie("src/mod.rs");
            tie.item = Some(item.parse().expect("cell"));
            StatedTies {
                add: vec![tie],
                remove: Vec::new(),
            }
        };

        let in_copy = read(
            &stating("pong"),
            &over,
            at.design(),
            Some(&crate_dir),
            Some(&kept),
            &roles,
            &files,
        )
        .expect("reads");
        assert!(matches!(in_copy, Ok(rows) if rows.len() == 1));
        let in_code_alone = read(
            &stating("ping"),
            &over,
            at.design(),
            Some(&crate_dir),
            Some(&kept),
            &roles,
            &files,
        )
        .expect("reads");
        assert!(
            matches!(&in_code_alone, Err(refused) if matches!(refused.as_slice(), [RowRefused::NoItem { .. }])),
            "{in_code_alone:?}"
        );
    }

    #[test]
    fn added_row_resolves_against_post_edit_design_and_removed_row_falls_back_to_pre_edit() {
        let opening = test_opening();
        let pre_dir = setup_folder(&opening);
        let pre_folder = Folder::read(&pre_dir.path().join("design"), &opening).expect("folder");
        let pre_at = pre_folder.at().expect("at");

        // Post-edit design removes `ping` and adds `pong`.
        let post_dir = setup_folder_with(
            &opening,
            "# fair\nvia deliver.code { path = \"../crates/pkg\" }\nfn pong(x: int) → int = x\n",
        );
        let post_folder =
            Folder::read(&post_dir.path().join("design"), &opening).expect("post folder");
        let post_at = post_folder.at().expect("post at");

        let deliverable = pre_at.design().deliverables().iter().next().expect("crate");
        let kept = RepoDir::named(".fair/code/pkg").expect("dir");
        let over = Over::new(
            &pre_at,
            deliverable,
            &kept,
            &kept,
            crate::Found::none(),
            PLAIN,
        );
        let crate_dir = RepoDir::named("crates/pkg").expect("crate dir");
        let allowed: std::collections::BTreeSet<TieRole> = [
            TieRole::code(CodeRole::CARRIES),
            TieRole::code(CodeRole::PLACES),
            TieRole::code(CodeRole::TESTS),
        ]
        .into_iter()
        .collect();
        let roles = RowRoles {
            judges: allowed.clone(),
            states: allowed,
            ..Default::default()
        };
        let mut writes = FileWrites::new();
        writes
            .write(
                "crates/pkg/src/mod.rs".parse::<RepoPath>().expect("path"),
                &Whole("pub fn pong() {}\n".to_owned()),
            )
            .expect("write");
        let files = MemoryFiles::new().write_files(&writes).expect("files");

        let add_new = StatedTie {
            node: "pong".parse().expect("cell"),
            role: TieRole::code(CodeRole::CARRIES),
            place: Some("src/mod.rs".parse().expect("place")),
            item: Some("pong".parse().expect("item")),
            reason: None,
        };
        let remove_old = StatedTie {
            node: "ping".parse().expect("cell"),
            role: TieRole::code(CodeRole::CARRIES),
            place: Some("src/mod.rs".parse().expect("place")),
            item: Some("ping".parse().expect("item")),
            reason: None,
        };
        // A node neither design holds, by its key.
        let remove_gone = StatedTie {
            node: "3nnt78dk".parse().expect("cell"),
            ..remove_old.clone()
        };
        let ties = StatedTies {
            add: vec![add_new],
            remove: vec![remove_old, remove_gone],
        };

        let Ok(rows) = read(
            &ties,
            &over,
            post_at.design(),
            Some(&crate_dir),
            None,
            &roles,
            &files,
        )
        .expect("reads") else {
            panic!("expected new add tie and deleted remove tie to resolve");
        };
        assert_eq!(rows.len(), 3);
        assert!(!rows[0].removes());
        assert_eq!(
            rows[0].node(),
            Some(
                post_at
                    .design()
                    .resolve(&"pong".parse().expect("name"))
                    .expect("pong key")
            )
        );
        assert!(rows[1].removes());
        assert_eq!(
            rows[1].node(),
            Some(
                pre_at
                    .design()
                    .resolve(&"ping".parse().expect("name"))
                    .expect("ping key")
            )
        );
        assert!(rows[2].removes());
        assert_eq!(rows[2].node(), Some("3nnt78dk".parse().expect("key")));
    }

    #[test]
    fn refuses_freeform_reason_on_carries_and_places_rows() {
        let opening = test_opening();
        let dir = setup_folder_with(
            &opening,
            "# fair\nvia deliver.code { path = \"../crates/pkg\" }\nfn ping(x: int) → int = x\n",
        );
        let folder = Folder::read(&dir.path().join("design"), &opening).expect("folder");
        let at = folder.at().expect("at");
        let deliverable = at.design().deliverables().iter().next().expect("crate");
        let kept = RepoDir::named(".fair/code/pkg").expect("dir");
        let over = Over::new(&at, deliverable, &kept, &kept, crate::Found::none(), PLAIN);
        let crate_dir = RepoDir::named("crates/pkg").expect("crate dir");
        let allowed: std::collections::BTreeSet<TieRole> = [
            TieRole::code(CodeRole::CARRIES),
            TieRole::code(CodeRole::PLACES),
            TieRole::code(CodeRole::TESTS),
        ]
        .into_iter()
        .collect();
        let roles = RowRoles {
            judges: allowed.clone(),
            states: allowed,
            ..Default::default()
        };
        let mut writes = FileWrites::new();
        writes
            .write(
                "crates/pkg/src/lib.rs".parse::<RepoPath>().expect("path"),
                &Whole("pub fn ping() {}\n".to_owned()),
            )
            .expect("write");
        let files = MemoryFiles::new().write_files(&writes).expect("files");

        let check = |role: TieRole, item: Option<&str>, reason: &str| {
            let ties = StatedTies {
                add: vec![StatedTie {
                    node: "ping".parse().expect("cell"),
                    role,
                    place: Some("src/lib.rs".parse().expect("place")),
                    item: item.map(|s| s.parse().expect("item")),
                    reason: Some(reason.parse().expect("cell")),
                }],
                remove: Vec::new(),
            };
            read(
                &ties,
                &over,
                at.design(),
                Some(&crate_dir),
                None,
                &roles,
                &files,
            )
            .expect("reads")
        };

        let carries = TieRole::code(CodeRole::CARRIES);
        assert!(matches!(
            check(carries, Some("ping"), "prose note"),
            Err(ref r) if matches!(r.as_slice(), [RowRefused::UnexpectedReason { role, .. }] if *role == carries)
        ));
        let places = TieRole::code(CodeRole::PLACES);
        assert!(matches!(
            check(places, None, "prose note"),
            Err(ref r) if matches!(r.as_slice(), [RowRefused::UnexpectedReason { role, .. }] if *role == places)
        ));
        assert!(
            check(
                TieRole::code(CodeRole::TESTS),
                Some("ping"),
                "corner_case: identity"
            )
            .is_ok(),
            "tests row with tagged reason must be accepted"
        );
        assert!(
            matches!(
                check(TieRole::code(CodeRole::TESTS), Some("ping"), "Checks the identity."),
                Err(ref r) if matches!(r.as_slice(), [RowRefused::TestReason { .. }])
            ),
            "a tests row whose reason has no tag is refused, whichever layer states it"
        );
    }
}
