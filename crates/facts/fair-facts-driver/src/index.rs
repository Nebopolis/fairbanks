//! The driver's `index` mode: the lift's index of a checkout, from a `cargo check` of each of its workspaces with this driver as the compiler of each member, held first against the fixture's known sites.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use fair_base::Digest;
use fair_facts::{CallFact, CallPaths, Compile, ItemRef, LiftCompile, LiftIndex, Pos};
use fair_form::Json;
use fair_os::{Disk, Processes, Program, Run, WholeFile as _};
use serde::Deserialize;

use crate::compiled::{Compiled, own_build};

/// How long one workspace's check may take.
const BOUND: Duration = Duration::from_hours(1);

/// The fixture's bodies by what the lift reads of them and compile, as each toolchain must record them: calls of repository items by their paths, a `?`, a trait, a field receiver, a callee called from other receivers on other paths and an argument below a place, writes and type paths.
const BODIES_EXPECTED: &[(&str, u64)] = &[
    ("argument below a place, prod", 1),
    ("argument below a place, test", 1),
    ("argument lent mut, prod", 7),
    ("argument lent mut, test", 7),
    ("call always, prod", 6),
    ("call always, test", 6),
    ("call at a trait's item, prod", 1),
    ("call at a trait's item, test", 1),
    ("call passed, prod", 1),
    ("call passed, test", 1),
    ("call sometimes of a callee made always, prod", 2),
    ("call sometimes of a callee made always, test", 2),
    ("call sometimes, prod", 6),
    ("call sometimes, test", 6),
    ("call through a trait to an impl's item, prod", 5),
    ("call through a trait to an impl's item, test", 5),
    ("call tried, prod", 1),
    ("call tried, test", 1),
    ("call unless returned, prod", 5),
    ("call unless returned, test", 5),
    ("receiver from a field, prod", 3),
    ("receiver from a field, test", 3),
    ("type path, prod", 1),
    ("type path, test", 1),
    ("write, prod", 2),
    ("write, test", 2),
];

/// The lines of cargo's JSON messages the index reads.
#[derive(Deserialize)]
#[serde(tag = "reason", rename_all = "kebab-case")]
enum Message {
    /// A compile cargo ran or found fresh.
    CompilerArtifact {
        package_id: String,
        manifest_path: PathBuf,
        target: Target,
        filenames: Vec<PathBuf>,
    },
    /// Any other line.
    #[serde(other)]
    Other,
}

/// A compile's target.
#[derive(Deserialize)]
struct Target {
    name: String,
    kind: Vec<String>,
}

/// One member compile: its package, target name, target kinds, and what the lift reads of it.
struct Unit {
    package: String,
    target: String,
    target_kind: Vec<String>,
    lift: LiftCompile,
}

/// Holds the fixture's bodies, checks the checkout's Cargo workspace, and writes the lift's index of its compiles to `out`.
///
/// # Errors
/// The driver's binary does not read, the fixture drifted, the workspace does not check, or a compile left no file of this driver's build; nothing is written.
pub(crate) fn index(checkout: &Path, out: &Path) -> Result<(), String> {
    let driver = Program::this().map_err(|error| error.to_string())?;
    let own = own_build().ok_or("the driver's own binary does not read")?;
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixture");
    let fixture = Disk::resolved(&fixture)
        .map_err(|error| error.to_string())?
        .ok_or("the driver's fixture is not there")?;
    hold_bodies(&check(&fixture, &fixture, &driver, own)?)?;
    let checkout = Disk::resolved(checkout)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| format!("{} is not there", checkout.display()))?;
    let checkout: &Path = &checkout;
    let manifest = checkout.join("Cargo.toml");
    Disk::resolved(&manifest)
        .map_err(|error| format!("{}: {error}", manifest.display()))?
        .ok_or_else(|| format!("{} is not there", manifest.display()))?;
    let units = check(checkout, checkout, &driver, own)?;
    out.write_whole(&LiftIndex {
        compiles: leave_out_shipped(units),
    })
    .map_err(|error| error.to_string())
}

/// Runs `cargo check` over the workspace at `folder` of `checkout`, with `driver` as its members' compiler in a build folder of the driver build `own`; each member compile.
fn check(
    checkout: &Path,
    folder: &Path,
    driver: &Program,
    own: Digest,
) -> Result<Vec<Unit>, String> {
    let mut command = Command::new("cargo");
    command
        .current_dir(folder)
        .args([
            "check",
            "--locked",
            "--workspace",
            "--all-targets",
            "--all-features",
            "--message-format=json-render-diagnostics",
        ])
        .env("RUSTC_WORKSPACE_WRAPPER", driver.path())
        .env("RUSTC_WRAPPER", "")
        .env("FAIR_FACTS_ROOT", checkout)
        .env(
            "CARGO_TARGET_DIR",
            folder.join(format!("target/fair-facts-{own}")),
        );
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    eprintln!("fair-facts-driver: {}", folder.display());
    let ended = Processes
        .stream(Run::new(command, BOUND), &mut |line| {
            let Ok(Json(message)) = line.read::<Json<Message>>() else {
                return false;
            };
            // Cargo runs the driver for the workspace's own members alone, whose manifests are in its folder.
            if let Message::CompilerArtifact {
                package_id,
                manifest_path,
                target,
                filenames,
            } = message
                && manifest_path.starts_with(folder)
                && !target.kind.iter().any(|kind| kind == "custom-build")
                && let Some(metadata) = filenames.first()
            {
                let file = Compiled::beside(metadata);
                if seen.insert(file.clone()) {
                    found.push((package_id, target.name, target.kind, file));
                }
            }
            true
        })
        .map_err(|error| error.to_string())?;
    if !ended.succeeded() {
        return Err(format!("{} did not check: {ended}", folder.display()));
    }
    found
        .into_iter()
        .map(|(package, target, target_kind, file)| {
            let compiled = Disk::read::<Compiled>(&file)
                .ok()
                .and_then(|read| read.present().ok().flatten());
            let lift = compiled
                .and_then(|compiled| compiled.of(own))
                .ok_or_else(|| {
                    format!("{} holds no compile of this driver's build", file.display())
                })?;
            Ok(Unit {
                package,
                target,
                target_kind,
                lift,
            })
        })
        .collect()
}

