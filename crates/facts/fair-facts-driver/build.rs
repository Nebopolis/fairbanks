//! Links the driver against this toolchain's compiler: the sysroot's library folder on the search path and in the binary's run path.

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use fair_os::{Env, Processes, Run, Runner as _};

/// How long `rustc --print sysroot` may take.
const BOUND: Duration = Duration::from_mins(1);

fn main() {
    let rustc = Env::read::<PathBuf>("RUSTC")
        .present()
        .ok()
        .flatten()
        .unwrap_or_else(|| PathBuf::from("rustc"));
    let mut asked = Command::new(rustc);
    asked.args(["--print", "sysroot"]);
    match Processes.wait(Run::new(asked, BOUND)) {
        Ok(end) => match end.whole_stdout() {
            Ok(out) => {
                let words = out.to_string();
                let sysroot = words.trim();
                println!("cargo:rustc-link-search=native={sysroot}/lib");
                println!("cargo:rustc-link-arg=-Wl,-rpath,{sysroot}/lib");
            }
            Err(_) => println!("cargo::warning=the toolchain's sysroot did not read: {end}"),
        },
        Err(error) => println!("cargo::warning=the toolchain's sysroot did not read: {error}"),
    }
}
