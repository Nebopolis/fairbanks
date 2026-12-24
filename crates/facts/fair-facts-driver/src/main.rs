//! The repository's rustc driver, and the lift's index of a checkout.
//!
//! Run by cargo as `RUSTC_WORKSPACE_WRAPPER`, it compiles each member crate as rustc does, and after analysis writes what the lift reads of the compile beside its metadata, replacing its extension with `.lift`, with the digest of its own build. It reads only what is compiled into it and the checkout's top from `FAIR_FACTS_ROOT`, which goes into the compile's dep-info, so cargo's fingerprint covers every input.
//!
//! Run as `fair-facts-driver index <checkout> --out <file>`, it holds its fixture's known sites, runs `cargo check` over the checkout's Cargo workspace with itself as that compiler, and writes the lift's index of every compile to the file.

#![feature(rustc_private)]
#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]

extern crate rustc_ast;
extern crate rustc_driver;
extern crate rustc_hir;
extern crate rustc_hir_analysis;
extern crate rustc_interface;
extern crate rustc_middle;
extern crate rustc_session;
extern crate rustc_span;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use fair_base::Digest;
use fair_os::{Env, WholeFile as _};
use rustc_middle::ty::TyCtxt;
use rustc_session::EarlyDiagCtxt;
use rustc_session::config::ErrorOutputType;
use rustc_span::Symbol;

/// What the driver writes beside a compile, which only it reads back.
mod compiled;
/// What the lift reads of a compile as it is gathered, and its places.
mod facts;
/// The `index` mode.
mod index;
/// The trait impls of repository traits.
mod items;
/// Each body's calls and writes, read from its MIR.
mod mir;
/// The walk of the crate's bodies and signatures: names and type paths.
mod walk;

/// The environment variable that names the checkout's top.
const ROOT: &str = "FAIR_FACTS_ROOT";

/// The driver's callbacks: its inputs, read once the session exists.
struct Driver {
    /// The digest of the driver's own build.
    own: Digest,
    /// The checkout's top.
    root: Option<PathBuf>,
}

impl rustc_driver::Callbacks for Driver {
    /// No callee's calls fold into its caller's MIR, so each body's calls are its own.
    fn config(&mut self, config: &mut rustc_interface::interface::Config) {
        config.opts.unstable_opts.inline_mir = Some(false);
    }

    fn after_crate_root_parsing(
        &mut self,
        compiler: &rustc_interface::interface::Compiler,
        _krate: &mut rustc_ast::Crate,
    ) -> rustc_driver::Compilation {
        let sess = &compiler.sess;
        let root = Env::read::<PathBuf>(ROOT).present().ok().flatten();
        sess.env_depinfo.lock().insert((
            Symbol::intern(ROOT),
            root.as_ref()
                .map(|root| Symbol::intern(&root.display().to_string())),
        ));
        self.root = root;
        rustc_driver::Compilation::Continue
    }

    fn after_analysis(
        &mut self,
        _compiler: &rustc_interface::interface::Compiler,
        tcx: TyCtxt<'_>,
    ) -> rustc_driver::Compilation {
        if let Some(root) = &self.root {
            write(tcx, self.own, root);
        }
        rustc_driver::Compilation::Continue
    }
}

/// Gathers what the lift reads of the compile and writes it beside its metadata; a failure to write fails the compile.
fn write(tcx: TyCtxt<'_>, own: Digest, root: &Path) {
    let outputs = tcx.output_filenames(());
    let rustc_session::config::OutFileName::Real(metadata) =
        rustc_session::output::filename_for_metadata(tcx.sess, outputs)
    else {
        return;
    };
    let mut facts = facts::Builder::new(tcx, root);
    items::gather(&mut facts);
    walk::walk(&mut facts);
    mir::bodies(&mut facts);
    let compiled = compiled::Compiled::new(own, facts.finish());
    if let Err(error) = compiled::Compiled::beside(&metadata).write_whole(&compiled) {
        tcx.dcx().fatal(format!(
            "fair-facts-driver: {}: {error}",
            metadata.display()
        ));
    }
}

/// The `index` mode's arguments, `<checkout> --out <file>`; none for any others.
fn index_args(args: &[OsString]) -> Option<(PathBuf, PathBuf)> {
    match args {
        [checkout, flag, out] if flag == "--out" => {
            Some((PathBuf::from(checkout), PathBuf::from(out)))
        }
        _ => None,
    }
}

fn main() -> ExitCode {
    let given = Env::args();
    if given.first().is_some_and(|first| first == "index") {
        let Some((checkout, out)) = index_args(&given[1..]) else {
            eprintln!("fair-facts-driver: usage: fair-facts-driver index <checkout> --out <file>");
            return ExitCode::from(2);
        };
        return match index::index(&checkout, &out) {
            Ok(()) => ExitCode::SUCCESS,
            Err(why) => {
                eprintln!("fair-facts-driver: {why}");
                ExitCode::FAILURE
            }
        };
    }
    let early_dcx = EarlyDiagCtxt::new(ErrorOutputType::default());
    rustc_driver::install_ice_hook("https://github.com/Nebopolis/fairbanks/issues", |_| ());
    let Some(own) = compiled::own_build() else {
        early_dcx.early_fatal("fair-facts-driver: its own binary does not read");
    };
    let mut args = rustc_driver::args::raw_args(&early_dcx);
    // Cargo runs `<wrapper> <rustc> <args>`; the driver is that rustc.
    if args.len() > 1 {
        args.remove(1);
    }
    let mut driver = Driver { own, root: None };
    rustc_driver::catch_with_exit_code(|| rustc_driver::compiler_entrypoint(&args, &mut driver))
}
