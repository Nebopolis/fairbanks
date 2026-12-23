//! Incremental program selection for observed nodes.

use std::collections::BTreeSet;
use std::time::Duration;

use fair_form::Whole;
use fair_layer::Target as _;
use fair_layer::engine::InUse;
use fair_os::{Disk, Scratch, WholeFile as _};
use fair_project::{EnvMark, Folder, GitCaller, Identity, Opening};
use fair_target_verify::Verify;

fn setup() -> Result<(InUse, Opening), Box<dyn std::error::Error>> {
    let layers = InUse::new(Verify.kinds(), Verify.derived(), &[], &[])?;
    let opening = Opening::over(
        layers.language().clone(),
        GitCaller {
            mark: fair_base::fixed!(EnvMark, "FAIR_VERIFY_PROBES_TEST"),
            identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_secs(60),
        },
    )?;
    Ok((layers, opening))
}

fn normalized(
    dir: &std::path::Path,
    opening: &Opening,
) -> Result<Folder, fair_project::ProjectError> {
    Folder::read(dir, opening)?.normalized()?.write(dir)?;
    Folder::read(dir, opening)
}

#[test]
fn changing_a_fact_reaches_only_its_own_probe_scope_even_before_a_probe_exists() {
    let (layers, opening) = setup().unwrap();
    let scratch = Scratch::new().unwrap();
    let dir = scratch.path().join("design");
    Disk::make_dir(&dir).unwrap();
    dir.join("project.fair")
        .write_whole(&Whole(
            r#"# fair 1.0
use std.observed { observed, outside, fact }
component ext
  via outside
fn ready → bool
  via observed { of = ext }
rule r_ready must by assumption then ready
  via fact { of = ext, source = "local" }
const other: int = 4
deliver.verify alpha_checks { path = "../one", covers = { ready } }
deliver.verify beta_checks { path = "../two", covers = { r_ready }, ephemeral = true }
"#
            .to_owned(),
        ))
        .unwrap();
    let folder = normalized(&dir, &opening).unwrap();
    let revision = layers.read(folder.at().unwrap());
    let key = |name: &str| {
        revision
            .at()
            .design()
            .resolve(&name.parse().unwrap())
            .unwrap()
    };
    let reached = |name| {
        revision
            .runs_reached(&BTreeSet::from([key(name)]), fair_layer::Direction::Carry)
            .unwrap()
            .into_iter()
            .map(|stage| stage.deliverable)
            .collect::<Vec<_>>()
    };
    assert_eq!(reached("r_ready"), [key("beta_checks")]);
    assert_eq!(reached("ready"), [key("alpha_checks")]);
    assert_eq!(reached("other"), [] as [fair_base::NodeKey; 0]);
    assert_eq!(revision.runs().unwrap().len(), 2);
}

#[test]
fn probes_run_apart_from_an_adapter_and_see_ephemeral_specs_only_present_at_staging() {
    let (layers, opening) = setup().unwrap();
    let scratch = Scratch::new().unwrap();
    let root = scratch.path();
    let dir = root.join("design");
    Disk::make_dir(&dir).unwrap();
    dir.join("project.fair").write_whole(&Whole(r#"# fair 1.0
use std.observed { observed, outside }
component ext
  via outside
fn ready → bool
  via observed { of = ext }
const other: int = 4
deliver.verify mixed_checks { path = "../mixed", covers = { ready, other }, adapters = { "run.sh" } }
deliver.verify local_checks { path = "../local", covers = { ext }, ephemeral = true }
"#.to_owned())).unwrap();
    Disk::make_dir(&root.join("mixed")).unwrap();
    root.join("mixed/vectors.jsonl").write_whole(&Whole(
        "# fair-vectors 1\n{\"id\":\"value\",\"node\":\"other\",\"folder\":\"\",\"expr\":\"other\",\"expected\":\"4\"}\n".to_owned()
    )).unwrap();
    let folder = normalized(&dir, &opening).unwrap();
    let revision = layers.read(folder.at().unwrap());
    let key = |name: &str| {
        revision
            .at()
            .design()
            .resolve(&name.parse().unwrap())
            .unwrap()
    };
    let reached = |name| {
        revision
            .runs_reached(&BTreeSet::from([key(name)]), fair_layer::Direction::Carry)
            .unwrap()
            .into_iter()
            .flat_map(|stage| revision.stage_of(&stage).unwrap().programs().unwrap())
            .map(|program| program.path().as_str().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(reached("other"), ["mixed/run.sh"]);
    let probes = reached("ready");
    assert_eq!(probes.len(), 1);
    assert!(probes[0].starts_with("mixed/probes/"));
    let local = revision
        .runs()
        .unwrap()
        .into_iter()
        .find(|stage| stage.deliverable == key("local_checks"))
        .unwrap();
    let stage = revision.stage_of(&local).unwrap();
    let path = stage.programs().unwrap()[0].path().clone();
    let staged = Scratch::new().unwrap();
    let probes = staged.path().join("local/probes");
    Disk::make_dir(&probes).unwrap();
    probes.join("version.toml").write_whole(&Whole("name = 'tool_version'\nnode = 'ext'\nmetric = 'version'\ncommand = 'echo'\nargs = ['1']\nexpect_equals = '2'\n".to_owned())).unwrap();
    let meta = root.join("host.meta");
    meta.write_whole(&Whole(format!("dir={}\n", staged.path().display())))
        .unwrap();
    let found = revision
        .at()
        .design()
        .placed(stage.judged(&[(path, meta.as_path())]).unwrap());
    assert!(
        found
            .iter()
            .any(|f| f.severity().fails() && f.to_string().contains("tool_version"))
    );
}
