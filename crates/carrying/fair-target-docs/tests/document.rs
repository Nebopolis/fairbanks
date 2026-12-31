//! The page's layer over a design folder with one page, through the engine's face of the layer contract: the units it states, the rules it holds a worker's page to, what a land writes, and the page's finding.

#![allow(clippy::expect_used, reason = "test helpers fail loudly")]

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Duration;

use fair_form::Whole;
use fair_os::WholeFile as _;

use fair_base::{DesignFile, DesignPath, NodeKey, RepoPath, TextFile};
use fair_lang::{Design, DesignFiles};
use fair_layer::engine::{EditBlobs, InUse, Made, StageAt, StatedUnit, UnitPaths};
use fair_layer::{
    ChangeId, ChangedFiles, Direction, HandEdit, LandFacts, LandKind, Target, TaskFacts, Unit,
    UnitKey,
};
use fair_project::{Folder, GitCaller, Identity, Opening, ProjectAt, Repository, Submitted};
use fair_target_docs::Docs;
use fair_ties::TieRows as _;

/// The page, which covers the section `limits` and the function `next_item`.
const PROJECT: &str = "# fair 1.0\ndeliver.page guide { path = \"../guide.md\", about = \"A guide to the list.\", covers = { limits, next_item } }\n";
/// A section with a constant whose value the page states.
const ITEMS: &str = "# fair\nsection limits\nconst max_items: int = 100\n";
/// A function the page covers alone.
const NEXT: &str = "# fair\nfn next_item(n: int) → int = n + 1\n";
/// The page as a worker wrote it, one section under each heading.
const GUIDE: &str = "# Guide\n\nA guide to the list.\n\n## limits\n\nThe list holds at most 100 items.\n\n## next_item\n\nIt adds one.\n";

/// The language over the docs target's kinds.
fn opening() -> Opening {
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    let caller = GitCaller {
        mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_DOCS_TEST"),
        identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
        leaves_out: Vec::new(),
        bound: Duration::from_mins(1),
    };
    Opening::over(in_use.language().clone(), caller).expect("std loads")
}

/// A folder holding the design folder with `files` and the ids fmt mints them, and the page `guide.md` holding `guide`.
fn project(opening: &Opening, files: &[(&str, &str)], guide: &str) -> fair_os::Scratch {
    let dir = fair_os::Scratch::new().expect("a folder");
    let design = dir.path().join("design");
    fair_os::Disk::make_dir(&design.join("meta")).expect("the design folder");
    for (name, text) in files {
        let path = design.join(name);
        fair_os::Disk::make_dir(path.parent().expect("a folder")).expect("the file's folder");
        (path.as_path())
            .write_whole(&Whole(text.to_string()))
            .expect("a design file");
    }
    Path::new(&dir.path().join("guide.md"))
        .write_whole(&Whole(guide.to_string()))
        .expect("the page");
    let sources: DesignFiles = (files.iter())
        .map(|(name, text)| {
            let path: DesignPath = name.parse().expect("a design path");
            let text = <fair_lang::DesignText as fair_form::Format>::read_bytes(text.as_bytes())
                .expect("design text");
            (DesignFile::fair(path), text)
        })
        .collect();
    let minted = (Design::load(opening.std(), sources))
        .minted(None)
        .expect("fmt");
    let ids = minted.files().get(&TextFile::Ids).cloned().flatten();
    let ids = ids.expect("fmt mints ids");
    Path::new(&design.join("meta/ids.tsv"))
        .write_whole(&ids)
        .expect("the ids table");
    dir
}

/// An empty repository in `dir`, which holds a person's blobs.
fn repository(dir: &fair_os::Scratch, opening: &Opening) -> Repository {
    let git = dir.path().join(".git");
    fair_os::Disk::make_dir(&git.join("objects")).expect("the objects folder");
    fair_os::Disk::make_dir(&git.join("refs")).expect("the refs folder");
    (git.join("HEAD").as_path())
        .write_whole(&Whole("ref: refs/heads/main\n".to_owned()))
        .expect("the head");
    Repository::open(dir.path(), opening).expect("the repository opens")
}

/// The design folder with the page and its two files, the page holding `guide`.
fn guide_project(opening: &Opening, guide: &str) -> fair_os::Scratch {
    let files = [
        ("project.fair", PROJECT),
        ("items.fair", ITEMS),
        ("next.fair", NEXT),
    ];
    project(opening, &files, guide)
}

/// The project in `dir`.
fn folder(dir: &fair_os::Scratch, opening: &Opening) -> Folder {
    Folder::read(&dir.path().join("design"), opening).expect("the folder reads")
}

