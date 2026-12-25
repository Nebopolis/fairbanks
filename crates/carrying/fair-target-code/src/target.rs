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

/// The codes the code target's crate states.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Codes)]
#[codes(word = "code")]
pub(crate) enum CodeFinding {
    /// A crate whose folder holds files and no manifest of its language, or whose manifest does not read.
    #[codes(code = "manifest", severity = Warning)]
    Manifest,
    /// A registry dependency of a crate's manifest that the design's imports do not name.
    #[codes(code = "dependency", severity = Warning)]
    Dependency,
    /// A crate the layers write whose folder lies in a git submodule, whose files no commit of the repository holds.
    #[codes(code = "submodule", severity = Error)]
    Submodule,
    /// A module whose skeleton copy declares an item that the module's code lacks.
    #[codes(code = "skeleton", severity = Error)]
    Skeleton,
    /// A non-test item in an adopted crate that no `carries` tie in `meta/ties.tsv` names.
    #[codes(code = "dangling", severity = Error)]
    Dangling,
    /// A leaf node in an adopted crate's design that neither a public boundary nor a rule reaches.
    #[codes(code = "disconnected", severity = Error)]
    Disconnected,
    /// A function, effect, or non-assumption rule in an adopted crate's design stated only in prose.
    #[codes(code = "prose_logic", severity = Error)]
    ProseLogic,
    /// A top-level `pub` node in an adopted crate's design that nothing outside the crate uses.
    #[codes(code = "unused_export", severity = Warning)]
    UnusedExport,
    /// A `store.file` in an adopted crate's design whose path duplicates another `store.file`.
    #[codes(code = "duplicate_store", severity = Error)]
    DuplicateStore,
    /// An implementor parameter in `params` that is malformed or unknown to the selected `lang`.
    #[codes(code = "param", severity = Error)]
    Param,
    /// A `carries` tie in this package for an imported design node already carried by another code package.
    #[codes(code = "duplicate_carry", severity = Error)]
    DuplicateCarry,
    /// A Rust source file in this package whose comments cite a path in a folder the host keeps.
    #[codes(code = "kept_citation", severity = Warning)]
    KeptCitation,
}

/// The implemented code target languages exposed by the synthesized `deliver.code_lang` enum.
const CODE_LANGS: &[Name] = &[fair_base::fixed!(Name, "rust")];

/// Which code implementor pass carries this deliverable (synthesized `deliver.code_lang` enum).
pub static LANG: KindField = KindField {
    name: fair_base::fixed!(Name, "lang"),
    ty: FieldType::choice(
        fair_base::fixed!(Name, "code_lang"),
        CODE_LANGS,
        fair_base::fixed!(Name, "rust"),
    ),
    about: "the code implementor pass that carries this package",
};

/// Optional implementor-specific `key=value` parameters validated by the chosen `lang` pass.
pub static PARAMS: KindField = KindField {
    name: fair_base::fixed!(Name, "params"),
    ty: FieldType::texts(),
    about: "optional implementor-specific key=value parameters validated by the chosen lang pass",
};

/// The crate kind's one field of its own: only ties read the crate. A lift writes it on each crate it declares.
pub static TIES_ONLY: KindField = KindField {
    name: fair_base::fixed!(Name, "ties_only"),
    ty: FieldType::bool(false),
    about: "only ties read the crate, so no layer writes there",
};

/// Whether every non-test item in the crate must be tied to a design node via `carries` in `meta/ties.tsv`.
pub static ADOPTED: KindField = KindField {
    name: fair_base::fixed!(Name, "adopted"),
    ty: FieldType::bool(false),
    about: "every non-test item in the crate is tied to a design node",
};

/// External platform symbols or dependencies exclusively owned by this package.
static OWNS: KindField = KindField {
    name: fair_base::fixed!(Name, "owns"),
    ty: FieldType::texts(),
    about: "external platform symbols or dependencies exclusively owned by this package",
};

/// The code package kind: a carried code package, selecting its implementor pass via `lang`. Its one declaration, which a lift declares code packages by.
pub static CRATE: KindDecl<CodeFolder, Covering> = KindDecl {
    name: fair_base::fixed!(KindName, "code"),
    about: "a code package at its path, carried from the design parts it covers by the chosen lang implementor",
    fields: &[&LANG, &TIES_ONLY, &ADOPTED, &PARAMS, &OWNS],
    scope: Covering,
    form: CodeFolder,
    codes: CodeFinding::DECLARED,
};

/// The workspace kind: a Cargo workspace whose members are the crates its folders hold. Its one declaration, which a lift declares workspaces by.
pub static WORKSPACE: KindDecl<PlainFolder, Grouping> = KindDecl {
    name: fair_base::fixed!(KindName, "workspace"),
    about: "a Cargo workspace: its manifest at its path, whose members are the crates its folders hold",
    fields: &[],
    scope: Grouping { of: &CRATE },
    form: PlainFolder,
    codes: &[],
};

/// rust-analyzer, which writes a crate's code index as SCIP.
struct RustAnalyzer;

impl Indexer for RustAnalyzer {
    fn name(&self) -> IndexerName {
        fair_base::fixed!(IndexerName, "rust-analyzer")
    }

    /// Only the layers read the index, they write only a crate that is not `ties_only`, and `rust-analyzer scip` requires a root `Cargo.toml` or `rust-project.json`.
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

/// The code package kind's kept folder name under the shared folder.
pub(crate) const CRATE_KEPT: Name = fair_base::fixed!(Name, "layers");

/// The code target, whose kinds are `code` and `workspace`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Code;

impl Target for Code {
    /// `code`: covering, ties read its files as code by their paths under its folder, its own fields `lang` and `params`, its layers `module_map`, `skeleton`, `bodies` (which runs the crate's checks with doc lints deferred), `cli_docs` (which polishes clap `--help` prose on CLI crates without changing flags or logic), `comments` (which runs strict checks, rustdoc, HTML bracket scanning, and doctests), and `ties`, its row `unrealized`, its codes `code.manifest`, `code.dependency`, and `code.submodule`, and rust-analyzer's index; it keeps each stage's state in `.fair/layers/KEY/LAYER/`. `workspace`: grouping the packages, ties name none of it, no layer, and its members as the design implies them. These are the one declarations of both.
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

    /// Each workspace's `Cargo.toml` members, as the design implies them.
    fn derived(&self) -> Vec<AnyDerives> {
        vec![fair_layer::Derives::into_any(Manifests)]
    }
}
