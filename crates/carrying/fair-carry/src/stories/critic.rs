//! Stories for automatic post-`bodies` adversarial critic and finding-scoped cross-tile
//! consolidator passes on `adopted = true` deliverables.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use std::sync::{Arc, Mutex};

use fair_base::{
    Codes, FilesAs as _, InDeliverable, Name, PartKey, ReadKind, RepoDir, RepoEntry, RepoPath, Tier,
};
use fair_form::{Format as _, Whole};
use fair_lang::{
    CodeFolder, Covering, DeliverableOf, FieldType, KindDecl, KindField, KindName, LayerName,
};
use fair_layer::{
    Accepting, AnyKind, Audits, BriefText, ChangedFiles, CriticFinding, Direction, Findings,
    HandEdit, Index, Layer, LayerError, LayerFacts, Offered, OrderFacts, Over, PartRead, Reads,
    ReadsEdits, Referrers, ResultWakes, RunsPrograms, RunsTasks, ShapeMoved, StageProgram, Steps,
    Target, TargetKind, TaskOver, Token, UnitKey, Units, Unrealized, Writing,
};
use fair_project::{Diff, StatedTies};

use super::{Host, Story, ended, refusals, seam_report};
use crate::slot::Action;
use crate::{Said, SeatId, TaskId, TaskStart, TaskWhy, Verdict};

static ADOPTED: KindField = KindField {
    name: fair_base::fixed!(Name, "adopted"),
    ty: FieldType::bool(false),
    about: "whether the deliverable runs automatic post-bodies adversarial auditing",
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Codes)]
#[codes(word = "pkg")]
enum PkgFinding {
    /// Consolidated source file triggered a design check failure.
    #[codes(code = "broken_design", severity = Error)]
    BrokenDesign,
}

static PKG_KIND: KindDecl<CodeFolder, Covering> = KindDecl {
    name: fair_base::fixed!(KindName, "pkg"),
    about: "a multi-module crate deliverable for critic and consolidator stories",
    fields: &[&ADOPTED],
    scope: Covering,
    form: CodeFolder,
    codes: PkgFinding::DECLARED,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Codes)]
#[codes(word = "tests")]
enum TestsFinding {
    /// Full verification observed a test/body version mismatch.
    #[codes(code = "mismatch", severity = Error)]
    Mismatch,
    /// Full verification found what it does not check.
    #[codes(code = "unchecked", severity = Gap)]
    Unchecked,
}

static TESTS_KIND: KindDecl<CodeFolder, Covering> = KindDecl {
    name: fair_base::fixed!(KindName, "tests"),
    about: "a covering verification suite owning crate tests/ for cross-stage gate stories",
    fields: &[],
    scope: Covering,
    form: CodeFolder,
    codes: TestsFinding::DECLARED,
};

struct PkgShape {
    folder: RepoDir,
    adopted: bool,
    nodes: Vec<(fair_base::NodeKey, String)>,
}

fn pkg_shape(over: &Over<'_>, own: DeliverableOf<'_, CodeFolder, Covering>) -> PkgShape {
    let design = over.design();
    let nodes = over
        .nodes()
        .filter_map(fair_lang::Part::as_node)
        .filter(|node| !design.deliverables().declares(&node.key))
        .map(|node| {
            let full = node.name().to_string();
            let leaf = full.rsplit('.').next().unwrap_or(&full).to_owned();
            (node.key, leaf)
        })
        .collect();
    PkgShape {
        folder: own.ships().clone(),
        adopted: own.deliverable().truth(&ADOPTED),
        nodes,
    }
}

struct PkgBodiesLayer {
    facts: LayerFacts,
    wait_for_tests: bool,
}

impl Layer for PkgBodiesLayer {
    type Shape = PkgShape;
    type Form = CodeFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        &self.facts
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, CodeFolder, Covering>,
    ) -> Result<PkgShape, LayerError> {
        Ok(pkg_shape(over, own))
    }

    fn units(&self, _over: &Over<'_>, shape: &PkgShape, units: &mut Units) {
        for (key, name) in &shape.nodes {
            let rel: InDeliverable = format!("src/{name}.rs").parse().unwrap();
            let path: RepoPath = format!("{}{rel}", shape.folder).parse().unwrap();
            units
                .unit(UnitKey::of_file(&rel))
                .write(RepoEntry::File(path.clone()))
                .find(RepoEntry::File(path))
                .read(PartKey::Section(*key), PartRead::Content);
        }
    }

    fn steps(&self, _: Direction) -> Steps<'_, PkgShape> {
        Steps::judgement()
    }

    fn brief(&self, task: &TaskOver<'_, PkgShape>) -> Result<BriefText, LayerError> {
        let mut brief = task.new_brief();
        brief.push(fair_base::CitedText::from("Implement the tile module."));
        Ok(brief)
    }

    fn accept(
        &self,
        _task: &TaskOver<'_, PkgShape>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        for path in offered.changed().paths() {
            let text = path.as_str();
            if !text.contains("/src/") {
                continue;
            }
            if let Some(Whole(body)) = offered.files().read_as::<Whole>(path)?.present()?
                && body.contains("#[allow(")
            {
                out.refuse(fair_base::CitedText::from(&format!(
                    "{path}: production `#[allow(...)]` is forbidden by bodies accept gate"
                )));
            }
        }
        Ok(())
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<PkgShape>> {
        Some(self)
    }

    fn audits(&self) -> Option<&dyn Audits<PkgShape>> {
        Some(self)
    }

    fn edits(&self) -> Option<&dyn ReadsEdits<PkgShape>> {
        Some(self)
    }

    fn check(
        &self,
        over: &Over<'_>,
        shape: &PkgShape,
        found: &mut Findings,
    ) -> Result<(), LayerError> {
        for (_, name) in &shape.nodes {
            let path: RepoPath = format!("{}src/{name}.rs", shape.folder).parse().unwrap();
            if let Some(Whole(body)) = over.files().read_as::<Whole>(&path)?.present()?
                && body.contains("BROKEN_DESIGN")
            {
                found.finding(
                    PkgFinding::BrokenDesign.declared(),
                    fair_base::said!(&format!("{path}: BROKEN_DESIGN marker failed design check")),
                );
            }
        }
        Ok(())
    }

    fn unrealized(
        &self,
        over: &Over<'_>,
        shape: &PkgShape,
        unit: &UnitKey,
    ) -> Result<Unrealized, LayerError> {
        let mut lacks = Unrealized::default();
        for (key, name) in &shape.nodes {
            let rel: InDeliverable = format!("src/{name}.rs").parse().unwrap();
            if UnitKey::of_file(&rel) != *unit {
                continue;
            }
            let path: RepoPath = format!("{}{rel}", shape.folder).parse().unwrap();
            if let Some(Whole(body)) = over.files().read_as::<Whole>(&path)?.present()?
                && body.contains("UNREALIZED")
            {
                lacks.nodes.insert(*key);
            }
        }
        Ok(lacks)
    }
}

impl RunsTasks<PkgShape> for PkgBodiesLayer {
    fn order(
        &self,
        over: &Over<'_>,
        _shape: &PkgShape,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        let covered_pkg = over
            .design()
            .deliverables()
            .of(&PKG_KIND)
            .next()
            .map(|pkg| pkg.deliverable().key);
        if !self.wait_for_tests
            || over
                .design()
                .deliverables()
                .of(&TESTS_KIND)
                .next()
                .is_none()
            || covered_pkg != Some(over.deliverable().key)
        {
            return Ok(BTreeMap::new());
        }
        let need = Token::Skeleton(PartKey::Section(over.deliverable().key));
        let mut out = BTreeMap::new();
        for unit in facts.units {
            out.insert(
                unit.clone(),
                Reads {
                    gives: BTreeSet::new(),
                    needs: BTreeSet::from([need.clone()]),
                },
            );
        }
        Ok(out)
    }
}

struct PkgCommentsLayer(LayerFacts);

impl Layer for PkgCommentsLayer {
    type Shape = PkgShape;
    type Form = CodeFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        &self.0
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, CodeFolder, Covering>,
    ) -> Result<PkgShape, LayerError> {
        Ok(pkg_shape(over, own))
    }

    fn units(&self, _over: &Over<'_>, shape: &PkgShape, units: &mut Units) {
        for (key, name) in &shape.nodes {
            let rel: InDeliverable = format!("docs/{name}.md").parse().unwrap();
            let path: RepoPath = format!("{}{rel}", shape.folder).parse().unwrap();
            let body_rel: InDeliverable = format!("src/{name}.rs").parse().unwrap();
            units
                .unit(UnitKey::of_file(&rel))
                .write(RepoEntry::File(path))
                .read(PartKey::Section(*key), PartRead::Content)
                .wait_on(
                    fair_base::fixed!(LayerName, "bodies"),
                    UnitKey::of_file(&body_rel),
                );
        }
    }

    fn steps(&self, _: Direction) -> Steps<'_, PkgShape> {
        Steps::judgement()
    }

    fn brief(&self, task: &TaskOver<'_, PkgShape>) -> Result<BriefText, LayerError> {
        let mut brief = task.new_brief();
        brief.push(fair_base::CitedText::from(
            "Write comments/docs from verified bodies.",
        ));
        Ok(brief)
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<PkgShape>> {
        Some(self)
    }
}

impl RunsTasks<PkgShape> for PkgCommentsLayer {}

impl ReadsEdits<PkgShape> for PkgBodiesLayer {
    fn units_of_edit(
        &self,
        over: &Over<'_>,
        _shape: &PkgShape,
        edit: &HandEdit,
    ) -> Result<Option<Vec<UnitKey>>, LayerError> {
        if edit.removed() {
            return Ok(None);
        }
        let (Some(was), Some(now)) = (
            edit.was_code(over.reading())?,
            edit.now_code(over.reading())?,
        ) else {
            return Ok(None);
        };
        if was.same_code(&now) {
            return Ok(Some(Vec::new()));
        }
        Ok(None)
    }

    fn shapes(
        &self,
        _over: &Over<'_>,
        shape: &PkgShape,
        changed: ChangedFiles<'_>,
    ) -> Result<Vec<ShapeMoved>, LayerError> {
        let mut moved = Vec::new();
        let prefix = shape.folder.to_string();
        for path in changed.paths() {
            if !path.as_str().starts_with(&prefix) {
                continue;
            }
            if let Some(Whole(body)) = changed.read::<Whole>(path)?.present()?
                && body.contains("SHAPE_MOVED")
            {
                let json = format!(r#"{{"item":{{"path":"{path}","symbol":"B"}},"shape":null}}"#);
                let fair_form::Json(shape_moved) =
                    fair_form::Json::<ShapeMoved>::read_bytes(json.as_bytes())
                        .expect("valid ShapeMoved fixture");
                moved.push(shape_moved);
            }
        }
        Ok(moved)
    }

    fn tracks_referrers(&self) -> bool {
        true
    }

    fn referrers(
        &self,
        _over: &Over<'_>,
        shape: &PkgShape,
        shapes: &[ShapeMoved],
        _index: Option<&Index>,
    ) -> Result<Referrers, LayerError> {
        let mut out = Referrers::default();
        if !shapes.is_empty() && shape.nodes.iter().any(|(_, name)| name == "c") {
            let rel: InDeliverable = "src/c.rs".parse().unwrap();
            out.sure.push((UnitKey::of_file(&rel), shapes.to_vec()));
        }
        Ok(out)
    }
}

impl Audits<PkgShape> for PkgBodiesLayer {
    fn audits(&self, _over: &Over<'_>, shape: &PkgShape) -> bool {
        shape.adopted
    }

    fn consolidator_path(&self, over: &Over<'_>, shape: &PkgShape, path: &RepoPath) -> bool {
        let prefix = shape.folder.to_string();
        let Some(rel) = path.as_str().strip_prefix(&prefix) else {
            return false;
        };
        let is_rs = (rel.starts_with("src/") || rel.starts_with("tests/"))
            && std::path::Path::new(rel)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("rs"));
        is_rs && over.files().is_file(path).unwrap_or(false)
    }

    fn critic_brief(
        &self,
        _over: &Over<'_>,
        shape: &PkgShape,
        pass: u32,
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        let mut text = String::new();
        let _ = writeln!(
            text,
            "Read-only adversarial audit (pass {pass}) for `{}`.\nCross-Crate Adversarial Audit Checklist:\n- Algorithmic edge cases\n- Module cohesion & visibility hygiene",
            shape.folder
        );
        brief.push(fair_base::CitedText::from(&text));
        Ok(())
    }

    fn consolidator_brief(
        &self,
        _over: &Over<'_>,
        shape: &PkgShape,
        pass: u32,
        files: &[RepoPath],
        findings: &[CriticFinding],
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        let mut text = String::new();
        let _ = writeln!(
            text,
            "Finding-scoped consolidator (pass {pass}) for `{}`.",
            shape.folder
        );
        for path in files {
            let _ = writeln!(text, "- granted: `{path}`");
        }
        for finding in findings {
            let _ = writeln!(text, "- finding: {}", fair_base::Plainly(&finding.text));
        }
        brief.push(fair_base::CitedText::from(&text));
        Ok(())
    }
}

struct TestsShape {
    target_tests_dir: RepoDir,
    target_src_dir: RepoDir,
    pkg_src_files: Vec<RepoPath>,
    nodes: Vec<fair_base::NodeKey>,
}

#[derive(Clone)]
struct ProgramVerify {
    runs: Arc<Mutex<Vec<bool>>>,
    finds: Finds,
}

/// What full verification finds besides its run.
#[derive(Clone, Copy)]
enum Finds {
    /// Nothing.
    Nothing,
    /// A mismatch of the test's version with the body's.
    VersionMismatch,
    /// This gap, which only its judgement knows.
    Gap(&'static str),
    /// Nothing, but a person stops the second full run.
    Stopped,
}

struct TestsAdaptersLayer {
    facts: LayerFacts,
    writes_src: bool,
    after_bodies: bool,
    verify: Option<ProgramVerify>,
}

impl Layer for TestsAdaptersLayer {
    type Shape = TestsShape;
    type Form = CodeFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        &self.facts
    }

    fn shape(
        &self,
        over: &Over<'_>,
        _own: DeliverableOf<'_, CodeFolder, Covering>,
    ) -> Result<TestsShape, LayerError> {
        let design = over.design();
        let pkg_dir = design.deliverables().of(&PKG_KIND).next().map_or_else(
            || fair_base::fixed!(RepoDir, "pkg"),
            |pkg| pkg.ships().clone(),
        );
        let target_tests_dir: RepoDir = format!("{pkg_dir}tests/").parse().unwrap();
        let target_src_dir: RepoDir = format!("{pkg_dir}src/").parse().unwrap();
        let mut nodes = Vec::new();
        let mut pkg_src_files = Vec::new();
        for node in over
            .nodes()
            .filter_map(fair_lang::Part::as_node)
            .filter(|node| !design.deliverables().declares(&node.key))
        {
            nodes.push(node.key);
            pkg_src_files.push(format!("{pkg_dir}src/{}.rs", node.name()).parse().unwrap());
        }
        Ok(TestsShape {
            target_tests_dir,
            target_src_dir,
            pkg_src_files,
            nodes,
        })
    }

    fn units(&self, _over: &Over<'_>, shape: &TestsShape, units: &mut Units) {
        let key: UnitKey = fair_base::fixed!(UnitKey, "adapters");
        let unit = units
            .unit(key)
            .write(RepoEntry::Dir(shape.target_tests_dir.clone()));
        if self.writes_src {
            unit.write(RepoEntry::Dir(shape.target_src_dir.clone()));
        }
        for node in &shape.nodes {
            unit.read(PartKey::Section(*node), PartRead::Content);
        }
    }

    fn steps(&self, _: Direction) -> Steps<'_, TestsShape> {
        Steps::judgement()
    }

    fn brief(&self, task: &TaskOver<'_, TestsShape>) -> Result<BriefText, LayerError> {
        let mut brief = task.new_brief();
        brief.push(fair_base::CitedText::from("Write crate tests."));
        Ok(brief)
    }

    fn accept(
        &self,
        _task: &TaskOver<'_, TestsShape>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        for path in offered.changed().paths() {
            if !path.as_str().contains("/tests/") {
                continue;
            }
            if let Some(Whole(body)) = offered.files().read_as::<Whole>(path)?.present()?
                && (body.contains("fn stub_test") || !body.contains("assert"))
            {
                out.refuse(fair_base::CitedText::from(&format!(
                    "{path}: adapter quality gate refused hollow test without real assertions"
                )));
            }
        }
        Ok(())
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<TestsShape>> {
        Some(self)
    }

    fn runs(&self) -> Option<&dyn RunsPrograms<TestsShape>> {
        self.verify.is_some().then_some(self)
    }
}

