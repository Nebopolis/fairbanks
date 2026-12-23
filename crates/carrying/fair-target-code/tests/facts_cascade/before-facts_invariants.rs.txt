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
    match NonZeroU32::new(n) {
        Some(v) => v,
        None => panic!("non-zero test coordinate"),
    }
}

fn sample_pos(line: u32, col: u32) -> Pos {
    Pos {
        file: fair_base::fixed!(RepoPath, "src/lib.rs"),
        line: nz(line),
        col: nz(col),
    }
}

fn sample_repo_item() -> ItemRef {
    ItemRef::Repository {
        krate: fair_base::fixed!(CrateName, "fair_facts"),
        path: DefPath::from("alpha::beta"),
        at: sample_pos(12, 5),
    }
}

fn sample_ext_item(path: &str) -> ItemRef {
    ItemRef::External {
        krate: fair_base::fixed!(CrateName, "std"),
        path: DefPath::from(path),
    }
}

#[test]
fn def_path_and_item_ref_display_and_accessors() {
    let empty = DefPath::from("");
    assert_eq!(empty.to_string(), "");

    let built: DefPath = ["a", "b", "c"].into_iter().map(Segment::from).collect();
    assert!(built == DefPath::from("a::b::c"));
    assert_eq!(built.to_string(), "a::b::c");

    let repo = sample_repo_item();
    assert!(repo.is_repository());
    assert!(repo.at() == Some(&sample_pos(12, 5)));
    assert_eq!(repo.krate().to_string(), "fair_facts");
    assert_eq!(repo.to_string(), "fair_facts::alpha::beta");

    let ext_root = sample_ext_item("");
    assert!(!ext_root.is_repository());
    assert!(ext_root.at().is_none());
    assert_eq!(ext_root.to_string(), "std");

    let ext_nested = sample_ext_item("vec::Vec");
    assert_eq!(ext_nested.to_string(), "std::vec::Vec");
}

#[test]
fn code_origin_predicates_satisfy_partition_and_implications() {
    let all = [
        CodeOrigin::Source,
        CodeOrigin::MacroInput,
        CodeOrigin::Derive,
        CodeOrigin::Bang,
        CodeOrigin::Attr,
        CodeOrigin::Desugaring,
    ];
    for origin in all {
        assert_eq!(origin.is_written(), !origin.is_generated());
        if origin.is_source() {
            assert!(origin.is_in_source());
            assert!(origin.is_written());
        }
        if origin.is_in_source() {
            assert!(origin.is_written());
        }
    }
    assert!(CodeOrigin::Source.is_source());
    assert!(!CodeOrigin::MacroInput.is_source());
    assert!(CodeOrigin::MacroInput.is_in_source());
    assert!(CodeOrigin::Bang.is_written());
    assert!(CodeOrigin::Desugaring.is_written());
    assert!(CodeOrigin::Derive.is_generated());
    assert!(CodeOrigin::Attr.is_generated());
}

#[test]
fn call_paths_followed_and_accepts_helper_laws() {
    let all = [
        CallPaths::Passed,
        CallPaths::Sometimes,
        CallPaths::UnlessReturned,
        CallPaths::Always,
    ];
    assert!(CallPaths::Passed < CallPaths::Sometimes);
    assert!(CallPaths::Sometimes < CallPaths::UnlessReturned);
    assert!(CallPaths::UnlessReturned < CallPaths::Always);

    assert!(CallPaths::Always.is_always());
    assert!(CallPaths::UnlessReturned.is_unless_returned());
    assert!(CallPaths::Passed.is_passed());
    assert!(!CallPaths::Sometimes.is_always());
    assert!(!CallPaths::Sometimes.is_unless_returned());
    assert!(!CallPaths::Sometimes.is_passed());

    for outer in all {
        for inner in all {
            for tried in [false, true] {
                let res = outer.followed(tried, inner);
                assert!(res <= outer);
                assert!(res <= inner);
                if inner == CallPaths::UnlessReturned && !tried {
                    assert!(res <= CallPaths::Sometimes);
                }
                if matches!(outer, CallPaths::Always | CallPaths::UnlessReturned) {
                    assert_eq!(outer.accepts_helper(inner, tried), res == outer);
                } else {
                    assert!(outer.accepts_helper(inner, tried));
                }
            }
        }
    }
}

