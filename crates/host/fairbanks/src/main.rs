//! The `fairbanks` command, and the wiring that picks its runtime and
//! its targets: subagents or an external orchestrator, and the code, docs,
//! and verification layers.

#![deny(
    dead_code,
    unreachable_pub,
    unnameable_types,
    clippy::disallowed_methods,
    clippy::disallowed_types
)]

/// Everything but the command line's declarations.
mod app;
/// The command line's commands and arguments.
mod cli;

/// Returns freed memory to the system between a long-lived host's checks, which glibc's pools per thread keep.
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> std::process::ExitCode {
    app::main()
}
