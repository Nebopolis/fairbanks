//! What the code target states of each kind of item code reading gives:
//! whether other code may name it, so a change of its shape reaches that
//! code.

use fair_base::Has;
use fair_code::item_kind;

/// Whether other code may name an item of some kind, so a change of its shape reaches that code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Referable(pub(crate) bool);

/// Whether an item of some kind declared in a module's skeleton copy must also be declared in the module's code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SkeletonDeclared(pub(crate) bool);

/// Compatibility class for matching skeleton-declared symbols against code items: allows reshaping
/// a type definition (`struct`, `enum`, `union`, `type`) while keeping callables, traits, values,
/// and modules distinct so a test or unrelated kind cannot mask a missing production item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum SkeletonClass {
    TypeShape,
    Callable,
    Trait,
    Value,
    Module,
    None,
}

/// Whether a non-test item of some kind in an adopted crate requires a `carries` tie in `meta/ties.tsv`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RequiresTie(pub(crate) bool);

/// One row per kind of item: referable by other code, required in code when declared in the skeleton copy, its compatibility class, and requiring a `carries` tie in an adopted crate.
macro_rules! item_rules {
    ($($kind:ident: $named:literal, $skeleton:literal, $class:ident, $tied:literal;)*) => {$(
        impl Has<Referable> for item_kind::$kind {
            const FACTS: Referable = Referable($named);
        }

        impl Has<SkeletonDeclared> for item_kind::$kind {
            const FACTS: SkeletonDeclared = SkeletonDeclared($skeleton);
        }

        impl Has<SkeletonClass> for item_kind::$kind {
            const FACTS: SkeletonClass = SkeletonClass::$class;
        }

        impl Has<RequiresTie> for item_kind::$kind {
            const FACTS: RequiresTie = RequiresTie($tied);
        }
    )*};
}

item_rules! {
    Function: true, true, Callable, true;
    Method: true, true, Callable, true;
    Test: false, false, None, false;
    Struct: true, true, TypeShape, true;
    Union: true, true, TypeShape, true;
    Enum: true, true, TypeShape, true;
    Variant: true, false, None, false;
    Trait: true, true, Trait, true;
    Impl: false, false, None, false;
    TypeAlias: true, true, TypeShape, true;
    Const: true, true, Value, true;
    Static: true, true, Value, true;
    Module: false, true, Module, false;
    Macro: true, false, None, false;
    MacroCall: true, false, None, false;
    ExternBlock: false, false, None, false;
    Use: false, false, None, false;
    Other: false, false, None, false;
}