#[test]
fn arg_place_and_call_fact_receiver_and_inputs() {
    let p0 = ParamPath {
        param: 0,
        fields: vec![
            FieldStep::Named(Segment::from("inner")),
            FieldStep::Tuple(1),
        ],
    };
    let p1 = ParamPath {
        param: 1,
        fields: Vec::new(),
    };
    assert_eq!(ParamPath::MAX_DEPTH, 4);

    let exact = ArgPlace::Exact(p0.clone());
    assert!(exact.path() == &p0);
    assert!(exact.exact() == Some(&p0));

    let within = ArgPlace::Within(p1.clone());
    assert!(within.path() == &p1);
    assert!(within.exact().is_none());

    let method_call = CallFact {
        to: sample_repo_item(),
        trait_item: None,
        paths: CallPaths::Always,
        callee_paths: CallPaths::Always,
        tried: false,
        takes_self: true,
        args: vec![
            Some(ArgFrom {
                place: exact,
                lent_mut: true,
            }),
            Some(ArgFrom {
                place: within,
                lent_mut: false,
            }),
        ],
    };
    assert!(method_call.receiver().map(|r| r.place.path()) == Some(&p0));
    assert_eq!(method_call.inputs().len(), 1);

    let empty_self_call = CallFact {
        to: sample_repo_item(),
        trait_item: None,
        paths: CallPaths::Sometimes,
        callee_paths: CallPaths::Sometimes,
        tried: false,
        takes_self: true,
        args: Vec::new(),
    };
    assert!(empty_self_call.receiver().is_none());
    assert!(empty_self_call.inputs().is_empty());

    let free_call = CallFact {
        to: sample_repo_item(),
        trait_item: None,
        paths: CallPaths::Passed,
        callee_paths: CallPaths::Passed,
        tried: false,
        takes_self: false,
        args: vec![None],
    };
    assert!(free_call.receiver().is_none());
    assert_eq!(free_call.inputs().len(), 1);
}

#[test]
fn lift_index_round_trips_full_payload_and_rejects_bad_headers() {
    let repo = sample_repo_item();
    let ext = sample_ext_item("clone::Clone");
    let idx = LiftIndex {
        compiles: vec![LiftCompile {
            compile: Compile::Prod,
            names: vec![NameUse {
                to: repo.clone(),
                trait_item: Some(ext.clone()),
                at: sample_pos(10, 3),
                origin: CodeOrigin::Source,
            }],
            implements: vec![Implements {
                trait_item: ext.clone(),
                at: sample_pos(20, 4),
                origin: CodeOrigin::Source,
            }],
            impls: vec![TraitImpl {
                at: sample_pos(19, 1),
                of_trait: ext.clone(),
                origin: CodeOrigin::Source,
            }],
            bodies: vec![FnBody {
                owner: repo.clone(),
                calls: vec![CallFact {
                    to: repo.clone(),
                    trait_item: None,
                    paths: CallPaths::UnlessReturned,
                    callee_paths: CallPaths::Always,
                    tried: true,
                    takes_self: true,
                    args: vec![Some(ArgFrom {
                        place: ArgPlace::Exact(ParamPath {
                            param: 0,
                            fields: vec![FieldStep::Tuple(0)],
                        }),
                        lent_mut: true,
                    })],
                }],
                blocks: vec![CallBlock {
                    call: Some(0),
                    returns: true,
                    residual: false,
                    next: Vec::new(),
                }],
                writes: vec![ParamPath {
                    param: 0,
                    fields: vec![FieldStep::Named(Segment::from("x"))],
                }],
            }],
            paths: vec![TypePathUse {
                at: sample_pos(5, 10),
                words: vec![Segment::from("Self")],
                to: repo,
            }],
        }],
    };

    let Ok(printed) = Printout::of(&idx) else {
        panic!("prints full LiftIndex");
    };
    let mut bytes = Vec::new();
    assert!(printed.write_to(&mut bytes).is_ok());
    assert!(bytes.len() >= 12);

    let Ok(decoded) = LiftIndex::read_bytes(&bytes) else {
        panic!("decodes full LiftIndex");
    };
    assert_eq!(decoded.compiles.len(), 1);
    let compile = &decoded.compiles[0];
    assert!(compile.compile == Compile::Prod);
    assert_eq!(compile.names.len(), 1);
    assert_eq!(compile.implements.len(), 1);
    assert_eq!(compile.impls.len(), 1);
    assert_eq!(compile.bodies.len(), 1);
    assert_eq!(compile.bodies[0].blocks.len(), 1);
    assert_eq!(compile.paths.len(), 1);

    let truncated = b"FAIRLIFT\x01\x00";
    let Err(err) = LiftIndex::read_bytes(truncated) else {
        panic!("truncated version fails");
    };
    assert!(
        err.to_string().contains("truncated version header"),
        "{err}"
    );

    let mut corrupt = Vec::from(&b"FAIRLIFT"[..]);
    corrupt.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    corrupt.extend_from_slice(&[0xff, 0xff, 0xff]);
    assert!(LiftIndex::read_bytes(&corrupt).is_err());
}