impl RunsPrograms<TestsShape> for TestsAdaptersLayer {
    fn programs(&self, _shape: &TestsShape) -> Vec<StageProgram> {
        vec![StageProgram::host(fair_base::fixed!(
            RepoPath,
            "verify/oracle.rs"
        ))]
    }

    fn reached(&self, shape: &TestsShape, nodes: &BTreeSet<fair_base::NodeKey>) -> bool {
        shape.nodes.iter().any(|node| nodes.contains(node))
    }

    fn judge(
        &self,
        over: &Over<'_>,
        _shape: &TestsShape,
        outputs: &[(RepoPath, &Path)],
        stop: &fair_os::Stop,
        found: &mut Findings,
    ) -> Result<(), LayerError> {
        let (_, path) = outputs.first().expect("host meta file");
        let Some(Whole(meta)) = fair_os::Disk::read::<Whole>(path)
            .expect("read host meta file")
            .present()
            .expect("utf-8 host meta file")
        else {
            panic!("missing host meta file at {}", path.display());
        };
        let compile_only = meta.contains("compile_only=1");
        if let Some(verify) = &self.verify {
            verify.runs.lock().unwrap().push(compile_only);
            if matches!(verify.finds, Finds::Stopped)
                && *verify.runs.lock().unwrap() == [false, false]
            {
                stop.stop();
            }
            if let (Finds::Gap(gap), false) = (verify.finds, compile_only) {
                found.finding(TestsFinding::Unchecked.declared(), fair_base::said!(gap));
            }
            if !compile_only && matches!(verify.finds, Finds::VersionMismatch) {
                let src = over
                    .files()
                    .read_as::<Whole>(&fair_base::fixed!(RepoPath, "pkg/src/a.rs"))?
                    .present()?
                    .map_or_default(|Whole(s)| s);
                let test = over
                    .files()
                    .read_as::<Whole>(&fair_base::fixed!(RepoPath, "pkg/tests/fair_verify.rs"))?
                    .present()?
                    .map_or_default(|Whole(s)| s);
                if src.contains("V2") != test.contains("V2") {
                    found.finding(
                        TestsFinding::Mismatch.declared(),
                        fair_base::said!(
                            "pkg/tests/fair_verify.rs disagrees with pkg/src/a.rs version"
                        ),
                    );
                }
            }
        }
        Ok(())
    }
}

impl RunsTasks<TestsShape> for TestsAdaptersLayer {
    fn order(
        &self,
        over: &Over<'_>,
        shape: &TestsShape,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        let mut out = BTreeMap::new();
        if self.after_bodies {
            for unit in facts.units {
                let needs = shape
                    .pkg_src_files
                    .iter()
                    .cloned()
                    .map(Token::Content)
                    .collect();
                out.insert(
                    unit.clone(),
                    Reads {
                        gives: BTreeSet::new(),
                        needs,
                    },
                );
            }
            return Ok(out);
        }
        let Some(pkg) = over.design().deliverables().of(&PKG_KIND).next() else {
            return Ok(BTreeMap::new());
        };
        let give = Token::Skeleton(PartKey::Section(pkg.deliverable().key));
        for unit in facts.units {
            out.insert(
                unit.clone(),
                Reads {
                    gives: BTreeSet::from([give.clone()]),
                    needs: BTreeSet::new(),
                },
            );
        }
        Ok(out)
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum TestsKind {
    #[default]
    None,
    TestsOnly,
    TestsAndSrc,
    AfterBodies,
}

struct PkgSkeletonLayer(LayerFacts);

impl Layer for PkgSkeletonLayer {
    type Shape = PkgShape;
    type Form = CodeFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        &self.0
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, CodeFolder, Covering>,
    ) -> Result<PkgShape, LayerError> {
        Ok(pkg_shape(over, own))
    }

    fn units(&self, _over: &Over<'_>, shape: &PkgShape, units: &mut Units) {
        for (key, name) in &shape.nodes {
            let rel: InDeliverable = format!("skel/{name}.rs").parse().unwrap();
            let path: RepoPath = format!("{}{rel}", shape.folder).parse().unwrap();
            units
                .unit(UnitKey::of_file(&rel))
                .write(RepoEntry::File(path.clone()))
                .find(RepoEntry::File(path))
                .read(PartKey::Section(*key), PartRead::Content);
        }
    }

    fn steps(&self, _: Direction) -> Steps<'_, PkgShape> {
        Steps::judgement()
    }

    fn brief(&self, task: &TaskOver<'_, PkgShape>) -> Result<BriefText, LayerError> {
        Ok(task.new_brief())
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<PkgShape>> {
        Some(self)
    }
}

impl RunsTasks<PkgShape> for PkgSkeletonLayer {}

#[derive(Clone, Copy, Default)]
enum PkgLayers {
    #[default]
    BodiesOnly,
    WithComments,
    SkeletonAndComments,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum TargetChecks {
    #[default]
    None,
    Declared,
    DeclaredAndBodiesCompile,
    DeclaredWritten,
}

impl TargetChecks {
    fn runs_checks(self) -> bool {
        !matches!(self, Self::None)
    }

