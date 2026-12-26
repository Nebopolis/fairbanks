use std::path::Path;
use std::process::Command;

use fair_os::Emitted;

use fair_base::{Codes, Files, Name, RepoPath};
use fair_lang::{
    CodeFolder, Covering, Design, FieldType, Grouping, KindDecl, KindField, KindName, PlainFolder,
};
use fair_layer::{AnyDerives, AnyKind, Indexer, IndexerName, Target, TargetKind};

use crate::manifest::Manifests;
use crate::module_map::UNREALIZED;
use crate::stages::CodeLayer;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Codes)]
#[codes(word = "code")]
pub(crate) enum CodeFinding {
    #[codes(code = "manifest", severity = Warning)]
    Manifest,
    #[codes(code = "dependency", severity = Warning)]
    Dependency,
    #[codes(code = "submodule", severity = Error)]
    Submodule,
    #[codes(code = "skeleton", severity = Error)]
    Skeleton,
    #[codes(code = "dangling", severity = Error)]
    Dangling,
    #[codes(code = "disconnected", severity = Error)]
    Disconnected,
    #[codes(code = "prose_logic", severity = Error)]
    ProseLogic,
    #[codes(code = "unused_export", severity = Warning)]
    UnusedExport,
    #[codes(code = "duplicate_store", severity = Error)]
    DuplicateStore,
    #[codes(code = "param", severity = Error)]
    Param,
    #[codes(code = "duplicate_carry", severity = Error)]
    DuplicateCarry,
    #[codes(code = "kept_citation", severity = Warning)]
    KeptCitation,
}

const CODE_LANGS: &[Name] = &[fair_base::fixed!(Name, "rust")];

/// The `lang` field of a [`CRATE`], which selects the language implementor.
///
/// `rust` is the only choice and the default.
pub static LANG: KindField = KindField {
    name: fair_base::fixed!(Name, "lang"),
    ty: FieldType::choice(
        fair_base::fixed!(Name, "code_lang"),
        CODE_LANGS,
        fair_base::fixed!(Name, "rust"),
    ),
    about: "the code implementor pass that carries this package",
};

/// The `params` field of a [`CRATE`], a list of `key=value` implementor settings.
///
/// `rust` accepts `edition` (`2015`, `2018`, `2021` or `2024`) and `lints`
/// (`workspace`, `pedantic` or `standard`). Any other entry is reported as a
/// finding.
pub static PARAMS: KindField = KindField {
    name: fair_base::fixed!(Name, "params"),
    ty: FieldType::texts(),
    about: "optional implementor-specific key=value parameters validated by the chosen lang pass",
};

/// The `ties_only` field of a [`CRATE`], false by default.
///
/// When true, no layer writes to the crate.
pub static TIES_ONLY: KindField = KindField {
    name: fair_base::fixed!(Name, "ties_only"),
    ty: FieldType::bool(false),
    about: "only ties read the crate, so no layer writes there",
};

/// The `adopted` field of a [`CRATE`], false by default.
///
/// When true, every non-test item in the crate must be tied to a design node.
pub static ADOPTED: KindField = KindField {
    name: fair_base::fixed!(Name, "adopted"),
    ty: FieldType::bool(false),
    about: "every non-test item in the crate is tied to a design node",
};

static OWNS: KindField = KindField {
    name: fair_base::fixed!(Name, "owns"),
    ty: FieldType::texts(),
    about: "external platform symbols or dependencies exclusively owned by this package",
};

/// The `code` deliverable kind: one code package.
pub static CRATE: KindDecl<CodeFolder, Covering> = KindDecl {
    name: fair_base::fixed!(KindName, "code"),
    about: "a code package at its path, carried from the design parts it covers by the chosen lang implementor",
    fields: &[&LANG, &TIES_ONLY, &ADOPTED, &PARAMS, &OWNS],
    scope: Covering,
    form: CodeFolder,
    codes: CodeFinding::DECLARED,
};

/// The `workspace` deliverable kind: a Cargo workspace grouping [`CRATE`]s.
pub static WORKSPACE: KindDecl<PlainFolder, Grouping> = KindDecl {
    name: fair_base::fixed!(KindName, "workspace"),
    about: "a Cargo workspace: its manifest at its path, whose members are the crates its folders hold",
    fields: &[],
    scope: Grouping { of: &CRATE },
    form: PlainFolder,
    codes: &[],
};

struct RustAnalyzer;

impl Indexer for RustAnalyzer {
    fn name(&self) -> IndexerName {
        fair_base::fixed!(IndexerName, "rust-analyzer")
    }

    fn indexes(&self, design: &Design, files: &dyn Files) -> bool {
        let has_root_project = files
            .is_file(&fair_base::fixed!(RepoPath, "Cargo.toml"))
            .unwrap_or(false)
            || files
                .is_file(&fair_base::fixed!(RepoPath, "rust-project.json"))
                .unwrap_or(false);
        has_root_project
            && (design.deliverables().of(&CRATE)).any(|one| !one.deliverable().truth(&TIES_ONLY))
    }

    fn command(&self, dir: &Path, output: &Path) -> Command {
        let mut command = Command::new("rust-analyzer");
        command.arg("scip").arg(dir).arg("--output").arg(output);
        command
    }

    fn failure(&self, out: &Emitted, err: &Emitted) -> fair_base::CrateWords {
        let said = if err.to_string().trim().is_empty() {
            out
        } else {
            err
        };
        fair_base::said!(said)
    }
}

pub(crate) const CRATE_KEPT: Name = fair_base::fixed!(Name, "layers");

/// The code target, which provides the [`CRATE`] and [`WORKSPACE`] kinds.
#[derive(Clone, Copy, Debug, Default)]
pub struct Code;

impl Target for Code {
    fn kinds(&self) -> Vec<AnyKind> {
        vec![
            TargetKind {
                decl: &CRATE,
                layers: CodeLayer::ALL
                    .into_iter()
                    .map(CodeLayer::into_layer)
                    .collect(),
                rows: vec![&UNREALIZED],
                indexer: Some(Box::new(RustAnalyzer)),
                kept: CRATE_KEPT,
            }
            .into_any(),
            TargetKind {
                decl: &WORKSPACE,
                layers: Vec::new(),
                rows: Vec::new(),
                indexer: None,
                kept: fair_base::fixed!(Name, "workspaces"),
            }
            .into_any(),
        ]
    }

    fn derived(&self) -> Vec<AnyDerives> {
        vec![fair_layer::Derives::into_any(Manifests)]
    }
}
