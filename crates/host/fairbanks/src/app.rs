//! Everything the binary does but declare its command line, under the forbid
//! of the gate list that clap's derives keep from the crate's root.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]

/// `design fmt` of a design folder.
mod design;
/// What a command fails with.
mod error;
/// Where the checks of the designs it reads are kept.
mod kept;
/// The lift of Rust code into a design folder.
mod lift;
/// Each command run on the jobs and the plugin.
mod run;
/// The scratch spaces: made, listed and promoted from.
mod scratch;
/// How far a long command is.
mod told;
/// The trials of what a design says by itself.
mod trials;
/// The command line's values, each read from its argument.
pub(crate) mod values;
/// The runtime, the targets and the plugin this binary picks.
mod wiring;

pub(crate) use run::main;
