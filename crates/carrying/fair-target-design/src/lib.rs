//! The design target: its one kind, `deliver.design`, ships nothing. It
//! names a design that workers question, in the layer `critique`, and build
//! on, in the layer `build_on`, when a person runs one of the two. So a
//! host has work on a design that is still thought through.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![deny(dead_code, unreachable_pub, unnameable_types)]

/// The two layers, and what each tells its workers.
mod layers;
/// The kind `design` and the target.
mod target;

pub use target::Design;
