//! Integration tests for `fair-facts` domain types, algebraic laws, and wire format.

use std::num::NonZeroU32;

use fair_base::{CrateName, RepoPath};
use fair_facts::{
    ArgFrom, ArgPlace, CallBlock, CallFact, CallPaths, CodeOrigin, Compile, DefPath,
    FORMAT_VERSION, FieldStep, FnBody, Implements, ItemRef, LiftCompile, LiftIndex, NameUse,
    ParamPath, Pos, Segment, TraitImpl, TypePathUse,
};
use fair_form::{Format as _, Printout};

fn nz(n: u32) -> NonZeroU32 {
    todo!()
}

fn sample_pos(line: u32, col: u32) -> Pos {
    todo!()
}

fn sample_repo_item() -> ItemRef {
    todo!()
}

fn sample_ext_item(path: &str) -> ItemRef {
    todo!()
}

#[test]
fn def_path_and_item_ref_display_and_accessors() {
    todo!()
}

#[test]
fn code_origin_predicates_satisfy_partition_and_implications() {
    todo!()
}

#[test]
fn call_paths_followed_and_accepts_helper_laws() {
    todo!()
}

#[test]
fn arg_place_and_call_fact_receiver_and_inputs() {
    todo!()
}

#[test]
fn lift_index_round_trips_full_payload_and_rejects_bad_headers() {
    todo!()
}
