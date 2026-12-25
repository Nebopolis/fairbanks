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
    match (a, b) {
        (None, None) => true,
        (Some(Held { tie: x, .. }), Some(Held { tie: y, .. })) => x == y,
        (_, _) => false,
    }
}

pub(super) fn move_part<T: Eq, S: Eq>(
    base: Option<&Held<T, S>>,
    ours: Option<&Held<T, S>>,
    theirs: Option<&Held<T, S>>,
) -> MovePart {
    match (base, ours, theirs) {
        (None, None, None) => MovePart::Stays,
        (None, o, t) if same_tie(o, t) => MovePart::AddedAlike,
        (None, _, _) => MovePart::AddedApart,
        (_, None, None) => MovePart::Left,
        (_, _, _) => MovePart::Stays,
    }
}

fn merge_row<T: Eq, S: Eq>(
    base: Option<&Held<T, S>>,
    ours: Option<&Held<T, S>>,
    theirs: Option<&Held<T, S>>,
) -> MergePick {
    match (base, ours, theirs) {
        (_, o, t) if o == t => MergePick::Ours,
        (b, o, _) if o == b => MergePick::Theirs,
        (b, _, t) if same_tie(t, b) => MergePick::Ours,
        (b, o, _) if same_tie(o, b) => MergePick::Theirs,
        (_, o, t) if same_tie(o, t) => MergePick::Ours,
        (_, _, _) => MergePick::Conflict,
    }
}

pub(super) fn merge_key<T: Eq, S: Eq>(
    base: Option<&Held<T, S>>,
    ours: Option<&Held<T, S>>,
    theirs: Option<&Held<T, S>>,
    group_moves: bool,
) -> MergePick {
    if group_moves && move_part(base, ours, theirs) != MovePart::Stays {
        MergePick::MoveConflict
    } else {
        merge_row(base, ours, theirs)
    }
}
