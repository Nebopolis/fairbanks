//! What the code target states of each kind of design node: whether a
//! crate's module carries a node of the kind, and which item answers it by
//! name, which the linker ties for certain.

use std::fmt;

use fair_base::Has;
use fair_code::{CasedKinds, CodeIdent, ItemKind};
use fair_lang::{Design, NodePart, PartKind, part_kind};
use fair_ties::CodeRole;

/// The Rust item name an answering item matches: either an unqualified identifier
/// (for top-level nodes) or a qualified `Type::method` symbol (for inherent `op`s
/// declared directly inside a `record`, `enum`, or `type`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AnswerName {
    Ident(CodeIdent),
    Symbol(String),
}

impl fmt::Display for AnswerName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AnswerName::Ident(ident) => fmt::Display::fmt(ident, f),
            AnswerName::Symbol(sym) => f.write_str(sym),
        }
    }
}

/// The item that answers a node of some kind by name: the kinds of item it may be, which share the case Rust writes its name in, and the role of its row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Answer {
    /// The kinds of item, with the case of their names.
    kinds: CasedKinds,
    /// What the item does for the node.
    role: CodeRole,
}

/// The code target's row of facts of one kind of node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PartFacts {
    /// A crate's module carries a node of the kind that sits under no other, so the module map places it.
    placed: bool,
    /// A top-level node of the kind governs the modules carrying the nodes it reads rather than being placed independently.
    governs: bool,
    /// An untied governing node of the kind must reach at least one placed module in a carried crate.
    must_reach: bool,
    /// The item that answers a node of the kind sitting under no other, by name.
    answer: Option<Answer>,
}

const TYPES: &[ItemKind] = &[
    ItemKind::STRUCT,
    ItemKind::UNION,
    ItemKind::ENUM,
    ItemKind::TYPE_ALIAS,
];
const TYPE_KINDS: CasedKinds = fair_base::fixed!(CasedKinds, TYPES);
const METHOD_KINDS: CasedKinds = fair_base::fixed!(CasedKinds, &[ItemKind::METHOD]);
const FUNCTIONS: &[ItemKind] = &[ItemKind::FUNCTION, ItemKind::METHOD];
const CONSTANTS: &[ItemKind] = &[ItemKind::CONST, ItemKind::STATIC];
const TESTS: &[ItemKind] = &[ItemKind::TEST];

/// One row per kind of node, each column a field of [`PartFacts`]; the answer is `-`, or its kinds and role.
macro_rules! carried {
    (@answer -) => { None };
    (@answer ($kinds:expr, $role:ident)) => {
        Some(Answer { kinds: fair_base::fixed!(CasedKinds, $kinds), role: CodeRole::$role })
    };
    ($($kind:ident: $placed:literal, $governs:literal, $must_reach:literal, $answer:tt;)*) => {$(
        impl Has<PartFacts> for part_kind::$kind {
            const FACTS: PartFacts = PartFacts {
                placed: $placed,
                governs: $governs,
                must_reach: $must_reach,
                answer: carried!(@answer $answer),
            };
        }
    )*};
}

carried! {
    Section: false, false, false, -;
    Record: true, false, false, (TYPES, CARRIES);
    Enum: true, false, false, (&[ItemKind::ENUM], CARRIES);
    Type: true, false, false, (TYPES, CARRIES);
    Unit: true, false, false, -;
    Const: true, false, false, (CONSTANTS, CARRIES);
    Var: true, false, false, -;
    Fn: true, false, false, (FUNCTIONS, CARRIES);
    Effect: true, false, false, (FUNCTIONS, CARRIES);
    Machine: false, true, false, -;
    Transition: true, false, false, -;
    Case: true, false, false, -;
    Rule: false, true, true, (TESTS, TESTS);
    Interface: true, false, false, (&[ItemKind::TRAIT], CARRIES);
    Op: true, false, false, -;
    Provision: true, false, false, -;
    Provided: true, false, false, -;
    Component: false, false, false, -;
    Flow: false, false, false, -;
    Via: false, false, false, -;
}

/// Whether `node` is a non-`pub` top-level `.fair` helper that governs the modules carrying the
/// declarations that reference it rather than demanding standalone placement or a mirror Rust item.
///
/// Non-`pub` top-level `fn` helpers always govern rather than place. When the crate declares a
/// `pub` boundary (`crate_has_pub`), non-`pub` top-level modeling helpers (`record`, `enum`,
/// `type`, `const`, `effect`) also govern rather than forcing standalone mirror items in Rust
/// (`interface` stays placed so internal DI traits can be exposed as `pub(crate)`).
pub(crate) fn is_private_helper(node: &NodePart, design: &Design, crate_has_pub: bool) -> bool {
    if node.parent.is_some() || design.node_is_pub(node.key) {
        return false;
    }
    if node.kind == PartKind::Fn {
        return true;
    }
    crate_has_pub
        && matches!(
            node.kind,
            PartKind::Record | PartKind::Enum | PartKind::Type | PartKind::Const | PartKind::Effect
        )
}

