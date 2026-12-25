//! The merge decision for one key.

/// What one side holds at a key.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Held<T, S> {
    pub(super) tie: T,
    pub(super) stamp: S,
}

/// The part a key plays in a move.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MovePart {
    Stays,
    Left,
    AddedAlike,
    AddedApart,
}

/// The side a merge takes at a key, or how the sides conflict there.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MergePick {
    Ours,
    Theirs,
    Conflict,
    MoveConflict,
}

fn same_tie<T: Eq, S: Eq>(a: Option<&Held<T, S>>, b: Option<&Held<T, S>>) -> bool {
    todo!()
}

pub(super) fn move_part<T: Eq, S: Eq>(
    base: Option<&Held<T, S>>,
    ours: Option<&Held<T, S>>,
    theirs: Option<&Held<T, S>>,
) -> MovePart {
    todo!()
}

fn merge_row<T: Eq, S: Eq>(
    base: Option<&Held<T, S>>,
    ours: Option<&Held<T, S>>,
    theirs: Option<&Held<T, S>>,
) -> MergePick {
    todo!()
}

pub(super) fn merge_key<T: Eq, S: Eq>(
    base: Option<&Held<T, S>>,
    ours: Option<&Held<T, S>>,
    theirs: Option<&Held<T, S>>,
    group_moves: bool,
) -> MergePick {
    todo!()
}
