//! End-to-end carry story for the post-`bodies` `comments` layer:
//! `bodies` (with deferred doc lints) -> `bodies` adversarial audit (`critic` -> `consolidate`
//! -> pass 2 `critic`) -> overlapping `deliver.page::document` (with `after_land` `outline.md`)
//! -> `comments` (`Transform` + `Judgement`, receiving `base_files` and `upstream_hints`)
//! -> strict `code_lint` + `doc` + `doctest` -> `land` -> `settle` -> incremental fixed point
//! -> single-module `Production` AST re-wake -> silent comment-only hand edit.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use fair_base::{
    Digest, FilesAs as _, InDeliverable, Name, PartKey, RepoDir, RepoEntry, RepoPath, Tier,
};
use fair_form::Whole;
use fair_lang::{
    CodeFolder, Covering, DeliverableOf, Extension, FieldType, HeadedFile, KindDecl, KindField,
    KindName, LayerName,
};
use fair_layer::{
    Accepting, AfterLanding, AnyKind, AtLanding, AuditPolicy, Audits, BriefText, CriticFinding,
    Direction, HandEdit, LandOver, Layer, LayerError, LayerFacts, Offered, OrderFacts, Over,
    PartRead, Reads, ReadsEdits, ResultWakes, RunsTasks, StepName, Steps, Target, TargetKind,
    TaskOver, Token, Transform, Transforming, UnitKey, Units, Writing, Written,
};
use fair_project::{Diff, StatedTies};

use super::{Host, Story, ended, refusals, seam_report};
use crate::{Decided, Model, Rerun, SessionEnd, TaskHolder, TaskId, TaskStart, TaskWhy, Verdict};

static ADOPTED: KindField = KindField {
    name: fair_base::fixed!(Name, "adopted"),
    ty: FieldType::bool(false),
    about: "whether the deliverable runs post-bodies adversarial auditing",
};

static PKG_KIND: KindDecl<CodeFolder, Covering> = KindDecl {
    name: fair_base::fixed!(KindName, "pkg"),
    about: "a multi-module Rust crate deliverable for comments pipeline stories",
    fields: &[&ADOPTED],
    scope: Covering,
    form: CodeFolder,
    codes: &[],
};

static PAGE_KIND: KindDecl<HeadedFile, Covering> = KindDecl {
    name: fair_base::fixed!(KindName, "page"),
    about: "an overlapping documentation page deliverable for comments ordering stories",
    fields: &[],
    scope: Covering,
    form: HeadedFile {
        extensions: &[fair_base::fixed!(Extension, "md")],
    },
    codes: &[],
};

