use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fair_base::{CrateName, RepoPath, Spelt};
use fair_facts::{
    CodeOrigin, Compile, DefPath, FnBody, Implements, ItemRef, LiftCompile, NameUse, Pos, Segment,
    TraitImpl, TypePathUse,
};
use rustc_hir::def::DefKind;
use rustc_hir::def_id::{CrateNum, DefId};
use rustc_hir::definitions::DefPathData;
use rustc_middle::ty::TyCtxt;
use rustc_span::hygiene::{ExpnKind, MacroKind};
use rustc_span::{FileName, RemapPathScopeComponents, SourceFile, Span};

/// What the lift reads of one compile, as it is gathered.
pub(crate) struct Builder<'tcx> {
    pub(crate) tcx: TyCtxt<'tcx>,
    root: PathBuf,
    /// Each source file seen, by its address in the source map, and its place in the checkout when it has one.
    file_index: std::collections::HashMap<usize, Option<RepoPath>>,
    repository: std::collections::HashMap<CrateNum, bool>,
    pub(crate) names: Vec<NameUse>,
    pub(crate) implements: Vec<Implements>,
    pub(crate) impls: Vec<TraitImpl>,
    pub(crate) bodies: Vec<FnBody>,
    pub(crate) paths: Vec<TypePathUse>,
}

impl<'tcx> Builder<'tcx> {
    pub(crate) fn new(tcx: TyCtxt<'tcx>, root: &Path) -> Self {
        Builder {
            tcx,
            root: root.to_path_buf(),
            file_index: std::collections::HashMap::new(),
            repository: std::collections::HashMap::new(),
            names: Vec::new(),
            implements: Vec::new(),
            impls: Vec::new(),
            bodies: Vec::new(),
            paths: Vec::new(),
        }
    }

    /// What the lift reads of the compile: its names outside a `use` line, its implements and impls, its bodies and its type paths.
    pub(crate) fn finish(self) -> LiftCompile {
        LiftCompile {
            compile: if self.tcx.sess.is_test_crate() {
                Compile::Test
            } else {
                Compile::Prod
            },
            names: self.names,
            implements: self.implements,
            impls: self.impls,
            bodies: self.bodies,
            paths: self.paths,
        }
    }

    /// The checkout's file `file` is, none for a file outside the checkout.
    fn file(&mut self, file: &Arc<SourceFile>) -> Option<RepoPath> {
        let key = Arc::as_ptr(file) as usize;
        if let Some(found) = self.file_index.get(&key) {
            return found.clone();
        }
        let found = match &file.name {
            FileName::Real(real) => {
                let (dir, name) = real.embeddable_name(RemapPathScopeComponents::DIAGNOSTICS);
                let full = dir.join(name);
                full.strip_prefix(&self.root)
                    .ok()
                    .and_then(|rel| Spelt::<RepoPath>::of_os(rel.as_os_str()).ok())
            }
            _ => None,
        };
        self.file_index.insert(key, found.clone());
        found
    }

    /// The place `span` starts in the checkout: the span itself when its file is in the checkout, else the first macro call it came from that is.
    pub(crate) fn place(&mut self, span: Span) -> Option<Pos> {
        let mut span = span;
        loop {
            let source_map = self.tcx.sess.source_map();
            let loc = source_map.lookup_char_pos(span.lo());
            if let Some(file) = self.file(&loc.file) {
                let line = NonZeroU32::new(u32::try_from(loc.line).unwrap_or(u32::MAX))
                    .unwrap_or(NonZeroU32::MIN);
                let col =
                    NonZeroU32::MIN.saturating_add(u32::try_from(loc.col.0).unwrap_or(u32::MAX));
                return Some(Pos { file, line, col });
            }
            if !span.from_expansion() {
                return None;
            }
            span = span.parent_callsite()?;
        }
    }

    /// Whether `krate`'s sources are in the checkout.
    pub(crate) fn is_repository(&mut self, krate: CrateNum) -> bool {
        if let Some(found) = self.repository.get(&krate) {
            return *found;
        }
        let span = self.tcx.def_span(krate.as_def_id());
        let file = self.tcx.sess.source_map().lookup_source_file(span.lo());
        let found = self.file(&file).is_some();
        self.repository.insert(krate, found);
        found
    }

    /// `def_id` as the facts name it: a repository item by its crate, path and name's place, any other by its crate and path.
    pub(crate) fn item(&mut self, def_id: DefId) -> ItemRef {
        let def_id = self.named(def_id);
        // rustc names every crate, so its name is never empty.
        let krate = (self.tcx.crate_name(def_id.krate).as_str().parse())
            .unwrap_or(fair_base::fixed!(CrateName, "unnamed"));
        let path = self.path(def_id);
        if self.is_repository(def_id.krate) {
            let span = self
                .tcx
                .def_ident_span(def_id)
                .unwrap_or_else(|| self.tcx.def_span(def_id));
            if let Some(at) = self.place(span) {
                return ItemRef::Repository { krate, path, at };
            }
        }
        ItemRef::External { krate, path }
    }

    /// The item a constructor makes, which a name of the constructor names.
    pub(crate) fn named(&self, def_id: DefId) -> DefId {
        match self.tcx.def_kind(def_id) {
            DefKind::Ctor(..) => self.tcx.parent(def_id),
            _ => def_id,
        }
    }

    /// `def_id`'s path in its crate as the compiler defines it, with no re-export: each segment, an impl named by its self type and trait.
    pub(crate) fn path(&self, def_id: DefId) -> DefPath {
        let tcx = self.tcx;
        let mut segments = Vec::new();
        let mut at = def_id;
        loop {
            let key = tcx.def_key(at);
            let disambiguator = key.disambiguated_data.disambiguator;
            let segment = match key.disambiguated_data.data {
                DefPathData::CrateRoot => break,
                DefPathData::Impl => {
                    let self_ty = tcx.type_of(at).skip_binder();
                    let named = self_ty.ty_adt_def().map_or_else(
                        || self_ty.to_string(),
                        |adt| tcx.item_name(adt.did()).to_string(),
                    );
                    match tcx.impl_opt_trait_ref(at) {
                        Some(trait_ref) => format!(
                            "<{named} as {}>",
                            tcx.item_name(trait_ref.skip_binder().def_id)
                        ),
                        None => named,
                    }
                }
                data => match data.get_opt_name() {
                    Some(name) if disambiguator > 0 => format!("{name}#{disambiguator}"),
                    Some(name) => name.to_string(),
                    None => format!("{{{data:?}#{disambiguator}}}"),
                },
            };
            segments.push(Segment::from(segment.as_str()));
            match key.parent {
                Some(parent) => {
                    at = DefId {
                        krate: at.krate,
                        index: parent,
                    };
                }
                None => break,
            }
        }
        segments.into_iter().rev().collect()
    }

    /// How the code at `span` came to be compiled when a macro made it, none for code written in the source.
    pub(crate) fn expansion(span: Span) -> Option<CodeOrigin> {
        if !span.from_expansion() {
            return None;
        }
        let data = span.ctxt().outer_expn_data();
        Some(match data.kind {
            ExpnKind::Macro(MacroKind::Derive, _) => CodeOrigin::Derive,
            ExpnKind::Macro(MacroKind::Attr, _) => CodeOrigin::Attr,
            ExpnKind::Macro(MacroKind::Bang, _) => CodeOrigin::Bang,
            ExpnKind::Desugaring(_) | ExpnKind::AstPass(_) | ExpnKind::Root => {
                CodeOrigin::Desugaring
            }
        })
    }
}
