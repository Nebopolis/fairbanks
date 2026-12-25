//! The target of a package a file belongs to, sealed with its facts.

use fair_base::Is;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Is)]
#[is(on = PackageTarget, facts = PackageTargetFacts)]
pub(crate) enum Target {
    /// `src/lib.rs`, the library's root.
    #[is(built = "pub(crate)")]
    Lib,
    /// `src/main.rs`, the main binary's root.
    #[is(built = "pub(crate)")]
    Main,
    /// A module under `src/` of the library or the main binary.
    #[is(built = "pub(crate)")]
    Src,
    /// `src/bin/`.
    #[is(built = "pub(crate)")]
    Bin,
    /// The build script.
    #[is(built = "pub(crate)")]
    Build,
    /// `tests/`.
    #[is(built = "pub(crate)")]
    Tests,
    /// `examples/`.
    #[is(built = "pub(crate)")]
    Examples,
    /// `benches/`.
    #[is(built = "pub(crate)")]
    Benches,
}

/// The target of a package a file belongs to.
#[derive(Clone, Copy, Debug, PartialOrd, Ord, Hash)]
pub(crate) struct PackageTarget(pub(crate) Target);

/// What each target states.
#[fair_base::facts(of = PackageTarget)]
pub(crate) trait PackageTargetFacts: fair_base::Is<PackageTarget> {
    /// Whether its files are test code.
    const TEST: bool;
    /// Where its crate roots stand among a package's, the library first
    /// since other crates name it. None for a target that has none.
    const RANK: Option<u8>;
    /// Whether its root names its modules by their path under `src/`: the library's and the main binary's.
    const NAMES_SRC_MODULES: bool;
}

/// One row per target, each column a fact of [`PackageTargetFacts`].
macro_rules! target_facts {
    ($($target:ident: $test:literal, $rank:expr, $src:literal;)*) => {$(
        impl PackageTargetFacts for package_target::$target {
            const TEST: bool = $test;
            const RANK: Option<u8> = $rank;
            const NAMES_SRC_MODULES: bool = $src;
        }
    )*};
}

target_facts! {
    Lib: false, Some(0), true;
    Main: false, Some(1), true;
    Src: false, None, false;
    Bin: false, Some(2), false;
    Build: false, Some(2), false;
    Tests: true, Some(3), false;
    Examples: false, Some(3), false;
    Benches: true, Some(3), false;
}