    fn bodies_runs_compile(self) -> bool {
        matches!(self, Self::DeclaredAndBodiesCompile)
    }
}

#[derive(Default)]
struct CriticTarget {
    tests: TestsKind,
    checks: TargetChecks,
    pkg_layers: PkgLayers,
    defers_doc_lints: bool,
    comments_runs_docs: bool,
    verify: Option<ProgramVerify>,
}

impl Target for CriticTarget {
    fn kinds(&self) -> Vec<AnyKind> {
        let mut pkg_layers: Vec<Box<dyn fair_layer::engine::LayerOf<CodeFolder, Covering>>> =
            Vec::new();
        if matches!(self.pkg_layers, PkgLayers::SkeletonAndComments) {
            let mut skeleton = LayerFacts::new(fair_base::fixed!(LayerName, "skeleton"));
            skeleton.tier = Some(Tier::STANDARD);
            skeleton.room = 1;
            skeleton.task_room = 1;
            skeleton.takes_findings = true;
            skeleton.result_wakes = ResultWakes::UnlessStanding;
            pkg_layers.push(Box::new(PkgSkeletonLayer(skeleton)));
        }
        let mut bodies = LayerFacts::new(fair_base::fixed!(LayerName, "bodies"));
        bodies.tier = Some(Tier::STANDARD);
        bodies.room = 1;
        bodies.task_room = 1;
        bodies.takes_findings = true;
        bodies.runs_checks = self.checks.runs_checks();
        bodies.runs_compile = self.checks.bodies_runs_compile();
        bodies.defers_doc_lints = self.defers_doc_lints;
        bodies.result_wakes = ResultWakes::UnlessStanding;
        bodies.rows.states = BTreeSet::from([fair_ties::TieRole::NONE]);
        bodies.rows.writes = BTreeSet::from([fair_ties::TieRole::NONE]);
        pkg_layers.push(Box::new(PkgBodiesLayer {
            facts: bodies,
            wait_for_tests: self.tests != TestsKind::AfterBodies,
        }));
        if matches!(
            self.pkg_layers,
            PkgLayers::WithComments | PkgLayers::SkeletonAndComments
        ) {
            let mut comments = LayerFacts::new(fair_base::fixed!(LayerName, "comments"));
            comments.upstream = vec![fair_base::fixed!(LayerName, "bodies")];
            comments.tier = Some(Tier::STANDARD);
            comments.room = 1;
            comments.task_room = 1;
            comments.takes_findings = true;
            if self.comments_runs_docs {
                comments.runs_checks = true;
                comments.runs_docs = true;
                comments.defers_doc_lints = false;
            }
            comments.result_wakes = ResultWakes::UnlessStanding;
            pkg_layers.push(Box::new(PkgCommentsLayer(comments)));
        }
        let mut kinds = vec![
            TargetKind {
                decl: &PKG_KIND,
                layers: pkg_layers,
                rows: Vec::new(),
                indexer: Some(Box::new(super::note::NoIndexer)),
                kept: fair_base::fixed!(Name, "pkg"),
            }
            .into_any(),
        ];
        if self.tests != TestsKind::None {
            let mut adapters = LayerFacts::new(fair_base::fixed!(LayerName, "adapters"));
            adapters.tier = Some(Tier::STANDARD);
            adapters.room = 1;
            adapters.task_room = 1;
            adapters.takes_findings = true;
            if self.checks == TargetChecks::DeclaredWritten {
                adapters.checks_written = true;
            } else {
                adapters.runs_checks = self.checks.runs_checks();
            }
            adapters.result_wakes = ResultWakes::UnlessStanding;
            kinds.push(
                TargetKind {
                    decl: &TESTS_KIND,
                    layers: vec![Box::new(TestsAdaptersLayer {
                        facts: adapters,
                        writes_src: self.tests == TestsKind::TestsAndSrc,
                        after_bodies: self.tests == TestsKind::AfterBodies,
                        verify: self.verify.clone(),
                    })],
                    rows: Vec::new(),
                    indexer: None,
                    kept: fair_base::fixed!(Name, "tests"),
                }
                .into_any(),
            );
        }
        kinds
    }
}

fn critic_story(design: &str, with_tests_kind: bool) -> Story {
    critic_story_with_checks(design, with_tests_kind, false, Vec::new())
}

fn critic_story_with_checks(
    design: &str,
    with_tests_kind: bool,
    with_checks: bool,
    runs: Vec<fair_os::End>,
) -> Story {
    Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        runs,
        Box::new(CriticTarget {
            tests: if with_tests_kind {
                TestsKind::TestsOnly
            } else {
                TestsKind::None
            },
            checks: if with_checks {
                TargetChecks::Declared
            } else {
                TargetChecks::None
            },
            ..CriticTarget::default()
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
    )
}

fn task_whys(host: &Host<'_>, task: TaskId) -> Vec<TaskWhy> {
    host.carrying
        .slot()
        .change()
        .expect("running change")
        .tasks()
        .into_iter()
        .find(|view| view.id == task)
        .expect("task exists")
        .why
}

fn working_with_why(host: &Host<'_>, why: TaskWhy) -> Option<TaskStart> {
    host.working
        .values()
        .find(|start| task_whys(host, start.task).contains(&why))
        .cloned()
}

fn grant_paths(host: &Host<'_>, task: TaskId) -> Vec<String> {
    host.carrying
        .task_grant(&host.story.engine, &host.story.repo, task)
        .expect("task grant")
        .into_iter()
        .map(|entry| entry.to_string())
        .collect()
}

fn finish_initial_bodies(host: &mut Host<'_>) -> (BTreeSet<SeatId>, BTreeSet<String>) {
    let mut seats = BTreeSet::new();
    let mut layers = BTreeSet::new();
    loop {
        let next_body = host
            .working
            .values()
            .find(|start| {
                let why = task_whys(host, start.task);
                !why.contains(&TaskWhy::Critic) && !why.contains(&TaskWhy::Consolidate)
            })
            .cloned();
        let Some(start) = next_body else {
            break;
        };
        seats.insert(start.seat);
        layers.insert(host.stage(start.task).layer.name().as_str().to_owned());
        let grant = host
            .carrying
            .task_grant(&host.story.engine, &host.story.repo, start.task)
            .unwrap();
        let mut diff = Diff::new();
        for entry in grant {
            match entry {
                RepoEntry::File(path) => {
                    let body = format!("pub fn item() -> i32 {{ 1 }} // {}\n", path.as_str());
                    diff.extend(host.story.writing(path, &body));
                }
                RepoEntry::Dir(dir) => {
                    let path: RepoPath = format!("{dir}edge.rs").parse().unwrap();
                    let body = "#[test]\nfn edge_initial() { assert_eq!(1, 1); }\n";
                    diff.extend(host.story.writing(path, body));
                }
            }
        }
        assert!(matches!(
            host.hand(&start, diff, StatedTies::default()),
            Verdict::Holds { .. }
        ));
    }
    (seats, layers)
}

const TWO_ITEMS: &str = "# fair 1.0\n\
    via deliver.pkg { path = \"../pkg\", adopted = true }\n\
    enum a = x | y\n\
    enum b = p | q\n";

/// The code is indexed while a worker writes, and a result that may move a shape is judged once it is.
#[test]
fn a_result_that_may_move_a_shape_waits_for_the_code_index() {
    let story = critic_story(TWO_ITEMS, false);
    let mut host = Host::start(&story);
    assert_eq!(story.index.made(), 1);

    // The index is still being made as the worker hands back.
    let state = &mut host.carrying.state;
    state.work.edit(&mut state.clock).indexed = None;
    let start = find_working_by_grant(&host, |g| g == ["pkg/src/a.rs"]);
    let path = fair_base::fixed!(RepoPath, "pkg/src/a.rs");
    let diff = story.writing(path, "pub const A: i32 = 1;\n");
    let next = host.handed(&start, diff, StatedTies::default());
    let asked: Vec<_> = (next.actions().iter())
        .filter_map(|action| match action {
            Action::Read(read) => Some(read.kind()),
            _ => None,
        })
        .collect();
    assert!(asked.contains(&ReadKind::INDEX), "{asked:?}");
    assert!(!asked.contains(&ReadKind::JUDGE), "{asked:?}");

    host.go(next);
    assert!(matches!(host.verdict(start.task), Verdict::Holds { .. }));
}

/// Outputs that stand as they are move no shape, so a host that takes them over indexes nothing.
#[test]
fn a_takeover_of_code_that_stands_makes_no_code_index() {
    let files = [
        ("design/project.fair", TWO_ITEMS),
        ("pkg/src/a.rs", "pub const A: i32 = 1;\n"),
        ("pkg/src/b.rs", "pub const B: i32 = 1;\n"),
    ];
    let story = Story::with_target(
        &files.map(|(path, text)| (path.to_owned(), text.to_owned())),
        Vec::new(),
        Box::new(CriticTarget::default()),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
    );
    let host = Host::start(&story);
    assert_eq!(host.imports_read, 1, "{:?}", host.said);
    assert_eq!(story.index.made(), 0);
}

/// An indexer fails over a repository with no manifest at its root, say. It is said once, and the change goes on without an index.
#[test]
fn an_index_that_fails_is_said_once_and_holds_no_change() {
    let story = critic_story(TWO_ITEMS, false);
    story.index.fail(fair_base::said!("no projects"));
    let mut host = Host::start(&story);
    finish_initial_bodies(&mut host);
    let critic = working_with_why(&host, TaskWhy::Critic).expect("the critic opens");
    let verdict = host.hand(&critic, Diff::new(), StatedTies::default());
    assert!(matches!(verdict, Verdict::Holds { .. }));
    assert!(host.change().is_none(), "{:?}", host.said);

    let failed = (host.said.iter())
        .filter(|said| matches!(said, Said::Failed { read, .. } if *read == ReadKind::INDEX));
    assert_eq!(failed.count(), 1, "{:?}", host.said);
}

#[test]
fn critic_clean_verdict_settles_adopted_crate_in_zero_consolidator_passes() {
    let design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\", adopted = true }\n\
        enum a = x | y\n\
        enum b = p | q\n";
    let story = critic_story(design, false);
    let mut host = Host::start(&story);

    finish_initial_bodies(&mut host);

    let critic = working_with_why(&host, TaskWhy::Critic).expect("critic pass 1 opens");
    assert!(
        grant_paths(&host, critic.task).is_empty(),
        "read-only critic must have an empty write grant"
    );
    let brief = host
        .carrying
        .brief(&story.engine, &story.repo, critic.task)
        .unwrap();
    let brief_text = fair_base::Plainly(&brief).to_string();
    assert!(
        brief_text.contains("Cross-Crate Adversarial Audit Checklist"),
        "{brief_text}"
    );

    // Verify read-only enforcement: any file edit by the critic is refused.
    let rogue_edit = story.writing(fair_base::fixed!(RepoPath, "pkg/src/a.rs"), "// rogue\n");
    let Verdict::SentBack { refused } = host.hand(&critic, rogue_edit, StatedTies::default())
    else {
        panic!("read-only critic edit must be refused");
    };
    assert!(
        refusals(&refused)
            .iter()
            .any(|line| line.contains("outside what your task may write")),
        "{refused:?}"
    );

    // Clean verdict (zero findings, empty diff) settles immediately with 0 consolidator passes.
    assert!(matches!(
        host.hand(&critic, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    assert_eq!(host.change(), None, "change must land and settle cleanly");
    assert!(
        host.said.iter().any(|s| matches!(s, Said::Settled { .. })),
        "expected Said::Settled: {:?}",
        host.said
    );
}

#[test]
fn critic_cross_tile_finding_spawns_scoped_consolidator_and_settles_on_pass_1() {
    let design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\", adopted = true }\n\
        enum a = x | y\n\
        enum b = p | q\n\
        enum c = m | n\n";
    let story = critic_story(design, false);
    let mut host = Host::start(&story);

    finish_initial_bodies(&mut host);

    let critic1 = working_with_why(&host, TaskWhy::Critic).expect("critic pass 1 opens");
    let report = super::seam_report_for(
        "pkg/src/a.rs",
        "Cross-tile mismatch. The contract in pkg/src/c.rs is correct.",
        "Align both helpers with pkg/src/c.rs without editing that file.",
        &["pkg/src/b.rs"],
    );
    let (next, _) = host
        .carrying
        .mover()
        .reported(critic1.task, report)
        .unwrap();
    host.go(next);
    assert!(matches!(
        host.hand(&critic1, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));

    // Exactly 1 finding-scoped consolidator spans ONLY pkg/src/a.rs and pkg/src/b.rs (never c.rs).
    let consolidators: Vec<TaskStart> = host
        .working
        .values()
        .filter(|start| task_whys(&host, start.task).contains(&TaskWhy::Consolidate))
        .cloned()
        .collect();
    assert_eq!(
        consolidators.len(),
        1,
        "expected 1 merged cross-tile consolidator"
    );
    let consol = consolidators[0].clone();
    let granted = grant_paths(&host, consol.task);
    assert_eq!(
        granted,
        vec!["pkg/src/a.rs".to_owned(), "pkg/src/b.rs".to_owned()],
        "consolidator write grant must strictly equal the finding cluster"
    );

    // Attempt to touch 3rd ungranted file pkg/src/c.rs must be REFUSED.
    let mut bad_diff = story.writing(
        fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
        "pub fn item() -> i32 { 2 }\n",
    );
    bad_diff.extend(story.writing(
        fair_base::fixed!(RepoPath, "pkg/src/c.rs"),
        "// ungranted edit\n",
    ));
    let Verdict::SentBack { refused } = host.hand(&consol, bad_diff, StatedTies::default()) else {
        panic!("consolidator edit to ungranted pkg/src/c.rs must be refused");
    };
    assert!(
        refusals(&refused)
            .iter()
            .any(|line| line.contains("pkg/src/c.rs") && line.contains("outside")),
        "{refused:?}"
    );

    // Scoped fix across pkg/src/a.rs and pkg/src/b.rs passes and triggers fresh Critic pass 2.
    let mut good_diff = story.writing(
        fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
        "pub fn item() -> i32 { 42 } // consolidated a\n",
    );
    good_diff.extend(story.writing(
        fair_base::fixed!(RepoPath, "pkg/src/b.rs"),
        "pub fn item() -> i32 { 42 } // consolidated b\n",
    ));
    assert!(matches!(
        host.hand(&consol, good_diff, StatedTies::default()),
        Verdict::Holds { .. }
    ));

    let critic2 = working_with_why(&host, TaskWhy::Critic).expect("fresh critic pass 2 opens");
    assert_ne!(critic2.seat, critic1.seat);
    assert_ne!(critic2.seat, consol.seat);
    assert!(matches!(
        host.hand(&critic2, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    assert_eq!(
        host.change(),
        None,
        "change must settle cleanly after pass 1"
    );

    let head = story.head();
    let check_text = |p: &str, needle: &str| {
        let content = story.text(&head, &p.parse().unwrap()).unwrap();
        assert!(content.contains(needle), "{p}: {content}");
    };
    check_text("pkg/src/a.rs", "consolidated a");
    check_text("pkg/src/b.rs", "consolidated b");
    check_text("pkg/src/c.rs", "// pkg/src/c.rs");
    let open = fair_propagate::Rows::at(&story.repo.at(&head).unwrap())
        .unwrap()
        .rows;
    assert_eq!(
        open.iter().count(),
        0,
        "resolved findings must close: {open:?}"
    );
}

#[test]
fn critic_persistent_findings_stop_cleanly_at_two_pass_cap() {
    let design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\", adopted = true }\n\
        enum a = x | y\n";
    let story = critic_story(design, false);
    let mut host = Host::start(&story);

    finish_initial_bodies(&mut host);

    let default_max_passes = fair_layer::AuditPolicy::DEFAULT.max_consolidator_passes();
    let mut critic_rounds = 0u32;
    let mut consolidator_rounds = 0u32;

    while host.change().is_some() {
        if let Some(critic) = working_with_why(&host, TaskWhy::Critic) {
            critic_rounds += 1;
            assert!(
                critic_rounds <= default_max_passes + 1,
                "critic exceeded 2-pass cap"
            );
            let report = seam_report(
                "pkg/src/a.rs",
                &format!("Persistent defect round {critic_rounds} in pkg/src/a.rs"),
                "Fix pkg/src/a.rs",
            );
            let (next, _) = host.carrying.mover().reported(critic.task, report).unwrap();
            host.go(next);
            assert!(matches!(
                host.hand(&critic, Diff::new(), StatedTies::default()),
                Verdict::Holds { .. }
            ));
        } else if let Some(consol) = working_with_why(&host, TaskWhy::Consolidate) {
            consolidator_rounds += 1;
            assert!(
                consolidator_rounds <= default_max_passes,
                "consolidator exceeded default max_consolidator_passes ({default_max_passes})"
            );
            let diff = story.writing(
                fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
                &format!("pub fn item() -> i32 {{ {} }}\n", consolidator_rounds + 10),
            );
            assert!(matches!(
                host.hand(&consol, diff, StatedTies::default()),
                Verdict::Holds { .. }
            ));
        } else {
            panic!("unexpected stalled change with working={:?}", host.working);
        }
    }

    assert_eq!(consolidator_rounds, default_max_passes);
    assert_eq!(critic_rounds, default_max_passes + 1);
    assert!(
        host.said.iter().any(|s| matches!(s, Said::Settled { .. })),
        "change must settle cleanly after cap: {:?}",
        host.said
    );
    let head = story.head();
    let open = fair_propagate::Rows::at(&story.repo.at(&head).unwrap())
        .unwrap()
        .rows;
    assert_eq!(
        open.iter().count(),
        1,
        "unresolved finding at 2-pass cap must be recorded cleanly: {open:?}"
    );
}

#[test]
fn critic_skips_non_adopted_crates_cleanly() {
    let design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\", adopted = false }\n\
        enum a = x | y\n\
        enum b = p | q\n";
    let story = critic_story(design, false);
    let mut host = Host::start(&story);

    finish_initial_bodies(&mut host);

    assert_eq!(
        host.change(),
        None,
        "non-adopted crate must skip critic and settle directly"
    );
    assert!(
        host.said.iter().any(|s| matches!(s, Said::Settled { .. })),
        "expected Said::Settled: {:?}",
        host.said
    );
}

#[test]
fn critic_runs_in_fresh_session_isolated_from_bodies() {
    let design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\", adopted = true }\n\
        deliver.tests spec { path = \"../verify\", covers = { a } }\n\
        enum a = x | y\n";
    let story = critic_story(design, true);
    let mut host = Host::start(&story);

    let (prior_seats, prior_layers) = finish_initial_bodies(&mut host);
    assert!(!prior_seats.is_empty());
    assert!(
        prior_layers.contains("bodies") && prior_layers.contains("adapters"),
        "expected both bodies and adapters to run before critic: {prior_layers:?}"
    );

    let critic1 = working_with_why(&host, TaskWhy::Critic).expect("critic pass 1 opens");
    assert!(
        !prior_seats.contains(&critic1.seat),
        "critic seat {:?} must be isolated from bodies/adapters seats {prior_seats:?}",
        critic1.seat
    );

    // Emit finding spanning both src/a.rs and tests/edge.rs so Consolidator touches both layers.
    let report = super::seam_report_for(
        "pkg/src/a.rs",
        "Bug in pkg/src/a.rs and missing edge assertion in pkg/tests/edge.rs",
        "Fix pkg/src/a.rs and strengthen pkg/tests/edge.rs",
        &["pkg/tests/edge.rs"],
    );
    let (next, _) = host
        .carrying
        .mover()
        .reported(critic1.task, report)
        .unwrap();
    host.go(next);
    assert!(matches!(
        host.hand(&critic1, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));

    let consol = working_with_why(&host, TaskWhy::Consolidate).expect("consolidator opens");
    assert_eq!(
        grant_paths(&host, consol.task),
        vec!["pkg/src/a.rs".to_owned(), "pkg/tests/edge.rs".to_owned()]
    );

    // Gate #2: Consolidator slipping `#[allow(dead_code)]` into src/a.rs is refused by BodiesLayer::accept.
    let bad_src = story.writing(
        fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
        "#[allow(dead_code)]\npub fn item() -> i32 { 2 }\n",
    );
    let Verdict::SentBack { refused } = host.hand(&consol, bad_src, StatedTies::default()) else {
        panic!("consolidator slipping #[allow] must be refused");
    };
    assert!(
        refusals(&refused)
            .iter()
            .any(|line| line.contains("#[allow(")),
        "{refused:?}"
    );

    // Gate #3: Consolidator slipping hollow stub test into tests/edge.rs is refused by AdaptersLayer::accept.
    let mut bad_test = story.writing(
        fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
        "pub fn item() -> i32 { 2 }\n",
    );
    bad_test.extend(story.writing(
        fair_base::fixed!(RepoPath, "pkg/tests/edge.rs"),
        "#[test]\nfn stub_test() {}\n",
    ));
    let verdict = host.hand(&consol, bad_test, StatedTies::default());
    let Verdict::SentBack { refused } = verdict else {
        panic!(
            "consolidator slipping hollow test must be refused by adapters gate, got: {verdict:?}"
        );
    };
    assert!(
        refusals(&refused)
            .iter()
            .any(|line| line.contains("adapter quality gate")),
        "{refused:?}"
    );

    // Clean fix in both src/a.rs and tests/edge.rs passes both accept gates.
    let mut clean_diff = story.writing(
        fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
        "pub fn item() -> i32 { 2 }\n",
    );
    clean_diff.extend(story.writing(
        fair_base::fixed!(RepoPath, "pkg/tests/edge.rs"),
        "#[test]\nfn edge_verified() { assert_eq!(2, 2); }\n",
    ));
    assert!(matches!(
        host.hand(&consol, clean_diff, StatedTies::default()),
        Verdict::Holds { .. }
    ));

    let critic2 = working_with_why(&host, TaskWhy::Critic).expect("critic pass 2 opens");
    assert!(!prior_seats.contains(&critic2.seat));
    assert_ne!(critic2.seat, critic1.seat);
    assert_ne!(critic2.seat, consol.seat);
    assert!(matches!(
        host.hand(&critic2, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    assert_eq!(host.change(), None);
}

#[test]
fn critic_consolidator_failing_design_check_is_refused_and_ignores_nonexistent_paths() {
    let design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\", adopted = true }\n\
        enum a = x | y\n";
    let story = critic_story_with_checks(design, false, true, Vec::new());
    let mut host = Host::start(&story);

    finish_initial_bodies(&mut host);

    let critic1 = working_with_why(&host, TaskWhy::Critic).expect("critic pass 1 opens");
    // Finding cites both an existing file and a non-existent file; only the existing file may be granted.
    let report = seam_report(
        "pkg/src/a.rs",
        "Fix pkg/src/a.rs; do not create untracked pkg/src/new_helper.rs",
        "Keep helpers in pkg/src/a.rs rather than pkg/src/new_helper.rs",
    );
    let (next, _) = host
        .carrying
        .mover()
        .reported(critic1.task, report)
        .unwrap();
    host.go(next);
    assert!(matches!(
        host.hand(&critic1, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));

    let consol = working_with_why(&host, TaskWhy::Consolidate).expect("consolidator opens");
    assert_eq!(
        grant_paths(&host, consol.task),
        vec!["pkg/src/a.rs".to_owned()],
        "non-existent pkg/src/new_helper.rs must not enter consolidator write grant"
    );

    // Consolidator breaking `check design` must be refused (`SentBack`), never accepted.
    let broken = story.writing(
        fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
        "pub fn item() -> i32 { 1 } // BROKEN_DESIGN\n",
    );
    let verdict = host.hand(&consol, broken, StatedTies::default());
    let Verdict::SentBack { refused } = verdict else {
        panic!("consolidator failing check design must be sent back, got: {verdict:?}");
    };
    assert!(
        refusals(&refused)
            .iter()
            .any(|line| line.contains("Design check failed") && line.contains("BROKEN_DESIGN")),
        "{refused:?}"
    );

    // Clean fix passes check design and settles on pass 1.
    let clean = story.writing(
        fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
        "pub fn item() -> i32 { 2 }\n",
    );
    assert!(matches!(
        host.hand(&consol, clean, StatedTies::default()),
        Verdict::Holds { .. }
    ));
    let critic2 = working_with_why(&host, TaskWhy::Critic).expect("critic pass 2 opens");
    assert!(matches!(
        host.hand(&critic2, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    assert_eq!(host.change(), None);
}

#[test]
fn critic_consolidator_ignores_unrelated_and_preexisting_design_findings() {
    let project = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\", adopted = true }\n\
        enum a = x | y\n\
        enum b = p | q\n";
    // Unrelated folder carries a failing language check (shapes.bool_table) outside the
    // consolidator's deliverable.
    let unrelated = "# fair 1.0\n\
        fn noisy(a: bool, b: bool, c: bool) → bool = a ∧ b ∧ c\n";
    let story = Story::with_target(
        &[
            ("design/project.fair".to_owned(), project.to_owned()),
            ("design/other/other.fair".to_owned(), unrelated.to_owned()),
        ],
        Vec::new(),
        Box::new(CriticTarget {
            checks: TargetChecks::Declared,
            ..CriticTarget::default()
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
    );
    let mut host = Host::start(&story);

    // Finish initial bodies; leave a pre-existing BROKEN_DESIGN finding in sibling pkg/src/b.rs.
    loop {
        let next_body = host
            .working
            .values()
            .find(|start| {
                let why = task_whys(&host, start.task);
                !why.contains(&TaskWhy::Critic) && !why.contains(&TaskWhy::Consolidate)
            })
            .cloned();
        let Some(start) = next_body else {
            break;
        };
        let path: RepoPath = grant_paths(&host, start.task)[0].parse().unwrap();
        let body = if path.as_str() == "pkg/src/b.rs" {
            "pub fn b() -> i32 { 1 } // BROKEN_DESIGN\n"
        } else {
            "pub fn a() -> i32 { 1 }\n"
        };
        assert!(matches!(
            host.hand(&start, story.writing(path, body), StatedTies::default()),
            Verdict::Holds { .. }
        ));
    }

    let critic1 = working_with_why(&host, TaskWhy::Critic).expect("critic pass 1 opens");
    let report = seam_report(
        "pkg/src/a.rs",
        "Refine pkg/src/a.rs",
        "Update pkg/src/a.rs return value",
    );
    let (next, _) = host
        .carrying
        .mover()
        .reported(critic1.task, report)
        .unwrap();
    host.go(next);
    assert!(matches!(
        host.hand(&critic1, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));

    let consol = working_with_why(&host, TaskWhy::Consolidate).expect("consolidator opens");

    // Newly introduced BROKEN_DESIGN in pkg/src/a.rs must still be refused, without citing the
    // unrelated design/other/other.fair finding or pre-existing pkg/src/b.rs finding.
    let broken_a = story.writing(
        fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
        "pub fn a() -> i32 { 9 } // BROKEN_DESIGN\n",
    );
    let verdict = host.hand(&consol, broken_a, StatedTies::default());
    let Verdict::SentBack { refused } = verdict else {
        panic!("new design finding in consolidator must be refused, got: {verdict:?}");
    };
    let lines = refusals(&refused);
    assert!(
        lines
            .iter()
            .any(|line| line.contains("Design check failed") && line.contains("pkg/src/a.rs")),
        "{lines:?}"
    );
    assert!(
        !lines
            .iter()
            .any(|line| line.contains("other.fair") || line.contains("pkg/src/b.rs")),
        "unrelated and pre-existing findings must not appear in consolidator refusal: {lines:?}"
    );

    // Clean fix in pkg/src/a.rs must be accepted despite unrelated and pre-existing findings.
    let clean_a = story.writing(
        fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
        "pub fn a() -> i32 { 2 }\n",
    );
    assert!(matches!(
        host.hand(&consol, clean_a, StatedTies::default()),
        Verdict::Holds { .. }
    ));
    let critic2 = working_with_why(&host, TaskWhy::Critic).expect("critic pass 2 opens");
    assert!(matches!(
        host.hand(&critic2, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    assert_eq!(host.change(), None);
}

#[test]
fn critic_parallel_consolidators_do_not_defer_checks() {
    let design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\", adopted = true }\n\
        deliver.check lint { program = \"lint\" }\n\
        enum a = x | y\n\
        enum b = p | q\n";
    // Scripted check runs:
    // 1) bodies tile 2 (final bodies tile before critic): pass
    // 2) consolidator C0 broken attempt: fail on pkg/src/a.rs (must NOT be deferred while C1 is open!)
    // 3) consolidator C0 fixed attempt: pass
    // 4) consolidator C1 attempt: pass
    // 5) settle check: pass
    let runs = vec![
        ended(0, ""),
        ended(1, "pkg/src/a.rs:1:1: error: broken lint in a"),
        ended(0, ""),
        ended(0, ""),
        ended(0, ""),
    ];
    let story = critic_story_with_checks(design, false, true, runs);
    let mut host = Host::start(&story);

    finish_initial_bodies(&mut host);

    let critic1 = working_with_why(&host, TaskWhy::Critic).expect("critic pass 1 opens");
    for (path, msg) in [
        ("pkg/src/a.rs", "Issue in pkg/src/a.rs"),
        ("pkg/src/b.rs", "Issue in pkg/src/b.rs"),
    ] {
        let report = seam_report(path, msg, msg);
        let (next, _) = host
            .carrying
            .mover()
            .reported(critic1.task, report)
            .unwrap();
        host.go(next);
    }
    assert!(matches!(
        host.hand(&critic1, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));

    // Both disjoint consolidators C0 (pkg/src/a.rs) and C1 (pkg/src/b.rs) are open concurrently.
    let consolidators: Vec<TaskStart> = host
        .working
        .values()
        .filter(|start| task_whys(&host, start.task).contains(&TaskWhy::Consolidate))
        .cloned()
        .collect();
    assert_eq!(
        consolidators.len(),
        2,
        "expected 2 parallel disjoint consolidators"
    );
    let c0 = consolidators
        .iter()
        .find(|s| grant_paths(&host, s.task) == vec!["pkg/src/a.rs".to_owned()])
        .expect("C0 for a.rs")
        .clone();
    let c1 = consolidators
        .iter()
        .find(|s| grant_paths(&host, s.task) == vec!["pkg/src/b.rs".to_owned()])
        .expect("C1 for b.rs")
        .clone();

    // C0 submits while C1 is still open; C0 must run full declared checks and be refused immediately.
    let bad_a = story.writing(
        fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
        "pub fn item() -> i32 { 99 }\n",
    );
    let verdict = host.hand(&c0, bad_a, StatedTies::default());
    let Verdict::SentBack { refused } = verdict else {
        panic!(
            "parallel consolidator C0 must run full checks and refuse broken edit, got: {verdict:?}"
        );
    };
    assert!(
        refusals(&refused)
            .iter()
            .any(|line| line.contains("broken lint in a")),
        "{refused:?}"
    );

    // C0 fixes its edit and accepts; then C1 accepts; then fresh Critic pass 2 returns clean and settles.
    let good_a = story.writing(
        fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
        "pub fn item() -> i32 { 2 }\n",
    );
    assert!(matches!(
        host.hand(&c0, good_a, StatedTies::default()),
        Verdict::Holds { .. }
    ));
    let good_b = story.writing(
        fair_base::fixed!(RepoPath, "pkg/src/b.rs"),
        "pub fn item() -> i32 { 2 }\n",
    );
    assert!(matches!(
        host.hand(&c1, good_b, StatedTies::default()),
        Verdict::Holds { .. }
    ));
    let critic2 = working_with_why(&host, TaskWhy::Critic).expect("critic pass 2 opens");
    assert!(matches!(
        host.hand(&critic2, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    assert_eq!(host.change(), None);
}

fn find_working_by_grant(host: &Host<'_>, predicate: impl Fn(&[String]) -> bool) -> TaskStart {
    host.working
        .values()
        .find(|s| predicate(&grant_paths(host, s.task)))
        .unwrap_or_else(|| {
            let grants: Vec<Vec<String>> = host
                .working
                .values()
                .map(|s| grant_paths(host, s.task))
                .collect();
            panic!(
                "matching working task; working grants: {grants:?}; said: {:?}",
                host.said
            );
        })
        .clone()
}

fn report_seam_and_hand(
    host: &mut Host<'_>,
    task: &TaskStart,
    target_path: &str,
    msg: &str,
    suggested: &str,
    diff: Diff,
) -> Verdict {
    let (next, _) = host
        .carrying
        .mover()
        .reported(task.task, super::seam_report(target_path, msg, suggested))
        .unwrap();
    host.go(next);
    host.hand(task, diff, StatedTies::default())
}

#[test]
fn track_c_a4_bodies_disagreement_wakes_adapters_and_sibling_src_seam_does_not() {
    let design = "\
# fair 1.0
via deliver.pkg { path = \"../pkg\" }
deliver.tests spec { path = \"../verify\", covers = { a, b } }
enum a = one
enum b = two
";
    let story = critic_story(design, true);
    let mut host = Host::start(&story);

    // 1. Accept initial `adapters` task first (mirroring test-first `adapters -> bodies`).
    let init_adapters = find_working_by_grant(&host, |g| g.iter().any(|p| p.contains("tests")));
    let bad_test = story.writing(
        fair_base::fixed!(RepoPath, "pkg/tests/fair_verify.rs"),
        "#[test] fn wrong_spec() { assert_eq!(1, 2); }\n",
    );
    assert!(matches!(
        host.hand(&init_adapters, bad_test, StatedTies::default()),
        Verdict::Holds { .. }
    ));

    // 2. `bodies` for `pkg/src/a.rs` reports `CONCRETE_EDIT_NEEDED` citing `pkg/tests/fair_verify.rs`.
    let body_a = find_working_by_grant(&host, |g| g == ["pkg/src/a.rs"]);
    let partial_a = story.writing(
        fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
        "// partial edit discarded while adapters fixes test\n",
    );
    let verdict = report_seam_and_hand(
        &mut host,
        &body_a,
        "pkg/tests/fair_verify.rs",
        "wrong_spec disagrees with enum a = one in .fair",
        "assert_eq!(1, 1);",
        partial_a,
    );
    assert!(matches!(verdict, Verdict::SentBack { .. }), "{verdict:?}");
    assert!(matches!(
        host.carrying.state.tasks.get(body_a.task).unwrap().state(),
        crate::task::TaskState::Waiting
    ));

    // 3. `adapters` wakes up with `TaskWhy::Found` and receives the discrepancy in its brief.
    let woken_adapters = find_working_by_grant(&host, |g| g.iter().any(|p| p.contains("tests")));
    assert!(task_whys(&host, woken_adapters.task).contains(&TaskWhy::Found));
    let woken_brief = fair_base::Plainly(
        &host
            .carrying
            .brief(&story.engine, &story.repo, woken_adapters.task)
            .unwrap(),
    )
    .to_string();
    assert!(
        woken_brief.contains("wrong_spec disagrees"),
        "{woken_brief}"
    );
    let fixed_test = story.writing(
        fair_base::fixed!(RepoPath, "pkg/tests/fair_verify.rs"),
        "#[test] fn fixed_spec() { assert_eq!(1, 1); }\n",
    );
    assert!(matches!(
        host.hand(&woken_adapters, fixed_test, StatedTies::default()),
        Verdict::Holds { .. }
    ));

    // 4. `body_a` resumes and lands cleanly.
    let resumed_a = host
        .working
        .values()
        .find(|s| s.task == body_a.task)
        .expect("body_a must resume after adapters accepts")
        .clone();
    let good_a = story.writing(
        fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
        "pub fn a() -> i32 { 1 }\n",
    );
    assert!(matches!(
        host.hand(&resumed_a, good_a, StatedTies::default()),
        Verdict::Holds { .. }
    ));

    // 5. `body_b` reports `CONCRETE_EDIT_NEEDED` citing sibling `pkg/src/a.rs`:
    //    ONLY `body_a` wakes up, NEVER `adapters`.
    let body_b = find_working_by_grant(&host, |g| g == ["pkg/src/b.rs"]);
    let _ = report_seam_and_hand(
        &mut host,
        &body_b,
        "pkg/src/a.rs",
        "expose pub(crate) fn helper in pkg/src/a.rs",
        "pub(crate) fn helper() -> i32 { 1 }",
        Diff::new(),
    );
    let woken: Vec<Vec<String>> = host
        .working
        .values()
        .filter(|s| task_whys(&host, s.task).contains(&TaskWhy::Found))
        .map(|s| grant_paths(&host, s.task))
        .collect();
    assert!(woken.iter().any(|g| g == &["pkg/src/a.rs"]), "{woken:?}");
    assert!(
        !woken.iter().any(|g| g.iter().any(|p| p.contains("tests"))),
        "{woken:?}"
    );
}

fn working_in_layer(host: &Host<'_>, layer_name: &str) -> Vec<TaskStart> {
    host.working
        .values()
        .filter(|start| host.stage(start.task).layer.name().as_str() == layer_name)
        .cloned()
        .collect()
}

fn accept_write(host: &mut Host<'_>, task: &TaskStart, path: &str, body: &str) {
    let diff = host.story.writing(path.parse().unwrap(), body);
    assert!(matches!(
        host.hand(task, diff, StatedTies::default()),
        Verdict::Holds { .. }
    ));
}

fn accept_critic_finding(
    host: &mut Host<'_>,
    critic: &TaskStart,
    path: &str,
    msg: &str,
    fix: &str,
) {
    let report = seam_report(path, msg, fix);
    let (next, _) = host.carrying.mover().reported(critic.task, report).unwrap();
    host.go(next);
    assert!(matches!(
        host.hand(critic, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
}

#[test]
fn stage_scoped_critic_fires_while_independent_stage_remains_open() {
    let story = Story::with_target(
        &[
            ("design/project.fair".to_owned(), "# fair 1.0\n".to_owned()),
            (
                "design/alpha/alpha.fair".to_owned(),
                "# fair\nvia deliver.pkg { path = \"../pkg_a\", adopted = true }\nenum a = x | y\n"
                    .to_owned(),
            ),
            (
                "design/beta/beta.fair".to_owned(),
                "# fair\nvia deliver.pkg { path = \"../pkg_b\", adopted = false }\nenum b = p | q\n"
                    .to_owned(),
            ),
        ],
        Vec::new(),
        Box::new(CriticTarget::default()),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
    );
    let mut host = Host::start(&story);

    let alpha_body = find_working_by_grant(&host, |g| g == ["pkg_a/src/a.rs"]);
    let beta_body = find_working_by_grant(&host, |g| g == ["pkg_b/src/b.rs"]);

    accept_write(
        &mut host,
        &alpha_body,
        "pkg_a/src/a.rs",
        "pub fn a() -> i32 { 1 }\n",
    );

    assert!(host.working.contains_key(&beta_body.task));
    let critic1 = working_with_why(&host, TaskWhy::Critic)
        .expect("alpha critic pass 1 must fire immediately while beta is still open");
    accept_critic_finding(
        &mut host,
        &critic1,
        "pkg_a/src/a.rs",
        "Tighten pkg_a/src/a.rs",
        "Return 42 in pkg_a/src/a.rs",
    );

    assert!(host.working.contains_key(&beta_body.task));
    let consol = working_with_why(&host, TaskWhy::Consolidate)
        .expect("alpha consolidator must open while beta is still open");
    accept_write(
        &mut host,
        &consol,
        "pkg_a/src/a.rs",
        "pub fn a() -> i32 { 42 } // consolidated\n",
    );

    assert!(host.working.contains_key(&beta_body.task));
    let critic2 = working_with_why(&host, TaskWhy::Critic)
        .expect("alpha critic pass 2 must open while beta is still open");
    assert!(matches!(
        host.hand(&critic2, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));

    assert!(host.change().is_some());
    assert!(host.working.contains_key(&beta_body.task));
    accept_write(
        &mut host,
        &beta_body,
        "pkg_b/src/b.rs",
        "pub fn b() -> i32 { 2 }\n",
    );
    assert_eq!(host.change(), None, "change must land once beta closes");
    let head = story.head();
    let a_text = story
        .text(&head, &fair_base::fixed!(RepoPath, "pkg_a/src/a.rs"))
        .unwrap();
    assert!(a_text.contains("// consolidated"), "{a_text}");
}

#[test]
fn downstream_stage_waits_through_upstream_critic_and_consolidator_rounds() {
    let design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\", adopted = true }\n\
        enum a = x | y\n\
        enum b = p | q\n";
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        Vec::new(),
        Box::new(CriticTarget {
            pkg_layers: PkgLayers::WithComments,
            ..CriticTarget::default()
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
    );
    let mut host = Host::start(&story);

    assert!(working_in_layer(&host, "comments").is_empty());
    let body_a = find_working_by_grant(&host, |g| g == ["pkg/src/a.rs"]);
    let body_b = find_working_by_grant(&host, |g| g == ["pkg/src/b.rs"]);

    accept_write(
        &mut host,
        &body_a,
        "pkg/src/a.rs",
        "pub fn a() -> i32 { 1 }\n",
    );
    assert!(working_in_layer(&host, "comments").is_empty());
    assert!(working_with_why(&host, TaskWhy::Critic).is_none());

    accept_write(
        &mut host,
        &body_b,
        "pkg/src/b.rs",
        "pub fn b() -> i32 { 2 }\n",
    );
    assert!(working_in_layer(&host, "comments").is_empty());
    let critic1 = working_with_why(&host, TaskWhy::Critic).expect("critic pass 1 opens");
    accept_critic_finding(
        &mut host,
        &critic1,
        "pkg/src/a.rs",
        "Refine pkg/src/a.rs before comments run",
        "Update pkg/src/a.rs to return 99",
    );

    assert!(working_in_layer(&host, "comments").is_empty());
    let consol = working_with_why(&host, TaskWhy::Consolidate).expect("consolidator opens");
    accept_write(
        &mut host,
        &consol,
        "pkg/src/a.rs",
        "pub fn a() -> i32 { 99 } // consolidated_before_comments\n",
    );
    assert!(working_in_layer(&host, "comments").is_empty());
    let critic2 = working_with_why(&host, TaskWhy::Critic).expect("critic pass 2 opens");
    assert!(matches!(
        host.hand(&critic2, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));

    let comments = working_in_layer(&host, "comments");
    assert_eq!(comments.len(), 2);
    let comment_a = comments
        .iter()
        .find(|s| grant_paths(&host, s.task) == ["pkg/docs/a.md"])
        .expect("comments/a opens")
        .clone();
    let seen_a = story
        .repo
        .at(&comment_a.input)
        .unwrap()
        .read_text(&fair_base::fixed!(RepoPath, "pkg/src/a.rs"))
        .unwrap()
        .expect("pkg/src/a.rs present at comments input");
    assert!(
        seen_a.contains("// consolidated_before_comments"),
        "{seen_a}"
    );

    for start in comments {
        let path = grant_paths(&host, start.task)[0].clone();
        accept_write(&mut host, &start, &path, "# doc\n");
    }
    assert_eq!(host.change(), None, "change settles cleanly after comments");
}

#[test]
fn non_adopted_stage_does_not_block_downstream_tasks() {
    let design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\", adopted = false }\n\
        enum a = x | y\n\
        enum b = p | q\n";
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        Vec::new(),
        Box::new(CriticTarget {
            pkg_layers: PkgLayers::WithComments,
            ..CriticTarget::default()
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
    );
    let mut host = Host::start(&story);

    let body_a = find_working_by_grant(&host, |g| g == ["pkg/src/a.rs"]);
    let body_b = find_working_by_grant(&host, |g| g == ["pkg/src/b.rs"]);

    // Accepting body_a immediately unblocks comments/a even while body_b is still open.
    assert!(matches!(
        host.hand(
            &body_a,
            story.writing(
                fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
                "pub fn a() -> i32 { 1 }\n",
            ),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    assert!(host.working.contains_key(&body_b.task));
    let comments_open = working_in_layer(&host, "comments");
    assert_eq!(
        comments_open.len(),
        1,
        "non-adopted bodies must not delay downstream comments/a while body_b is open"
    );
    assert_eq!(
        grant_paths(&host, comments_open[0].task),
        vec!["pkg/docs/a.md".to_owned()]
    );
}

#[test]
fn change_does_not_declare_done_while_audit_candidate_incomplete() {
    let design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\", adopted = true }\n\
        enum a = x | y\n";
    let story = critic_story(design, false);
    let mut host = Host::start(&story);
    host.held = Some(Vec::new());

    finish_initial_bodies(&mut host);
    let critic = working_with_why(&host, TaskWhy::Critic).expect("critic opens");
    assert!(matches!(
        host.hand(&critic, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));

    // At this point all tasks are closed and the audit reached Done.
    let slot = host
        .carrying
        .in_slot()
        .expect("change still held before land");
    assert!(slot.done(), "change is done once audit reaches Done");

    // Simulate an incomplete audit candidate while all tasks are closed: done() and due() must
    // refuse to build/land the change.
    let stage = host
        .carrying
        .state
        .accepts
        .audit_candidates
        .iter()
        .next()
        .cloned()
        .expect("audit candidate recorded");
    host.carrying
        .state
        .accepts
        .edit(&mut host.carrying.state.clock)
        .audited
        .remove(&stage);
    assert!(
        !host.carrying.in_slot().unwrap().done(),
        "InSlot::done() must be false while any audit candidate has not reached AuditProgress::Done"
    );
    let head = story.head();
    let read = crate::state::StateRead::new(&host.carrying.state);
    let err = read
        .build_change(&story.engine, &story.repo, &head, false)
        .expect_err("build_change must refuse NotDone when an audit candidate is incomplete");
    assert!(
        matches!(
            err,
            crate::CarryError(crate::error::Carried::Nothing(crate::StateFound(
                crate::state::StateFoundKind::NotDone
            )))
        ),
        "unexpected error: {err:?}"
    );
}

fn tile_key_of(host: &Host<'_>, task: TaskId) -> fair_schedule::TileKey {
    let slot = host.carrying.in_slot().expect("change running");
    slot.change
        .plan
        .tile_of(task, slot.tasks)
        .expect("task tile")
        .key()
        .clone()
}

fn wake_via_finding(host: &mut Host<'_>, reporter: &TaskStart, target_path: &str) {
    let (next, _) = host
        .carrying
        .mover()
        .reported(
            reporter.task,
            seam_report(target_path, "re-carry target file", "update target file"),
        )
        .unwrap();
    host.go(next);
}

#[test]
fn open_earlier_rank_stage_delays_bodies_critic_until_closed() {
    let design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\", adopted = true }\n\
        enum a = x | y\n";
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        Vec::new(),
        Box::new(CriticTarget {
            pkg_layers: PkgLayers::SkeletonAndComments,
            ..CriticTarget::default()
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
    );
    let mut host = Host::start(&story);

    let skel_a = find_working_by_grant(&host, |g| g == ["pkg/skel/a.rs"]);
    let body_a = find_working_by_grant(&host, |g| g == ["pkg/src/a.rs"]);

    accept_write(
        &mut host,
        &body_a,
        "pkg/src/a.rs",
        "pub fn a() -> i32 { 1 }\n",
    );
    assert!(
        working_with_why(&host, TaskWhy::Critic).is_none(),
        "bodies critic must not launch while same-deliverable skeleton stage is still open"
    );
    assert!(working_in_layer(&host, "comments").is_empty());

    accept_write(&mut host, &skel_a, "pkg/skel/a.rs", "pub trait A {}\n");
    let critic = working_with_why(&host, TaskWhy::Critic)
        .expect("bodies critic launches once same-deliverable skeleton closes");
    assert!(working_in_layer(&host, "comments").is_empty());
    assert!(matches!(
        host.hand(&critic, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    let comment_a = find_working_by_grant(&host, |g| g == ["pkg/docs/a.md"]);
    accept_write(&mut host, &comment_a, "pkg/docs/a.md", "# a\n");
    assert_eq!(host.change(), None);
}

fn two_pkg_story(alpha_body: &str, beta_body: &str, pkg_layers: PkgLayers) -> Story {
    Story::with_target(
        &[
            ("design/project.fair".to_owned(), "# fair 1.0\n".to_owned()),
            ("design/alpha/alpha.fair".to_owned(), alpha_body.to_owned()),
            ("design/beta/beta.fair".to_owned(), beta_body.to_owned()),
        ],
        Vec::new(),
        Box::new(CriticTarget {
            pkg_layers,
            ..CriticTarget::default()
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
    )
}

#[test]
fn done_stage_reopens_and_reaudits_with_distinct_tile_key_after_wake() {
    let story = two_pkg_story(
        "# fair\nvia deliver.pkg { path = \"../pkg_a\", adopted = true }\nenum a = x | y\n",
        "# fair\nvia deliver.pkg { path = \"../pkg_b\", adopted = false }\nenum b = p | q\n",
        PkgLayers::WithComments,
    );
    let mut host = super::start_with_cap(&story, 4);

    let alpha_body = find_working_by_grant(&host, |g| g == ["pkg_a/src/a.rs"]);
    let beta_body = find_working_by_grant(&host, |g| g == ["pkg_b/src/b.rs"]);
    let alpha_stage = host.stage(alpha_body.task);

    accept_write(
        &mut host,
        &alpha_body,
        "pkg_a/src/a.rs",
        "pub fn a() -> i32 { 1 }\n",
    );
    let critic_r1 = working_with_why(&host, TaskWhy::Critic).expect("round 1 critic opens");
    let critic_r1_tile = tile_key_of(&host, critic_r1.task);
    assert!(matches!(
        host.hand(&critic_r1, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    assert_eq!(
        host.carrying.state.accepts.audited.get(&alpha_stage),
        Some(&crate::audit::AuditProgress::Done)
    );
    assert_eq!(
        host.carrying.state.accepts.audit_cycles.get(&alpha_stage),
        Some(&1)
    );

    // Finish comments from round 1, then wake alpha/bodies and a new comments task after Done.
    let comment_r1 = find_working_by_grant(&host, |g| g == ["pkg_a/docs/a.md"]);
    accept_write(&mut host, &comment_r1, "pkg_a/docs/a.md", "# doc r1\n");
    wake_via_finding(&mut host, &beta_body, "pkg_a/src/a.rs");
    assert_eq!(host.carrying.state.accepts.audited.get(&alpha_stage), None);
    assert!(
        host.carrying
            .in_slot()
            .unwrap()
            .pending_audit_stages()
            .contains(&alpha_stage),
        "waking a Done stage must return it to pending_audit_stages"
    );
    wake_via_finding(&mut host, &beta_body, "pkg_a/docs/a.md");
    assert!(
        working_in_layer(&host, "comments").is_empty(),
        "reopened stage must re-gate waiting downstream comments tasks"
    );

    let woke_a = find_working_by_grant(&host, |g| g == ["pkg_a/src/a.rs"]);
    accept_write(
        &mut host,
        &woke_a,
        "pkg_a/src/a.rs",
        "pub fn a() -> i32 { 2 }\n",
    );
    let critic_r2 = working_with_why(&host, TaskWhy::Critic).expect("round 2 critic opens");
    assert!(working_in_layer(&host, "comments").is_empty());
    assert_ne!(
        critic_r1_tile,
        tile_key_of(&host, critic_r2.task),
        "re-audit critic must use a distinct TileKey from round 1"
    );
    assert_eq!(
        host.carrying.state.accepts.audit_cycles.get(&alpha_stage),
        Some(&2)
    );
    assert!(matches!(
        host.hand(&critic_r2, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));

    let comment_r2 = find_working_by_grant(&host, |g| g == ["pkg_a/docs/a.md"]);
    accept_write(&mut host, &comment_r2, "pkg_a/docs/a.md", "# doc r2\n");
    accept_write(
        &mut host,
        &beta_body,
        "pkg_b/src/b.rs",
        "pub fn b() -> i32 { 3 }\n",
    );
    for start in working_in_layer(&host, "comments") {
        let path = grant_paths(&host, start.task)[0].clone();
        accept_write(&mut host, &start, &path, "# doc\n");
    }
    assert_eq!(host.change(), None);
}

/// The first carry writes the adopted package's code fresh, and its accepted result opens the audit. A design edit after it lands carries that code again, and its accepted result opens none, so the change lands with no critic.
#[test]
fn a_carry_over_code_a_carry_wrote_before_opens_no_audit() {
    let story = two_pkg_story(
        "# fair\nvia deliver.pkg { path = \"../pkg_a\", adopted = true }\nenum a = x | y\n",
        "# fair\nvia deliver.pkg { path = \"../pkg_b\", adopted = false }\nenum b = p | q\n",
        PkgLayers::BodiesOnly,
    );
    let mut host = super::start_with_cap(&story, 4);
    let alpha_body = find_working_by_grant(&host, |g| g == ["pkg_a/src/a.rs"]);
    let beta_body = find_working_by_grant(&host, |g| g == ["pkg_b/src/b.rs"]);
    accept_write(
        &mut host,
        &alpha_body,
        "pkg_a/src/a.rs",
        "pub fn a() -> i32 { 1 }\n",
    );
    let critic = working_with_why(&host, TaskWhy::Critic).expect("the fresh carry's audit");
    assert!(matches!(
        host.hand(&critic, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    accept_write(
        &mut host,
        &beta_body,
        "pkg_b/src/b.rs",
        "pub fn b() -> i32 { 2 }\n",
    );
    assert_eq!(host.change(), None);

    host.follow(
        &[(
            "design/alpha/alpha.fair",
            Some("# fair\nvia deliver.pkg { path = \"../pkg_a\", adopted = true }\nenum a = x | y | z\n"),
        )],
        "Add z",
    );
    let again = find_working_by_grant(&host, |g| g == ["pkg_a/src/a.rs"]);
    accept_write(
        &mut host,
        &again,
        "pkg_a/src/a.rs",
        "pub fn a() -> i32 { 3 }\n",
    );
    assert!(working_with_why(&host, TaskWhy::Critic).is_none());
    assert_eq!(host.change(), None);
}

/// A carry that finds its code as it should be writes no file, so no critic reads the crate.
#[test]
fn a_fresh_carry_that_writes_nothing_opens_no_audit() {
    let story = critic_story(
        "# fair 1.0\nvia deliver.pkg { path = \"../pkg\", adopted = true }\nenum a = x | y\n",
        false,
    );
    let mut host = Host::start(&story);
    let body = find_working_by_grant(&host, |g| g == ["pkg/src/a.rs"]);
    assert!(matches!(
        host.hand(&body, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    assert!(working_with_why(&host, TaskWhy::Critic).is_none());
    assert_eq!(host.change(), None);
}

#[test]
fn audit_cycle_cap_bounds_repeated_reaudits_and_restores_legacy_accepts() {
    let story = two_pkg_story(
        "# fair\nvia deliver.pkg { path = \"../pkg_a\", adopted = true }\nenum a = x | y\n",
        "# fair\nvia deliver.pkg { path = \"../pkg_b\", adopted = false }\nenum b = p | q\n",
        PkgLayers::BodiesOnly,
    );
    let mut host = super::start_with_cap(&story, 4);
    let alpha_body = find_working_by_grant(&host, |g| g == ["pkg_a/src/a.rs"]);
    let beta_body = find_working_by_grant(&host, |g| g == ["pkg_b/src/b.rs"]);
    let alpha_stage = host.stage(alpha_body.task);

    // Run through MAX_AUDIT_CYCLES (3) audit cycles, starting with a legacy state lacking audit_cycles.
    accept_write(
        &mut host,
        &alpha_body,
        "pkg_a/src/a.rs",
        "pub fn a() -> i32 { 1 }\n",
    );
    let critic_r1 = working_with_why(&host, TaskWhy::Critic).expect("round 1 critic");
    assert!(matches!(
        host.hand(&critic_r1, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    // Simulate legacy restored Accepts where `audit_cycles` was absent before deserialization.
    let mut legacy = host.carrying.state.accepts.clone();
    let mut raw = serde_json::to_value(&*legacy).unwrap();
    raw.as_object_mut().unwrap().remove("audit_cycles");
    let fair_form::Json(restored): fair_form::Json<crate::change::Accepts> =
        fair_form::Json::read_bytes(&serde_json::to_vec(&raw).unwrap()).unwrap();
    assert_eq!(restored.audit_cycle(&alpha_stage), 1);
    *legacy.edit(&mut host.carrying.state.clock) = restored;
    host.carrying.state.accepts = legacy;

    for cycle in 2..=crate::audit::MAX_AUDIT_CYCLES {
        wake_via_finding(&mut host, &beta_body, "pkg_a/src/a.rs");
        let woke = find_working_by_grant(&host, |g| g == ["pkg_a/src/a.rs"]);
        accept_write(
            &mut host,
            &woke,
            "pkg_a/src/a.rs",
            &format!("pub fn a() -> i32 {{ {cycle} }}\n"),
        );
        let critic = working_with_why(&host, TaskWhy::Critic).expect("re-audit critic opens");
        assert_eq!(
            host.carrying.state.accepts.audit_cycles.get(&alpha_stage),
            Some(&cycle)
        );
        assert!(matches!(
            host.hand(&critic, Diff::new(), StatedTies::default()),
            Verdict::Holds { .. }
        ));
    }

    // One more wake past MAX_AUDIT_CYCLES runs the carry task without launching a 4th critic cycle.
    wake_via_finding(&mut host, &beta_body, "pkg_a/src/a.rs");
    let woke_capped = find_working_by_grant(&host, |g| g == ["pkg_a/src/a.rs"]);
    accept_write(
        &mut host,
        &woke_capped,
        "pkg_a/src/a.rs",
        "pub fn a() -> i32 { 99 }\n",
    );
    assert!(working_with_why(&host, TaskWhy::Critic).is_none());
    assert_eq!(
        host.carrying.state.accepts.audited.get(&alpha_stage),
        Some(&crate::audit::AuditProgress::Done)
    );
    accept_write(
        &mut host,
        &beta_body,
        "pkg_b/src/b.rs",
        "pub fn b() -> i32 { 2 }\n",
    );
    assert_eq!(host.change(), None);
}

#[test]
fn same_stage_wake_during_critic_and_consolidator_serializes_and_reaudits() {
    let story = two_pkg_story(
        "# fair\nvia deliver.pkg { path = \"../pkg_a\", adopted = true }\nenum a = x | y\nenum b = u | v\n",
        "# fair\nvia deliver.pkg { path = \"../pkg_b\", adopted = false }\nenum c = p | q\n",
        PkgLayers::WithComments,
    );
    let mut host = super::start_with_cap(&story, 4);
    let has_grant =
        |h: &Host<'_>, path: &str| h.working.values().any(|s| grant_paths(h, s.task) == [path]);

    let alpha_a = find_working_by_grant(&host, |g| g == ["pkg_a/src/a.rs"]);
    let alpha_b = find_working_by_grant(&host, |g| g == ["pkg_a/src/b.rs"]);
    let beta_c = find_working_by_grant(&host, |g| g == ["pkg_b/src/c.rs"]);
    let alpha_stage = host.stage(alpha_a.task);

    accept_write(
        &mut host,
        &alpha_a,
        "pkg_a/src/a.rs",
        "pub fn a() -> i32 { 1 }\n",
    );
    accept_write(
        &mut host,
        &alpha_b,
        "pkg_a/src/b.rs",
        "pub fn b() -> i32 { 1 }\n",
    );

    // 1. Wake pkg_a/src/a.rs while round 1 critic is running.
    let critic_r1 = working_with_why(&host, TaskWhy::Critic).expect("round 1 critic opens");
    let critic_r1_tile = tile_key_of(&host, critic_r1.task);
    wake_via_finding(&mut host, &beta_c, "pkg_a/src/a.rs");
    assert!(!has_grant(&host, "pkg_a/src/a.rs"));
    assert!(matches!(
        host.hand(&critic_r1, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    assert_ne!(
        host.carrying.state.accepts.audited.get(&alpha_stage),
        Some(&crate::audit::AuditProgress::Done)
    );
    assert!(working_in_layer(&host, "comments").is_empty());

    let woke_a = find_working_by_grant(&host, |g| g == ["pkg_a/src/a.rs"]);
    accept_write(
        &mut host,
        &woke_a,
        "pkg_a/src/a.rs",
        "pub fn a() -> i32 { 2 }\n",
    );

    // 2. Round 2 critic emits a finding -> consolidator opens -> wake pkg_a/src/b.rs during consolidator.
    let critic_r2 = working_with_why(&host, TaskWhy::Critic).expect("round 2 critic opens");
    assert_ne!(critic_r1_tile, tile_key_of(&host, critic_r2.task));
    accept_critic_finding(
        &mut host,
        &critic_r2,
        "pkg_a/src/a.rs",
        "Consolidate pkg_a/src/a.rs",
        "Update pkg_a/src/a.rs to 3",
    );
    let consol = working_with_why(&host, TaskWhy::Consolidate).expect("consolidator opens");
    wake_via_finding(&mut host, &beta_c, "pkg_a/src/b.rs");
    assert!(!has_grant(&host, "pkg_a/src/b.rs"));
    accept_write(
        &mut host,
        &consol,
        "pkg_a/src/a.rs",
        "pub fn a() -> i32 { 3 }\n",
    );
    assert!(working_with_why(&host, TaskWhy::Critic).is_none());

    let woke_b = find_working_by_grant(&host, |g| g == ["pkg_a/src/b.rs"]);
    accept_write(
        &mut host,
        &woke_b,
        "pkg_a/src/b.rs",
        "pub fn b() -> i32 { 4 }\n",
    );

    let critic_r2_p2 =
        working_with_why(&host, TaskWhy::Critic).expect("verification critic opens after woke_b");
    assert!(matches!(
        host.hand(&critic_r2_p2, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    assert_eq!(working_in_layer(&host, "comments").len(), 2);
}

fn run_doc_deferral_story(defers_doc_lints: bool) -> (bool, Vec<Vec<std::ffi::OsString>>) {
    let design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\" }\n\
        deliver.check code_lint { program = \"cargo\", args = [\"clippy\", \"--manifest-path\", \"pkg/Cargo.toml\", \"--all-targets\", \"--\", \"-D\", \"warnings\"] }\n\
        enum a = x | y\n";
    let cargo = "[package]\nname = \"pkg\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    let files = [
        ("design/project.fair".to_owned(), design.to_owned()),
        ("pkg/Cargo.toml".to_owned(), cargo.to_owned()),
    ];
    let story = Story::with_target(
        &files,
        vec![ended(0, ""), ended(0, "")],
        Box::new(CriticTarget {
            tests: TestsKind::None,
            checks: TargetChecks::Declared,
            defers_doc_lints,
            ..CriticTarget::default()
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
    );
    let mut host = Host::start(&story);
    let start = host
        .working
        .values()
        .next()
        .expect("bodies task open")
        .clone();
    let workspace = story.workspace(&start);
    let plan = host
        .carrying
        .worker_check_plan(
            &story.engine,
            &story.repo,
            start.task,
            &workspace,
            &fair_project::LocalFiles::default(),
            &start.input,
        )
        .expect("worker_check_plan");
    let diff = story.writing(
        fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
        "pub fn a() -> i32 { 1 }\n",
    );
    assert!(matches!(
        host.hand(&start, diff, StatedTies::default()),
        Verdict::Holds { .. }
    ));
    let runs = story.runner.given(|run, _| {
        run.command()
            .get_args()
            .map(std::ffi::OsStr::to_os_string)
            .collect()
    });
    (plan.context.defer_doc_lints, runs)
}

#[test]
fn defers_doc_lints_sets_worker_context_and_relaxes_submit_checks_only() {
    let (worker_defers, deferred_runs) = run_doc_deferral_story(true);
    assert!(worker_defers);
    assert_eq!(
        deferred_runs.len(),
        2,
        "expected submit + settle checks: {deferred_runs:?}"
    );
    for lint in fair_layer::DEFERRED_DOC_LINTS {
        assert!(
            deferred_runs[0].iter().any(|arg| arg == lint),
            "submit clippy run must defer `{lint}`: {:?}",
            deferred_runs[0]
        );
    }
    assert!(
        !deferred_runs[1].iter().any(|arg| arg == "missing_docs"),
        "settle clippy run must stay strict: {:?}",
        deferred_runs[1]
    );

    let (strict_defers, strict_runs) = run_doc_deferral_story(false);
    assert!(!strict_defers);
    assert_eq!(strict_runs.len(), 2, "{strict_runs:?}");
    assert!(
        !strict_runs[0].iter().any(|arg| arg == "missing_docs"),
        "non-deferring submit run must stay strict: {:?}",
        strict_runs[0]
    );
}

#[test]
fn comment_only_hand_edit_wakes_zero_carry_back_tasks_even_with_sibling_writer() {
    let cargo = "[package]\nname = \"pkg\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";

    // 1. Single writer (`bodies` alone): comment-only edit wakes zero tasks; real code edit wakes carry-back.
    let single_design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\" }\n\
        enum a = x | y\n";
    let single_story = Story::with_target(
        &[
            ("design/project.fair".to_owned(), single_design.to_owned()),
            ("pkg/Cargo.toml".to_owned(), cargo.to_owned()),
        ],
        Vec::new(),
        Box::new(CriticTarget {
            tests: TestsKind::None,
            checks: TargetChecks::None,
            defers_doc_lints: true,
            ..CriticTarget::default()
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
    );
    let mut single_host = Host::start(&single_story);
    finish_initial_bodies(&mut single_host);
    assert_eq!(single_host.change(), None);

    single_host.follow(
        &[(
            "pkg/src/a.rs",
            Some("//! Crate docs.\n/// Function docs.\npub fn item() -> i32 { /* note */ 1 }\n"),
        )],
        "Comment-only hand edit",
    );
    assert!(
        single_host.working.is_empty(),
        "comment-only hand edit must wake zero carry-back tasks"
    );
    assert_eq!(single_host.change(), None);

    single_host.follow(
        &[(
            "pkg/src/a.rs",
            Some("//! Crate docs.\n/// Function docs.\npub fn item() -> i32 { 2 }\n"),
        )],
        "Production code hand edit",
    );
    assert_eq!(
        single_host.working.len(),
        1,
        "production code edit must wake carry-back"
    );

    // 2. Multi-stage writers on `pkg/src/a.rs`: a sibling stage returning `None` from
    //    `units_of_edit` must NOT wake `bodies` when `bodies` returned `Some(vec![])`.
    let shared_design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\" }\n\
        deliver.tests spec { path = \"../verify\", covers = { a } }\n\
        enum a = x | y\n";
    let shared_story = Story::with_target(
        &[
            ("design/project.fair".to_owned(), shared_design.to_owned()),
            ("pkg/Cargo.toml".to_owned(), cargo.to_owned()),
        ],
        Vec::new(),
        Box::new(CriticTarget {
            tests: TestsKind::TestsAndSrc,
            checks: TargetChecks::None,
            defers_doc_lints: true,
            ..CriticTarget::default()
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
    );
    let mut shared_host = Host::start(&shared_story);
    finish_initial_bodies(&mut shared_host);
    assert_eq!(shared_host.change(), None);

    shared_host.follow(
        &[(
            "pkg/src/a.rs",
            Some("/// Updated doc comment.\npub fn item() -> i32 { 1 }\n"),
        )],
        "Comment-only edit with sibling src writer",
    );
    let woken_layers: Vec<String> = shared_host
        .working
        .values()
        .map(|s| shared_host.stage(s.task).layer.name().as_str().to_owned())
        .collect();
    assert_eq!(
        woken_layers,
        vec!["adapters".to_owned()],
        "bodies must stay silent when its units_of_edit returns Some([]), while sibling returning None still wakes only itself"
    );
}

#[test]
fn woken_adapters_defers_doc_lints_after_bodies_closes_while_settle_stays_strict() {
    let design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\" }\n\
        deliver.tests spec { path = \"../verify\", covers = { a } }\n\
        deliver.check code_lint { program = \"cargo\", args = [\"clippy\", \"--manifest-path\", \"pkg/Cargo.toml\", \"--all-targets\", \"--\", \"-D\", \"warnings\"] }\n\
        enum a = x | y\n";
    let cargo = "[package]\nname = \"pkg\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    // Scripted runs:
    // 0) bodies submit (defers doc lints on pkg)
    // 1) post-bodies adapters worker `check code_lint` (must defer doc lints on closed pkg)
    // 2) post-bodies adapters submit (must defer doc lints on closed pkg)
    // 3) settle `code_lint` (must stay strict)
    let story = Story::with_target(
        &[
            ("design/project.fair".to_owned(), design.to_owned()),
            ("pkg/Cargo.toml".to_owned(), cargo.to_owned()),
        ],
        vec![ended(0, ""), ended(0, ""), ended(0, ""), ended(0, "")],
        Box::new(CriticTarget {
            tests: TestsKind::AfterBodies,
            checks: TargetChecks::Declared,
            defers_doc_lints: true,
            ..CriticTarget::default()
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
    );
    let mut host = Host::start(&story);

    // 1. `bodies` runs first and closes while `adapters` waits on `Token::Content(pkg/src/a.rs)`.
    let bodies = find_working_by_grant(&host, |g| g == ["pkg/src/a.rs"]);
    let pkg_key = host.stage(bodies.task).deliverable;
    let bodies_diff = story.writing(
        fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
        "pub fn a() -> i32 { 2 }\n",
    );
    assert!(matches!(
        host.hand(&bodies, bodies_diff, StatedTies::default()),
        Verdict::Holds { .. }
    ));

    // 2. `adapters` wakes after `bodies` closed: worker_check_plan marks `pkg` in
    //    `deferred_doc_deliverables`, and worker `check code_lint` defers doc lints.
    let adapters = find_working_by_grant(&host, |g| g.iter().any(|p| p.contains("tests")));
    let workspace = story.workspace(&adapters);
    let plan = host
        .carrying
        .worker_check_plan(
            &story.engine,
            &story.repo,
            adapters.task,
            &workspace,
            &fair_project::LocalFiles::default(),
            &adapters.input,
        )
        .expect("worker_check_plan");
    assert!(!plan.context.defer_doc_lints);
    assert_eq!(plan.context.open_covered, Vec::new());
    assert_eq!(plan.context.deferred_doc_deliverables, vec![pkg_key]);

    let worker_ask = plan
        .on
        .ask_for_worker(
            fair_run::CheckCall::read("code_lint", Vec::new()).unwrap(),
            &plan.context,
        )
        .expect("worker code_lint ask");
    let _ = story.check(&worker_ask);

    // 3. `adapters` submits; submit-time `judge` defers doc lints on `pkg`, then change
    //    lands and `settle` runs strict `code_lint`.
    let edge = story.writing(
        fair_base::fixed!(RepoPath, "pkg/tests/edge.rs"),
        "#[test] fn edge() { assert_eq!(2, 2); }\n",
    );
    assert!(matches!(
        host.hand(&adapters, edge, StatedTies::default()),
        Verdict::Holds { .. }
    ));
    assert_eq!(host.change(), None);

    let runs: Vec<Vec<std::ffi::OsString>> = story.runner.given(|run, _| {
        run.command()
            .get_args()
            .map(std::ffi::OsStr::to_os_string)
            .collect()
    });
    assert_eq!(runs.len(), 4, "expected 4 check runs: {runs:?}");
    for (label, args) in [
        ("bodies submit", &runs[0]),
        ("post-bodies adapters worker check", &runs[1]),
        ("post-bodies adapters submit", &runs[2]),
    ] {
        for lint in fair_layer::DEFERRED_DOC_LINTS {
            assert!(
                args.iter().any(|arg| arg == lint),
                "{label} must defer `{lint}`: {args:?}"
            );
        }
    }
    assert!(
        !runs[3].iter().any(|arg| arg == "missing_docs"),
        "settle clippy run must stay strict: {:?}",
        runs[3]
    );
}

fn run_checks_written_doc_story(
    pkg_layers: PkgLayers,
    defers_doc_lints: bool,
) -> Vec<std::ffi::OsString> {
    let design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\" }\n\
        deliver.tests spec { path = \"../verify\", covers = { a } }\n\
        deliver.check code_lint { program = \"cargo\", args = [\"clippy\", \"--manifest-path\", \"pkg/Cargo.toml\", \"--all-targets\", \"--\", \"-D\", \"warnings\"] }\n\
        enum a = x | y\n";
    let cargo = "[package]\nname = \"pkg\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    let story = Story::with_target(
        &[
            ("design/project.fair".to_owned(), design.to_owned()),
            ("pkg/Cargo.toml".to_owned(), cargo.to_owned()),
        ],
        vec![ended(0, ""), ended(0, ""), ended(0, ""), ended(0, "")],
        Box::new(CriticTarget {
            tests: TestsKind::AfterBodies,
            checks: TargetChecks::DeclaredWritten,
            pkg_layers,
            defers_doc_lints,
            ..CriticTarget::default()
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
    );
    let mut host = Host::start(&story);
    let bodies = find_working_by_grant(&host, |g| g == ["pkg/src/a.rs"]);
    accept_write(
        &mut host,
        &bodies,
        "pkg/src/a.rs",
        "pub fn a() -> i32 { 2 }\n",
    );
    let adapters = find_working_by_grant(&host, |g| g.iter().any(|p| p.contains("tests")));
    accept_write(
        &mut host,
        &adapters,
        "pkg/tests/edge.rs",
        "//! Edge test.\n#[test] fn edge() { assert_eq!(2, 2); }\n",
    );
    runner_args(&story).swap_remove(1)
}

#[test]
fn checks_written_defers_doc_lints_only_while_deliverable_defers_docs() {
    let deferred = run_checks_written_doc_story(PkgLayers::WithComments, true);
    assert!(
        deferred.iter().any(|arg| arg == "missing_docs"),
        "checks_written submit while comments is open must defer doc lints: {deferred:?}"
    );
    let strict = run_checks_written_doc_story(PkgLayers::BodiesOnly, false);
    assert!(
        !strict.iter().any(|arg| arg == "missing_docs"),
        "checks_written submit on documented crate must stay strict: {strict:?}"
    );
}

fn worker_plan(host: &Host<'_>, story: &Story, start: &TaskStart) -> crate::WorkerCheckPlan {
    let workspace = story.workspace(start);
    host.carrying
        .worker_check_plan(
            &story.engine,
            &story.repo,
            start.task,
            &workspace,
            &fair_project::LocalFiles::default(),
            &start.input,
        )
        .expect("worker_check_plan")
}

fn run_worker_verify(
    host: &Host<'_>,
    story: &Story,
    start: &TaskStart,
) -> (crate::WorkerCheckPlan, fair_run::CheckResult) {
    let plan = worker_plan(host, story, start);
    let ask = plan
        .on
        .ask_for_worker(
            fair_run::CheckCall::read("verify", Vec::new()).unwrap(),
            &plan.context,
        )
        .expect("worker verify ask");
    let result = story.check(&ask);
    (plan, result)
}

fn runner_args(story: &Story) -> Vec<Vec<std::ffi::OsString>> {
    story.runner.given(|run, _| {
        run.command()
            .get_args()
            .map(std::ffi::OsStr::to_os_string)
            .collect()
    })
}

fn spawn_consolidator_for_a(host: &mut Host<'_>, a_body: &str) -> TaskStart {
    let body_a = find_working_by_grant(host, |g| g == ["pkg/src/a.rs"]);
    accept_write(host, &body_a, "pkg/src/a.rs", a_body);
    if let Some(body_b) = host
        .working
        .values()
        .find(|s| grant_paths(host, s.task) == ["pkg/src/b.rs"])
        .cloned()
    {
        accept_write(host, &body_b, "pkg/src/b.rs", "pub fn b() -> i32 { 2 }\n");
    }
    let critic = working_with_why(host, TaskWhy::Critic).expect("critic opens");
    let (next, _) = host
        .carrying
        .mover()
        .reported(
            critic.task,
            seam_report("pkg/src/a.rs", "update a", "update a"),
        )
        .unwrap();
    host.go(next);
    assert!(matches!(
        host.hand(&critic, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    working_with_why(host, TaskWhy::Consolidate).expect("consolidator opens")
}

#[test]
fn post_bodies_adapters_runs_full_verification_while_comments_are_open() {
    let design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\" }\n\
        deliver.tests spec { path = \"../verify\", covers = { a, b } }\n\
        deliver.check code_lint { program = \"cargo\", args = [\"clippy\", \"--manifest-path\", \"pkg/Cargo.toml\", \"--all-targets\", \"--\", \"-D\", \"warnings\"] }\n\
        enum a = x | y\n\
        enum b = p | q\n";
    let cargo = "[package]\nname = \"pkg\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    let program_runs = Arc::new(Mutex::new(Vec::new()));
    let story = Story::with_target(
        &[
            ("design/project.fair".to_owned(), design.to_owned()),
            ("pkg/Cargo.toml".to_owned(), cargo.to_owned()),
        ],
        vec![ended(0, ""); 16],
        Box::new(CriticTarget {
            tests: TestsKind::AfterBodies,
            checks: TargetChecks::Declared,
            pkg_layers: PkgLayers::WithComments,
            defers_doc_lints: true,
            comments_runs_docs: true,
            verify: Some(ProgramVerify {
                runs: program_runs.clone(),
                finds: Finds::Nothing,
            }),
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
    );
    let mut host = Host::start(&story);

    // 1. Both `bodies` tasks accept while `comments` (`runs_docs = true`) remains open.
    let body_a = find_working_by_grant(&host, |g| g == ["pkg/src/a.rs"]);
    let pkg_key = host.stage(body_a.task).deliverable;
    accept_write(
        &mut host,
        &body_a,
        "pkg/src/a.rs",
        "pub fn a() -> i32 { 1 }\n",
    );
    let body_b = find_working_by_grant(&host, |g| g == ["pkg/src/b.rs"]);
    accept_write(
        &mut host,
        &body_b,
        "pkg/src/b.rs",
        "pub fn b() -> i32 { 2 }\n",
    );
    program_runs.lock().unwrap().clear();

    // 2. Post-bodies `adapters` runs full verification while BOTH `comments` tasks are open.
    let adapters = find_working_by_grant(&host, |g| g.iter().any(|p| p.contains("tests")));
    let (plan, verify_result) = run_worker_verify(&host, &story, &adapters);
    assert_eq!(plan.context.open_covered, Vec::new());
    assert_eq!(plan.context.closed_covered, vec![pkg_key]);
    assert_eq!(plan.context.deferred_doc_deliverables, vec![pkg_key]);
    assert!(!verify_result.is_relaxed());
    assert_eq!(*program_runs.lock().unwrap(), vec![false]);

    // 3. Accepting one of two `comments` tasks keeps `deferred_doc_deliverables` active while the second stays open.
    let comment_a = find_working_by_grant(&host, |g| g == ["pkg/docs/a.md"]);
    accept_write(&mut host, &comment_a, "pkg/docs/a.md", "# a\n");
    let plan_mid = worker_plan(&host, &story, &adapters);
    assert_eq!(plan_mid.context.open_covered, Vec::new());
    assert_eq!(plan_mid.context.deferred_doc_deliverables, vec![pkg_key]);

    // 4. Submitting `adapters` runs full verification AND doc-deferred `code_lint`.
    program_runs.lock().unwrap().clear();
    let runs_before_submit = runner_args(&story).len();
    accept_write(
        &mut host,
        &adapters,
        "pkg/tests/edge.rs",
        "#[test] fn edge() { assert_eq!(2, 2); }\n",
    );
    assert_eq!(*program_runs.lock().unwrap(), vec![false]);
    let runs_after_submit = runner_args(&story);
    let submit_lint = runs_after_submit[runs_before_submit..]
        .iter()
        .find(|args| args.iter().any(|arg| arg == "clippy"))
        .expect("adapters submit clippy run");
    for lint in fair_layer::DEFERRED_DOC_LINTS {
        assert!(
            submit_lint.iter().any(|arg| arg == lint),
            "adapters submit `code_lint` must defer `{lint}` while second `comments` task is open: {submit_lint:?}"
        );
    }

    // 5. Remaining `comments` task accepts and settle runs strict `code_lint`.
    let comment_b = find_working_by_grant(&host, |g| g == ["pkg/docs/b.md"]);
    accept_write(&mut host, &comment_b, "pkg/docs/b.md", "# b\n");
    assert_eq!(host.change(), None);
    let all_runs = runner_args(&story);
    let settle_clippy = all_runs
        .iter()
        .rev()
        .find(|args| args.iter().any(|arg| arg == "clippy"))
        .expect("settle clippy run");
    assert!(
        !settle_clippy.iter().any(|arg| arg == "missing_docs"),
        "settle clippy run must stay strict: {settle_clippy:?}"
    );
}

#[test]
fn a_gap_only_the_verification_runs_judgement_states_is_said_at_the_settle() {
    let design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\" }\n\
        deliver.tests spec { path = \"../verify\", covers = { a } }\n\
        enum a = x | y\n";
    let cargo = "[package]\nname = \"pkg\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    let story = Story::with_target(
        &[
            ("design/project.fair".to_owned(), design.to_owned()),
            ("pkg/Cargo.toml".to_owned(), cargo.to_owned()),
        ],
        vec![ended(0, ""); 16],
        Box::new(CriticTarget {
            tests: TestsKind::AfterBodies,
            checks: TargetChecks::None,
            pkg_layers: PkgLayers::BodiesOnly,
            defers_doc_lints: false,
            comments_runs_docs: false,
            verify: Some(ProgramVerify {
                runs: Arc::new(Mutex::new(Vec::new())),
                finds: Finds::Gap("a break of pkg nothing caught"),
            }),
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
    );
    let mut host = Host::start(&story);
    let body = find_working_by_grant(&host, |g| g == ["pkg/src/a.rs"]);
    accept_write(
        &mut host,
        &body,
        "pkg/src/a.rs",
        "pub fn a() -> i32 { 1 }\n",
    );
    let adapters = find_working_by_grant(&host, |g| g.iter().any(|p| p.contains("tests")));
    accept_write(
        &mut host,
        &adapters,
        "pkg/tests/edge.rs",
        "#[test] fn edge() { assert_eq!(2, 2); }\n",
    );
    assert_eq!(host.change(), None, "{:?}", host.said);
    let said: Vec<String> = (host.said.iter())
        .filter(|said| matches!(said, crate::Said::Gaps { .. }))
        .map(|said| fair_base::Plainly(said).to_string())
        .collect();
    assert!(
        said.iter()
            .any(|line| line.contains("a break of pkg nothing caught")),
        "{said:?}"
    );
}

#[test]
fn a_stage_run_a_person_stopped_runs_anew_when_the_same_files_are_handed_in_again() {
    let design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\" }\n\
        deliver.tests spec { path = \"../verify\", covers = { a } }\n\
        enum a = x | y\n";
    let cargo = "[package]\nname = \"pkg\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    let program_runs = Arc::new(Mutex::new(Vec::new()));
    let story = Story::with_target(
        &[
            ("design/project.fair".to_owned(), design.to_owned()),
            ("pkg/Cargo.toml".to_owned(), cargo.to_owned()),
        ],
        vec![ended(0, ""); 16],
        Box::new(CriticTarget {
            tests: TestsKind::AfterBodies,
            checks: TargetChecks::Declared,
            verify: Some(ProgramVerify {
                runs: program_runs.clone(),
                finds: Finds::Stopped,
            }),
            ..CriticTarget::default()
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
    );
    let mut host = Host::start(&story);
    let body = find_working_by_grant(&host, |g| g == ["pkg/src/a.rs"]);
    accept_write(
        &mut host,
        &body,
        "pkg/src/a.rs",
        "pub fn a() -> i32 { 1 }\n",
    );
    let adapters = find_working_by_grant(&host, |g| g.iter().any(|p| p.contains("tests")));
    let written = story.writing(
        fair_base::fixed!(RepoPath, "pkg/tests/edge.rs"),
        "#[test] fn edge() { assert_eq!(2, 2); }\n",
    );
    let verdict = host.hand(&adapters, written.clone(), StatedTies::default());
    assert!(matches!(verdict, Verdict::SentBack { .. }), "{verdict:?}");
    assert_eq!(*program_runs.lock().unwrap(), [false, false]);

    let verdict = host.hand(&adapters, written, StatedTies::default());
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    assert_eq!(program_runs.lock().unwrap().get(2), Some(&false));
}

#[test]
fn a_stop_of_the_hand_ins_run_heard_after_its_other_strictness_is_not_asked_again() {
    let design = "# fair 1.0\n\
        deliver.pkg code { path = \"../pkg\", covers = { a } }\n\
        deliver.tests spec { path = \"../verify\", covers = { a } }\n\
        deliver.check code_lint { program = \"cargo\", args = [\"clippy\", \"--manifest-path\", \"pkg/Cargo.toml\", \"--all-targets\", \"--\", \"-D\", \"warnings\"] }\n\
        deliver.pkg inner { path = \"../pkg/tests/inner\", covers = {} }\n\
        enum a = x | y\n";
    let cargo = "[package]\nname = \"pkg\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    let stops = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stopping = stops.clone();
    let story = Story::with_target_script(
        &[
            ("design/project.fair".to_owned(), design.to_owned()),
            ("pkg/Cargo.toml".to_owned(), cargo.to_owned()),
        ],
        Box::new(CriticTarget {
            tests: TestsKind::AfterBodies,
            checks: TargetChecks::Declared,
            pkg_layers: PkgLayers::WithComments,
            comments_runs_docs: true,
            ..CriticTarget::default()
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
        move |_| {
            if stopping.load(std::sync::atomic::Ordering::SeqCst) {
                super::stopped()
            } else {
                ended(0, "")
            }
        },
    );
    let mut host = Host::start(&story);
    let bodies = find_working_by_grant(&host, |g| g == ["pkg/src/a.rs"]);
    accept_write(
        &mut host,
        &bodies,
        "pkg/src/a.rs",
        "pub fn a() -> i32 { 2 }\n",
    );
    let adapters = find_working_by_grant(&host, |g| g.iter().any(|p| p.contains("tests")));
    // Its file lies in two deliverables, of which only the outer one defers doc lints.
    let written = story.writing(
        fair_base::fixed!(RepoPath, "pkg/tests/inner/edge.rs"),
        "#[test] fn edge() { assert_eq!(2, 2); }\n",
    );
    host.held_checks = Some(Vec::new());
    let next = host.handed(&adapters, written, StatedTies::default());
    host.go(next);
    let held = host.held_checks.replace(Vec::new()).unwrap();
    let [checking] = &held[..] else {
        panic!("one batch of checks: {held:?}");
    };
    let [first, second] = checking.asks() else {
        panic!("one check asked twice: {:?}", checking.asks());
    };
    assert_eq!(first.check(), second.check());

    let passed = story.check(second);
    stops.store(true, std::sync::atomic::Ordering::SeqCst);
    let stopped = story.check(first);
    assert_ne!(passed.is_relaxed(), stopped.is_relaxed());
    for result in [passed, stopped] {
        let next = (host.carrying.mover()).checked(checking.evidence().clone(), result);
        host.go(next);
    }
    let verdict = host.verdict(adapters.task);
    assert!(matches!(verdict, Verdict::Stuck { .. }), "{verdict:?}");
    assert!(host.held_checks.unwrap().is_empty());
}

#[test]
fn consolidator_seam_finding_parks_behind_compile_only_adapters_and_verifies_together() {
    let design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\", adopted = true }\n\
        deliver.tests spec { path = \"../verify\", covers = { a } }\n\
        deliver.check code_lint { program = \"cargo\", args = [\"clippy\", \"--manifest-path\", \"pkg/Cargo.toml\", \"--all-targets\", \"--\", \"-D\", \"warnings\"] }\n\
        enum a = x | y\n";
    let cargo = "[package]\nname = \"pkg\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    let program_runs = Arc::new(Mutex::new(Vec::new()));
    let story = Story::with_target(
        &[
            ("design/project.fair".to_owned(), design.to_owned()),
            ("pkg/Cargo.toml".to_owned(), cargo.to_owned()),
        ],
        vec![ended(0, ""); 24],
        Box::new(CriticTarget {
            tests: TestsKind::TestsOnly,
            checks: TargetChecks::Declared,
            pkg_layers: PkgLayers::WithComments,
            defers_doc_lints: true,
            comments_runs_docs: true,
            verify: Some(ProgramVerify {
                runs: program_runs.clone(),
                finds: Finds::VersionMismatch,
            }),
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
    );
    let mut host = Host::start(&story);

    // 1. Test-first `adapters` writes V1 test while `bodies` is open: stays compile-only.
    let init_adapters = find_working_by_grant(&host, |g| g.iter().any(|p| p.contains("tests")));
    let (init_plan, init_result) = run_worker_verify(&host, &story, &init_adapters);
    let pkg_key = init_plan.context.open_covered[0];
    assert!(init_result.is_relaxed());
    accept_write(
        &mut host,
        &init_adapters,
        "pkg/tests/fair_verify.rs",
        "#[test] fn checks_v1() { assert_eq!(\"V1\", \"V1\"); }\n",
    );
    assert_eq!(*program_runs.lock().unwrap(), vec![true, true]);

    // 2. `bodies` writes matching V1 impl -> critic spawns consolidator on `pkg/src/a.rs`.
    let consol = spawn_consolidator_for_a(&mut host, "pub const V: &str = \"V1\";\n");
    let partial = story.writing(
        fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
        "pub const V: &str = \"V2\";\n",
    );
    let verdict = report_seam_and_hand(
        &mut host,
        &consol,
        "pkg/tests/fair_verify.rs",
        "update test expectation to V2",
        "assert V2",
        partial,
    );
    assert!(matches!(verdict, Verdict::SentBack { .. }), "{verdict:?}");
    assert!(matches!(
        host.carrying.state.tasks.get(consol.task).unwrap().state(),
        crate::task::TaskState::Waiting
    ));

    // 3. Woken `adapters` updates test to V2 while parked consolidator waits on it: stays compile-only
    //    so it does not deadlock against the still-V1 body in accepted.
    program_runs.lock().unwrap().clear();
    let woken = find_working_by_grant(&host, |g| g.iter().any(|p| p.contains("tests")));
    assert!(task_whys(&host, woken.task).contains(&TaskWhy::Found));
    let brief = fair_base::Plainly(
        &host
            .carrying
            .brief(&story.engine, &story.repo, woken.task)
            .unwrap(),
    )
    .to_string();
    assert!(brief.contains("update test expectation to V2"), "{brief}");
    let (woken_plan, woken_result) = run_worker_verify(&host, &story, &woken);
    assert_eq!(woken_plan.context.open_covered, vec![pkg_key]);
    assert!(woken_result.is_relaxed());
    accept_write(
        &mut host,
        &woken,
        "pkg/tests/fair_verify.rs",
        "#[test] fn checks_v2() { assert_eq!(\"V2\", \"V2\"); }\n",
    );
    assert_eq!(*program_runs.lock().unwrap(), vec![true, true]);

    // 4. Consolidator resumes, writes V2 body, runs full verify (`V2 == V2`), and change settles.
    program_runs.lock().unwrap().clear();
    let resumed = host
        .working
        .values()
        .find(|s| s.task == consol.task)
        .expect("consolidator resumes")
        .clone();
    accept_write(
        &mut host,
        &resumed,
        "pkg/src/a.rs",
        "pub const V: &str = \"V2\";\n",
    );
    assert_eq!(*program_runs.lock().unwrap(), vec![false]);

    let verify_critic = working_with_why(&host, TaskWhy::Critic).expect("verification critic");
    assert!(matches!(
        host.hand(&verify_critic, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    let comment_a = find_working_by_grant(&host, |g| g == ["pkg/docs/a.md"]);
    accept_write(&mut host, &comment_a, "pkg/docs/a.md", "# a\n");
    assert_eq!(host.change(), None);
}

#[test]
fn consolidator_passing_on_cyclic_same_stage_seam_wakes_sibling_after_accept() {
    let design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\", adopted = true }\n\
        enum a = x | y\n\
        enum b = p | q\n";
    let story = critic_story(design, false);
    let mut host = Host::start(&story);

    let consol = spawn_consolidator_for_a(&mut host, "pub fn a() -> i32 { 1 }\n");
    let diff = story.writing(
        fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
        "pub fn a() -> i32 { 3 }\n",
    );
    let verdict = report_seam_and_hand(
        &mut host,
        &consol,
        "pkg/src/b.rs",
        "follow-up cleanup in sibling b",
        "align b with refactored a",
        diff,
    );
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");

    let woken_b = find_working_by_grant(&host, |g| g == ["pkg/src/b.rs"]);
    assert!(task_whys(&host, woken_b.task).contains(&TaskWhy::Found));
    accept_write(
        &mut host,
        &woken_b,
        "pkg/src/b.rs",
        "pub fn b() -> i32 { 4 }\n",
    );

    let verify_critic = working_with_why(&host, TaskWhy::Critic).expect("re-audit critic opens");
    assert!(matches!(
        host.hand(&verify_critic, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    assert_eq!(host.change(), None);
}

#[test]
fn a_relaunched_consolidator_starts_from_its_kept_edits() {
    let design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\", adopted = true }\n\
        enum a = x | y\n\
        enum b = p | q\n";
    let story = critic_story(design, false);
    let mut host = Host::start(&story);
    let consol = spawn_consolidator_for_a(&mut host, "pub fn a() -> i32 { 1 }\n");

    let a = fair_base::fixed!(RepoPath, "pkg/src/a.rs");
    let input = story.repo.at(&consol.input).unwrap();
    let by = crate::trees::WrittenBy::Taken;
    let edited = crate::trees::moved(&input, by, &story.writing(a.clone(), "// half\n")).unwrap();
    let message = fair_project::NewMessage::new("kept");
    let kept = story.repo.commit_of(&edited, &[&consol.input], &message);
    let ended = crate::SessionEnd::Relaunched {
        kept: Some(kept.unwrap()),
        model: None,
        by: None,
        why: None,
        ran: true,
    };
    let next = (host.carrying.mover()).session_ended(crate::TaskHolder::Seat(consol.seat), ended);
    host.go(next);

    let resumed = working_with_why(&host, TaskWhy::Consolidate).expect("consolidator relaunches");
    assert_eq!(resumed.task, consol.task);
    assert!(resumed.kept);
    let tree = story.repo.at(&resumed.input).unwrap();
    assert_eq!(super::read_text(&tree, &a).as_deref(), Some("// half\n"));
}

#[test]
fn consolidator_empty_on_cyclic_same_stage_seam_accepts_and_wakes_sibling() {
    let design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\", adopted = true }\n\
        enum a = x | y\n\
        enum b = p | q\n";
    let story = critic_story(design, false);
    let mut host = Host::start(&story);

    let consol = spawn_consolidator_for_a(&mut host, "pub fn a() -> i32 { 1 }\n");
    let verdict = report_seam_and_hand(
        &mut host,
        &consol,
        "pkg/src/b.rs",
        "real fix belongs in sibling b",
        "update b directly",
        Diff::new(),
    );
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");

    let woken_b = find_working_by_grant(&host, |g| g == ["pkg/src/b.rs"]);
    assert!(task_whys(&host, woken_b.task).contains(&TaskWhy::Found));
    let woken_brief = fair_base::Plainly(
        &host
            .carrying
            .brief(&story.engine, &story.repo, woken_b.task)
            .unwrap(),
    )
    .to_string();
    assert!(
        woken_brief.contains("real fix belongs in sibling b"),
        "{woken_brief}"
    );
    accept_write(
        &mut host,
        &woken_b,
        "pkg/src/b.rs",
        "pub fn b() -> i32 { 5 }\n",
    );

    let verify_critic = working_with_why(&host, TaskWhy::Critic).expect("re-audit critic opens");
    assert!(matches!(
        host.hand(&verify_critic, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    assert_eq!(host.change(), None);
}

#[test]
fn consolidator_disagreement_on_unrealized_node_in_own_grant_is_refused_as_placed() {
    let design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\", adopted = true }\n\
        enum a = x | y\n";
    let story = critic_story(design, false);
    let mut host = Host::start(&story);

    let consol = spawn_consolidator_for_a(&mut host, "// UNREALIZED\npub fn a() -> i32 { 1 }\n");
    let report = super::results::disagreement_on("a", "a is not implemented yet");
    let (next, _) = host.carrying.mover().reported(consol.task, report).unwrap();
    host.go(next);
    let refused_path = host.told.iter().rev().find_map(|(_, tell)| match tell {
        super::Tell::Reported(crate::ReportedFinding {
            outcome:
                crate::ReportOutcome::Refused(crate::ReportRefused(
                    crate::task::ReportRefusedKind::Placed { path, .. },
                )),
            ..
        }) => Some(path.as_str().to_owned()),
        _ => None,
    });
    assert_eq!(
        refused_path.as_deref(),
        Some("pkg/src/a.rs"),
        "expected ReportRefusedKind::Placed naming pkg/src/a.rs: {:?}",
        host.told
    );
}

#[test]
fn consolidator_ignores_preexisting_ties_line_shifts_but_catches_new_regressions() {
    let design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\", adopted = true }\n\
        enum a = x | y\n";
    let story = Story::with_target(
        &[
            ("design/project.fair".to_owned(), design.to_owned()),
            (
                "design/meta/ties.tsv".to_owned(),
                "# fair-ties 1\nzzzzzzzz\t\t\tnone\tworker\nmalformed_unread_line\n".to_owned(),
            ),
        ],
        Vec::new(),
        Box::new(CriticTarget {
            checks: TargetChecks::Declared,
            ..CriticTarget::default()
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
    );
    let mut host = Host::start(&story);

    let consol = spawn_consolidator_for_a(&mut host, "pub fn a() -> i32 { 1 }\n");
    let shifted_ties = super::stating("a");

    // Verify `zzzzzzzz` sits on line 2 before consolidation so adding `a`'s row moves it to line 3.
    let read_ties = || {
        story
            .repo
            .at(&story.head())
            .unwrap()
            .at()
            .unwrap()
            .files()
            .read_as::<Whole>(&fair_base::fixed!(RepoPath, "design/meta/ties.tsv"))
            .unwrap()
            .present()
            .unwrap()
            .unwrap()
            .0
    };
    let before_ties = read_ties();
    assert_eq!(
        before_ties.lines().position(|l| l.starts_with("zzzzzzzz")),
        Some(1),
        "{before_ties}"
    );
    assert_eq!(
        before_ties
            .lines()
            .position(|l| l == "malformed_unread_line"),
        Some(2),
        "{before_ties}"
    );

    // Shifting `zzzzzzzz` down by adding a tie row for `a` while introducing a real regression
    // must report only the new regression and never the shifted pre-existing `ties.gone` row.
    let bad_diff = story.writing(
        fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
        "// BROKEN_DESIGN\npub fn a() -> i32 { 2 }\n",
    );
    let Verdict::SentBack { refused } = host.hand(&consol, bad_diff, shifted_ties.clone()) else {
        panic!("expected consolidator with BROKEN_DESIGN to be sent back");
    };
    let msg = refused
        .iter()
        .map(|w| fair_base::Plainly(w).to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(msg.contains("BROKEN_DESIGN"), "{msg}");
    assert!(
        !msg.contains("zzzzzzzz") && !msg.contains("ties.unread"),
        "pre-existing shifted ties.gone/ties.unread rows must not be reported as regressions:\n{msg}"
    );

    // Clean edit with the same tie row shift must accept despite `zzzzzzzz` moving lines.
    let good_diff = story.writing(
        fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
        "pub fn a() -> i32 { 2 }\n",
    );
    let verdict = host.hand(&consol, good_diff, shifted_ties);
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    let verify_critic = working_with_why(&host, TaskWhy::Critic).expect("re-audit critic opens");
    assert!(matches!(
        host.hand(&verify_critic, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    let after_ties = read_ties();
    assert_eq!(
        after_ties.lines().position(|l| l.starts_with("zzzzzzzz")),
        Some(2),
        "expected zzzzzzzz row to shift from line 2 to line 3:\n{after_ties}"
    );
    assert_eq!(
        after_ties
            .lines()
            .position(|l| l == "malformed_unread_line"),
        Some(3),
        "expected malformed_unread_line to shift from line 3 to line 4:\n{after_ties}"
    );
}

fn deferred_consolidator_story(
    extra_alpha_items: &str,
    covers: &str,
    check_results: Vec<fair_os::End>,
    program_runs: Arc<Mutex<Vec<bool>>>,
) -> Story {
    let alpha_design = format!(
        "# fair\n\
        via deliver.pkg {{ path = \"../pkg\", adopted = true }}\n\
        deliver.tests spec {{ path = \"../verify\", covers = {{ {covers} }} }}\n\
        deliver.check code_lint {{ program = \"cargo\", args = [\"clippy\", \"--manifest-path\", \"pkg/Cargo.toml\", \"--all-targets\", \"--\", \"-D\", \"warnings\"] }}\n\
        enum a = x | y\n\
        enum b = u | v\n\
        {extra_alpha_items}"
    );
    let beta_design = "# fair\n\
        via deliver.pkg { path = \"../pkg_b\", adopted = false }\n\
        enum d = p | q\n";
    let cargo = "[package]\nname = \"pkg\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    Story::with_target(
        &[
            ("design/project.fair".to_owned(), "# fair 1.0\n".to_owned()),
            ("design/alpha/alpha.fair".to_owned(), alpha_design),
            ("design/beta/beta.fair".to_owned(), beta_design.to_owned()),
            ("pkg/Cargo.toml".to_owned(), cargo.to_owned()),
        ],
        check_results,
        Box::new(CriticTarget {
            tests: TestsKind::TestsOnly,
            checks: TargetChecks::DeclaredAndBodiesCompile,
            pkg_layers: PkgLayers::WithComments,
            defers_doc_lints: true,
            comments_runs_docs: true,
            verify: Some(ProgramVerify {
                runs: program_runs,
                finds: Finds::Nothing,
            }),
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
    )
}

fn setup_deferred_consolidator(
    host: &mut Host<'_>,
    extra_tile: Option<(&str, &str)>,
) -> (TaskStart, TaskStart) {
    let init_adapters = find_working_by_grant(host, |g| g.iter().any(|p| p.contains("tests")));
    accept_write(
        host,
        &init_adapters,
        "pkg/tests/fair_verify.rs",
        "#[test] fn checks_v1() { assert_eq!(\"V1\", \"V1\"); }\n",
    );
    let body_a = find_working_by_grant(host, |g| g == ["pkg/src/a.rs"]);
    let body_b = find_working_by_grant(host, |g| g == ["pkg/src/b.rs"]);
    let beta_d = find_working_by_grant(host, |g| g == ["pkg_b/src/d.rs"]);
    accept_write(
        host,
        &body_a,
        "pkg/src/a.rs",
        "pub const V: &str = \"V1\";\n",
    );
    if let Some((path, content)) = extra_tile {
        let extra = find_working_by_grant(host, |g| g == [path]);
        accept_write(host, &extra, path, content);
    }
    accept_write(
        host,
        &body_b,
        "pkg/src/b.rs",
        "pub const B: &str = \"V1\";\n",
    );

    let critic = working_with_why(host, TaskWhy::Critic).expect("pkg bodies critic opens");
    wake_via_finding(host, &beta_d, "pkg/src/a.rs");
    accept_critic_finding(
        host,
        &critic,
        "pkg/src/b.rs",
        "tighten b helper",
        "pub const B: &str = \"V1_clean\";",
    );
    let consol_b = working_with_why(host, TaskWhy::Consolidate).expect("consolidator on b opens");
    assert_eq!(grant_paths(host, consol_b.task), vec!["pkg/src/b.rs"]);
    (consol_b, beta_d)
}

#[test]
fn consolidator_defers_verify_while_waiting_non_audit_same_stage_carry_task_remains_open() {
    let program_runs = Arc::new(Mutex::new(Vec::new()));
    let mut check_results = vec![
        ended(0, ""),
        ended(0, ""),
        ended(0, ""),
        ended(1, "pkg/src/b.rs:1:1: error: broken syntax in b"),
        ended(1, "pkg/src/a.rs:1:1: error: broken signature in waiting a"),
    ];
    check_results.extend(vec![ended(0, ""); 24]);
    let story = deferred_consolidator_story("", "a, b", check_results, program_runs.clone());
    let mut host = super::start_with_cap(&story, 4);
    let (consol_b, beta_d) = setup_deferred_consolidator(&mut host, None);

    program_runs.lock().unwrap().clear();
    let checks_before_consol = runner_args(&story).len();
    assert_eq!(checks_before_consol, 3, "setup runs 3 scripted checks");
    let own_broken = host.hand(
        &consol_b,
        story.writing(
            fair_base::fixed!(RepoPath, "pkg/src/b.rs"),
            "pub const B: &str = \"BROKEN\";\n",
        ),
        StatedTies::default(),
    );
    let Verdict::SentBack { refused } = own_broken else {
        panic!(
            "consolidator compile error in its own granted file must refuse, got: {own_broken:?}"
        );
    };
    assert!(
        refusals(&refused)
            .iter()
            .any(|line| line.contains("broken syntax in b")),
        "{refused:?}"
    );
    accept_write(
        &mut host,
        &consol_b,
        "pkg/src/b.rs",
        "pub const B: &str = \"V1_clean\";\n",
    );
    assert!(
        program_runs.lock().unwrap().is_empty(),
        "consolidator must defer full verify while non-audit same-stage carry task waits: {:?}",
        *program_runs.lock().unwrap()
    );
    let consol_runs = &runner_args(&story)[checks_before_consol..];
    assert_eq!(
        consol_runs.len(),
        2,
        "consolidator must run compile check on both attempts: {consol_runs:?}"
    );
    assert!(
        consol_runs
            .iter()
            .all(|args| args.iter().any(|a| a == "check")),
        "consolidator must run only `cargo check` (not `clippy`) while non-audit carry task waits: {consol_runs:?}"
    );

    let checks_before_fix_a = runner_args(&story).len();
    let fix_a = find_working_by_grant(&host, |g| g == ["pkg/src/a.rs"]);
    assert!(task_whys(&host, fix_a.task).contains(&TaskWhy::Found));
    accept_write(
        &mut host,
        &fix_a,
        "pkg/src/a.rs",
        "pub const V: &str = \"V2\";\n",
    );
    assert_eq!(*program_runs.lock().unwrap(), vec![false]);
    assert!(
        runner_args(&story)[checks_before_fix_a..]
            .iter()
            .any(|args| args.iter().any(|a| a == "clippy")),
        "final carry task must run deliverable `code_lint` once consolidator closes"
    );

    let reaudit =
        working_with_why(&host, TaskWhy::Critic).expect("re-audit critic opens after fix_a");
    assert!(matches!(
        host.hand(&reaudit, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    accept_write(
        &mut host,
        &beta_d,
        "pkg_b/src/d.rs",
        "pub const D: i32 = 1;\n",
    );
    for (path, body) in [
        ("pkg/docs/a.md", "docs a\n"),
        ("pkg/docs/b.md", "docs b\n"),
        ("pkg_b/docs/d.md", "docs d\n"),
    ] {
        let doc = find_working_by_grant(&host, |g| g == [path]);
        accept_write(&mut host, &doc, path, body);
    }
    assert!(host.change().is_none(), "change must settle cleanly");
}

#[test]
fn deferred_consolidator_wakes_closed_sibling_on_moved_shape_compile_error() {
    let program_runs = Arc::new(Mutex::new(Vec::new()));
    let mut check_results = vec![
        ended(0, ""),
        ended(0, ""),
        ended(0, ""),
        ended(0, ""),
        ended(1, "pkg/src/c.rs:1:1: error: mismatched signature from B"),
    ];
    check_results.extend(vec![ended(0, ""); 24]);
    let story =
        deferred_consolidator_story("enum c = m | n\n", "a, b, c", check_results, program_runs);
    let mut host = super::start_with_cap(&story, 5);
    let (consol_b, _) =
        setup_deferred_consolidator(&mut host, Some(("pkg/src/c.rs", "pub const C: i32 = 1;\n")));

    assert_eq!(runner_args(&story).len(), 4, "setup runs 4 scripted checks");
    accept_write(
        &mut host,
        &consol_b,
        "pkg/src/b.rs",
        "pub const B: &str = \"SHAPE_MOVED\";\n",
    );

    let woke_c = find_working_by_grant(&host, |g| g == ["pkg/src/c.rs"]);
    assert!(task_whys(&host, woke_c.task).contains(&TaskWhy::Found));
    let brief_c = fair_base::Plainly(
        &host
            .carrying
            .brief(&story.engine, &story.repo, woke_c.task)
            .unwrap(),
    )
    .to_string();
    assert!(
        brief_c.contains("mismatched signature from B"),
        "woken closed sibling must carry compiler diagnostic:\n{brief_c}"
    );
}

/// A carry a finding wakes beside an open `Direction::Back` task of its own stage runs its checks rather than deferring them, so its failing check sends it back; it carries code a carry wrote before, so it opens no audit.
#[test]
fn a_carry_beside_an_open_back_task_does_not_defer_its_checks() {
    let alpha = "# fair\n\
        via deliver.pkg { path = \"../pkg\", adopted = true }\n\
        deliver.check lint { program = \"lint\" }\n\
        enum a = x | y\n\
        enum b = u | v\n";
    let beta = "# fair\n\
        via deliver.pkg { path = \"../pkg_b\", adopted = false }\n\
        enum c = p | q\n";
    let runs = vec![
        ended(0, ""),
        ended(0, ""),
        ended(1, "pkg/src/b.rs:1:1: error: broken lint in b"),
    ];
    let story = Story::with_target(
        &[
            ("design/project.fair".to_owned(), "# fair 1.0\n".to_owned()),
            ("design/alpha/alpha.fair".to_owned(), alpha.to_owned()),
            ("design/beta/beta.fair".to_owned(), beta.to_owned()),
        ],
        runs,
        Box::new(CriticTarget {
            tests: TestsKind::None,
            checks: TargetChecks::Declared,
            pkg_layers: PkgLayers::BodiesOnly,
            defers_doc_lints: false,
            comments_runs_docs: false,
            verify: None,
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
    );
    let mut host = super::start_with_cap(&story, 4);
    finish_initial_bodies(&mut host);
    let init_critic = working_with_why(&host, TaskWhy::Critic).expect("initial critic");
    assert!(matches!(
        host.hand(&init_critic, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    assert_eq!(host.change(), None);

    host.follow(
        &[
            ("pkg/src/a.rs", Some("pub fn item() -> i32 { 2 }\n")),
            ("pkg_b/src/c.rs", Some("pub fn item() -> i32 { 2 }\n")),
        ],
        "Hand edits on pkg/a and pkg_b/c",
    );
    let back_c = find_working_by_grant(&host, |g| g.iter().any(|p| p == "pkg_b/src/c.rs"));
    wake_via_finding(&mut host, &back_c, "pkg/src/b.rs");
    let carry_b = find_working_by_grant(&host, |g| g == ["pkg/src/b.rs"]);
    let pkg_stage = host.stage(carry_b.task);
    let has_open_pkg_back = |h: &Host<'_>| {
        h.carrying
            .state
            .tasks
            .open()
            .any(|(id, run)| run.entry().direction().is_back() && h.stage(id) == pkg_stage)
    };
    assert!(has_open_pkg_back(&host), "open same-stage Back task exists");
    let verdict = host.hand(
        &carry_b,
        story.writing(
            fair_base::fixed!(RepoPath, "pkg/src/b.rs"),
            "pub fn b() -> i32 { 2 }\n",
        ),
        StatedTies::default(),
    );
    let Verdict::SentBack { refused } = verdict else {
        panic!("a carry must not defer checks for an open Direction::Back task: {verdict:?}");
    };
    assert!(
        refusals(&refused)
            .iter()
            .any(|line| line.contains("broken lint in b")),
        "{refused:?}"
    );
    assert!(working_with_why(&host, TaskWhy::Critic).is_none());
}