/// Strips `//` comment lines and blank lines to isolate production tokens for the synthetic story.
fn prod_only(text: &str) -> String {
    text.lines()
        .filter(|line| !line.trim_start().starts_with("//") && !line.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Deterministic production digest of a Rust file (ignoring `//` comments and blank lines).
fn prod_digest(text: &str) -> Digest {
    Digest::of(prod_only(text).as_bytes())
}

struct PkgShape {
    folder: RepoDir,
    adopted: bool,
    modules: Vec<(fair_base::NodeKey, String)>,
}

fn pkg_shape(over: &Over<'_>, own: DeliverableOf<'_, CodeFolder, Covering>) -> PkgShape {
    let design = over.design();
    let mut modules: Vec<(fair_base::NodeKey, String)> = over
        .nodes()
        .filter_map(fair_lang::Part::as_node)
        .filter(|node| !design.deliverables().declares(&node.key))
        .map(|node| {
            let full = node.name().to_string();
            let leaf = full.rsplit('.').next().unwrap_or(&full).to_owned();
            (node.key, leaf)
        })
        .collect();
    modules.sort_by(|a, b| a.1.cmp(&b.1));
    PkgShape {
        folder: own.ships().clone(),
        adopted: own.deliverable().truth(&ADOPTED),
        modules,
    }
}

struct BodiesLayer {
    facts: LayerFacts,
}

impl Layer for BodiesLayer {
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
        let lib_rel: InDeliverable = "src/lib.rs".parse().unwrap();
        let lib_path: RepoPath = format!("{}{lib_rel}", shape.folder).parse().unwrap();
        let lib_unit = units
            .unit(UnitKey::of_file(&lib_rel))
            .write(RepoEntry::File(lib_path));
        for (key, _) in &shape.modules {
            lib_unit.read(PartKey::Section(*key), PartRead::Presence);
        }
        for (key, name) in &shape.modules {
            let rel: InDeliverable = format!("src/{name}.rs").parse().unwrap();
            let path: RepoPath = format!("{}{rel}", shape.folder).parse().unwrap();
            units
                .unit(UnitKey::of_file(&rel))
                .write(RepoEntry::File(path))
                .read(PartKey::Section(*key), PartRead::Content);
        }
    }

    fn steps(&self, _: Direction) -> Steps<'_, PkgShape> {
        Steps::judgement()
    }

    fn brief(&self, task: &TaskOver<'_, PkgShape>) -> Result<BriefText, LayerError> {
        let mut brief = task.new_brief();
        brief.push(fair_base::CitedText::from("Implement module bodies."));
        Ok(brief)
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
}

impl RunsTasks<PkgShape> for BodiesLayer {
    fn order(
        &self,
        over: &Over<'_>,
        _shape: &PkgShape,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        let give = Token::Part(PartKey::Section(over.deliverable().key));
        let mut out = BTreeMap::new();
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

impl ReadsEdits<PkgShape> for BodiesLayer {
    fn units_of_edit(
        &self,
        over: &Over<'_>,
        _shape: &PkgShape,
        edit: &HandEdit<'_>,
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
}

impl Audits<PkgShape> for BodiesLayer {
    fn audits(&self, _over: &Over<'_>, shape: &PkgShape) -> bool {
        shape.adopted
    }

    fn consolidator_path(&self, over: &Over<'_>, shape: &PkgShape, path: &RepoPath) -> bool {
        let prefix = shape.folder.to_string();
        let Some(rel) = path.as_str().strip_prefix(&prefix) else {
            return false;
        };
        rel.starts_with("src/") && over.files().is_file(path).unwrap_or(false)
    }

    fn critic_brief(
        &self,
        _over: &Over<'_>,
        _shape: &PkgShape,
        pass: u32,
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        brief.push(fair_base::CitedText::from(&format!(
            "Read-only bodies audit pass {pass}."
        )));
        Ok(())
    }

    fn consolidator_brief(
        &self,
        _over: &Over<'_>,
        _shape: &PkgShape,
        pass: u32,
        _files: &[RepoPath],
        findings: &[CriticFinding],
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        brief.push(fair_base::CitedText::from(&format!(
            "Consolidate pass {pass}: {} finding(s).",
            findings.len()
        )));
        Ok(())
    }
}

struct PageShape {
    page_path: RepoPath,
    covered_pkg: Option<fair_base::NodeKey>,
}

struct DocumentLayer {
    facts: LayerFacts,
}

impl Layer for DocumentLayer {
    type Shape = PageShape;
    type Form = HeadedFile;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        &self.facts
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, HeadedFile, Covering>,
    ) -> Result<PageShape, LayerError> {
        let covered_pkg = over
            .design()
            .deliverables()
            .of(&PKG_KIND)
            .next()
            .map(|d| d.deliverable().key);
        Ok(PageShape {
            page_path: own.ships().clone(),
            covered_pkg,
        })
    }

    fn units(&self, over: &Over<'_>, shape: &PageShape, units: &mut Units) {
        let key = UnitKey::of_file(&"guide".parse::<InDeliverable>().unwrap());
        let unit = units
            .unit(key)
            .write(RepoEntry::File(shape.page_path.clone()));
        for node in over
            .design()
            .parts()
            .iter()
            .filter_map(fair_lang::Part::as_node)
            .filter(|n| !over.design().deliverables().declares(&n.key))
        {
            unit.read(PartKey::Section(node.key), PartRead::Presence);
        }
    }

    fn steps(&self, _: Direction) -> Steps<'_, PageShape> {
        Steps::judgement()
    }

    fn brief(&self, task: &TaskOver<'_, PageShape>) -> Result<BriefText, LayerError> {
        let mut brief = task.new_brief();
        brief.push(fair_base::CitedText::from(
            "Write overlapping documentation page.",
        ));
        Ok(brief)
    }

    fn after_land(
        &self,
        land: &LandOver<'_, PageShape>,
        out: &mut Writing<'_, AfterLanding>,
    ) -> Result<(), LayerError> {
        let outline_path: RepoPath = format!("{}outline.md", land.over().kept()).parse().unwrap();
        let page_text = land
            .over()
            .files()
            .read_as::<Whole>(&land.shape().page_path)?
            .present()?
            .map_or_else(String::new, |w| w.0);
        if !page_text.is_empty() {
            let outline = format!("# Outline\n{page_text}");
            let current = land
                .over()
                .files()
                .read_as::<Whole>(&outline_path)?
                .present()?
                .map(|w| w.0);
            if current.as_deref() != Some(outline.as_str()) {
                out.write(outline_path, &Written::of(&Whole(outline)).unwrap())?;
            }
        }
        Ok(())
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<PageShape>> {
        Some(self)
    }
}

impl RunsTasks<PageShape> for DocumentLayer {
    fn order(
        &self,
        _over: &Over<'_>,
        shape: &PageShape,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        let Some(pkg) = shape.covered_pkg else {
            return Ok(BTreeMap::new());
        };
        let need = Token::Part(PartKey::Section(pkg));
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

struct CommentsShape {
    folder: RepoDir,
    files: Vec<InDeliverable>,
    prod_digests: BTreeMap<InDeliverable, Digest>,
    crate_prod_digest: Digest,
    page_vocab_digest: Digest,
    page_vocab_text: String,
    page_paths: Vec<RepoPath>,
    room: usize,
}

fn stamp_path(over: &Over<'_>, file: &InDeliverable) -> RepoPath {
    format!("{}stamps/{file}.stamp", over.kept())
        .parse()
        .unwrap()
}

fn dossier_path(over: &Over<'_>) -> RepoPath {
    format!("{}dossier.md", over.kept()).parse().unwrap()
}

fn module_dossier_path(over: &Over<'_>, file: &InDeliverable) -> RepoPath {
    format!("{}dossiers/{file}.md", over.kept())
        .parse()
        .unwrap()
}

fn dossier_path_for_task(
    over: &Over<'_>,
    shape: &CommentsShape,
    target_keys: &[UnitKey],
) -> RepoPath {
    let root: InDeliverable = "src/lib.rs".parse().unwrap();
    if target_keys.contains(&UnitKey::of_file(&root)) {
        return dossier_path(over);
    }
    shape
        .files
        .iter()
        .find(|f| target_keys.contains(&UnitKey::of_file(f)))
        .map_or_else(|| dossier_path(over), |f| module_dossier_path(over, f))
}

struct StoryDossierTransform {
    runs: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl Transform<CommentsShape> for StoryDossierTransform {
    fn name(&self) -> StepName {
        fair_base::fixed!(StepName, "build-dossier")
    }

    fn run(
        &self,
        task: &TaskOver<'_, CommentsShape>,
        out: &mut Writing<'_, Transforming>,
    ) -> Result<(), LayerError> {
        self.runs.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let over = task.over();
        let shape = task.shape();

        let target_keys = if task.facts().stale.is_empty() {
            task.facts().units
        } else {
            task.facts().stale
        };
        let dossier = dossier_path_for_task(over, shape, target_keys);
        let mut stale_files = Vec::new();
        for file in &shape.files {
            if target_keys.contains(&UnitKey::of_file(file)) {
                stale_files.push(file.clone());
            }
        }
        let mut stripped_hints = Vec::new();
        let (mut any_incremental, mut any_fresh) = (false, false);
        for file in &stale_files {
            let forced = task.facts().forced.contains(&UnitKey::of_file(file));
            let stamp = stamp_path(over, file);
            let stamp_exists = task
                .facts()
                .base_files
                .is_some_and(|base| base.is_file(&stamp).unwrap_or(false));
            let incremental = !task.facts().fresh && !forced && stamp_exists;
            any_incremental |= incremental;
            any_fresh |= !incremental;
            let repo_path: RepoPath = format!("{}{file}", shape.folder).parse().unwrap();
            let Some(Whole(body)) = over.files().read_as::<Whole>(&repo_path)?.present()? else {
                continue;
            };
            let kept = strip_story_file(
                &repo_path,
                &body,
                incremental,
                task.facts().base_files,
                &mut stripped_hints,
            )?;
            if kept != body {
                out.write(repo_path, &Written::of(&Whole(kept)).unwrap())?;
            }
            let stamp_body = format!("prod={}\n", shape.prod_digests[file]);
            out.write(stamp, &Written::of(&Whole(stamp_body)).unwrap())?;
        }

        let mode_label = match (any_incremental, any_fresh) {
            (true, false) => "Incremental",
            (true, true) => "Mixed",
            (false, true | false) => "Fresh",
        };
        let mut md = String::new();
        let _ = writeln!(md, "mode: {mode_label}");
        let _ = writeln!(
            md,
            "stale: {}",
            stale_files
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(",")
        );
        if !shape.page_vocab_text.is_empty() {
            let _ = writeln!(md, "page_vocab: {}", shape.page_vocab_text.trim());
        }
        for s in &task.facts().upstream_hints.summaries {
            let _ = writeln!(md, "summary: [{}] {}", s.layer, s.summary);
        }
        for f in &task.facts().upstream_hints.findings {
            let _ = writeln!(
                md,
                "finding: [{}] {}",
                f.layer,
                fair_base::Plainly(&f.finding.text)
            );
        }
        for v in &task.facts().upstream_hints.verify_outcomes {
            let _ = writeln!(md, "verify: [{}] {}: {}", v.layer, v.check, v.summary);
        }
        for h in &stripped_hints {
            let _ = writeln!(md, "stripped: {h}");
        }
        out.write(dossier, &Written::of(&Whole(md)).unwrap())?;
        Ok(())
    }
}

fn strip_story_file(
    repo_path: &RepoPath,
    body: &str,
    incremental: bool,
    base_files: Option<&dyn fair_base::Files>,
    stripped_hints: &mut Vec<String>,
) -> Result<String, LayerError> {
    let base_comments: BTreeSet<String> = if incremental
        && let Some(base) = base_files
        && let Some(Whole(base_body)) = base.read_as::<Whole>(repo_path)?.present()?
    {
        base_body
            .lines()
            .filter(|l| l.trim_start().starts_with("//"))
            .map(str::to_owned)
            .collect()
    } else {
        BTreeSet::new()
    };
    let mut kept = String::new();
    for line in body.lines() {
        if line.trim_start().starts_with("//") {
            if incremental && base_comments.contains(line) {
                let _ = writeln!(kept, "{line}");
            } else {
                stripped_hints.push(format!("{repo_path}: {}", line.trim()));
            }
        } else {
            let _ = writeln!(kept, "{line}");
        }
    }
    Ok(kept)
}

struct CommentsLayer {
    facts: LayerFacts,
    audited: bool,
    dossier_transform: StoryDossierTransform,
}

impl Layer for CommentsLayer {
    type Shape = CommentsShape;
    type Form = CodeFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        &self.facts
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, CodeFolder, Covering>,
    ) -> Result<CommentsShape, LayerError> {
        let folder = own.ships().clone();
        let mut files: Vec<InDeliverable> = vec!["src/lib.rs".parse().unwrap()];
        let mut mods: Vec<String> = over
            .nodes()
            .filter_map(fair_lang::Part::as_node)
            .filter(|node| !over.design().deliverables().declares(&node.key))
            .map(|node| {
                let full = node.name().to_string();
                full.rsplit('.').next().unwrap_or(&full).to_owned()
            })
            .collect();
        mods.sort();
        for name in mods {
            files.push(format!("src/{name}.rs").parse().unwrap());
        }

        let mut prod_digests = BTreeMap::new();
        let mut crate_buf = String::new();
        for file in &files {
            let path: RepoPath = format!("{folder}{file}").parse().unwrap();
            let digest = match over.files().read_as::<Whole>(&path)?.present()? {
                Some(Whole(body)) => prod_digest(&body),
                None => Digest::of(b"absent"),
            };
            prod_digests.insert(file.clone(), digest);
            let _ = writeln!(crate_buf, "{file}\t{digest}");
        }
        let crate_prod_digest = Digest::of(crate_buf.as_bytes());

        let mut page_paths = Vec::new();
        let mut page_buf = String::new();
        let mut page_vocab_text = String::new();
        for page in over.design().deliverables().of(&PAGE_KIND) {
            let live_path = page.ships().clone();
            page_paths.push(live_path.clone());
            if let Some(Whole(live)) = over.files().read_as::<Whole>(&live_path)?.present()? {
                let _ = writeln!(page_buf, "{live_path}\t{live}");
                page_vocab_text.push_str(&live);
            } else {
                let outline_path: RepoPath =
                    format!(".fair/docs/{}/document/outline.md", page.deliverable().key)
                        .parse()
                        .unwrap();
                if let Some(Whole(outline)) =
                    over.files().read_as::<Whole>(&outline_path)?.present()?
                {
                    let _ = writeln!(page_buf, "{outline_path}\t{outline}");
                    page_vocab_text.push_str(&outline);
                }
            }
        }
        // Include deliverable ties in page_vocab_digest so tie-only `bodies` updates stale comments.
        for row in over.rows()? {
            let _ = writeln!(page_buf, "tie:{:?}", row.tie());
        }
        let page_vocab_digest = Digest::of(page_buf.as_bytes());

        Ok(CommentsShape {
            folder,
            files,
            prod_digests,
            crate_prod_digest,
            page_vocab_digest,
            page_vocab_text,
            page_paths,
            room: self.facts.room,
        })
    }

    fn units(&self, over: &Over<'_>, shape: &CommentsShape, units: &mut Units) {
        let dossier = dossier_path(over);
        let multi_tile = shape.files.len() > shape.room;
        for file in &shape.files {
            let key = UnitKey::of_file(file);
            let is_root = file.to_string() == "src/lib.rs";
            let src_path: RepoPath = format!("{}{file}", shape.folder).parse().unwrap();
            let unit = units
                .unit(key.clone())
                .write(RepoEntry::File(stamp_path(over, file)))
                .grant(RepoEntry::File(src_path))
                .sized(if multi_tile && is_root { shape.room } else { 1 })
                .stale_on(&shape.prod_digests[file])
                .stale_on(&shape.page_vocab_digest);
            if is_root {
                unit.write(RepoEntry::File(dossier.clone()))
                    .stale_on(&shape.crate_prod_digest);
                for other in &shape.files {
                    unit.wait_on(
                        fair_base::fixed!(LayerName, "bodies"),
                        UnitKey::of_file(other),
                    );
                }
            } else {
                unit.write(RepoEntry::File(module_dossier_path(over, file)))
                    .wait_on(fair_base::fixed!(LayerName, "bodies"), key);
            }
        }
    }

    fn steps(&self, direction: Direction) -> Steps<'_, CommentsShape> {
        match direction {
            Direction::Carry => Steps::transform(&self.dossier_transform).then_judgement(),
            Direction::Back | Direction::Import | Direction::Finish => Steps::none(),
        }
    }

    fn brief(&self, task: &TaskOver<'_, CommentsShape>) -> Result<BriefText, LayerError> {
        let target_keys = if task.facts().stale.is_empty() {
            task.facts().units
        } else {
            task.facts().stale
        };
        let stale: Vec<String> = target_keys.iter().map(ToString::to_string).collect();
        let mut brief = task.new_brief();
        brief.push(fair_base::CitedText::from(&format!(
            "Write comments for stale modules: {}. Read `{}`.",
            stale.join(", "),
            dossier_path_for_task(task.over(), task.shape(), target_keys),
        )));
        Ok(brief)
    }

    fn accept(
        &self,
        task: &TaskOver<'_, CommentsShape>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        if !task.facts().direction.is_carry() {
            return Ok(());
        }
        for path in offered.changed().paths() {
            if task.over().kept().holds(path).is_some() {
                continue;
            }
            let before = task
                .over()
                .files()
                .read_as::<Whole>(path)?
                .present()?
                .map(|w| prod_only(&w.0));
            let after = offered
                .files()
                .read_as::<Whole>(path)?
                .present()?
                .map(|w| prod_only(&w.0));
            if before != after {
                out.refuse(fair_base::CitedText::from(&format!(
                    "{path}: production code tokens changed during comments pass"
                )));
            }
        }
        Ok(())
    }

    fn at_land(
        &self,
        land: &LandOver<'_, CommentsShape>,
        out: &mut Writing<'_, AtLanding>,
    ) -> Result<(), LayerError> {
        for key in land.facts().tasked {
            out.count_carried(key.clone());
        }
        Ok(())
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<CommentsShape>> {
        Some(self)
    }

    fn audits(&self) -> Option<&dyn Audits<CommentsShape>> {
        Some(self)
    }
}

impl Audits<CommentsShape> for CommentsLayer {
    fn audits(&self, _over: &Over<'_>, _shape: &CommentsShape) -> bool {
        self.audited
    }

    fn policy(&self) -> AuditPolicy {
        AuditPolicy::ONE_PASS
    }

    fn consolidator_path(&self, over: &Over<'_>, shape: &CommentsShape, path: &RepoPath) -> bool {
        let prefix = shape.folder.to_string();
        let Some(rel) = path.as_str().strip_prefix(&prefix) else {
            return false;
        };
        rel.starts_with("src/")
            && std::path::Path::new(rel)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("rs"))
            && over.files().is_file(path).unwrap_or(false)
    }

    fn critic_brief(
        &self,
        _over: &Over<'_>,
        _shape: &CommentsShape,
        pass: u32,
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        brief.push(fair_base::CitedText::from(&format!(
            "Read-only comments audit pass {pass}."
        )));
        Ok(())
    }

    fn consolidator_brief(
        &self,
        _over: &Over<'_>,
        _shape: &CommentsShape,
        pass: u32,
        _files: &[RepoPath],
        findings: &[CriticFinding],
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        brief.push(fair_base::CitedText::from(&format!(
            "Consolidate comments pass {pass}: {} finding(s).",
            findings.len()
        )));
        Ok(())
    }
}

impl RunsTasks<CommentsShape> for CommentsLayer {
    fn order(
        &self,
        over: &Over<'_>,
        shape: &CommentsShape,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        let multi_tile = shape.files.len() > shape.room;
        let root_file: InDeliverable = "src/lib.rs".parse().unwrap();
        let root_stamp = stamp_path(over, &root_file);
        let mut out = BTreeMap::new();
        for unit in facts.units {
            let mut needs: BTreeSet<Token> = shape
                .page_paths
                .iter()
                .cloned()
                .map(Token::Content)
                .collect();
            if multi_tile && *unit != UnitKey::of_file(&root_file) {
                needs.insert(Token::Content(root_stamp.clone()));
            }
            if !needs.is_empty() {
                out.insert(
                    unit.clone(),
                    Reads {
                        gives: BTreeSet::new(),
                        needs,
                    },
                );
            }
        }
        Ok(out)
    }
}

struct CommentsStoryTarget {
    comments_room: usize,
    with_cross_mutator: bool,
    comments_audited: bool,
    dossier_runs: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl Default for CommentsStoryTarget {
    fn default() -> CommentsStoryTarget {
        CommentsStoryTarget {
            comments_room: 10,
            with_cross_mutator: false,
            comments_audited: false,
            dossier_runs: std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        }
    }
}

impl Target for CommentsStoryTarget {
    fn kinds(&self) -> Vec<AnyKind> {
        let mut bodies = LayerFacts::new(fair_base::fixed!(LayerName, "bodies"));
        bodies.tier = Some(Tier::STANDARD);
        bodies.room = 1;
        bodies.task_room = 1;
        bodies.takes_findings = true;
        bodies.runs_checks = true;
        bodies.defers_doc_lints = true;
        bodies.result_wakes = ResultWakes::UnlessStanding;
        bodies.rows.writes = [fair_ties::TieRole::code(fair_ties::CodeRole::CARRIES)].into();
        bodies.rows.states = [fair_ties::TieRole::code(fair_ties::CodeRole::CARRIES)].into();

        let mut comments = LayerFacts::new(fair_base::fixed!(LayerName, "comments"));
        comments.upstream = vec![fair_base::fixed!(LayerName, "bodies")];
        comments.tier = Some(Tier::STANDARD);
        comments.critic_tier = Some(Tier::STRONG);
        comments.omit_project_instructions = true;
        comments.room = self.comments_room;
        comments.task_room = self.comments_room;
        comments.takes_findings = true;
        comments.runs_checks = true;
        comments.runs_docs = true;
        comments.defers_doc_lints = false;
        comments.result_wakes = ResultWakes::UnlessStanding;

        let mut document = LayerFacts::new(fair_base::fixed!(LayerName, "document"));
        document.tier = Some(Tier::STANDARD);
        document.room = 10;
        document.task_room = 10;
        document.result_wakes = ResultWakes::UnlessStanding;

        let mut kinds = vec![
            TargetKind {
                decl: &PKG_KIND,
                layers: vec![
                    Box::new(BodiesLayer { facts: bodies }),
                    Box::new(CommentsLayer {
                        facts: comments,
                        audited: self.comments_audited,
                        dossier_transform: StoryDossierTransform {
                            runs: self.dossier_runs.clone(),
                        },
                    }),
                ],
                rows: Vec::new(),
                indexer: None,
                kept: fair_base::fixed!(Name, "pkg"),
            }
            .into_any(),
            TargetKind {
                decl: &PAGE_KIND,
                layers: vec![Box::new(DocumentLayer { facts: document })],
                rows: Vec::new(),
                indexer: None,
                kept: fair_base::fixed!(Name, "docs"),
            }
            .into_any(),
        ];
        if self.with_cross_mutator {
            let mut hook = LayerFacts::new(fair_base::fixed!(LayerName, "hook"));
            hook.tier = Some(Tier::STANDARD);
            hook.room = 10;
            hook.task_room = 10;
            hook.result_wakes = ResultWakes::UnlessStanding;
            kinds.push(
                TargetKind {
                    decl: &HOOK_KIND,
                    layers: vec![Box::new(HookLayer { facts: hook })],
                    rows: Vec::new(),
                    indexer: None,
                    kept: fair_base::fixed!(Name, "hooks"),
                }
                .into_any(),
            );
        }
        kinds
    }
}

static HOOK_KIND: KindDecl<CodeFolder, Covering> = KindDecl {
    name: fair_base::fixed!(KindName, "hook"),
    about: "a cross-deliverable mutator that runs after comments and edits pkg/src/alpha.rs",
    fields: &[],
    scope: Covering,
    form: CodeFolder,
    codes: &[],
};

struct HookLayer {
    facts: LayerFacts,
}

impl Layer for HookLayer {
    type Shape = (RepoDir, Option<RepoPath>);
    type Form = CodeFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        &self.facts
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, CodeFolder, Covering>,
    ) -> Result<(RepoDir, Option<RepoPath>), LayerError> {
        let pkg = over
            .design()
            .deliverables()
            .of(&PKG_KIND)
            .next()
            .map(|d| d.deliverable().key);
        let stamp = pkg.map(|k| {
            format!(".fair/pkg/{k}/comments/stamps/src/alpha.rs.stamp")
                .parse::<RepoPath>()
                .unwrap()
        });
        Ok((own.ships().clone(), stamp))
    }

    fn units(&self, over: &Over<'_>, (folder, _): &(RepoDir, Option<RepoPath>), units: &mut Units) {
        let key = UnitKey::of_file(&"hook".parse::<InDeliverable>().unwrap());
        let marker: RepoPath = format!("{folder}marker.txt").parse().unwrap();
        let pkg_alpha: RepoPath = "pkg/src/alpha.rs".parse().unwrap();
        let unit = units
            .unit(key)
            .write(RepoEntry::File(marker))
            .grant(RepoEntry::File(pkg_alpha));
        for node in over
            .design()
            .parts()
            .iter()
            .filter_map(fair_lang::Part::as_node)
            .filter(|n| !over.design().deliverables().declares(&n.key))
        {
            unit.read(PartKey::Section(node.key), PartRead::Presence);
        }
    }

    fn steps(&self, _: Direction) -> Steps<'_, (RepoDir, Option<RepoPath>)> {
        Steps::judgement()
    }

    fn brief(
        &self,
        task: &TaskOver<'_, (RepoDir, Option<RepoPath>)>,
    ) -> Result<BriefText, LayerError> {
        let mut brief = task.new_brief();
        brief.push(fair_base::CitedText::from("Run cross-deliverable hook."));
        Ok(brief)
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<(RepoDir, Option<RepoPath>)>> {
        Some(self)
    }
}

impl RunsTasks<(RepoDir, Option<RepoPath>)> for HookLayer {
    fn order(
        &self,
        _over: &Over<'_>,
        (_, stamp): &(RepoDir, Option<RepoPath>),
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        let Some(stamp) = stamp else {
            return Ok(BTreeMap::new());
        };
        let mut out = BTreeMap::new();
        for unit in facts.units {
            out.insert(
                unit.clone(),
                Reads {
                    gives: BTreeSet::new(),
                    needs: BTreeSet::from([Token::Content(stamp.clone())]),
                },
            );
        }
        Ok(out)
    }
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

fn working_by_layer(host: &Host<'_>, layer: &str) -> Vec<TaskStart> {
    host.working
        .values()
        .filter(|start| host.stage(start.task).layer.name().as_str() == layer)
        .cloned()
        .collect()
}

fn diff_of(story: &Story, entries: &[(&str, &str)]) -> Diff {
    let mut diff = Diff::new();
    for &(path, body) in entries {
        for (k, v) in story.writing(path.parse().unwrap(), body) {
            diff.insert(k, v);
        }
    }
    diff
}

fn recorded_check_args(story: &Story) -> Vec<Vec<std::ffi::OsString>> {
    story.runner.given(|run, _| {
        run.command()
            .get_args()
            .map(std::ffi::OsStr::to_os_string)
            .collect()
    })
}

fn drive_initial_bodies_and_audit(story: &Story, host: &mut Host<'_>) {
    // 1. Initial carry: `bodies` runs on lib.rs, alpha.rs, beta.rs first (document and comments wait).
    assert!(working_by_layer(host, "document").is_empty());
    assert!(working_by_layer(host, "comments").is_empty());
    let mut bodies_done = 0usize;
    while let Some(start) = working_by_layer(host, "bodies").into_iter().find(|s| {
        let why = task_whys(host, s.task);
        !why.contains(&TaskWhy::Critic) && !why.contains(&TaskWhy::Consolidate)
    }) {
        let grants: Vec<String> = host
            .carrying
            .task_grant(&story.engine, &story.repo, start.task)
            .unwrap()
            .into_iter()
            .map(|e| e.to_string())
            .collect();
        let target = grants[0].as_str();
        let body = match target {
            "pkg/src/lib.rs" => "// bodies draft lib\npub mod alpha;\npub mod beta;\n",
            "pkg/src/alpha.rs" => "// bodies draft alpha\npub fn alpha() -> i32 { 1 }\n",
            "pkg/src/beta.rs" => "// bodies draft beta\npub fn beta() -> i32 { 2 }\n",
            other => panic!("unexpected bodies grant {other}"),
        };
        assert!(matches!(
            host.hand(
                &start,
                diff_of(story, &[(target, body)]),
                StatedTies::default()
            ),
            Verdict::Holds { .. }
        ));
        bodies_done += 1;
    }
    assert_eq!(bodies_done, 3);

    // 2. Post-bodies adversarial audit opens before `document` and `comments`.
    assert!(working_by_layer(host, "document").is_empty());
    assert!(working_by_layer(host, "comments").is_empty());
    let critic1 = working_by_layer(host, "bodies")
        .into_iter()
        .find(|s| task_whys(host, s.task).contains(&TaskWhy::Critic))
        .expect("bodies critic pass 1 must open");
    let report = seam_report(
        "pkg/src/alpha.rs",
        "Refine alpha return value",
        "Return 10 in pkg/src/alpha.rs",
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

    let consol = working_by_layer(host, "bodies")
        .into_iter()
        .find(|s| task_whys(host, s.task).contains(&TaskWhy::Consolidate))
        .expect("bodies consolidator must open");
    assert!(matches!(
        host.hand(
            &consol,
            diff_of(
                story,
                &[(
                    "pkg/src/alpha.rs",
                    "// consolidated draft\npub fn alpha() -> i32 { 10 }\n"
                )]
            ),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));

    let critic2 = working_by_layer(host, "bodies")
        .into_iter()
        .find(|s| task_whys(host, s.task).contains(&TaskWhy::Critic))
        .expect("bodies critic pass 2 must open");
    assert!(matches!(
        host.hand(&critic2, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
}

fn read_whole(story: &Story, commit: &fair_project::ReadCommit, path: &RepoPath) -> String {
    story
        .repo
        .at(commit)
        .unwrap()
        .read_as::<Whole>(path)
        .unwrap()
        .present()
        .unwrap()
        .unwrap_or_else(|| panic!("expected file {path} in commit"))
        .0
}

fn drive_document_and_initial_comments(story: &Story, host: &mut Host<'_>) -> (RepoPath, usize) {
    // 3. Overlapping `deliver.page::document` runs strictly AFTER audited `bodies` and BEFORE `comments`.
    assert!(working_by_layer(host, "comments").is_empty());
    let doc_task = working_by_layer(host, "document")
        .into_iter()
        .next()
        .expect("overlapping document task must open after audited bodies");
    assert!(matches!(
        host.hand(
            &doc_task,
            diff_of(story, &[("docs/guide.md", "# Guide\nAlpha and beta.\n")]),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));

    // 4. `comments` opens strictly AFTER `document` as ONE whole-crate task (not split by
    //    overlapping page `Token::Content`): Transform ran in Fresh mode, wrote dossier.md with
    //    newly written live `docs/guide.md` vocabulary + upstream summaries/findings/verify_outcomes,
    //    and brief advertises `doc` and `doctest`.
    let comments_open = working_by_layer(host, "comments");
    assert_eq!(
        comments_open.len(),
        1,
        "clean-carry small crate with overlapping page must stay 1 whole-crate comments task"
    );
    let comments = comments_open.into_iter().next().unwrap();
    let comments_brief_words = host
        .carrying
        .brief(&story.engine, &story.repo, comments.task)
        .unwrap();
    let comments_brief = fair_base::Plainly(&comments_brief_words).to_string();
    assert!(
        comments_brief.contains("`doc`") && comments_brief.contains("`doctest`"),
        "comments brief must advertise `doc` and `doctest`: {comments_brief}"
    );
    let pkg_key = host.stage(comments.task).deliverable;
    let dossier_repo: RepoPath = format!(".fair/pkg/{pkg_key}/comments/dossier.md")
        .parse()
        .unwrap();
    let dossier_text = read_whole(story, &comments.input, &dossier_repo);
    assert!(dossier_text.contains("mode: Fresh"), "{dossier_text}");
    assert!(
        dossier_text.contains("page_vocab:") && dossier_text.contains("Alpha and beta."),
        "comments dossier must read newly written live page text in the same change:\n{dossier_text}"
    );
    assert!(
        dossier_text.contains("finding: ") && dossier_text.contains("Refine alpha return value")
    );
    assert!(dossier_text.contains("summary: ") && dossier_text.contains("verify: "));
    assert!(dossier_text.contains("stripped: pkg/src/alpha.rs: // consolidated draft"));

    // 4a. Refusal check: mutating a production code token during `comments` is refused.
    let Verdict::SentBack { refused } = host.hand(
        &comments,
        diff_of(
            story,
            &[(
                "pkg/src/alpha.rs",
                "/// Alpha doc.\npub fn alpha() -> i32 { 999 }\n",
            )],
        ),
        StatedTies::default(),
    ) else {
        panic!("mutating production code token during comments must be refused");
    };
    assert!(
        refusals(&refused)
            .iter()
            .any(|r| r.contains("production code tokens changed")),
        "expected code-edit refusal, got: {refused:?}"
    );

    // 4b. Comment-only edit accepts, runs strict code_lint + doc + doctest, lands, writes
    //     Document::after_land outline.md, and settles with strict doc + doctest and 0 stale!
    let runs_before = recorded_check_args(story).len();
    assert!(matches!(
        host.hand(
            &comments,
            diff_of(
                story,
                &[
                    (
                        "pkg/src/lib.rs",
                        "//! Crate story.\npub mod alpha;\npub mod beta;\n"
                    ),
                    (
                        "pkg/src/alpha.rs",
                        "/// Standing alpha doc.\npub fn alpha() -> i32 { 10 }\n"
                    ),
                    (
                        "pkg/src/beta.rs",
                        "/// Standing beta doc.\npub fn beta() -> i32 { 2 }\n"
                    ),
                ]
            ),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    assert_eq!(host.change(), None);
    assert_eq!(host.carrying.slot().stale(), []);
    (dossier_repo, runs_before)
}

fn assert_strict_doc_and_doctest_runs(story: &Story, runs_before_comments: usize) {
    let all_runs = recorded_check_args(story);
    assert!(
        all_runs[0].iter().any(|a| a == "missing_docs"),
        "bodies submit clippy must defer missing_docs: {:?}",
        all_runs[0]
    );
    let post_comments = &all_runs[runs_before_comments..];
    let strict_clippy = post_comments
        .iter()
        .filter(|args| {
            args.first().is_some_and(|a| a == "clippy") && !args.iter().any(|a| a == "missing_docs")
        })
        .count();
    let doc_runs = post_comments
        .iter()
        .filter(|args| args.first().is_some_and(|a| a == "doc"))
        .count();
    let doctest_runs = post_comments
        .iter()
        .filter(|args| {
            args.first().is_some_and(|a| a == "test") && args.iter().any(|a| a == "--doc")
        })
        .count();
    assert!(
        strict_clippy >= 2 && doc_runs >= 2 && doctest_runs >= 2,
        "expected strict clippy, cargo doc, and cargo test --doc on both comments submit and settle; got:\n{post_comments:?}"
    );
}

fn drive_incremental_alpha_edit_and_comment_hand_edit(
    story: &Story,
    host: &mut Host<'_>,
    design: &str,
    dossier_repo: &RepoPath,
) {
    // 5. Incremental edit to ONLY `alpha`: `bodies` mutates `pkg/src/alpha.rs` -> `comments`
    //    stales ONLY `src/alpha.rs` and `src/lib.rs` (NOT `src/beta.rs`), running in Incremental mode!
    let design_v2 = design.replace("enum alpha = one | two", "enum alpha = one | two | three");
    host.follow(
        &[("design/project.fair", Some(&design_v2))],
        "Edit alpha only",
    );

    let alpha_body = working_by_layer(host, "bodies")
        .into_iter()
        .next()
        .expect("bodies for alpha must open");
    assert!(matches!(
        host.hand(
            &alpha_body,
            diff_of(
                story,
                &[(
                    "pkg/src/alpha.rs",
                    "/// Standing alpha doc.\n// New bodies draft note.\npub fn alpha() -> i32 { 11 }\n",
                )]
            ),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    assert!(
        !(working_by_layer(host, "bodies").into_iter())
            .any(|s| task_whys(host, s.task).contains(&TaskWhy::Critic)),
        "a carry over code a carry wrote before opens no audit"
    );

    let comments_v2 = working_by_layer(host, "comments")
        .into_iter()
        .next()
        .expect("incremental comments must wake after alpha bodies");
    let dossier_v2 = story
        .repo
        .at(&comments_v2.input)
        .unwrap()
        .read_as::<Whole>(dossier_repo)
        .unwrap()
        .present()
        .unwrap()
        .expect("incremental dossier.md")
        .0;
    assert!(
        dossier_v2.contains("mode: Incremental"),
        "second run must switch to Incremental mode:\n{dossier_v2}"
    );
    let stale_line = dossier_v2
        .lines()
        .find(|l| l.starts_with("stale: "))
        .expect("stale line");
    assert!(
        stale_line.contains("src/alpha.rs")
            && stale_line.contains("src/lib.rs")
            && !stale_line.contains("src/beta.rs"),
        "editing alpha.rs Production AST must stale ONLY src/alpha.rs and src/lib.rs: {stale_line}"
    );
    let stripped_alpha_v2 = story
        .repo
        .at(&comments_v2.input)
        .unwrap()
        .read_as::<Whole>(&"pkg/src/alpha.rs".parse().unwrap())
        .unwrap()
        .present()
        .unwrap()
        .unwrap()
        .0;
    assert!(
        stripped_alpha_v2.contains("/// Standing alpha doc.")
            && !stripped_alpha_v2.contains("// New bodies draft note."),
        "incremental strip must preserve standing comment and strip new draft note:\n{stripped_alpha_v2}"
    );
    assert!(matches!(
        host.hand(
            &comments_v2,
            diff_of(
                story,
                &[(
                    "pkg/src/alpha.rs",
                    "/// Updated alpha doc.\npub fn alpha() -> i32 { 11 }\n",
                )]
            ),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    assert_eq!(host.change(), None);
    assert_eq!(host.carrying.slot().stale(), []);
}

#[test]
fn full_comments_pipeline_audit_doc_strict_gates_fixed_point_and_incremental_rewake() {
    let design = "# fair 1.0\n\
        via deliver.pkg { path = \"../pkg\", adopted = true }\n\
        deliver.page guide { path = \"../docs/guide.md\", covers = { alpha, beta } }\n\
        deliver.check code_lint { program = \"cargo\", args = [\"clippy\", \"--manifest-path\", \"pkg/Cargo.toml\", \"--all-targets\", \"--\", \"-D\", \"warnings\"] }\n\
        enum alpha = one | two\n\
        enum beta = red | blue\n";
    let cargo = "[package]\nname = \"pkg\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";

    let runs = (0..32).map(|_| ended(0, "")).collect();
    let story = Story::with_target(
        &[
            ("design/project.fair".to_owned(), design.to_owned()),
            ("pkg/Cargo.toml".to_owned(), cargo.to_owned()),
        ],
        runs,
        Box::new(CommentsStoryTarget::default()),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
    );
    let mut host = Host::start(&story);

    drive_initial_bodies_and_audit(&story, &mut host);
    let (dossier_repo, runs_before) = drive_document_and_initial_comments(&story, &mut host);
    assert_strict_doc_and_doctest_runs(&story, runs_before);
    drive_incremental_alpha_edit_and_comment_hand_edit(&story, &mut host, design, &dossier_repo);

    // 6. Comment-only hand edit wakes 0 `bodies` tasks and 0 `comments` tasks.
    host.follow(
        &[(
            "pkg/src/alpha.rs",
            Some("/// Hand-tweaked alpha comment.\npub fn alpha() -> i32 { 11 }\n"),
        )],
        "Comment-only hand edit",
    );
    assert!(
        host.working.is_empty(),
        "comment-only hand edit must wake 0 bodies and 0 comments tasks: {:?}",
        host.working.keys().collect::<Vec<_>>()
    );
    assert_eq!(host.change(), None);
}

const STANDARD_DESIGN: &str = "# fair 1.0\n\
    via deliver.pkg { path = \"../pkg\", adopted = true }\n\
    deliver.page guide { path = \"../docs/guide.md\", covers = { alpha, beta } }\n\
    deliver.check code_lint { program = \"cargo\", args = [\"clippy\", \"--manifest-path\", \"pkg/Cargo.toml\", \"--all-targets\", \"--\", \"-D\", \"warnings\"] }\n\
    enum alpha = one | two\n\
    enum beta = red | blue\n";
const STANDARD_CARGO: &str = "[package]\nname = \"pkg\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";

fn clean_comments_diff(story: &Story) -> Diff {
    diff_of(
        story,
        &[
            (
                "pkg/src/lib.rs",
                "//! Crate story.\npub mod alpha;\npub mod beta;\n",
            ),
            (
                "pkg/src/alpha.rs",
                "/// Standing alpha doc.\npub fn alpha() -> i32 { 10 }\n",
            ),
            (
                "pkg/src/beta.rs",
                "/// Standing beta doc.\npub fn beta() -> i32 { 2 }\n",
            ),
        ],
    )
}

fn drive_document_only(story: &Story, host: &mut Host<'_>) {
    let doc_task = working_by_layer(host, "document")
        .into_iter()
        .next()
        .expect("overlapping document task must open after audited bodies");
    assert!(matches!(
        host.hand(
            &doc_task,
            diff_of(story, &[("docs/guide.md", "# Guide\nAlpha and beta.\n")]),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
}

#[test]
fn comments_kept_commit_baseline_prevents_bypass_and_allows_revert() {
    let story = Story::with_target_script(
        &[
            ("design/project.fair".to_owned(), STANDARD_DESIGN.to_owned()),
            ("pkg/Cargo.toml".to_owned(), STANDARD_CARGO.to_owned()),
        ],
        Box::new(CommentsStoryTarget::default()),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
        |_| ended(0, ""),
    );
    let mut host = Host::start(&story);
    drive_initial_bodies_and_audit(&story, &mut host);
    drive_document_only(&story, &mut host);

    let start1 = working_by_layer(&host, "comments")
        .into_iter()
        .next()
        .unwrap();
    // Simulate a worktree holding an illegal production mutation kept across a seat relaunch.
    let bad_diff = diff_of(
        &story,
        &[(
            "pkg/src/alpha.rs",
            "/// Bad doc.\npub fn alpha() -> i32 { 999 }\n",
        )],
    );
    let input_tree = story.repo.at(&start1.input).unwrap();
    let bad_tree =
        crate::trees::moved(&input_tree, crate::trees::WrittenBy::Taken, &bad_diff).unwrap();
    let bad_commit = story
        .repo
        .commit_of(
            &bad_tree,
            &[&start1.input],
            &fair_project::NewMessage::new("fair: kept bad production edit"),
        )
        .unwrap();

    let next = host.carrying.mover().session_ended(
        TaskHolder::Seat(start1.seat),
        SessionEnd::Relaunched {
            kept: Some(bad_commit),
            model: None,
            by: None,
            why: None,
            ran: true,
        },
    );
    host.go(next);
    let start2 = working_by_layer(&host, "comments")
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(
        super::read_text(
            &story.repo.at(&start2.input).unwrap(),
            &fair_base::fixed!(RepoPath, "pkg/src/alpha.rs")
        )
        .as_deref(),
        Some("/// Bad doc.\npub fn alpha() -> i32 { 999 }\n")
    );
    assert!(start2.kept);

    // Submitting with no further diff leaves the illegal kept edit in place and MUST be refused
    // against the immutable pre-worker `steps` baseline (cannot bypass same_code!).
    let Verdict::SentBack { refused } = host.hand(&start2, Diff::new(), StatedTies::default())
    else {
        panic!("illegal production edit inside kept_commit must still be refused");
    };
    assert!(
        refusals(&refused)
            .iter()
            .any(|r| r.contains("production code tokens changed")),
        "expected code-edit refusal against steps baseline, got: {refused:?}"
    );

    // Reverting the illegal production edit back to original code with clean comments accepts!
    assert!(matches!(
        host.hand(&start2, clean_comments_diff(&story), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    assert_eq!(host.change(), None);
}

fn comments_diff_v(story: &Story, tag: &str) -> Diff {
    diff_of(
        story,
        &[
            (
                "pkg/src/lib.rs",
                &format!("//! Crate story {tag}.\npub mod alpha;\npub mod beta;\n"),
            ),
            (
                "pkg/src/alpha.rs",
                &format!("/// Standing alpha doc {tag}.\npub fn alpha() -> i32 {{ 10 }}\n"),
            ),
            (
                "pkg/src/beta.rs",
                &format!("/// Standing beta doc {tag}.\npub fn beta() -> i32 {{ 2 }}\n"),
            ),
        ],
    )
}

fn doc_and_doctest_failure_story() -> (Story, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    let doc_calls = Arc::new(AtomicUsize::new(0));
    let doctest_calls = Arc::new(AtomicUsize::new(0));
    let rustdocflags_seen: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let rdf = rustdocflags_seen.clone();
    let story = Story::with_target_script(
        &[
            ("design/project.fair".to_owned(), STANDARD_DESIGN.to_owned()),
            ("pkg/Cargo.toml".to_owned(), STANDARD_CARGO.to_owned()),
        ],
        Box::new(CommentsStoryTarget::default()),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
        move |run| {
            let args: Vec<&std::ffi::OsStr> = run.command().get_args().collect();
            if args.first().copied() == Some(std::ffi::OsStr::new("doc")) {
                if let Some(val) = run
                    .command()
                    .get_envs()
                    .find_map(|(k, v)| (k == "RUSTDOCFLAGS").then_some(v).flatten())
                    && let Ok(Whole(s)) = <Whole as fair_form::Format>::read_os(val)
                {
                    rdf.lock().unwrap().push(s);
                }
                match doc_calls.fetch_add(1, Ordering::Relaxed) {
                    0 => ended(1, "error: unresolved link\n --> pkg/src/alpha.rs:1:1\n"),
                    3 => ended(1, "error: settle doc link\n --> pkg/src/alpha.rs:1:1\n"),
                    _ => ended(0, ""),
                }
            } else if args.first().copied() == Some(std::ffi::OsStr::new("test"))
                && args.contains(&std::ffi::OsStr::new("--doc"))
            {
                match doctest_calls.fetch_add(1, Ordering::Relaxed) {
                    1 => ended(1, "error: doctest fail\n --> pkg/src/beta.rs:1:1\n"),
                    5 => ended(1, "error: settle doctest\n --> pkg/src/beta.rs:1:1\n"),
                    _ => ended(0, ""),
                }
            } else {
                ended(0, "")
            }
        },
    );
    (story, rustdocflags_seen)
}

#[test]
fn failing_doc_with_rustdocflags_and_failing_doctest_refuse_submit_and_settle() {
    let (story, rustdocflags_seen) = doc_and_doctest_failure_story();
    let mut host = Host::start(&story);
    drive_initial_bodies_and_audit(&story, &mut host);
    drive_document_only(&story, &mut host);

    let comments = working_by_layer(&host, "comments")
        .into_iter()
        .next()
        .unwrap();
    // Submit #1: cargo doc fails (checking RUSTDOCFLAGS="-D warnings") -> SentBack.
    assert!(matches!(
        host.hand(
            &comments,
            comments_diff_v(&story, "v1"),
            StatedTies::default()
        ),
        Verdict::SentBack { .. }
    ));
    let flags = rustdocflags_seen.lock().unwrap().clone();
    assert!(
        !flags.is_empty() && flags.iter().all(|f| f.contains("-D warnings")),
        "cargo doc must set RUSTDOCFLAGS=-D warnings, saw: {flags:?}"
    );
    // Submit #2: cargo doc passes, cargo doctest fails -> SentBack.
    assert!(matches!(
        host.hand(
            &comments,
            comments_diff_v(&story, "v2"),
            StatedTies::default()
        ),
        Verdict::SentBack { .. }
    ));
    // Submit #3: submit passes, then settle #1 fails cargo doc on pkg/src/alpha.rs ->
    // Look::fix routes to `comments` (NOT `bodies`).
    assert!(matches!(
        host.hand(
            &comments,
            comments_diff_v(&story, "v3"),
            StatedTies::default()
        ),
        Verdict::Holds { .. }
    ));
    assert!(working_by_layer(&host, "bodies").is_empty());
    let fix_doc = working_by_layer(&host, "comments")
        .into_iter()
        .next()
        .expect("settle doc failure must wake comments");
    // Submit fix #1 passes, then settle #2 fails cargo doctest on pkg/src/beta.rs ->
    // Look::fix routes to `comments` (NOT `bodies`).
    assert!(matches!(
        host.hand(
            &fix_doc,
            comments_diff_v(&story, "v4"),
            StatedTies::default()
        ),
        Verdict::Holds { .. }
    ));
    assert!(working_by_layer(&host, "bodies").is_empty());
    let fix_doctest = working_by_layer(&host, "comments")
        .into_iter()
        .next()
        .expect("settle doctest failure must wake comments");
    assert!(matches!(
        host.hand(
            &fix_doctest,
            comments_diff_v(&story, "v5"),
            StatedTies::default()
        ),
        Verdict::Holds { .. }
    ));
    assert_eq!(host.change(), None);
}

fn finish_multi_tile_root_and_check_siblings(
    story: &Story,
    host: &mut Host<'_>,
) -> (TaskStart, TaskStart) {
    let tile1_list = working_by_layer(host, "comments");
    assert_eq!(tile1_list.len(), 1, "root tile must run alone first");
    let tile1 = tile1_list.into_iter().next().unwrap();
    let pkg_key = host.stage(tile1.task).deliverable;
    let tile1_grant: Vec<String> = host
        .carrying
        .task_grant(&story.engine, &story.repo, tile1.task)
        .unwrap()
        .into_iter()
        .map(|e| e.to_string())
        .collect();
    assert!(tile1_grant.iter().any(|g| g == "pkg/src/lib.rs"));
    assert!(!tile1_grant.iter().any(|g| g == "pkg/src/alpha.rs"));
    assert!(matches!(
        host.hand(
            &tile1,
            diff_of(
                story,
                &[(
                    "pkg/src/lib.rs",
                    "//! Crate story.\npub mod alpha;\npub mod beta;\n",
                )]
            ),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));

    let siblings = working_by_layer(host, "comments");
    assert_eq!(siblings.len(), 2, "expected 2 parallel module tiles");
    let alpha_dossier: RepoPath = format!(".fair/pkg/{pkg_key}/comments/dossiers/src/alpha.rs.md")
        .parse()
        .unwrap();
    let beta_dossier: RepoPath = format!(".fair/pkg/{pkg_key}/comments/dossiers/src/beta.rs.md")
        .parse()
        .unwrap();
    let (alpha_tile, beta_tile) = if host
        .carrying
        .task_grant(&story.engine, &story.repo, siblings[0].task)
        .unwrap()
        .iter()
        .any(|e| e.to_string() == "pkg/src/alpha.rs")
    {
        (siblings[0].clone(), siblings[1].clone())
    } else {
        (siblings[1].clone(), siblings[0].clone())
    };
    assert!(read_whole(story, &alpha_tile.input, &alpha_dossier).contains("src/alpha.rs"));
    assert!(read_whole(story, &beta_tile.input, &beta_dossier).contains("src/beta.rs"));
    (alpha_tile, beta_tile)
}

fn resolve_woken_root_and_beta_retry(story: &Story, host: &mut Host<'_>) {
    assert!(
        working_by_layer(host, "bodies").is_empty(),
        "comments doc failure on root must wake sibling comments Tile 1, not bodies"
    );
    let woken_root = working_by_layer(host, "comments")
        .into_iter()
        .next()
        .expect("sibling comments Tile 1 must wake");
    assert!(
        host.carrying
            .task_grant(&story.engine, &story.repo, woken_root.task)
            .unwrap()
            .iter()
            .any(|e| e.to_string() == "pkg/src/lib.rs")
    );
    assert!(matches!(
        host.hand(
            &woken_root,
            diff_of(
                story,
                &[(
                    "pkg/src/lib.rs",
                    "//! Fixed crate story.\npub mod alpha;\npub mod beta;\n",
                )]
            ),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    let beta_retry = working_by_layer(host, "comments")
        .into_iter()
        .next()
        .expect("blocked beta tile must resume after Tile 1");
    assert!(matches!(
        host.hand(
            &beta_retry,
            diff_of(
                story,
                &[(
                    "pkg/src/beta.rs",
                    "/// Beta doc.\npub fn beta() -> i32 { 2 }\n",
                )]
            ),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    assert_eq!(host.change(), None);
    let head_snap = story.repo.at(&story.head()).unwrap();
    let rows = fair_propagate::Rows::at(&head_snap).unwrap();
    assert!(
        rows.rows.iter().next().is_none(),
        "parallel multi-tile comments with disjoint dossiers must leave zero OVERLAP rows: {:?}",
        rows.rows
    );
}

#[test]
fn multi_tile_comments_isolates_root_avoids_overlap_and_routes_doc_failure_to_sibling() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let doc_calls = Arc::new(AtomicUsize::new(0));
    let story = Story::with_target_script(
        &[
            ("design/project.fair".to_owned(), STANDARD_DESIGN.to_owned()),
            ("pkg/Cargo.toml".to_owned(), STANDARD_CARGO.to_owned()),
        ],
        Box::new(CommentsStoryTarget {
            comments_room: 1,
            ..CommentsStoryTarget::default()
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
        move |run| {
            let args: Vec<&std::ffi::OsStr> = run.command().get_args().collect();
            if args.first().copied() == Some(std::ffi::OsStr::new("doc"))
                && doc_calls.fetch_add(1, Ordering::Relaxed) == 0
            {
                ended(
                    1,
                    "error: missing crate root doc\n --> pkg/src/lib.rs:1:1\n",
                )
            } else {
                ended(0, "")
            }
        },
    );
    let mut host = Host::start(&story);
    drive_initial_bodies_and_audit(&story, &mut host);
    drive_document_only(&story, &mut host);

    let (alpha_tile, beta_tile) = finish_multi_tile_root_and_check_siblings(&story, &mut host);
    assert!(matches!(
        host.hand(
            &alpha_tile,
            diff_of(
                &story,
                &[(
                    "pkg/src/alpha.rs",
                    "/// Alpha doc.\npub fn alpha() -> i32 { 10 }\n",
                )]
            ),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    let _ = host.hand(
        &beta_tile,
        diff_of(
            &story,
            &[(
                "pkg/src/beta.rs",
                "/// Beta doc.\npub fn beta() -> i32 { 2 }\n",
            )],
        ),
        StatedTies::default(),
    );
    resolve_woken_root_and_beta_retry(&story, &mut host);
}

fn drive_comments_audit_and_check_consolidator(story: &Story, host: &mut Host<'_>) {
    let critic1 = working_by_layer(host, "comments")
        .into_iter()
        .find(|s| task_whys(host, s.task).contains(&TaskWhy::Critic))
        .expect("comments critic pass 1");
    let (next, _) = host
        .carrying
        .mover()
        .reported(
            critic1.task,
            seam_report(
                "pkg/src/alpha.rs",
                "Tighten alpha doc wording",
                "Clarify alpha doc",
            ),
        )
        .unwrap();
    host.go(next);
    assert!(matches!(
        host.hand(&critic1, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    let consol = working_by_layer(host, "comments")
        .into_iter()
        .find(|s| task_whys(host, s.task).contains(&TaskWhy::Consolidate))
        .expect("comments consolidator");
    let consol_run = host
        .carrying
        .state
        .tasks
        .get(consol.task)
        .expect("consolidator run");
    let consol_facts = consol_run.entry().facts(&[], &[]);
    assert!(
        consol_facts
            .stale
            .contains(&"src/alpha.rs".parse::<UnitKey>().unwrap()),
        "comments consolidator covered_units (task.stale) must include src/alpha.rs: {:?}",
        consol_facts.stale
    );
    assert!(matches!(
        host.hand(
            &consol,
            diff_of(
                story,
                &[(
                    "pkg/src/alpha.rs",
                    "/// Standing alpha doc.\npub fn alpha() -> i32 { 10 }\n",
                )]
            ),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    assert!(
        working_by_layer(host, "comments").is_empty(),
        "1-pass comments audit must finish after consolidator pass 1 without a 2nd verification critic"
    );
}

#[test]
fn comments_preserves_bodies_owner_supports_layer_scope_audit_consolidators_and_forced_fresh() {
    let story = Story::with_target_script(
        &[
            ("design/project.fair".to_owned(), STANDARD_DESIGN.to_owned()),
            ("pkg/Cargo.toml".to_owned(), STANDARD_CARGO.to_owned()),
        ],
        Box::new(CommentsStoryTarget {
            comments_audited: true,
            ..CommentsStoryTarget::default()
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
        |_| ended(0, ""),
    );
    let mut host = Host::start(&story);
    drive_initial_bodies_and_audit(&story, &mut host);
    drive_document_only(&story, &mut host);

    let comments = working_by_layer(&host, "comments")
        .into_iter()
        .next()
        .unwrap();
    let pkg_key = host.stage(comments.task).deliverable;
    assert!(matches!(
        host.hand(
            &comments,
            clean_comments_diff(&story),
            StatedTies::default()
        ),
        Verdict::Holds { .. }
    ));
    drive_comments_audit_and_check_consolidator(&story, &mut host);
    assert_eq!(host.change(), None);

    // 1. The carry record keeps `bodies` as output owner of `src/*.rs` after `comments` lands.
    let head_snap = story.repo.at(&story.head()).unwrap();
    let record = fair_propagate::CarryRecord::at(&head_snap, story.engine.layers()).unwrap();
    for file in ["pkg/src/lib.rs", "pkg/src/alpha.rs", "pkg/src/beta.rs"] {
        let path: RepoPath = file.parse().unwrap();
        let owner = record.outputs().get(&path).and_then(|o| o.by());
        assert_eq!(
            owner.map(|s| s.layer.name().name().as_str()),
            Some("bodies"),
            "{file} must stay owned by bodies in .fair/carry, got: {owner:?}"
        );
    }

    // 2. `Works::scope` with `--layer comments` matches extra-granted crate & file paths.
    let found = fair_layer::Found::default();
    let rev = story.engine.read(head_snap.at().unwrap(), &found);
    let works = fair_propagate::Works::of(&rev, &|_| true).unwrap();
    let comments_layer = fair_base::fixed!(LayerName, "comments");
    let pkg_scope = works
        .scope(
            &["pkg".parse::<fair_base::NamedPath>().unwrap()],
            std::slice::from_ref(&comments_layer),
        )
        .expect("pkg + --layer comments scope");
    assert_eq!(pkg_scope.forced.len(), 3);
    assert!(
        pkg_scope
            .forced
            .iter()
            .all(|u| u.stage.layer == comments_layer)
    );
    let file_scope = works
        .scope(
            &["pkg/src/alpha.rs".parse::<fair_base::NamedPath>().unwrap()],
            std::slice::from_ref(&comments_layer),
        )
        .expect("pkg/src/alpha.rs + --layer comments scope");
    assert_eq!(file_scope.forced.len(), 1);
    assert_eq!(
        file_scope.forced.iter().next().unwrap().unit,
        "src/alpha.rs".parse::<UnitKey>().unwrap()
    );

    // 3. Explicit forced fresh rebuild (`Ask::Run` via `Rerun`) strips standing comments fresh!
    let (_, next) = host.carrying.mover().run(Rerun {
        layers: vec![comments_layer],
        ..Rerun::default()
    });
    host.go(next);
    let forced = working_by_layer(&host, "comments")
        .into_iter()
        .next()
        .expect("forced comments rebuild must open");
    let dossier_repo: RepoPath = format!(".fair/pkg/{pkg_key}/comments/dossier.md")
        .parse()
        .unwrap();
    assert!(read_whole(&story, &forced.input, &dossier_repo).contains("mode: Fresh"));
    let stripped_alpha = read_whole(&story, &forced.input, &"pkg/src/alpha.rs".parse().unwrap());
    assert!(
        !stripped_alpha.contains("Standing alpha doc."),
        "explicit forced rebuild must strip standing comments fresh:\n{stripped_alpha}"
    );
}

fn drive_tie_only_bodies_rewake(host: &mut Host<'_>) {
    let (_, next) = host.carrying.mover().run(Rerun {
        paths: vec!["pkg/src/alpha.rs".parse().unwrap()],
        layers: vec![fair_base::fixed!(LayerName, "bodies")],
        ..Rerun::default()
    });
    host.go(next);
    let bodies_tie = working_by_layer(host, "bodies")
        .into_iter()
        .next()
        .expect("forced bodies alpha tile");
    let carries_tie = StatedTies {
        add: vec![fair_project::StatedTie {
            node: "alpha".parse().unwrap(),
            place: Some("src/alpha.rs".parse().unwrap()),
            item: Some("alpha".parse().unwrap()),
            role: fair_ties::TieRole::code(fair_ties::CodeRole::CARRIES),
            reason: None,
        }],
        remove: Vec::new(),
    };
    assert!(matches!(
        host.hand(&bodies_tie, Diff::new(), carries_tie),
        Verdict::Holds { .. }
    ));
    assert!(
        !(working_by_layer(host, "bodies").into_iter())
            .any(|s| task_whys(host, s.task).contains(&TaskWhy::Critic)),
        "a rerun of code a carry wrote before opens no audit"
    );
    let comments_tie = working_by_layer(host, "comments")
        .into_iter()
        .next()
        .expect("tie-only bodies update must wake comments in-change");
    assert!(task_whys(host, comments_tie.task).contains(&TaskWhy::InputsChanged));
    assert!(matches!(
        host.hand(&comments_tie, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    assert_eq!(host.change(), None);
}

#[test]
fn comments_rewakes_in_change_from_cross_deliverable_mutation_and_tie_only_bodies_update() {
    let design = format!(
        "{STANDARD_DESIGN}deliver.hook mutator {{ path = \"../hook\", covers = {{ alpha }} }}\n"
    );
    let story = Story::with_target_script(
        &[
            ("design/project.fair".to_owned(), design),
            ("pkg/Cargo.toml".to_owned(), STANDARD_CARGO.to_owned()),
        ],
        Box::new(CommentsStoryTarget {
            with_cross_mutator: true,
            ..CommentsStoryTarget::default()
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
        |_| ended(0, ""),
    );
    let mut host = Host::start(&story);
    drive_initial_bodies_and_audit(&story, &mut host);
    drive_document_only(&story, &mut host);

    let comments1 = working_by_layer(&host, "comments")
        .into_iter()
        .next()
        .unwrap();
    let pkg_key = host.stage(comments1.task).deliverable;
    assert!(matches!(
        host.hand(
            &comments1,
            clean_comments_diff(&story),
            StatedTies::default()
        ),
        Verdict::Holds { .. }
    ));

    // Part A: cross-deliverable `hook` mutates `pkg/src/alpha.rs` after `comments` accepted ->
    // `comments` immediately re-wakes inside the SAME change!
    let hook = working_by_layer(&host, "hook")
        .into_iter()
        .next()
        .expect("hook opens after comments");
    assert!(matches!(
        host.hand(
            &hook,
            diff_of(
                &story,
                &[
                    ("hook/marker.txt", "ran\n"),
                    (
                        "pkg/src/alpha.rs",
                        "/// Standing alpha doc.\npub fn alpha() -> i32 { 42 }\n",
                    ),
                ]
            ),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    let comments_rewoke = working_by_layer(&host, "comments")
        .into_iter()
        .next()
        .expect("cross-deliverable src/*.rs mutation must re-wake comments in-change");
    assert!(task_whys(&host, comments_rewoke.task).contains(&TaskWhy::InputsChanged));
    let dossier_repo: RepoPath = format!(".fair/pkg/{pkg_key}/comments/dossier.md")
        .parse()
        .unwrap();
    let dossier_a = read_whole(&story, &comments_rewoke.input, &dossier_repo);
    assert!(dossier_a.contains("src/alpha.rs") && dossier_a.contains("src/lib.rs"));
    assert!(matches!(
        host.hand(
            &comments_rewoke,
            diff_of(
                &story,
                &[(
                    "pkg/src/alpha.rs",
                    "/// Updated alpha after hook.\npub fn alpha() -> i32 { 42 }\n",
                )]
            ),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    assert_eq!(host.change(), None);

    // Part B: tie-only `bodies` update (`rows_moved` non-empty, zero file edits) wakes `comments`.
    drive_tie_only_bodies_rewake(&mut host);
}

#[test]
fn retry_without_kept_reruns_build_dossier_transform() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let dossier_runs = Arc::new(AtomicUsize::new(0));
    let story = Story::with_target_script(
        &[
            ("design/project.fair".to_owned(), STANDARD_DESIGN.to_owned()),
            ("pkg/Cargo.toml".to_owned(), STANDARD_CARGO.to_owned()),
        ],
        Box::new(CommentsStoryTarget {
            dossier_runs: dossier_runs.clone(),
            ..CommentsStoryTarget::default()
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
        |_| ended(0, ""),
    );
    let mut host = Host::start(&story);
    drive_initial_bodies_and_audit(&story, &mut host);
    drive_document_only(&story, &mut host);

    let change = host.change().unwrap();
    let comments = working_by_layer(&host, "comments")
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(dossier_runs.load(Ordering::Relaxed), 1);

    host.working.remove(&comments.task);
    let next = host.carrying.mover().session_ended(
        TaskHolder::Seat(comments.seat),
        SessionEnd::Ended {
            kept: None,
            why: Some(fair_base::said!("seat died before writing")),
        },
    );
    host.go(next);
    assert!(matches!(
        host.carrying.state.tasks.state(comments.task),
        Some(crate::task::TaskState::Stuck(_))
    ));
    assert!(working_by_layer(&host, "comments").is_empty());

    // Record step invocations during `Decided::Retry` with `kept == None`:
    // `comments` MUST transition to Waiting and re-run `BuildDossier` before reseating!
    host.steps = Some(Vec::new());
    let next = host
        .carrying
        .mover()
        .decided(
            Decided::Retry {
                change,
                task: comments.task,
                model: None,
            },
            fair_base::Speaker::Person,
        )
        .unwrap();
    host.go(next);
    assert_eq!(
        host.steps.as_ref().map(Vec::len),
        Some(1),
        "retry with kept == None must emit a ReadKind::STEP before seating"
    );
    assert_eq!(dossier_runs.load(Ordering::Relaxed), 1);
    host.release_steps();
    assert_eq!(
        dossier_runs.load(Ordering::Relaxed),
        2,
        "retry with kept == None must re-run BuildDossier transform"
    );
    let relaunched = working_by_layer(&host, "comments")
        .into_iter()
        .next()
        .expect("comments must reseat after re-running BuildDossier");
    assert!(matches!(
        host.hand(
            &relaunched,
            clean_comments_diff(&story),
            StatedTies::default()
        ),
        Verdict::Holds { .. }
    ));
    assert_eq!(host.change(), None);
}

fn drive_bodies_with_inline_test(story: &Story, host: &mut Host<'_>) {
    while let Some(start) = working_by_layer(host, "bodies").into_iter().find(|s| {
        let why = task_whys(host, s.task);
        !why.contains(&TaskWhy::Critic) && !why.contains(&TaskWhy::Consolidate)
    }) {
        let grants: Vec<String> = host
            .carrying
            .task_grant(&story.engine, &story.repo, start.task)
            .unwrap()
            .into_iter()
            .map(|e| e.to_string())
            .collect();
        let target = grants[0].as_str();
        let body = match target {
            "pkg/src/lib.rs" => "pub mod alpha;\npub mod beta;\n",
            "pkg/src/alpha.rs" => {
                "pub fn alpha() -> i32 { 10 }\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn checks() { assert_eq!(super::alpha(), 10); }\n}\n"
            }
            "pkg/src/beta.rs" => "pub fn beta() -> i32 { 2 }\n",
            other => panic!("unexpected bodies grant {other}"),
        };
        assert!(matches!(
            host.hand(
                &start,
                diff_of(story, &[(target, body)]),
                StatedTies::default()
            ),
            Verdict::Holds { .. }
        ));
    }
    let critic1 = working_by_layer(host, "bodies")
        .into_iter()
        .find(|s| task_whys(host, s.task).contains(&TaskWhy::Critic))
        .expect("bodies critic pass 1");
    assert_eq!(critic1.model, Model::of(None, Some(Tier::STANDARD)));
    assert!(!critic1.omit_project_instructions);
    assert!(matches!(
        host.hand(&critic1, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    drive_document_only(story, host);
}

fn assert_consolidator_refuses_code_edits_and_accepts_comment_edit(
    story: &Story,
    host: &mut Host<'_>,
    consol: &TaskStart,
) {
    let consol_brief = fair_base::Plainly(
        &host
            .carrying
            .brief(&story.engine, &story.repo, consol.task)
            .unwrap(),
    )
    .to_string();
    assert!(
        consol_brief.contains("Available `check` calls:")
            && consol_brief.contains("`doc`")
            && consol_brief.contains("`doctest`")
            && consol_brief.contains("`code_lint`"),
        "comments consolidator brief must append dynamic Available `check` calls:\n{consol_brief}"
    );
    let bad_prod = "/// Returns ten.\npub fn alpha() -> i32 { 99 }\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn checks() { assert_eq!(super::alpha(), 10); }\n}\n";
    let Verdict::SentBack { refused: prod_ref } = host.hand(
        consol,
        diff_of(story, &[("pkg/src/alpha.rs", bad_prod)]),
        StatedTies::default(),
    ) else {
        panic!("Production token mutation in comments consolidator must be refused");
    };
    assert!(
        refusals(&prod_ref)
            .iter()
            .any(|r| r.contains("production code tokens"))
    );

    let bad_test = "/// Returns ten.\npub fn alpha() -> i32 { 10 }\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn checks() { assert_eq!(super::alpha(), 11); }\n}\n";
    let Verdict::SentBack { refused: test_ref } = host.hand(
        consol,
        diff_of(story, &[("pkg/src/alpha.rs", bad_test)]),
        StatedTies::default(),
    ) else {
        panic!("Test token mutation in comments consolidator must be refused");
    };
    assert!(
        refusals(&test_ref)
            .iter()
            .any(|r| r.contains("production code tokens"))
    );

    let clean_alpha = "/// Returns ten.\npub fn alpha() -> i32 { 10 }\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn checks() { assert_eq!(super::alpha(), 10); }\n}\n";
    assert!(matches!(
        host.hand(
            consol,
            diff_of(story, &[("pkg/src/alpha.rs", clean_alpha)]),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
}

fn assert_post_comments_consolidation_fixed_point(story: &Story, host: &mut Host<'_>) {
    let head = story.head();
    let head_snap = story.repo.at(&head).unwrap();
    let record = fair_propagate::CarryRecord::at(&head_snap, story.engine.layers()).unwrap();
    for file in ["pkg/src/lib.rs", "pkg/src/alpha.rs", "pkg/src/beta.rs"] {
        let path: RepoPath = file.parse().unwrap();
        let owner = record.outputs().get(&path).and_then(|o| o.by());
        assert_eq!(
            owner.map(|s| s.layer.name().name().as_str()),
            Some("bodies"),
            "{file} must stay owned by bodies after comments consolidation"
        );
    }
    let rows = fair_propagate::Rows::at(&head_snap).unwrap();
    assert!(
        rows.rows.iter().next().is_none(),
        "consumed comments critic finding must not linger in .fair/rows on land"
    );
    assert_eq!(host.carrying.slot().stale(), []);
    let (_, next) = host.carrying.mover().run(Rerun::default());
    host.go(next);
    assert_eq!(
        host.change(),
        None,
        "re-settling after comments consolidation must be a fixed point with 0 stale units"
    );
}

fn assert_task_launch(start: &TaskStart, tier: Tier, omit_project_instructions: bool) {
    assert_eq!(start.model, Model::of(None, Some(tier)));
    assert_eq!(start.omit_project_instructions, omit_project_instructions);
}

#[test]
fn comments_one_pass_critic_enforces_same_code_fixed_point_and_no_re_strip() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let dossier_runs = Arc::new(AtomicUsize::new(0));
    let story = Story::with_target_script(
        &[
            ("design/project.fair".to_owned(), STANDARD_DESIGN.to_owned()),
            ("pkg/Cargo.toml".to_owned(), STANDARD_CARGO.to_owned()),
        ],
        Box::new(CommentsStoryTarget {
            comments_audited: true,
            dossier_runs: dossier_runs.clone(),
            ..CommentsStoryTarget::default()
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
        |_| ended(0, ""),
    );
    let mut host = Host::start(&story);
    drive_bodies_with_inline_test(&story, &mut host);

    let comments = working_by_layer(&host, "comments")
        .into_iter()
        .next()
        .expect("comments carry task opens");
    assert_task_launch(&comments, Tier::STANDARD, true);
    assert_eq!(dossier_runs.load(Ordering::Relaxed), 1);
    let alpha_commented = "/// Returns ten.\n// Redundant duplicate comment.\npub fn alpha() -> i32 { 10 }\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn checks() { assert_eq!(super::alpha(), 10); }\n}\n";
    assert!(matches!(
        host.hand(
            &comments,
            diff_of(
                &story,
                &[
                    (
                        "pkg/src/lib.rs",
                        "//! Crate doc.\npub mod alpha;\npub mod beta;\n"
                    ),
                    ("pkg/src/alpha.rs", alpha_commented),
                    (
                        "pkg/src/beta.rs",
                        "/// Returns two.\npub fn beta() -> i32 { 2 }\n"
                    ),
                ]
            ),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));

    let critic = working_by_layer(&host, "comments")
        .into_iter()
        .find(|s| task_whys(&host, s.task).contains(&TaskWhy::Critic))
        .expect("comments critic pass 1 opens");
    assert_task_launch(&critic, Tier::STRONG, true);
    assert_eq!(dossier_runs.load(Ordering::Relaxed), 1);
    let critic_brief = fair_base::Plainly(
        &host
            .carrying
            .brief(&story.engine, &story.repo, critic.task)
            .unwrap(),
    )
    .to_string();
    assert!(
        !critic_brief.contains("Available `check` calls:"),
        "read-only critic brief must not advertise check calls:\n{critic_brief}"
    );
    assert!(
        read_whole(&story, &critic.input, &"pkg/src/alpha.rs".parse().unwrap())
            .contains("Returns ten.")
    );
    let (next, _) = host
        .carrying
        .mover()
        .reported(
            critic.task,
            seam_report(
                "pkg/src/alpha.rs",
                "Delete duplicate // comment repeating /// on alpha",
                "Remove `// Redundant duplicate comment.` in pkg/src/alpha.rs",
            ),
        )
        .unwrap();
    host.go(next);
    assert!(matches!(
        host.hand(&critic, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));

    let consol = working_by_layer(&host, "comments")
        .into_iter()
        .find(|s| task_whys(&host, s.task).contains(&TaskWhy::Consolidate))
        .expect("comments consolidator pass 1 opens");
    assert_task_launch(&consol, Tier::STANDARD, true);
    assert_eq!(dossier_runs.load(Ordering::Relaxed), 1);
    assert!(
        read_whole(&story, &consol.input, &"pkg/src/alpha.rs".parse().unwrap())
            .contains("Returns ten.")
    );

    assert_consolidator_refuses_code_edits_and_accepts_comment_edit(&story, &mut host, &consol);
    assert!(working_by_layer(&host, "comments").is_empty());
    assert_eq!(host.change(), None);
    assert_eq!(dossier_runs.load(Ordering::Relaxed), 1);
    assert_post_comments_consolidation_fixed_point(&story, &mut host);
}

#[test]
fn comments_one_pass_critic_clean_and_unroutable_paths_end_without_consolidators() {
    let run_to_critic = || {
        Story::with_target_script(
            &[
                ("design/project.fair".to_owned(), STANDARD_DESIGN.to_owned()),
                ("pkg/Cargo.toml".to_owned(), STANDARD_CARGO.to_owned()),
                (
                    "pkg/tests/edge.rs".to_owned(),
                    "#[test]\nfn edge() {}\n".to_owned(),
                ),
            ],
            Box::new(CommentsStoryTarget {
                comments_audited: true,
                ..CommentsStoryTarget::default()
            }),
            super::note::ShapeReads::default(),
            super::note::Heard::default(),
            |_| ended(0, ""),
        )
    };

    // Part A: clean 0-finding comments critic ends immediately with 0 consolidators.
    let story_clean = run_to_critic();
    let mut host_clean = Host::start(&story_clean);
    drive_initial_bodies_and_audit(&story_clean, &mut host_clean);
    drive_document_only(&story_clean, &mut host_clean);
    let comments = working_by_layer(&host_clean, "comments")
        .into_iter()
        .next()
        .unwrap();
    assert!(matches!(
        host_clean.hand(
            &comments,
            clean_comments_diff(&story_clean),
            StatedTies::default()
        ),
        Verdict::Holds { .. }
    ));
    let critic = working_by_layer(&host_clean, "comments")
        .into_iter()
        .find(|s| task_whys(&host_clean, s.task).contains(&TaskWhy::Critic))
        .expect("clean comments critic opens");
    assert!(matches!(
        host_clean.hand(&critic, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    assert!(working_by_layer(&host_clean, "comments").is_empty());
    assert_eq!(host_clean.change(), None);

    // Part B: findings targeting tests/*.rs and Cargo.toml (outside src/*.rs) are unroutable ->
    // CriticDone with 0 consolidators.
    let story_unroutable = run_to_critic();
    let mut host = Host::start(&story_unroutable);
    drive_initial_bodies_and_audit(&story_unroutable, &mut host);
    drive_document_only(&story_unroutable, &mut host);
    let comments = working_by_layer(&host, "comments")
        .into_iter()
        .next()
        .unwrap();
    assert!(matches!(
        host.hand(
            &comments,
            clean_comments_diff(&story_unroutable),
            StatedTies::default()
        ),
        Verdict::Holds { .. }
    ));
    let critic = working_by_layer(&host, "comments")
        .into_iter()
        .find(|s| task_whys(&host, s.task).contains(&TaskWhy::Critic))
        .expect("unroutable comments critic opens");
    for (target, msg) in [
        ("pkg/tests/edge.rs", "Test file comment note"),
        ("pkg/Cargo.toml", "Manifest comment note"),
    ] {
        let (next, _) = host
            .carrying
            .mover()
            .reported(critic.task, seam_report(target, msg, ""))
            .unwrap();
        host.go(next);
    }
    assert!(matches!(
        host.hand(&critic, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    assert!(working_by_layer(&host, "comments").is_empty());
    assert_eq!(host.change(), None);
}

fn task_grant_strings(story: &Story, host: &Host<'_>, id: TaskId) -> Vec<String> {
    host.carrying
        .task_grant(&story.engine, &story.repo, id)
        .unwrap()
        .into_iter()
        .map(|e| e.to_string())
        .collect()
}

fn drive_pkg_to_comments_consolidator_with_parallel_other(
    story: &Story,
    host: &mut Host<'_>,
) -> (fair_layer::engine::StageKey, TaskStart) {
    while let Some(start) = working_by_layer(host, "bodies").into_iter().find(|s| {
        let why = task_whys(host, s.task);
        !why.contains(&TaskWhy::Critic)
            && !why.contains(&TaskWhy::Consolidate)
            && task_grant_strings(story, host, s.task)
                .first()
                .is_some_and(|g| g.starts_with("pkg/"))
    }) {
        let grants = task_grant_strings(story, host, start.task);
        let target = grants[0].as_str();
        let body = match target {
            "pkg/src/lib.rs" => "pub mod alpha;\npub mod beta;\n",
            "pkg/src/alpha.rs" => "pub fn alpha() -> i32 { 10 }\n",
            "pkg/src/beta.rs" => "pub fn beta() -> i32 { 2 }\n",
            other => panic!("unexpected pkg bodies grant {other}"),
        };
        assert!(matches!(
            host.hand(
                &start,
                diff_of(story, &[(target, body)]),
                StatedTies::default()
            ),
            Verdict::Holds { .. }
        ));
    }
    let bodies_critic = working_by_layer(host, "bodies")
        .into_iter()
        .find(|s| task_whys(host, s.task).contains(&TaskWhy::Critic))
        .expect("pkg bodies critic opens");
    assert!(matches!(
        host.hand(&bodies_critic, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    drive_document_only(story, host);

    let pkg_comments = working_by_layer(host, "comments")
        .into_iter()
        .find(|s| {
            task_grant_strings(story, host, s.task)
                .iter()
                .any(|g| g.starts_with("pkg/"))
        })
        .expect("pkg comments task opens");
    let comments_stage = host.stage(pkg_comments.task);
    assert!(matches!(
        host.hand(
            &pkg_comments,
            clean_comments_diff(story),
            StatedTies::default()
        ),
        Verdict::Holds { .. }
    ));

    let critic1 = working_by_layer(host, "comments")
        .into_iter()
        .find(|s| {
            host.stage(s.task) == comments_stage
                && task_whys(host, s.task).contains(&TaskWhy::Critic)
        })
        .expect("pkg comments critic cycle 1 opens");
    let (next, _) = host
        .carrying
        .mover()
        .reported(
            critic1.task,
            seam_report("pkg/src/alpha.rs", "Tighten alpha doc", "Shorten alpha doc"),
        )
        .unwrap();
    host.go(next);
    assert!(matches!(
        host.hand(&critic1, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));

    let consol = working_by_layer(host, "comments")
        .into_iter()
        .find(|s| {
            host.stage(s.task) == comments_stage
                && task_whys(host, s.task).contains(&TaskWhy::Consolidate)
        })
        .expect("pkg comments consolidator opens");
    (comments_stage, consol)
}

#[test]
fn comments_one_pass_consolidator_reopens_audit_when_earlier_stage_wakes_during_consolidation() {
    let design =
        format!("{STANDARD_DESIGN}deliver.pkg other {{ path = \"../other\", adopted = false }}\n");
    let story = Story::with_target_script(
        &[
            ("design/project.fair".to_owned(), design),
            ("pkg/Cargo.toml".to_owned(), STANDARD_CARGO.to_owned()),
            (
                "other/Cargo.toml".to_owned(),
                "[package]\nname = \"other\"\nversion = \"0.1.0\"\nedition = \"2024\"\n".to_owned(),
            ),
        ],
        Box::new(CommentsStoryTarget {
            comments_audited: true,
            ..CommentsStoryTarget::default()
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
        |_| ended(0, ""),
    );
    let mut host = super::start_with_cap(&story, 8);
    let (comments_stage, consol) =
        drive_pkg_to_comments_consolidator_with_parallel_other(&story, &mut host);

    // Parallel `other` bodies worker reports a defect on `pkg/src/beta.rs` while `pkg/comments`
    // consolidator pass 1 is open, waking earlier-rank `pkg/bodies` via Plan::grow.
    let other_worker = working_by_layer(&host, "bodies")
        .into_iter()
        .find(|s| {
            task_grant_strings(&story, &host, s.task)
                .first()
                .is_some_and(|g| g.starts_with("other/"))
        })
        .expect("parallel other bodies worker must be open");
    let (next, _) = host
        .carrying
        .mover()
        .reported(
            other_worker.task,
            seam_report(
                "pkg/src/beta.rs",
                "Fix beta implementation",
                "Return 20 in pkg/src/beta.rs",
            ),
        )
        .unwrap();
    host.go(next);

    // Consolidator pass 1 accepts -> `finish_or_reopen_stage_audit` reopens `pkg/comments`.
    assert!(matches!(
        host.hand(
            &consol,
            diff_of(
                &story,
                &[(
                    "pkg/src/alpha.rs",
                    "/// Short alpha doc.\npub fn alpha() -> i32 { 10 }\n",
                )]
            ),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    assert_eq!(
        host.carrying.state.accepts.audited.get(&comments_stage),
        None
    );
    assert_eq!(
        host.carrying
            .state
            .accepts
            .audit_cycles
            .get(&comments_stage),
        Some(&1)
    );

    finish_woken_beta_and_cycle2_comments_critic(&story, &mut host, &comments_stage);
}

fn finish_woken_beta_and_cycle2_comments_critic(
    story: &Story,
    host: &mut Host<'_>,
    comments_stage: &fair_layer::engine::StageKey,
) {
    let woke_beta = working_by_layer(host, "bodies")
        .into_iter()
        .find(|s| task_grant_strings(story, host, s.task) == ["pkg/src/beta.rs"])
        .expect("woken pkg/bodies beta task opens");
    assert!(matches!(
        host.hand(
            &woke_beta,
            diff_of(
                story,
                &[("pkg/src/beta.rs", "pub fn beta() -> i32 { 20 }\n")]
            ),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    let bodies_critic2 = working_by_layer(host, "bodies")
        .into_iter()
        .find(|s| task_whys(host, s.task).contains(&TaskWhy::Critic))
        .expect("pkg bodies re-audit critic opens");
    assert!(matches!(
        host.hand(&bodies_critic2, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    let woke_comments = working_by_layer(host, "comments")
        .into_iter()
        .find(|s| {
            host.stage(s.task) == *comments_stage
                && !task_whys(host, s.task).contains(&TaskWhy::Critic)
        })
        .expect("pkg comments re-wakes after woken bodies edited beta");
    assert!(matches!(
        host.hand(
            &woke_comments,
            diff_of(
                story,
                &[(
                    "pkg/src/beta.rs",
                    "/// Returns twenty.\npub fn beta() -> i32 { 20 }\n",
                )]
            ),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    let critic2 = working_by_layer(host, "comments")
        .into_iter()
        .find(|s| {
            host.stage(s.task) == *comments_stage
                && task_whys(host, s.task).contains(&TaskWhy::Critic)
        })
        .expect("fresh cycle-2 comments critic must open after reopened audit");
    assert_eq!(
        host.carrying.state.accepts.audit_cycles.get(comments_stage),
        Some(&2)
    );
    assert!(matches!(
        host.hand(&critic2, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    assert_eq!(
        host.carrying.state.accepts.audited.get(comments_stage),
        Some(&crate::audit::AuditProgress::Done)
    );
}

#[test]
fn comments_accept_never_clears_bodies_code_finding() {
    let story = Story::with_target_script(
        &[
            ("design/project.fair".to_owned(), STANDARD_DESIGN.to_owned()),
            ("pkg/Cargo.toml".to_owned(), STANDARD_CARGO.to_owned()),
        ],
        Box::new(CommentsStoryTarget {
            comments_room: 1,
            ..CommentsStoryTarget::default()
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
        |_| ended(0, ""),
    );
    let mut host = Host::start(&story);
    let head = story.repo.at(&story.repo.head().unwrap()).unwrap();
    let pkg_deliv = head
        .design()
        .unwrap()
        .deliverables()
        .iter()
        .find(|d| d.entry().to_string().trim_end_matches('/') == "pkg")
        .unwrap()
        .key;
    let alpha_stamp = format!(".fair/layers/{pkg_deliv}/comments/stamps/src/alpha.rs.stamp");

    // 1. `bodies/alpha` reports a finding targeting `comments`'s own output stamp while `comments`
    //    is `Waiting`: `doc_compatible` must refuse to track it in `pending_seam_rows`.
    let msg_doc_target =
        "bodies finding targeting comments stamp must stay out of pending_seam_rows";
    let mut alpha_task = None;
    while let Some(seat) = working_by_layer(&host, "bodies").into_iter().next() {
        let grants = task_grant_strings(&story, &host, seat.task);
        if grants.iter().any(|g| g == "pkg/src/alpha.rs") {
            alpha_task = Some(seat.task);
            let (next, _) = host
                .carrying
                .mover()
                .reported(seat.task, seam_report(&alpha_stamp, msg_doc_target, ""))
                .unwrap();
            host.go(next);
        }
        let mut diff = Diff::new();
        for g in &grants {
            diff.extend(diff_of(&story, &[(g.as_str(), "pub fn item() {}\n")]));
        }
        assert!(matches!(
            host.hand(&seat, diff, StatedTies::default()),
            Verdict::Holds { .. }
        ));
    }
    let alpha_task = alpha_task.expect("bodies alpha task ran");
    assert!(
        host.carrying
            .state
            .tasks
            .get(alpha_task)
            .unwrap()
            .pending_seam_rows
            .is_empty(),
        "doc_compatible must keep runs_docs outputs out of non-doc pending_seam_rows"
    );

    // 2. Finish comments and docs cleanly: comments accepting must never clear bodies's finding.
    while let Some(seat) = host.working.values().next().cloned() {
        let grants = task_grant_strings(&story, &host, seat.task);
        let mut diff = Diff::new();
        for g in &grants {
            let content = if std::path::Path::new(g)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("rs"))
            {
                "/// Doc.\npub fn item() {}\n"
            } else {
                "# Doc\n"
            };
            diff.extend(diff_of(&story, &[(g.as_str(), content)]));
        }
        assert!(matches!(
            host.hand(&seat, diff, StatedTies::default()),
            Verdict::Holds { .. }
        ));
    }
    assert!(host.change().is_none());
    let landed = super::landed_row_texts(&story);
    assert!(
        landed.iter().any(|text| text.contains(msg_doc_target)),
        "doc-only comments accept must never clear a bodies finding: {landed:?}"
    );
}

#[test]
fn comments_extra_grant_sibling_accept_does_not_drop_unseen_finding() {
    let story = Story::with_target_script(
        &[
            ("design/project.fair".to_owned(), STANDARD_DESIGN.to_owned()),
            ("pkg/Cargo.toml".to_owned(), STANDARD_CARGO.to_owned()),
        ],
        Box::new(CommentsStoryTarget {
            comments_room: 1,
            ..CommentsStoryTarget::default()
        }),
        super::note::ShapeReads::default(),
        super::note::Heard::default(),
        |_| ended(0, ""),
    );
    let mut host = Host::start(&story);
    let hand_granted = |host: &mut Host, seat: &crate::TaskStart, rs_text: &str, md_text: &str| {
        let mut diff = Diff::new();
        for g in task_grant_strings(&story, host, seat.task) {
            let is_rs = std::path::Path::new(&g)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("rs"));
            diff.extend(diff_of(
                &story,
                &[(g.as_str(), if is_rs { rs_text } else { md_text })],
            ));
        }
        assert!(matches!(
            host.hand(seat, diff, StatedTies::default()),
            Verdict::Holds { .. }
        ));
    };

    while let Some(seat) = host
        .working
        .values()
        .find(|s| {
            !task_grant_strings(&story, &host, s.task)
                .iter()
                .any(|g| g.contains("/comments/"))
        })
        .cloned()
    {
        hand_granted(&mut host, &seat, "pub fn item() {}\n", "# Doc\n");
    }

    // Comments root (`src/lib.rs`) runs first; citing `pkg/src/alpha.rs` (only in `comments/alpha`
    // `extra_grants`, not `outputs`) must not be tracked in `pending_seam_rows` or silently dropped.
    let msg = "comments root finding citing extra-grant sibling pkg/src/alpha.rs";
    let root_seat = working_by_layer(&host, "comments")
        .into_iter()
        .find(|s| {
            task_grant_strings(&story, &host, s.task)
                .iter()
                .any(|g| g == "pkg/src/lib.rs")
        })
        .expect("comments root tile runs first");
    let (next, _) = host
        .carrying
        .mover()
        .reported(root_seat.task, seam_report("pkg/src/alpha.rs", msg, ""))
        .unwrap();
    host.go(next);
    hand_granted(
        &mut host,
        &root_seat,
        "/// Root doc.\npub fn item() {}\n",
        "# Root\n",
    );
    assert!(
        host.carrying
            .state
            .tasks
            .get(root_seat.task)
            .unwrap()
            .pending_seam_rows
            .is_empty(),
        "extra_grants-only sibling path must not be tracked in pending_seam_rows"
    );

    while let Some(seat) = host.working.values().next().cloned() {
        hand_granted(
            &mut host,
            &seat,
            "/// Module doc.\npub fn item() {}\n",
            "# Module\n",
        );
    }
    assert!(host.change().is_none());
    let landed = super::landed_row_texts(&story);
    assert!(
        landed.iter().any(|text| text.contains(msg)),
        "finding unseen by comments extra_grants sibling must not be silently cleared: {landed:?}"
    );
}
