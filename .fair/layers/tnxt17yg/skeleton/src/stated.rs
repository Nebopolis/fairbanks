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
        todo!()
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
    todo!()
}

fn resolve_node(design: &Design, name: &str) -> Option<NodeKey> {
    todo!()
}

/// The row `tie` states, of the task's deliverable `over` over `design`, recorded as the worker's; or why it does not read so. Its node is read by name against `design` (falling back to `over`, then to the key it spells, when removing a tie), its place in the deliverable as its role writes one, the rest by the ties' one reader of a row, [`Tie::of`], and an added `tests` row's reason by the ties' one reader of it, [`Tie::test_statements`].
fn read_tie(
    tie: &StatedTie,
    over: &Over<'_>,
    design: &Design,
    adding: bool,
    roles: &RowRoles,
) -> Result<Tie, RowRefused> {
    todo!()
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
    todo!()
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

    struct StubLayer(LayerFacts);

    impl Layer for StubLayer {
        type Shape = ();
        type Form = CodeFolder;
        type Rule = Covering;

        fn facts(&self) -> &LayerFacts {
            todo!()
        }

        fn shape(
            &self,
            _: &Over<'_>,
            _: fair_lang::DeliverableOf<'_, CodeFolder, Covering>,
        ) -> Result<(), LayerError> {
            todo!()
        }

        fn units(&self, _: &Over<'_>, (): &(), _: &mut Units) {
            todo!()
        }

        fn steps(&self, _: Direction) -> Steps<'_, ()> {
            todo!()
        }

        fn brief(&self, task: &TaskOver<'_, ()>) -> Result<BriefText, LayerError> {
            todo!()
        }
    }

    fn test_opening() -> Opening {
        todo!()
    }

    fn setup_folder(opening: &Opening) -> fair_os::Scratch {
        todo!()
    }

    fn setup_folder_with(opening: &Opening, fair: &str) -> fair_os::Scratch {
        todo!()
    }

    fn folder_files() -> MemoryFiles {
        todo!()
    }

    fn stated_tie(place: &str) -> StatedTie {
        todo!()
    }

    #[test]
    fn folder_refusal_names_in_deliverable_path_not_repo_top() {
        todo!()
    }

    #[test]
    fn remove_row_naming_folder_is_read_not_refused() {
        todo!()
    }

    #[test]
    fn tied_row_validates_file_and_item_existence() {
        todo!()
    }

    #[test]
    fn a_row_of_a_layer_that_keeps_a_copy_names_an_item_of_the_copy() {
        todo!()
    }

    #[test]
    fn added_row_resolves_against_post_edit_design_and_removed_row_falls_back_to_pre_edit() {
        todo!()
    }

    #[test]
    fn refuses_freeform_reason_on_carries_and_places_rows() {
        todo!()
    }
}