/// Whether `kind` is a top-level declaration kind that a module places (as opposed to a `rule` or
/// `machine` that only governs).
pub(crate) fn is_placed_kind(kind: PartKind) -> bool {
    kind.facts::<PartFacts>().placed
}

/// Whether a crate's module carries `node`: a top-level node (`parent.is_none()`) of a kind a
/// module carries, excluding non-`pub` top-level helpers (which govern their callers' modules
/// instead). Nested nodes (such as an `op` in an `interface`, a `transition` in a `machine`, or a
/// `case` in a `fn`) belong to their enclosing top-level node and are not placed independently.
pub(crate) fn placed(node: &NodePart, design: &Design, crate_has_pub: bool) -> bool {
    node.parent.is_none()
        && node.kind.facts::<PartFacts>().placed
        && !is_private_helper(node, design, crate_has_pub)
}

/// Whether `node` is a top-level behavioral specification (`rule`, `machine`, or non-`pub` helper)
/// that governs the modules carrying what references or is read by it rather than being placed
/// independently as its own item.
pub(crate) fn governs(node: &NodePart, design: &Design, crate_has_pub: bool) -> bool {
    node.parent.is_none()
        && (node.kind.facts::<PartFacts>().governs
            || is_private_helper(node, design, crate_has_pub))
}

/// Whether an untied governing `node` must reach at least one placed module in a carried crate
/// (true for `rule` and non-`pub` `fn` helpers; false for `machine` and private modeling types
/// such as machine-state records/enums that may only be referenced by machines or rules).
pub(crate) fn must_reach(node: &NodePart, design: &Design) -> bool {
    node.parent.is_none()
        && (node.kind.facts::<PartFacts>().must_reach
            || (node.kind == PartKind::Fn && !design.node_is_pub(node.key)))
}

/// The exact Rust name, answering item kinds, and tie role for `node`.
///
/// For top-level nodes (`parent.is_none()`) whose kind has an answering item (excluding non-`pub`
/// top-level helpers), the name is the node path's last segment converted to Rust's case for
/// those kinds (`PascalCase` for types/traits, `snake_case` for functions/tests,
/// `SCREAMING_SNAKE_CASE` for consts/statics).
///
/// For inherent `op` nodes (`PartKind::Op`) whose parent is a placed `record`, `enum`, or `type`,
/// the answer is the qualified inherent method symbol `Type::op` (`ItemKind::METHOD`,
/// `CodeRole::CARRIES`). Other nested nodes (such as interface ops, transitions, and cases) and
/// kinds without a direct item answer return `None`.
pub(crate) fn answer(
    node: &NodePart,
    design: &Design,
    crate_has_pub: bool,
) -> Option<(AnswerName, &'static [ItemKind], CodeRole)> {
    if is_private_helper(node, design, crate_has_pub) {
        return None;
    }
    if let Some(parent_key) = node.parent {
        if node.kind != PartKind::Op {
            return None;
        }
        if crate_has_pub && !design.node_is_pub(node.key) {
            return None;
        }
        let parent = design.node(parent_key)?;
        if is_private_helper(parent, design, crate_has_pub)
            || !matches!(
                parent.kind,
                PartKind::Record | PartKind::Enum | PartKind::Type
            )
        {
            return None;
        }
        let type_name = TYPE_KINDS.case().of_name(parent.label.path()?.last());
        let method_name = METHOD_KINDS.case().of_name(node.label.path()?.last());
        return Some((
            AnswerName::Symbol(format!("{type_name}::{method_name}")),
            METHOD_KINDS.kinds(),
            CodeRole::CARRIES,
        ));
    }
    let (name, kinds) = named(node)?;
    Some((
        AnswerName::Ident(name),
        kinds,
        node.kind.facts::<PartFacts>().answer?.role,
    ))
}

/// The name and the kinds of the item a top-level `node` of a kind with an answering item is carried by, a private helper's included: the node path's last segment in the case Rust writes those kinds' names in.
pub(crate) fn named(node: &NodePart) -> Option<(CodeIdent, &'static [ItemKind])> {
    if node.parent.is_some() {
        return None;
    }
    let answer = node.kind.facts::<PartFacts>().answer?;
    Some((
        answer.kinds.case().of_name(node.label.path()?.last()),
        answer.kinds.kinds(),
    ))
}