/// A named stage (`doc_map` or `document`) over `at`, read through `in_use`, handed to `then`.
fn with_named_stage<T>(
    in_use: &InUse,
    at: ProjectAt<'_>,
    layer: &str,
    then: impl FnOnce(&dyn StageAt, &ProjectAt<'_>) -> T,
) -> T {
    let revision = in_use.read(at);
    let stage = revision
        .stages()
        .find(|s| s.stage().layer.name().name().as_str() == layer)
        .unwrap_or_else(|| panic!("expected `{layer}` stage"));
    then(stage.as_ref(), revision.at())
}

/// The page's `document` stage over `at`, read through the kinds `in_use`, handed to `then`.
fn with_stage<T>(
    in_use: &InUse,
    at: ProjectAt<'_>,
    then: impl FnOnce(&dyn StageAt, &ProjectAt<'_>) -> T,
) -> T {
    with_named_stage(in_use, at, "document", then)
}

/// The key of the node `name` in `at`'s design.
fn node(at: &ProjectAt<'_>, name: &str) -> NodeKey {
    (at.design().parts().iter())
        .find_map(|part| {
            let node = part.as_node()?;
            (node.label.to_string() == name).then_some(node.key)
        })
        .expect("the node")
}

/// The unit of `units` that reads the node `node`.
fn unit_reading(units: &BTreeMap<UnitKey, std::sync::Arc<Unit>>, node: NodeKey) -> UnitKey {
    (units.iter())
        .find(|(_, unit)| (unit.reads().iter()).any(|(part, _)| part.node() == Some(node)))
        .map(|(key, _)| key.clone())
        .expect("a unit reads the node")
}

/// The page's path.
fn guide() -> RepoPath {
    "guide.md".parse().expect("a path")
}

#[test]
fn a_page_is_its_head_and_a_section_per_covered_part_and_an_edit_stales_one_section() {
    let opening = opening();
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    let dir = guide_project(&opening, GUIDE);
    let read = folder(&dir, &opening);
    let at = read.at().expect("the project reads");
    let (before, next) = with_stage(&in_use, at, |stage, at| {
        let (tree, units) = stage.units().expect("the units read");
        assert_eq!(tree.len(), 3);
        (units.clone(), unit_reading(units, node(at, "next_item")))
    });
    let edited = "# fair\nfn next_item(n: int) → int = n + 2\n";
    Path::new(&dir.path().join("design/next.fair"))
        .write_whole(&Whole(edited.to_string()))
        .expect("the edit");
    let read_again = folder(&dir, &opening);
    let at = read_again.at().expect("the project reads");
    let after = with_stage(&in_use, at, |stage, _| {
        stage.units().expect("the units read").1.clone()
    });
    let stale: Vec<&UnitKey> = (before.iter())
        .filter(|(key, unit)| after.get(*key).map(|u| u.also()) != Some(unit.also()))
        .map(|(key, _)| key)
        .collect();
    assert_eq!(stale, [&next]);
}

#[test]
fn a_carry_states_each_constant_and_writes_only_its_own_sections() {
    let opening = opening();
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    let dir = guide_project(&opening, GUIDE);
    let read = folder(&dir, &opening);
    let at = read.at().expect("the project reads");
    with_stage(&in_use, at, |stage, at| {
        let (_, units) = stage.units().expect("the units read");
        let limits = [unit_reading(units, node(at, "max_items"))];
        let next = [unit_reading(units, node(at, "next_item"))];
        let refused = |stale: &[UnitKey], page: String| -> Vec<String> {
            let mut facts = TaskFacts::made((stale, Direction::Carry));
            facts.stale = stale;
            let merged: BTreeMap<RepoPath, String> = BTreeMap::from([(guide(), page)]);
            let paths = BTreeSet::from([guide()]);
            let changed = ChangedFiles::new(&merged, &paths);
            let mut rows = at.editing();
            let submitted = Submitted::default();
            let wrote =
                (stage.accept(&facts, at.design(), &merged, changed, &submitted, &mut rows))
                    .expect("the layer judges");
            (wrote.refused().iter())
                .map(|words| fair_base::Plainly(words).to_string())
                .collect()
        };

        let missed = refused(&limits, GUIDE.replace("at most 100 items", "a few items"));
        assert!(
            missed.iter().any(|one| one.contains("`max_items` is 100")),
            "{missed:?}"
        );
        let outside = refused(&next, GUIDE.replace("100 items.", "100 items, in order."));
        assert!(
            (outside.iter()).any(|one| one.contains("section `limits` is not this task's")),
            "{outside:?}"
        );
        let own = refused(
            &next,
            GUIDE.replace("It adds one.", "It returns the next item."),
        );
        assert_eq!(own, Vec::<String>::new());
    });
}

#[test]
fn a_page_states_a_duration_in_any_units_that_come_to_it() {
    let opening = opening();
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    let files = [
        ("project.fair", PROJECT),
        (
            "items.fair",
            "# fair\nsection limits\nconst max_wait: duration = 90m\n",
        ),
        ("next.fair", NEXT),
    ];
    let dir = project(&opening, &files, GUIDE);
    let read = folder(&dir, &opening);
    let at = read.at().expect("the project reads");
    with_stage(&in_use, at, |stage, at| {
        let (_, units) = stage.units().expect("the units read");
        let limits = [unit_reading(units, node(at, "max_wait"))];
        let refused = |said: &str| -> Vec<String> {
            let mut facts = TaskFacts::made((&limits[..], Direction::Carry));
            facts.stale = &limits;
            let page = GUIDE.replace("at most 100 items", said);
            let merged: BTreeMap<RepoPath, String> = BTreeMap::from([(guide(), page)]);
            let paths = BTreeSet::from([guide()]);
            let changed = ChangedFiles::new(&merged, &paths);
            let mut rows = at.editing();
            let submitted = Submitted::default();
            let wrote =
                (stage.accept(&facts, at.design(), &merged, changed, &submitted, &mut rows))
                    .expect("the layer judges");
            (wrote.refused().iter())
                .map(|words| fair_base::Plainly(words).to_string())
                .collect()
        };
        for said in [
            "`90m`",
            "90 minutes",
            "a 90-minute wait",
            "1h30m",
            "1 hour and 30 minutes",
            "1.5 hours",
            "5,400,000 ms",
        ] {
            assert_eq!(refused(said), Vec::<String>::new(), "{said}");
        }
        for said in [
            "90 items",
            "90s",
            "1h",
            "30m",
            "2h 30m",
            "1h, then 90s",
            "190m",
        ] {
            let missed = refused(said);
            assert!(
                missed.iter().any(|one| one.contains("`max_wait` is 90m")),
                "{said}: {missed:?}"
            );
        }
    });
}

#[test]
fn a_land_writes_the_rows_and_the_outline_under_a_heading_the_worker_renamed() {
    let opening = opening();
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    let dir = guide_project(&opening, &GUIDE.replace("## next_item", "## next_items"));
    let read = folder(&dir, &opening);
    let at = read.at().expect("the project reads");
    with_stage(&in_use, at, |stage, at| {
        let (_, units) = stage.units().expect("the units read");
        let ours = UnitPaths::of_deliverable(units.values().map(std::sync::Arc::as_ref));
        let mut facts = LandFacts::made((ChangeId::made(None), LandKind::Carry, at.design()));
        let written: BTreeSet<RepoPath> = [guide()].into();
        let written = ours.paths(&written);
        facts.written = &written;
        let mut rows = at.editing();
        let wrote = stage.after_land(&facts, &mut rows).expect("the land");
        let page = at
            .design()
            .deliverables()
            .iter()
            .next()
            .expect("the page")
            .key;
        let headings: BTreeSet<String> = (rows.pages_of(page))
            .map(|(_, heading)| heading.to_string())
            .collect();
        assert_eq!(
            headings,
            ["limits".to_owned(), "next_items".to_owned()].into()
        );
        let written = outline(at);
        let outline = (wrote.files().get(&written).cloned().flatten()).expect("the land writes it");
        let Whole(outline) = Whole::printed(&outline);
        assert!(
            outline.contains("## limits\n") && outline.contains("## next_items\n"),
            "{outline}"
        );
    });
}

#[test]
fn no_task_writes_the_outline_and_an_edit_of_it_reaches_the_section_under_its_heading() {
    let opening = opening();
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    let dir = guide_project(&opening, GUIDE);
    let read = folder(&dir, &opening);
    let at = read.at().expect("the project reads");
    with_stage(&in_use, at, |stage, at| {
        let outline = outline(at);
        let (_, units) = stage.units().expect("the units read");
        let granted =
            (units.values().flat_map(|unit| unit.outputs())).any(|out| out.covers(&outline));
        let landed =
            (units.values().flat_map(|unit| unit.landed())).any(|out| out.covers(&outline));
        assert!(landed && !granted);
        let facts = LandFacts::made((ChangeId::made(None), LandKind::Carry, at.design()));
        let mut rows = at.editing();
        let wrote = stage.after_land(&facts, &mut rows).expect("the land");
        let was = (wrote.files().get(&outline).cloned().flatten()).expect("the land writes it");
        let Whole(was) = Whole::printed(&was);
        let now = was.replace(
            "## next_item\n\n",
            "## next_item\n\nIt returns the next item.\n\n",
        );
        assert_ne!(now, was);
        let repository = repository(&dir, &opening);
        let was = repository.put(&Whole(was)).expect("the blob is stored");
        let now = repository.put(&Whole(now)).expect("the blob is stored");
        let blobs = EditBlobs::Recorded {
            was,
            now: Some(now),
        };
        let edit = HandEdit::made((&outline, &blobs, &repository));
        let next = unit_reading(units, node(at, "next_item"));
        let reached = stage
            .units_of_edit(&edit)
            .expect("the layer reads the edit");
        assert_eq!(reached, Some(vec![next]));
    });
}

#[test]
fn a_heading_a_person_renamed_in_the_outline_is_renamed_on_the_page() {
    let opening = opening();
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    let dir = guide_project(&opening, GUIDE);
    let read = folder(&dir, &opening);
    let at = read.at().expect("the project reads");
    let path = outline(&at);
    let was = with_stage(&in_use, at, |stage, at| {
        let facts = LandFacts::made((ChangeId::made(None), LandKind::Carry, at.design()));
        let mut rows = at.editing();
        let wrote = stage.after_land(&facts, &mut rows).expect("the land");
        (wrote.files().get(&path).cloned().flatten()).expect("the land writes it")
    });
    let Whole(was) = Whole::printed(&was);
    let now = was.replace("## next_item\n", "## next_items\n");
    let outline_file = dir.path().join(path.to_string());
    fair_os::Disk::make_dir(outline_file.parent().expect("a folder")).expect("the kept folder");
    outline_file
        .as_path()
        .write_whole(&Whole(now.clone()))
        .expect("the person's edit");
    let read = folder(&dir, &opening);
    let at = read.at().expect("the project reads");
    let repository = repository(&dir, &opening);
    let was = repository.put(&Whole(was)).expect("the blob is stored");
    let now = repository.put(&Whole(now)).expect("the blob is stored");
    with_stage(&in_use, at, |stage, at| {
        let (_, units) = stage.units().expect("the units read");
        let ours = UnitPaths::of_deliverable(units.values().map(std::sync::Arc::as_ref));
        let path = outline(at);
        let blobs = EditBlobs::Recorded {
            was,
            now: Some(now),
        };
        let edits = ours.edits(&[HandEdit::made((&path, &blobs, &repository))]);
        let mut facts = LandFacts::made((ChangeId::made(None), LandKind::Back, at.design()));
        facts.edits = &edits;
        let mut rows = at.editing();
        let wrote = stage.after_land(&facts, &mut rows).expect("the land");
        let page = (wrote.files().get(&guide()).cloned().flatten()).expect("the land renames it");
        let Whole(page) = Whole::printed(&page);
        assert_eq!(page, GUIDE.replace("## next_item\n", "## next_items\n"));
    });
}

/// The page's outline in `at`.
fn outline(at: &ProjectAt<'_>) -> RepoPath {
    let page = (at.design().deliverables().iter())
        .next()
        .expect("the page");
    (format!(".fair/docs/{}/document/outline.md", page.key).parse()).expect("a path")
}

#[test]
fn a_standing_cascade_on_a_tracked_page_opens_doc_behind_with_each_sections_suggestion() {
    let opening = opening();
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    let dir = guide_project(&opening, GUIDE);
    let read = folder(&dir, &opening);
    let at = read.at().expect("the project reads");
    with_stage(&in_use, at, |stage, at| {
        let (_, units) = stage.units().expect("the units read");
        let limits = unit_reading(units, node(at, "max_items"));
        let next = unit_reading(units, node(at, "next_item"));
        let behind: BTreeSet<UnitKey> = [limits.clone(), next.clone()].into();
        let shared: BTreeMap<RepoPath, String> = BTreeMap::from([(guide(), GUIDE.to_owned())]);
        let stands = fair_layer::Stands {
            whole: true,
            ..Default::default()
        };
        let mut facts = LandFacts::made((ChangeId::made(None), LandKind::Cascade, at.design()));
        facts.behind = &behind;
        facts.stands = &stands;
        facts.shared = Some(&shared);
        let mut rows = at.editing();
        let wrote = stage.at_land(&facts, &mut rows).expect("at_land");
        assert_eq!(wrote.carried().len(), 2);
        let [noted] = wrote.noted() else {
            panic!("expected one doc-behind row: {:?}", wrote.noted());
        };
        assert_eq!(
            noted.kind().head,
            fair_base::fixed!(fair_layer::RowHead, "doc-behind")
        );
        let suggestion = fair_base::Plainly(noted.suggested()).to_string();
        assert_eq!(
            suggestion.matches("Under the heading `limits`").count(),
            1,
            "{suggestion}"
        );
        assert_eq!(
            suggestion.matches("Under the heading `next_item`").count(),
            1,
            "{suggestion}"
        );
    });
}

#[test]
fn removing_a_section_drops_its_page_row_and_removing_a_page_opens_doc_uncovered() {
    let opening = opening();
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    let dir = guide_project(&opening, GUIDE);
    // First land places page rows for both `limits` and `next_item`.
    let read = folder(&dir, &opening);
    let at = read.at().expect("the project reads");
    let initial_table = with_stage(&in_use, at, |stage, at| {
        let facts = LandFacts::made((ChangeId::made(None), LandKind::Carry, at.design()));
        let mut rows = at.editing();
        let _ = stage.after_land(&facts, &mut rows).expect("first land");
        rows.table().expect("page rows written")
    });
    Path::new(&dir.path().join("design/meta/ties.tsv"))
        .write_whole(&initial_table)
        .expect("write ties");

    // Remove `next_item` from the page's covered parts and from the design.
    let reduced =
        "# fair 1.0\ndeliver.page guide { path = \"../guide.md\", covers = { limits } }\n";
    Path::new(&dir.path().join("design/project.fair"))
        .write_whole(&Whole(reduced.to_owned()))
        .expect("rewrite project");
    fair_os::Disk::remove_file(&dir.path().join("design/next.fair")).expect("remove next");

    let read = folder(&dir, &opening);
    let at = read.at().expect("the project reads");
    with_stage(&in_use, at, |stage, at| {
        let facts = LandFacts::made((ChangeId::made(None), LandKind::Carry, at.design()));
        let mut rows = at.editing();
        let wrote = stage.after_land(&facts, &mut rows).expect("second land");
        let page = at
            .design()
            .deliverables()
            .iter()
            .next()
            .expect("the page")
            .key;
        let headings: BTreeSet<String> = (rows.pages_of(page))
            .map(|(_, heading)| heading.to_string())
            .collect();
        assert_eq!(headings, ["limits".to_owned()].into());
        let written = outline(at);
        let outline_file = (wrote.files().get(&written).cloned().flatten()).expect("outline");
        let Whole(outline_text) = Whole::printed(&outline_file);
        assert!(outline_text.contains("## limits\n"), "{outline_text}");
        assert!(!outline_text.contains("## next_item\n"), "{outline_text}");

        // Removing the deliverable while leaving guide.md opens `doc-uncovered`.
        let left = BTreeSet::from([guide()]);
        let removed = stage
            .stage()
            .removed(ChangeId::made(None), &left)
            .expect("removed");
        assert_eq!(removed.len(), 1);
        assert_eq!(
            removed[0].kind().head,
            fair_base::fixed!(fair_layer::RowHead, "doc-uncovered")
        );
    });
}

#[test]
fn covering_a_part_the_design_lacks_gives_a_refusal_without_failing_units() {
    let opening = opening();
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    // `sub` has only a nested subfolder `sub/child/item.fair` and no `.fair` file directly in `sub`,
    // so `sub` is a folder path with no folder part in `Design::parts()`.
    let dir = fair_os::Scratch::new().expect("a folder");
    let design = dir.path().join("design");
    fair_os::Disk::make_dir(&design.join("meta")).expect("meta");
    fair_os::Disk::make_dir(&design.join("sub/child")).expect("sub/child");
    let project_fair =
        "# fair 1.0\ndeliver.page guide { path = \"../guide.md\", covers = { sub } }\n";
    let item_fair = "# fair\nfn item(x: int) → int = x\n";
    Path::new(&design.join("project.fair"))
        .write_whole(&Whole(project_fair.to_owned()))
        .expect("project");
    Path::new(&design.join("sub/child/item.fair"))
        .write_whole(&Whole(item_fair.to_owned()))
        .expect("item");
    let sources: DesignFiles = [
        (
            DesignFile::fair("project.fair".parse::<DesignPath>().expect("p")),
            <fair_lang::DesignText as fair_form::Format>::read_bytes(project_fair.as_bytes())
                .expect("design text"),
        ),
        (
            DesignFile::fair("sub/child/item.fair".parse::<DesignPath>().expect("p")),
            <fair_lang::DesignText as fair_form::Format>::read_bytes(item_fair.as_bytes())
                .expect("design text"),
        ),
    ]
    .into_iter()
    .collect();
    let minted = Design::load(opening.std(), sources)
        .minted(None)
        .expect("fmt");
    let ids = minted
        .files()
        .get(&fair_base::TextFile::Ids)
        .cloned()
        .flatten()
        .expect("ids");
    Path::new(&design.join("meta/ids.tsv"))
        .write_whole(&ids)
        .expect("ids");

    let read = folder(&dir, &opening);
    let at = read.at().expect("the project reads");
    with_stage(&in_use, at, |stage, _| {
        // Does not fail the whole plan: units succeed cleanly with no units.
        let (tree, units) = stage
            .units()
            .expect("units do not fail on missing covered part");
        assert_eq!(tree, []);
        assert_eq!(units.len(), 0);
        // Check reports the refusal naming the missing covered part.
        let findings = stage.findings().expect("findings");
        assert_eq!(findings.len(), 1, "{findings:?}");
        let (code, _, _, text) = findings
            .into_iter()
            .next()
            .expect("one finding")
            .into_parts();
        assert_eq!(code.to_string(), "docs.covers");
        let text = fair_base::Plainly(&text).to_string();
        assert!(text.contains("sub"), "{text}");
    });
}

#[test]
fn free_natural_headings_with_stated_page_ties_accept_and_persist_without_fair_names() {
    let opening = opening();
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    let prose = concat!(
        "# List User Guide\n\n",
        "Track work cleanly with bounded queues.\n\n",
        "## Capacity and Quotas\n\n",
        "Each list holds up to 100 items before rejecting new entries.\n\n",
        "## Advancing the Cursor\n\n",
        "Calling the step helper increments the index by one.\n",
    );
    let dir = guide_project(&opening, prose);
    let read = folder(&dir, &opening);
    let at = read.at().expect("the project reads");
    with_stage(&in_use, at, |stage, at| {
        let (_, units) = stage.units().expect("the units read");
        let stale: Vec<UnitKey> = units.keys().cloned().collect();
        let max_items = node(at, "max_items");
        let next_item = node(at, "next_item");

        let mut facts = TaskFacts::made((&stale[..], Direction::Carry));
        facts.stale = &stale;
        let merged: BTreeMap<RepoPath, String> = BTreeMap::from([(guide(), prose.to_owned())]);
        let paths = BTreeSet::from([guide()]);
        let changed = ChangedFiles::new(&merged, &paths);
        let mut rows = at.editing();
        let mut submitted = Submitted::default();
        submitted.ties.add.push(fair_project::StatedTie {
            node: max_items.to_string().parse().expect("cell"),
            role: fair_ties::TieRole::PAGE,
            place: Some("Capacity and Quotas".parse().expect("cell")),
            item: None,
            reason: None,
        });
        submitted.ties.add.push(fair_project::StatedTie {
            node: next_item.to_string().parse().expect("cell"),
            role: fair_ties::TieRole::PAGE,
            place: Some("Advancing the Cursor".parse().expect("cell")),
            item: None,
            reason: None,
        });

        let wrote = stage
            .accept(&facts, at.design(), &merged, changed, &submitted, &mut rows)
            .expect("accept judges");
        assert!(
            wrote.refused().is_empty(),
            "free natural headings with stated ties must accept: {:?}",
            wrote.refused()
        );
        let page = at
            .design()
            .deliverables()
            .iter()
            .next()
            .expect("the page")
            .key;
        let placed: BTreeMap<NodeKey, String> = rows
            .pages_of(page)
            .map(|(n, c)| (n, c.to_string()))
            .collect();
        assert_eq!(
            placed.get(&max_items).map(String::as_str),
            Some("Capacity and Quotas")
        );
        assert_eq!(
            placed.get(&next_item).map(String::as_str),
            Some("Advancing the Cursor")
        );
    });
}

#[test]
fn folder_deliverable_plans_pages_orders_index_after_topics_and_carries_back_edits() {
    let opening = opening();
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    let project_fair = concat!(
        "# fair 1.0\n",
        "deliver.page handbook {\n",
        "  path = \"../docs\",\n",
        "  kind = architecture,\n",
        "  about = \"Architecture handbook for the worker service.\",\n",
        "  covers = { limits, next_item }\n",
        "}\n",
    );
    let dir = project(
        &opening,
        &[
            ("project.fair", project_fair),
            ("items.fair", ITEMS),
            ("next.fair", NEXT),
        ],
        "",
    );
    let read = folder(&dir, &opening);
    let at = read.at().expect("the project reads");

    // 1. `doc_map` activates for folder deliverables and produces one plan unit; its transform
    //    seeds `plan.json` in the layer's kept folder.
    let plan_json = with_named_stage(&in_use, at, "doc_map", |stage, at| {
        let (tree, units) = stage.units().expect("doc_map units");
        assert_eq!(tree.len(), 1, "folder doc_map emits one plan unit");
        assert_eq!(units.len(), 1);
        let deliv = at.design().deliverables().iter().next().expect("deliv").key;
        let max_k = node(at, "max_items");
        let next_k = node(at, "next_item");
        let rel = format!(".fair/docs/{deliv}/doc_map/plan.json");
        let body = format!(
            r#"{{"pages":[{{"file":"README.md","title":"Docs","is_index":true,"sections":[{{"id":"contents","heading":"Contents","items":["{max_k}","{next_k}"],"summary":"Index","diagrams":[],"cross_refs":["./guide.md"]}}]}},{{"file":"guide.md","title":"Guide","is_index":false,"sections":[{{"id":"limits","heading":"Limits","items":["{max_k}"],"summary":"Cap","diagrams":[],"cross_refs":[]}},{{"id":"next","heading":"Next Item","items":["{next_k}"],"summary":"Next","diagrams":[],"cross_refs":[]}}]}}]}}"#
        );
        (rel, body)
    });
    let plan_abs = dir.path().join(&plan_json.0);
    fair_os::Disk::make_dir(plan_abs.parent().expect("doc_map dir")).expect("make doc_map dir");
    plan_abs
        .as_path()
        .write_whole(&Whole(plan_json.1))
        .expect("write plan.json");

    // 2. `document` produces per-page units with README.md index ordered after topic pages.
    let read = folder(&dir, &opening);
    let at = read.at().expect("the project reads");
    let (index_key, topic_key, topic_path) = with_stage(&in_use, at, |stage, _| {
        let (_, units) = stage.units().expect("document units");
        assert!(
            units.len() >= 2,
            "folder deliverable must emit root index + topic page(s): {:?}",
            units.keys().collect::<Vec<_>>()
        );
        let keys: Vec<UnitKey> = units.keys().cloned().collect();
        let order = stage
            .order(&fair_layer::OrderFacts::made(&keys[..]))
            .expect("order");
        let index_key = keys
            .iter()
            .find(|k| k.to_string().contains("readme"))
            .expect("index unit")
            .clone();
        let topic_key = keys
            .iter()
            .find(|k| **k != index_key)
            .expect("topic unit")
            .clone();
        let topic_path = units[&topic_key]
            .outputs()
            .iter()
            .find_map(|entry| entry.as_file().cloned())
            .expect("topic repo path");
        let index_needs = &order[&index_key].needs;
        assert!(
            index_needs.contains(&fair_layer::Token::Content(topic_path.clone())),
            "folder README.md index must wait on topic page `{topic_path}`: {index_needs:?}"
        );
        (index_key, topic_key, topic_path)
    });
    let _ = index_key;

    // A task may write each page of its tile, so each page it changed is judged.
    refuses_a_broken_page_it_was_not_sent_for(&read, &in_use, &topic_key, &topic_path);

    // 3. Write live folder pages and verify carry-back routes a page edit to that page unit
    //    and reconciles a hand-renamed heading into opaque `file#heading` ties.
    verify_folder_carry_back(&dir, &opening, &in_use, &topic_key, &topic_path);
}

fn refuses_a_broken_page_it_was_not_sent_for(
    read: &Folder,
    in_use: &InUse,
    topic_key: &UnitKey,
    topic_path: &RepoPath,
) {
    let index: RepoPath = "docs/README.md".parse().expect("the index's path");
    let topic = "# Guide\n\n## Limits\n\nAt most 100 items.\n\n## Next Item\n\nAdds one.\n";
    let whole = "# Docs\n\n## Contents\n\nSee [Guide](./guide.md).\n";
    let broken = "# Docs\n\nSee [Guide](./gone.md).\n";
    with_stage(
        in_use,
        read.at().expect("the project reads"),
        |stage, at| {
            let refused = |index_text: &str| -> Vec<String> {
                let stale = [topic_key.clone()];
                let mut facts = TaskFacts::made((&stale[..], Direction::Carry));
                facts.stale = &stale;
                let merged = BTreeMap::from([
                    (topic_path.clone(), topic.to_owned()),
                    (index.clone(), index_text.to_owned()),
                ]);
                let paths = merged.keys().cloned().collect();
                let changed = ChangedFiles::new(&merged, &paths);
                let mut rows = at.editing();
                let wrote = stage
                    .accept(
                        &facts,
                        at.design(),
                        &merged,
                        changed,
                        &Submitted::default(),
                        &mut rows,
                    )
                    .expect("accept");
                (wrote.refused().iter())
                    .map(|why| fair_base::Plainly(why).to_string())
                    .collect()
            };
            assert_eq!(refused(whole), Vec::<String>::new());
            let refused = refused(broken);
            assert!(refused.iter().any(|r| r.contains("gone.md")), "{refused:?}");
            assert!(
                refused.iter().any(|r| r.contains("Contents")),
                "{refused:?}"
            );
        },
    );
}

/// Every plan of a folder holds its index as a Markdown page, so one that names no Markdown file is said at the design, and no plan is asked for.
#[test]
fn a_folder_whose_index_is_no_markdown_file_is_a_finding_and_asks_for_no_plan() {
    let opening = opening();
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    for (index, finds) in [("README.txt", true), ("../a.md", true), ("start.md", false)] {
        let project_fair = format!(
            "# fair 1.0\ndeliver.page handbook {{ path = \"../docs\", index = \"{index}\", covers = {{ limits, next_item }} }}\n"
        );
        let files = [
            ("project.fair", project_fair.as_str()),
            ("items.fair", ITEMS),
            ("next.fair", NEXT),
        ];
        let dir = project(&opening, &files, "");
        let read = folder(&dir, &opening);
        let at = || read.at().expect("the project reads");
        with_named_stage(&in_use, at(), "doc_map", |stage, _| {
            let (_, units) = stage.units().expect("units");
            assert_eq!(units.is_empty(), finds, "{index}: {units:?}");
        });
        with_stage(&in_use, at(), |stage, _| {
            let found: Vec<String> = (stage.findings().expect("findings").into_iter())
                .map(|finding| {
                    let (code, _, _, text) = finding.into_parts();
                    format!("{code} {}", fair_base::Plainly(&text))
                })
                .collect();
            let said =
                (found.iter()).any(|line| line.starts_with("docs.index") && line.contains(index));
            assert_eq!(said, finds, "{index}: {found:?}");
        });
    }
}

fn verify_folder_carry_back(
    dir: &fair_os::Scratch,
    opening: &Opening,
    in_use: &InUse,
    topic_key: &UnitKey,
    topic_path: &RepoPath,
) {
    let topic_abs = dir.path().join(topic_path.as_str());
    fair_os::Disk::make_dir(topic_abs.parent().expect("docs dir")).expect("make docs dir");
    let was_topic = "# Guide\n\n## Limits\n\nAt most 100 items.\n\n## Next Item\n\nAdds one.\n";
    let now_topic = "# Guide\n\n## Limits Cap\n\nAt most 100 items.\n\n## Next Item\n\nAdds one.\n";
    topic_abs
        .as_path()
        .write_whole(&Whole(now_topic.to_owned()))
        .expect("write topic");
    Path::new(&dir.path().join("docs/README.md"))
        .write_whole(&Whole(format!(
            "# Docs\n\n## Contents\n\nSee [Guide](./{}).\n",
            topic_path.file_name()
        )))
        .expect("write index");

    let repository = repository(dir, opening);
    let was_blob = repository.put(&Whole(was_topic.to_owned())).expect("was");
    let now_blob = repository.put(&Whole(now_topic.to_owned())).expect("now");
    let read = folder(dir, opening);
    let at = read.at().expect("the project reads");
    with_stage(in_use, at, |stage, at| {
        let blobs = EditBlobs::Recorded {
            was: was_blob,
            now: Some(now_blob),
        };
        let edit = HandEdit::made((topic_path, &blobs, &repository));
        let reached = stage.units_of_edit(&edit).expect("units_of_edit");
        assert_eq!(reached, Some(vec![topic_key.clone()]));

        let facts = LandFacts::made((ChangeId::made(None), LandKind::Back, at.design()));
        let mut rows = at.editing();
        let wrote = stage.after_land(&facts, &mut rows).expect("back land");
        let deliv = at.design().deliverables().iter().next().expect("deliv").key;
        let tied_cells: BTreeSet<String> =
            rows.pages_of(deliv).map(|(_, c)| c.to_string()).collect();
        assert!(
            tied_cells.iter().any(|c| c.ends_with("#Limits Cap")),
            "expected folder carry-back to follow renamed heading into `file#Limits Cap`: {tied_cells:?}"
        );
        let outline_path = outline(at);
        let outline_file = wrote
            .files()
            .get(&outline_path)
            .cloned()
            .flatten()
            .expect("outline written");
        let Whole(outline_text) = Whole::printed(&outline_file);
        assert!(outline_text.contains("#Limits Cap"), "{outline_text}");
    });
}

#[test]
fn links_and_mermaid_validation_refuse_broken_output_and_report_check_findings() {
    let opening = opening();
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    let broken = concat!(
        "# Guide\n\n",
        "See [missing anchor](#does-not-exist) and [missing file](./nope.md).\n\n",
        "## limits\n\n",
        "At most 100 items.\n\n",
        "```mermaid\n",
        "flowchart LR\n",
        "  A[Step (broken)] --> B\n",
        "```\n\n",
        "## next_item\n\n",
        "Adds one.\n",
    );
    let dir = guide_project(&opening, broken);
    let read = folder(&dir, &opening);
    let at = read.at().expect("the project reads");
    with_stage(&in_use, at, |stage, at| {
        // 1. Check reports both `docs.link` and `docs.diagram` findings.
        let findings = stage.findings().expect("findings");
        let codes: BTreeSet<String> = findings
            .into_iter()
            .map(|f| f.into_parts().0.to_string())
            .collect();
        assert!(codes.contains("docs.link"), "{codes:?}");
        assert!(codes.contains("docs.diagram"), "{codes:?}");

        // 2. Submission accept also refuses broken anchors, missing files, and invalid Mermaid.
        let (_, units) = stage.units().expect("units");
        let stale: Vec<UnitKey> = units.keys().cloned().collect();
        let mut facts = TaskFacts::made((&stale[..], Direction::Carry));
        facts.stale = &stale;
        let merged = BTreeMap::from([(guide(), broken.to_owned())]);
        let paths = BTreeSet::from([guide()]);
        let changed = ChangedFiles::new(&merged, &paths);
        let mut rows = at.editing();
        let wrote = stage
            .accept(
                &facts,
                at.design(),
                &merged,
                changed,
                &Submitted::default(),
                &mut rows,
            )
            .expect("accept");
        let refused: Vec<String> = wrote
            .refused()
            .iter()
            .map(|w| fair_base::Plainly(w).to_string())
            .collect();
        assert!(
            refused.iter().any(|r| r.contains("#does-not-exist")),
            "{refused:?}"
        );
        assert!(refused.iter().any(|r| r.contains("nope.md")), "{refused:?}");
        assert!(
            refused.iter().any(|r| r.contains("parentheses")),
            "{refused:?}"
        );

        // 3. Valid internal anchor and valid Mermaid diagram accept cleanly.
        let clean = concat!(
            "# Guide\n\n",
            "Jump to [Limits](#limits) or [Next item](#next_item).\n\n",
            "## limits\n\n",
            "At most 100 items.\n\n",
            "```mermaid\n",
            "flowchart LR\n",
            "  A[\"Step (quoted)\"] --> B[Done]\n",
            "```\n\n",
            "## next_item\n\n",
            "Adds one.\n",
        );
        let merged = BTreeMap::from([(guide(), clean.to_owned())]);
        let changed = ChangedFiles::new(&merged, &paths);
        let mut rows = at.editing();
        let wrote = stage
            .accept(
                &facts,
                at.design(),
                &merged,
                changed,
                &Submitted::default(),
                &mut rows,
            )
            .expect("accept clean");
        assert!(wrote.refused().is_empty(), "{:?}", wrote.refused());
    });
}

#[test]
fn selective_coverage_exclude_and_index_ordering_work_across_overlapping_docs() {
    let opening = opening();
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    let project_fair = concat!(
        "# fair 1.0\n",
        "deliver.page full {\n",
        "  path = \"../full.md\",\n",
        "  covers = { limits, next_item },\n",
        "  exclude = { next_item }\n",
        "}\n",
        "deliver.page quick {\n",
        "  path = \"../quick.md\",\n",
        "  kind = overview,\n",
        "  coverage = selective,\n",
        "  indexes = { full },\n",
        "  covers = { limits, next_item }\n",
        "}\n",
    );
    let dir = project(
        &opening,
        &[
            ("project.fair", project_fair),
            ("items.fair", ITEMS),
            ("next.fair", NEXT),
        ],
        "",
    );
    Path::new(&dir.path().join("full.md"))
        .write_whole(&Whole(
            "# Full\n\n## limits\n\nAt most 100 items.\n".to_owned(),
        ))
        .expect("full");
    let read = folder(&dir, &opening);
    let at = read.at().expect("the project reads");
    let revision = in_use.read(at);
    let doc_stages: Vec<_> = revision
        .stages()
        .filter(|s| s.stage().layer.name().name().as_str() == "document")
        .collect();
    assert_eq!(doc_stages.len(), 2);

    let full_key = node(revision.at(), "full");
    let quick_key = node(revision.at(), "quick");
    let full_stage = doc_stages
        .iter()
        .find(|s| s.stage().deliverable == full_key)
        .expect("full stage");
    let quick_stage = doc_stages
        .iter()
        .find(|s| s.stage().deliverable == quick_key)
        .expect("quick stage");

    // `full` excluded `next_item`, so only `head` + `limits` units exist (2 units).
    let (_, full_units) = full_stage.units().expect("full units");
    assert_eq!(
        full_units.len(),
        2,
        "{:?}",
        full_units.keys().collect::<Vec<_>>()
    );

    // `quick` has `indexes = { full }`, so its units wait on `full.md` (`Token::Content`),
    // and `coverage = selective` accepts a page documenting only `limits` while omitting `next_item`.
    let (_, quick_units) = quick_stage.units().expect("quick units");
    let quick_keys: Vec<UnitKey> = quick_units.keys().cloned().collect();
    let order = quick_stage
        .order(&fair_layer::OrderFacts::made(&quick_keys[..]))
        .expect("quick order");
    let full_path: RepoPath = "full.md".parse().expect("path");
    assert!(
        order.values().any(|r| r
            .needs
            .contains(&fair_layer::Token::Content(full_path.clone()))),
        "index/overview doc must wait on indexed `full.md`: {order:?}"
    );

    let quick_path: RepoPath = "quick.md".parse().expect("path");
    let selective_page =
        "# Quick Overview\n\nSee [Full](./full.md#limits).\n\n## limits\n\nAt most 100 items.\n";
    let mut facts = TaskFacts::made((&quick_keys[..], Direction::Carry));
    facts.stale = &quick_keys;
    let merged = BTreeMap::from([
        (
            full_path,
            "# Full\n\n## limits\n\nAt most 100 items.\n".to_owned(),
        ),
        (quick_path.clone(), selective_page.to_owned()),
    ]);
    let paths = BTreeSet::from([quick_path]);
    let changed = ChangedFiles::new(&merged, &paths);
    let mut rows = revision.at().editing();
    let wrote = quick_stage
        .accept(
            &facts,
            revision.at().design(),
            &merged,
            changed,
            &Submitted::default(),
            &mut rows,
        )
        .expect("selective accept");
    assert!(
        wrote.refused().is_empty(),
        "selective doc documenting a subset must accept: {:?}",
        wrote.refused()
    );
}

/// A folder deliverable on `docs/`, whose design covers the two items.
const HANDBOOK: &str = "# fair 1.0\ndeliver.page handbook { path = \"../docs\", polish = false, covers = { limits, next_item } }\n";

/// A project whose folder deliverable `docs/` holds `files`, its saved plan the JSON `plan` gives over its revision.
fn handbook(
    opening: &Opening,
    files: &[(&str, &str)],
    plan: impl FnOnce(&ProjectAt<'_>) -> String,
) -> fair_os::Scratch {
    let design = [
        ("project.fair", HANDBOOK),
        ("items.fair", ITEMS),
        ("next.fair", NEXT),
    ];
    let dir = project(opening, &design, "");
    let read = folder(&dir, opening);
    let at = read.at().expect("the project reads");
    let key = (at.design().deliverables().iter().next())
        .expect("the page")
        .key;
    let saved = (format!(".fair/docs/{key}/doc_map/plan.json"), plan(&at));
    let saved = [(saved.0.as_str(), saved.1.as_str())];
    for (path, text) in files.iter().chain(&saved) {
        let path = dir.path().join(path);
        fair_os::Disk::make_dir(path.parent().expect("a folder")).expect("the folder");
        (path.as_path())
            .write_whole(&Whole((*text).to_owned()))
            .expect("the file");
    }
    dir
}

/// One planned page as JSON, a section under each heading with its items.
fn planned(file: &str, is_index: bool, sections: &[(&str, &[NodeKey])]) -> String {
    let sections: Vec<String> = (sections.iter())
        .map(|(heading, items)| {
            let items: Vec<String> = items.iter().map(|key| format!("\"{key}\"")).collect();
            format!(
                r#"{{"id":"{file}-{heading}","heading":"{heading}","items":[{}]}}"#,
                items.join(",")
            )
        })
        .collect();
    format!(
        r#"{{"file":"{file}","title":"Handbook","is_index":{is_index},"sections":[{}]}}"#,
        sections.join(",")
    )
}

/// A plan of `pages` as JSON.
fn plan_json(pages: &[String]) -> String {
    format!(r#"{{"pages":[{}]}}"#, pages.join(","))
}

#[test]
fn a_land_removes_the_pages_it_wrote_that_left_the_plan_and_no_other_file() {
    let opening = opening();
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    let files = [
        (
            "docs/README.md",
            "# Handbook\n\n## Contents\n\nAll of it.\n",
        ),
        ("docs/old.md", "# Old\n\nA page this target wrote.\n"),
        ("docs/mine.md", "# Mine\n\nA page a person wrote.\n"),
    ];
    let paths = |names: &[&str]| -> BTreeSet<RepoPath> {
        (names.iter())
            .map(|name| name.parse().expect("a path"))
            .collect()
    };
    let removed = |dir: &fair_os::Scratch, kind: LandKind, leftover: &[&str]| {
        let read = folder(dir, &opening);
        let at = read.at().expect("the project reads");
        with_stage(&in_use, at, |stage, at| {
            let mut facts = LandFacts::made((ChangeId::made(None), kind, at.design()));
            let leftover = paths(leftover);
            facts.leftover = &leftover;
            let mut rows = at.editing();
            let wrote = stage.after_land(&facts, &mut rows).expect("the land");
            (wrote.files().iter())
                .filter(|(_, file)| file.is_none())
                .map(|(path, _)| path.clone())
                .collect::<BTreeSet<RepoPath>>()
        })
    };
    let dir = handbook(&opening, &files, |at| {
        let items = [node(at, "max_items"), node(at, "next_item")];
        plan_json(&[planned("README.md", true, &[("Contents", &items)])])
    });
    let wrote = ["docs/old.md"];
    assert_eq!(removed(&dir, LandKind::Carry, &wrote), paths(&wrote));
    assert_eq!(removed(&dir, LandKind::Carry, &[]), paths(&[]));
    assert_eq!(removed(&dir, LandKind::Back, &wrote), paths(&[]));

    // A folder with no plan says of no page that it left the plan.
    let unplanned = handbook(&opening, &files, |_| plan_json(&[]));
    assert_eq!(removed(&unplanned, LandKind::Carry, &wrote), paths(&[]));
}

/// What `stage` refuses of a carry of the units `due` that leaves the guide as `page`.
fn refusals(stage: &dyn StageAt, at: &ProjectAt<'_>, due: &[UnitKey], page: &str) -> Vec<String> {
    let mut facts = TaskFacts::made((due, Direction::Carry));
    facts.stale = due;
    let merged = BTreeMap::from([(guide(), page.to_owned())]);
    let paths = BTreeSet::from([guide()]);
    let changed = ChangedFiles::new(&merged, &paths);
    let mut rows = at.editing();
    let submitted = Submitted::default();
    let wrote = (stage.accept(&facts, at.design(), &merged, changed, &submitted, &mut rows))
        .expect("the layer judges");
    (wrote.refused().iter())
        .map(|words| fair_base::Plainly(words).to_string())
        .collect()
}

/// Writes the page rows that tie each node of `ties` to its place on the design's one page.
fn tie_pages(dir: &fair_os::Scratch, opening: &Opening, ties: &[(&str, &str)]) {
    let read = folder(dir, opening);
    let at = read.at().expect("the project reads");
    let page = (at.design().deliverables().iter().next())
        .expect("the page")
        .key;
    let ties: Vec<(NodeKey, fair_base::Cell)> = (ties.iter())
        .map(|(name, place)| (node(&at, name), place.parse().expect("a cell")))
        .collect();
    let mut rows = at.editing();
    rows.place_pages(page, &ties, None);
    Path::new(&dir.path().join("design/meta/ties.tsv"))
        .write_whole(&rows.table().expect("the rows changed"))
        .expect("the ties");
}

#[test]
fn a_section_no_item_owns_stays_as_the_person_wrote_it() {
    let opening = opening();
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    let mine = "## My notes\n\nAsk Ann before a release.\n\n";
    let page = GUIDE.replace("## next_item", &format!("{mine}## next_item"));
    let dir = guide_project(&opening, &page);
    let read = folder(&dir, &opening);
    let at = read.at().expect("the project reads");
    with_stage(&in_use, at, |stage, at| {
        let (_, units) = stage.units().expect("the units read");
        let next = [unit_reading(units, node(at, "next_item"))];
        let every: Vec<UnitKey> = units.keys().cloned().collect();
        let own = page.replace("It adds one.", "It returns the next item.");
        for stale in [&next[..], &every[..]] {
            assert_eq!(refusals(stage, at, stale, &own), Vec::<String>::new());
            for changed in [
                own.replace(mine, ""),
                own.replace("Ask Ann", "Ask Bob"),
                own.replace("## My notes", "## Notes"),
                own.replace(mine, &format!("{mine}### Later\n\nMore of it.\n\n")),
            ] {
                let refused = refusals(stage, at, stale, &changed);
                assert!(
                    (refused.iter()).any(|one| one.contains("section `My notes`")),
                    "{changed}\n{refused:?}"
                );
            }
        }
        // A section the task adds is its own.
        let added = format!("{own}\n## See also\n\nNothing yet.\n");
        assert_eq!(refusals(stage, at, &next, &added), Vec::<String>::new());
    });
}

#[test]
fn a_summary_is_held_to_its_length_and_not_to_the_values_of_the_design() {
    let opening = opening();
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    let project_of = |kind: &str| PROJECT.replace("path = ", &format!("{kind}path = "));
    let said = "It keeps the names of people who wait. ";
    let page = |sentences: usize| {
        let long = said.repeat(sentences);
        format!("# The list\n\n{long}\n\n## limits\n\nIt is never full for long.\n")
    };
    let refused = |kind: &str, sentences: usize| {
        let files = [
            ("project.fair", &*project_of(kind)),
            ("items.fair", ITEMS),
            ("next.fair", NEXT),
        ];
        let dir = project(&opening, &files, GUIDE);
        let read = folder(&dir, &opening);
        let at = read.at().expect("the project reads");
        with_stage(&in_use, at, |stage, at| {
            let (_, units) = stage.units().expect("the units read");
            let every: Vec<UnitKey> = units.keys().cloned().collect();
            refusals(stage, at, &every, &page(sentences))
        })
    };
    // Eight words a sentence, and eleven beside them.
    assert_eq!(refused("kind = summary, ", 29), Vec::<String>::new());
    let long = refused("kind = summary, ", 30);
    assert!(
        matches!(&long[..], [one] if one.contains("251 words") && one.contains("at most 250")),
        "{long:?}"
    );
    // Another page owes each part that it covers and each of its values, and has no limit.
    let owed = refused("", 30);
    assert!(owed.iter().any(|one| one.contains("max_items")), "{owed:?}");
    assert!(owed.iter().any(|one| one.contains("next_item")), "{owed:?}");
    assert!(!owed.iter().any(|one| one.contains("words")), "{owed:?}");
}

#[test]
fn an_item_under_two_headings_gives_each_section_its_own_unit() {
    let opening = opening();
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    let page = "# Guide\n\nA list.\n\n## Caps\n\nAt most 100 items.\n\n## More caps\n\nThe cap again.\n\n## next_item\n\nIt adds one.\n";
    let dir = guide_project(&opening, page);
    let ties = [
        ("max_items", "Caps"),
        ("max_items", "More caps"),
        ("next_item", "next_item"),
    ];
    tie_pages(&dir, &opening, &ties);
    let read = folder(&dir, &opening);
    let at = read.at().expect("the project reads");
    with_stage(&in_use, at, |stage, at| {
        let (_, units) = stage.units().expect("the units read");
        assert_eq!(units.len(), 4, "{:?}", units.keys().collect::<Vec<_>>());
        let every: Vec<UnitKey> = units.keys().cloned().collect();
        // The value stated under one of its headings is stated.
        assert_eq!(refusals(stage, at, &every, page), Vec::<String>::new());
        let empty = refusals(stage, at, &every, &page.replace("The cap again.", ""));
        assert!(
            (empty.iter()).any(|one| one.contains("section `More caps` is empty")),
            "{empty:?}"
        );
    });
}

#[test]
fn two_pages_whose_names_spell_alike_have_a_unit_each() {
    let opening = opening();
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    let dir = handbook(&opening, &[], |at| {
        let (max, next) = (node(at, "max_items"), node(at, "next_item"));
        plan_json(&[
            planned("README.md", true, &[("Contents", &[max, next])]),
            planned("a/b.md", false, &[("Limits", &[max])]),
            // No unit key holds the tab in the ids of these two sections of one item.
            planned(
                "a-b.md",
                false,
                &[("Next\\tone", &[next]), ("Next\\ttwo", &[next])],
            ),
        ])
    });
    let read = folder(&dir, &opening);
    let at = read.at().expect("the project reads");
    with_stage(&in_use, at, |stage, _| {
        let (_, units) = stage.units().expect("the units read");
        assert_eq!(units.len(), 3, "{:?}", units.keys().collect::<Vec<_>>());
        assert!((units.values()).all(|unit| unit.outputs().len() == 1));
    });
}

#[test]
fn an_outline_edit_renames_the_one_heading_it_changes() {
    let opening = opening();
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    let page = "# Guide\n\nA list.\n\n## Caps\n\nAt most 100 items.\n\n## Limits\n\nThe cap again.\n\n## next_item\n\nIt adds one.\n";
    for (from, to) in [("next_item", "next_items"), ("Limits", "Limitsy")] {
        let dir = guide_project(&opening, page);
        let ties = [
            ("max_items", "Caps"),
            ("max_items", "Limits"),
            ("next_item", "next_item"),
        ];
        tie_pages(&dir, &opening, &ties);
        let read = folder(&dir, &opening);
        let at = read.at().expect("the project reads");
        let path = outline(&at);
        let was = with_stage(&in_use, at, |stage, at| {
            let facts = LandFacts::made((ChangeId::made(None), LandKind::Carry, at.design()));
            let mut rows = at.editing();
            let wrote = stage.after_land(&facts, &mut rows).expect("the land");
            (wrote.files().get(&path).cloned().flatten()).expect("the land writes it")
        });
        let Whole(was) = Whole::printed(&was);
        let now = was.replace(&format!("## {from}\n"), &format!("## {to}\n"));
        assert_ne!(was, now);
        let outline_file = dir.path().join(path.to_string());
        fair_os::Disk::make_dir(outline_file.parent().expect("a folder")).expect("the kept folder");
        (outline_file.as_path())
            .write_whole(&Whole(now.clone()))
            .expect("the person's edit");
        let read = folder(&dir, &opening);
        let at = read.at().expect("the project reads");
        let repository = repository(&dir, &opening);
        let was = repository.put(&Whole(was)).expect("the blob is stored");
        let now = repository.put(&Whole(now)).expect("the blob is stored");
        with_stage(&in_use, at, |stage, at| {
            let (_, units) = stage.units().expect("the units read");
            let ours = UnitPaths::of_deliverable(units.values().map(std::sync::Arc::as_ref));
            let blobs = EditBlobs::Recorded {
                was,
                now: Some(now),
            };
            let edits = ours.edits(&[HandEdit::made((&path, &blobs, &repository))]);
            let mut facts = LandFacts::made((ChangeId::made(None), LandKind::Back, at.design()));
            facts.edits = &edits;
            let mut rows = at.editing();
            let wrote = stage.after_land(&facts, &mut rows).expect("the land");
            let written = (wrote.files().get(&guide()).cloned().flatten()).expect("the page");
            let Whole(written) = Whole::printed(&written);
            assert_eq!(
                written,
                page.replace(&format!("## {from}\n"), &format!("## {to}\n"))
            );
        });
    }
}

#[test]
fn the_root_page_of_a_folder_is_its_index_whatever_the_plan_says() {
    let opening = opening();
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    let dir = handbook(&opening, &[], |at| {
        let (max, next) = (node(at, "max_items"), node(at, "next_item"));
        plan_json(&[
            planned("README.md", false, &[("Contents", &[max, next])]),
            planned("limits.md", false, &[("Limits", &[max])]),
        ])
    });
    let read = folder(&dir, &opening);
    let at = read.at().expect("the project reads");
    with_stage(&in_use, at, |stage, at| {
        let (_, units) = stage.units().expect("the units read");
        let keys: Vec<UnitKey> = units.keys().cloned().collect();
        let order = stage
            .order(&fair_layer::OrderFacts::made(&keys[..]))
            .expect("the order");
        let root = keys
            .iter()
            .find(|key| key.to_string().contains("readme"))
            .expect("the root page");
        let topic: RepoPath = "docs/limits.md".parse().expect("a path");
        assert!((order[root].needs).contains(&fair_layer::Token::Content(topic)));
        assert!((units[root].landed().iter()).any(|entry| entry.covers(&outline(at))));
    });
}

#[test]
fn a_seeded_plan_names_each_file_once() {
    let opening = opening();
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    let project_fair = "# fair 1.0\ndeliver.page handbook { path = \"../docs\", index = \"index.md\", reach = internals, covers = { limits, index } }\n";
    let dir = project(
        &opening,
        &[
            ("project.fair", project_fair),
            (
                "limits/items.fair",
                "# fair\nconst max_items: int = 100\nconst min_items: int = 2\n",
            ),
            ("index/items.fair", "# fair\nconst shelf: int = 3\n"),
        ],
        "",
    );
    tie_pages(&dir, &opening, &[("limits.max_items", "limits.md#Cap")]);
    let read = folder(&dir, &opening);
    let at = read.at().expect("the project reads");
    with_stage(&in_use, at, |stage, _| {
        let (_, units) = stage.units().expect("the units read");
        let files: Vec<RepoPath> = (units.values())
            .flat_map(|unit| unit.outputs())
            .filter_map(|entry| entry.as_file().cloned())
            .collect();
        let once: BTreeSet<RepoPath> = files.iter().cloned().collect();
        assert_eq!(files.len(), once.len(), "{files:?}");
        let keys: Vec<UnitKey> = units.keys().cloned().collect();
        let mut facts = TaskFacts::made((&keys[..], Direction::Carry));
        facts.stale = &keys;
        let brief = fair_base::Plainly(&stage.brief(&facts).expect("a brief")).to_string();
        for (heading, item) in [
            ("Cap", "limits.max_items"),
            ("Limits", "limits.min_items"),
            ("Index", "index.shelf"),
        ] {
            let asked = format!("  - `## {heading}` (covers `{item}`)");
            assert_eq!(brief.matches(&asked).count(), 1, "{asked}\n{brief}");
        }
    });
}

#[test]
fn a_page_with_two_dots_inside_its_name_is_planned_and_one_that_climbs_is_not() {
    let opening = opening();
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    let dir = handbook(&opening, &[], |at| {
        let (max, next) = (node(at, "max_items"), node(at, "next_item"));
        plan_json(&[
            planned("README.md", true, &[("Contents", &[max, next])]),
            planned("v1..v2.md", false, &[("Limits", &[max])]),
            planned("../out.md", false, &[("Next", &[next])]),
        ])
    });
    let read = folder(&dir, &opening);
    let at = read.at().expect("the project reads");
    with_stage(&in_use, at, |stage, _| {
        let (_, units) = stage.units().expect("the units read");
        let files: BTreeSet<String> = (units.values())
            .flat_map(|unit| unit.outputs())
            .filter_map(|entry| Some(entry.as_file()?.to_string()))
            .collect();
        let expected = ["docs/README.md", "docs/v1..v2.md"].map(str::to_owned);
        assert_eq!(files, expected.into());
    });
}

#[test]
fn an_index_page_is_out_of_date_only_for_pages_it_waits_for() {
    let opening = opening();
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    let notes: RepoPath = "guide.md".parse().expect("a path");
    for (kind, lists) in [
        ("kind = guide", false),
        ("kind = overview", true),
        ("indexes = { notes }", true),
    ] {
        let project_fair = format!(
            "# fair 1.0\ndeliver.page notes {{ path = \"../guide.md\", covers = {{ next_item }} }}\ndeliver.page handbook {{ path = \"../docs\", {kind}, covers = {{ limits, next_item }} }}\n"
        );
        let files = [
            ("project.fair", project_fair.as_str()),
            ("items.fair", ITEMS),
            ("next.fair", NEXT),
        ];
        let dir = project(&opening, &files, "# Notes\n\n## One\n\nText.\n");
        let read = folder(&dir, &opening);
        let at = read.at().expect("the project reads");
        let (max, next) = (node(&at, "max_items"), node(&at, "next_item"));
        let plan = plan_json(&[
            planned("README.md", true, &[("Contents", &[max, next])]),
            planned("limits.md", false, &[("Limits", &[max])]),
        ]);
        let handbook = node(&at, "handbook");
        let saved = dir
            .path()
            .join(format!(".fair/docs/{handbook}/doc_map/plan.json"));
        fair_os::Disk::make_dir(saved.parent().expect("a folder")).expect("the kept folder");
        (saved.as_path())
            .write_whole(&Whole(plan))
            .expect("the plan");
        let units = || {
            let read = folder(&dir, &opening);
            let at = read.at().expect("the project reads");
            let revision = in_use.read(at);
            let stage = (revision.stages())
                .find(|stage| {
                    stage.stage().deliverable == handbook
                        && stage.stage().layer.name().name().as_str() == "document"
                })
                .unwrap_or_else(|| panic!("the folder's stage with {kind}"));
            let units = stage.units().expect("the units read").1.clone();
            let keys: Vec<UnitKey> = units.keys().cloned().collect();
            let order = stage
                .order(&fair_layer::OrderFacts::made(&keys[..]))
                .expect("the order");
            (units, order)
        };
        let (before, order) = units();
        (dir.path().join("guide.md").as_path())
            .write_whole(&Whole("# Notes\n\n## Two\n\nText.\n".to_owned()))
            .expect("the other page changes");
        let (after, _) = units();
        for (key, unit) in &before {
            let index = key.to_string().contains("readme");
            let waits = (order.get(key)).is_some_and(|reads| {
                reads
                    .needs
                    .contains(&fair_layer::Token::Content(notes.clone()))
            });
            let stale = after[key].also() != unit.also();
            assert_eq!(
                (waits, stale),
                (index && lists, index && lists),
                "{kind} {key}"
            );
        }
    }
}

#[test]
fn a_brief_for_several_pages_gives_the_links_of_each() {
    let opening = opening();
    let in_use = InUse::new(Docs.kinds(), Docs.derived(), &[], &[]).expect("the kinds read");
    let files = [(
        "docs/README.md",
        "# Handbook\n\n## Contents\n\nAll of it.\n",
    )];
    let dir = handbook(&opening, &files, |at| {
        let (max, next) = (node(at, "max_items"), node(at, "next_item"));
        plan_json(&[
            planned("README.md", true, &[("Contents", &[max, next])]),
            planned("limits.md", false, &[("Limits", &[max])]),
            planned("deep/next.md", false, &[("Next", &[next])]),
        ])
    });
    let read = folder(&dir, &opening);
    let at = read.at().expect("the project reads");
    with_stage(&in_use, at, |stage, _| {
        let (_, units) = stage.units().expect("the units read");
        let stale: Vec<UnitKey> = (units.keys())
            .filter(|key| !key.to_string().contains("readme"))
            .cloned()
            .collect();
        assert_eq!(stale.len(), 2);
        let mut facts = TaskFacts::made((&stale[..], Direction::Carry));
        facts.stale = &stale;
        let brief = fair_base::Plainly(&stage.brief(&facts).expect("a brief")).to_string();
        for link in ["(./README.md)", "(../README.md)"] {
            assert!(brief.contains(link), "{link}\n{brief}");
        }
        let links = |page: &str| {
            let from = brief.find(&format!("From `{page}`:")).expect("its links");
            let rest = &brief[from + 1..];
            rest[..rest.find("From `").unwrap_or(rest.len())].to_owned()
        };
        assert!(links("docs/limits.md").contains("(./README.md)"), "{brief}");
        assert!(
            links("docs/deep/next.md").contains("(../README.md)"),
            "{brief}"
        );
    });
}