/// Each compile, a `--test` build less what the shipping compile of its target holds at the same place, which the lift joins from the shipping compile.
fn leave_out_shipped(units: Vec<Unit>) -> Vec<LiftCompile> {
    let shipped: BTreeMap<(String, String, Vec<String>), Shipped> = (units.iter())
        .filter(|unit| unit.lift.compile == Compile::Prod)
        .map(|unit| {
            let key = (
                unit.package.clone(),
                unit.target.clone(),
                unit.target_kind.clone(),
            );
            (key, Shipped::of(&unit.lift))
        })
        .collect();
    units
        .into_iter()
        .map(|mut unit| {
            let key = (unit.package, unit.target, unit.target_kind);
            if unit.lift.compile == Compile::Test
                && let Some(shipped) = shipped.get(&key)
            {
                shipped.leave_out(&mut unit.lift);
            }
            unit.lift
        })
        .collect()
}

/// What a shipping compile holds, by place: its names, implements, impls and type paths, and the owner of each body.
struct Shipped {
    at: HashSet<Pos>,
    owners: HashSet<ItemRef>,
}

impl Shipped {
    fn of(compile: &LiftCompile) -> Shipped {
        let at = (compile.names.iter().map(|name| &name.at))
            .chain(compile.implements.iter().map(|implements| &implements.at))
            .chain(compile.impls.iter().map(|of| &of.at))
            .chain(compile.paths.iter().map(|path| &path.at))
            .cloned()
            .collect();
        let owners = (compile.bodies.iter())
            .map(|body| body.owner.clone())
            .collect();
        Shipped { at, owners }
    }

    /// Leaves out of `compile` what this holds.
    fn leave_out(&self, compile: &mut LiftCompile) {
        compile.names.retain(|name| !self.at.contains(&name.at));
        (compile.implements).retain(|implements| !self.at.contains(&implements.at));
        compile.impls.retain(|of| !self.at.contains(&of.at));
        compile.paths.retain(|path| !self.at.contains(&path.at));
        compile
            .bodies
            .retain(|body| !self.owners.contains(&body.owner));
    }
}

/// The words a count gives the paths a call is made on.
fn made(paths: CallPaths) -> &'static str {
    match paths {
        CallPaths::Always => "always",
        CallPaths::UnlessReturned => "unless returned",
        CallPaths::Sometimes => "sometimes",
        CallPaths::Passed => "passed",
    }
}

/// The fixture's bodies counted by what the lift reads of them and compile.
fn bodies_summary(units: &[Unit]) -> BTreeMap<String, u64> {
    let mut counts: BTreeMap<String, u64> = BTreeMap::new();
    for unit in units {
        let compile = match unit.lift.compile {
            Compile::Prod => "prod",
            Compile::Test => "test",
        };
        let mut add = |what: &str| *counts.entry(format!("{what}, {compile}")).or_default() += 1;
        for body in &unit.lift.bodies {
            for _ in &body.writes {
                add("write");
            }
            let repository = |call: &&CallFact| call.to.is_repository();
            for call in body.calls.iter().filter(repository) {
                let (call_made, callee_made) = (made(call.paths), made(call.callee_paths));
                add(&format!("call {call_made}"));
                if callee_made != call_made {
                    add(&format!("call {call_made} of a callee made {callee_made}"));
                }
                if call.tried {
                    add("call tried");
                }
                match &call.trait_item {
                    Some(item) if *item == call.to => add("call at a trait's item"),
                    Some(_) => add("call through a trait to an impl's item"),
                    None => {}
                }
                if let Some(receiver) = call.receiver()
                    && let Some(path) = receiver.place.exact()
                    && !path.fields.is_empty()
                {
                    add("receiver from a field");
                }
                for arg in call.args.iter().flatten() {
                    if arg.lent_mut {
                        add("argument lent mut");
                    }
                    if arg.place.exact().is_none() {
                        add("argument below a place");
                    }
                }
            }
        }
        for _ in &unit.lift.paths {
            add("type path");
        }
    }
    counts
}

/// Holds the fixture's bodies against their expected counts; a drift is the index's refusal, naming each count that differs.
fn hold_bodies(units: &[Unit]) -> Result<(), String> {
    let found = bodies_summary(units);
    let expected: BTreeMap<String, u64> = (BODIES_EXPECTED.iter())
        .map(|(what, count)| ((*what).to_owned(), *count))
        .collect();
    let drift: Vec<String> = (found.keys().chain(expected.keys()))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .filter_map(|what| {
            let (has, wants) = (found.get(what), expected.get(what));
            (has != wants).then(|| {
                format!(
                    "{what}: {} where {} is expected",
                    has.copied().unwrap_or(0),
                    wants.copied().unwrap_or(0)
                )
            })
        })
        .collect();
    if drift.is_empty() {
        return Ok(());
    }
    Err(format!(
        "the fixture's bodies drifted, so this toolchain's driver reads them otherwise: {}",
        drift.join("; ")
    ))
}
