//! Integration tests covering `fair-code` bug fixes, rustc body analysis, shared caching,
//! manifest glob/workspace/dependency editing, and structural shape invariants.

#![allow(clippy::unwrap_used, reason = "integration tests assert loudly")]

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;
use std::sync::Arc;

use fair_base::{BlobId, CrateName, DirName, Files, RepoDir, RepoPath, Sink, Unreadable};
use fair_code::{
    Blobs, CodeBodies, CodeFiles, CodeLanguage, CodeType, InPackage, ItemKey, ItemShape, Manifest,
    ManifestText, Outside, ReadFiles, Scip, every_build_dir,
};
use fair_facts::{
    ArgFrom, ArgPlace, CallBlock, CallFact, CallPaths, Compile, DefPath, FieldStep, FnBody,
    ItemRef, LiftCompile, LiftIndex, ParamPath, Pos, Segment,
};
use fair_form::{Fault, Format, Print, Printout, Raw};

struct PlainText(String);

impl Format for PlainText {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<PlainText, Fault> {
        todo!()
    }
}

fn printed_text(value: &impl Print) -> String {
    todo!()
}

fn rp(text: &str) -> RepoPath {
    todo!()
}

fn rd(text: &str) -> RepoDir {
    todo!()
}

fn cn(text: &str) -> CrateName {
    todo!()
}

fn nz(n: u32) -> NonZeroU32 {
    todo!()
}

/// Deterministic in-memory `Files` + `Blobs` fixture keyed by content hash.
struct MemBlobs {
    files: BTreeMap<RepoPath, Vec<u8>>,
}

impl MemBlobs {
    fn from_texts(entries: &[(&str, &str)]) -> Arc<MemBlobs> {
        todo!()
    }

    fn blob_of(bytes: &[u8]) -> BlobId {
        todo!()
    }
}

impl Files for MemBlobs {
    fn open(&self, at: &RepoPath, into: &mut Sink<'_>) -> Result<bool, Unreadable> {
        todo!()
    }

    fn paths(&self, dir: &RepoDir) -> Result<Vec<RepoPath>, Unreadable> {
        todo!()
    }

    fn is_file(&self, at: &RepoPath) -> Result<bool, Unreadable> {
        todo!()
    }

    fn is_dir(&self, dir: &RepoDir) -> Result<bool, Unreadable> {
        todo!()
    }
}

impl Blobs for MemBlobs {
    fn blob(&self, path: &RepoPath) -> Result<Option<BlobId>, Unreadable> {
        todo!()
    }
}

fn sample_lift(lib: &RepoPath) -> LiftIndex {
    todo!()
}

#[test]
fn conditional_fields_keep_their_declared_visibility() {
    todo!()
}

#[test]
fn a_slice_of_arrays_keeps_the_element_path_and_distinguishes_the_lengths() {
    todo!()
}

#[test]
fn borrowing_fields_requires_a_struct_with_known_alignment() {
    todo!()
}

#[test]
fn generic_declarations_include_defaults_and_lifetimes() {
    todo!()
}

#[test]
fn type_arguments_alone_cannot_prove_a_const_or_lifetime_specialization() {
    todo!()
}

#[test]
fn compiled_bodies_writes_unbodied_trait_method_and_closed_mut_propagation() {
    todo!()
}

#[test]
fn conflicting_inherent_methods_have_no_owner() {
    todo!()
}

#[test]
fn manifest_glob_literal_separator_non_virtual_workspace_and_set_path_deps() {
    todo!()
}

#[test]
fn raw_identifier_trait_members_referring_items_dedup_fn_bounds_and_empty_inline_mod() {
    todo!()
}

#[test]
fn shared_read_files_cache_reuses_blobs_prunes_and_tracks_in_package() {
    todo!()
}
