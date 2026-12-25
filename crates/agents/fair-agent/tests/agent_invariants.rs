//! Integration tests for the `fair-agent` contract, types, and fake runtime.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fair_agent::{
    Access, AgentError, Answered, Backend, ExternalBackend, GitAllowed, GitRead, Hook, HookAnswer,
    Hooked, Invalid, Launch, Launcher, McpTool, Observed, PluginHook, RuntimeWorktree,
    ServingBackend, SessionId, SessionName, SessionState, Sessions, Usage, Worktrees,
};
use fair_base::{BranchName, Fails, Failure, ModelName, NameWord, RepoDir, Tier};
use fair_form::{Format as _, Json};
use fair_os::Disk;

type TestResult = Result<(), Box<dyn Error>>;

fn round_trip_json<T>(value: &T) -> Result<(String, T), Box<dyn Error>>
where
    T: serde::Serialize + serde::de::DeserializeOwned,
{
    let text = Json(value).pretty()?;
    let fair_form::FileOf::Read(Json(decoded)) = Json::<T>::read_by(|sink| {
        sink.take(text.as_bytes());
        Ok::<_, std::convert::Infallible>(true)
    })?
    else {
        return Err("decode json failed".into());
    };
    Ok((text, decoded))
}

#[derive(Debug)]
struct SampleTool(&'static str);

impl McpTool for SampleTool {
    fn word(&self) -> &'static str {
        self.0
    }
}

static TOOL_A: SampleTool = SampleTool("take");
static TOOL_B: SampleTool = SampleTool("status");

#[derive(Debug)]
struct TestWorktrees {
    folder: PathBuf,
}

impl Worktrees for TestWorktrees {
    fn folder(&self) -> &Path {
        &self.folder
    }

    fn branch(&self, name: &SessionName) -> BranchName {
        fair_base::fixed!(BranchName, "test").dashed(name.as_branch())
    }

    fn ignore(&self) -> Option<RepoDir> {
        Some(fair_base::fixed!(RepoDir, ".test-wt"))
    }
}

#[test]
fn session_id_and_name_validation_and_serde() -> TestResult {
    let id: SessionId = "abc-123_XYZ".parse()?;
    assert_eq!(id.as_str(), "abc-123_XYZ");
    let (json, back) = round_trip_json(&id)?;
    assert_eq!(json, "\"abc-123_XYZ\"");
    assert_eq!(back, id);

    // Path traversal, separators, whitespace, and control chars must all fail.
    for bad in [
        "",
        " ",
        "a b",
        "a\tb",
        "a\nb",
        ".",
        "..",
        "../secret",
        "a/b",
        "a\\b",
        "a\0b",
        "a\x1fb",
    ] {
        assert!(
            bad.parse::<SessionId>().is_err(),
            "SessionId should reject {bad:?}"
        );
    }

    let name: SessionName = "fair-0a1b2c3d-t1".parse()?;
    assert_eq!(name.as_str(), "fair-0a1b2c3d-t1");
    assert_eq!(name.as_branch().as_str(), "fair-0a1b2c3d-t1");
    let from_word = SessionName::from(fair_base::fixed!(NameWord, "worker-one"));
    assert_eq!(from_word.as_str(), "worker-one");
    let (_, back_name) = round_trip_json(&name)?;
    assert_eq!(back_name, name);

    for bad in ["", ".", "..", "a/b", "a\\b", "a b", "bad..name", "-leading"] {
        assert!(
            bad.parse::<SessionName>().is_err(),
            "SessionName should reject {bad:?}"
        );
    }
    Ok(())
}

#[test]
fn access_git_read_and_launch_invariants() -> TestResult {
    assert!(Access::EditsWorktree.writes());
    assert!(Access::EditsWorktree.git());
    assert!(Access::EditsWorktree.worktree());
    assert!(Access::EditsWorktree.hears());
    assert!(!Access::EditsWorktree.confined());

    assert!(!Access::ReadsWorktree.writes());
    assert!(Access::ReadsWorktree.git());
    assert!(Access::ReadsWorktree.worktree());
    assert!(Access::ReadsWorktree.hears());
    assert!(!Access::ReadsWorktree.confined());

    assert!(Access::EditsCheckout.writes());
    assert!(!Access::EditsCheckout.git());
    assert!(!Access::EditsCheckout.worktree());
    assert!(Access::EditsCheckout.hears());
    assert!(!Access::EditsCheckout.confined());

    assert!(!Access::ReadsCheckout.writes());
    assert!(Access::ReadsCheckout.git());
    assert!(!Access::ReadsCheckout.worktree());
    assert!(!Access::ReadsCheckout.hears());
    assert!(Access::ReadsCheckout.confined());

    let words: Vec<&str> = GitRead::all().iter().map(|g| g.word()).collect();
    assert_eq!(
        words,
        vec!["log", "show", "diff", "blame", "ls-tree", "merge-base"]
    );
    let output_flags: Vec<(&str, bool)> = GitRead::all()
        .iter()
        .map(|g| (g.word(), g.writes_output()))
        .collect();
    assert_eq!(
        output_flags,
        vec![
            ("log", true),
            ("show", true),
            ("diff", true),
            ("blame", false),
            ("ls-tree", false),
            ("merge-base", false),
        ]
    );
    assert_eq!(
        GitAllowed.to_string(),
        "You may run only read-only git, `git log`, `git show`, `git diff`, `git blame`, `git ls-tree`, `git merge-base`."
    );

    let name: SessionName = "fair-job-t1".parse()?;
    let model: ModelName = "sonnet".parse()?;
    let launch = Launch::new(
        name.clone(),
        Access::ReadsCheckout,
        vec![&TOOL_A, &TOOL_B],
        Some(PathBuf::from("/tmp/reads")),
        Some(model.clone()),
    );
    assert_eq!(launch.name(), &name);
    assert_eq!(launch.access(), Access::ReadsCheckout);
    assert_eq!(launch.tools().len(), 2);
    assert_eq!(launch.tools()[0].word(), "take");
    assert_eq!(launch.tools()[1].word(), "status");
    assert_eq!(launch.reads(), Some(Path::new("/tmp/reads")));
    assert_eq!(launch.model(), Some(&model));
    assert_eq!(launch.prompt(), "Follow your session start instructions.");
    Ok(())
}

#[test]
fn plugin_hooks_session_state_and_error_classification() -> TestResult {
    let stop: PluginHook = "stop".parse()?;
    let start: PluginHook = "session-start".parse()?;
    let resume: PluginHook = "resume".parse()?;
    let end: PluginHook = "session-end".parse()?;
    assert_eq!(stop.to_string(), "stop");
    assert_eq!(start.to_string(), "session-start");
    assert_eq!(resume.to_string(), "resume");
    assert_eq!(end.to_string(), "session-end");
    assert!("unknown".parse::<PluginHook>().is_err());

    assert_eq!(stop.reports(false), Hook::TurnEnds);
    assert_eq!(start.reports(true), Hook::Started);
    assert_eq!(resume.reports(false), Hook::Resumed);
    assert_eq!(end.reports(false), Hook::Ended { replaced: false });
    assert_eq!(end.reports(true), Hook::Ended { replaced: true });

    let hooked = Hooked {
        session: "s1".parse()?,
        hook: Hook::TurnEnds,
    };
    assert_eq!(hooked.hook, Hook::TurnEnds);
    let _answers = [
        HookAnswer::KeepTurn("go".to_owned()),
        HookAnswer::Note("note".to_owned()),
        HookAnswer::Context("ctx".to_owned()),
        HookAnswer::Prompt("prompt".to_owned()),
    ];
    let answered = Answered::default();
    assert_eq!(answered.code, 0);
    assert_eq!(answered.out, "");
    assert_eq!(answered.err, "");

    assert!(!SessionState::Working.ended() && !SessionState::Working.waiting());
    assert!(!SessionState::Idle.ended() && SessionState::Idle.waiting());
    assert!(!SessionState::Blocked.ended() && SessionState::Blocked.waiting());
    assert!(SessionState::Failed.ended() && !SessionState::Failed.waiting());
    assert!(SessionState::Stopped.ended() && !SessionState::Stopped.waiting());

    for (state, text) in [
        (SessionState::Working, "\"working\""),
        (SessionState::Idle, "\"idle\""),
        (SessionState::Blocked, "\"blocked\""),
        (SessionState::Failed, "\"failed\""),
        (SessionState::Stopped, "\"stopped\""),
    ] {
        let (encoded, decoded) = round_trip_json(&state)?;
        assert_eq!(encoded, text);
        assert_eq!(decoded, state);
    }

    let usage = Usage {
        input: 100,
        output: 25,
        context: 40,
    };
    let (_, decoded_usage) = round_trip_json(&usage)?;
    assert_eq!(decoded_usage, usage);

    let id: SessionId = "s-missing".parse()?;
    let name: SessionName = "fair-job-t1".parse()?;
    let not_found = AgentError::not_found(id);
    assert_eq!(not_found.failure(), Failure::NOT_FOUND);
    assert!(!not_found.is_unrecorded());
    assert!(not_found.to_string().contains("s-missing"));

    let invalid = AgentError::invalid(Invalid::Hook(fair_base::said!("bad json")));
    assert_eq!(invalid.failure(), Failure::INVALID);
    assert!(!invalid.is_unrecorded());
    assert!(invalid.to_string().contains("bad json"));

    let setup = AgentError::setup(fair_base::said!("missing plugin"));
    assert_eq!(setup.failure(), Failure::CONFIG);
    assert!(!setup.is_unrecorded());
    assert!(setup.to_string().contains("missing plugin"));

    let Err(disk_err) = Disk::list(Path::new("/dev/null")) else {
        return Err("expected Disk::list on file path to fail".into());
    };
    let os_err = AgentError::from(disk_err);
    assert_eq!(os_err.failure(), Failure::IO);
    assert!(!os_err.is_unrecorded());

    let ran = AgentError::ran(fair_base::said!("exit 1"));
    assert_eq!(ran.failure(), Failure::PROCESS);
    assert!(!ran.is_unrecorded());
    assert!(ran.to_string().contains("exit 1"));

    let runtime = AgentError::runtime(fair_base::said!("unexpected"));
    assert_eq!(runtime.failure(), Failure::PROCESS);
    assert!(!runtime.is_unrecorded());
    assert!(runtime.to_string().contains("unexpected"));

    let unrecorded = AgentError::unrecorded(name, fair_base::said!("timed out"));
    assert_eq!(unrecorded.failure(), Failure::PROCESS);
    assert!(unrecorded.is_unrecorded());
    assert!(unrecorded.to_string().contains("fair-job-t1"));
    Ok(())
}

#[test]
fn sessions_workplace_and_serving_backend() -> TestResult {
    let wt_sessions = Sessions::own(Some(Arc::new(TestWorktrees {
        folder: PathBuf::from("/repo/.test-wt/worktrees"),
    })));
    assert_eq!(
        wt_sessions.ignore(),
        Some(fair_base::fixed!(RepoDir, ".test-wt"))
    );

    let caller_sessions = Sessions::own(None);
    assert_eq!(caller_sessions.ignore(), None);

    let name: SessionName = "fair-job-t1".parse()?;

    let place = wt_sessions.place(&name, Access::EditsWorktree);
    let resolved: Option<Result<RuntimeWorktree, ()>> =
        place.resolve_worktree(false, |wt| Ok(wt.clone()), || Err(()));
    let Some(Ok(wt)) = resolved else {
        return Err("expected runtime worktree".into());
    };
    assert_eq!(wt.dir(), Path::new("/repo/.test-wt/worktrees/fair-job-t1"));
    assert_eq!(wt.branch().as_str(), "test-fair-job-t1");

    let unmade = caller_sessions.place(&name, Access::ReadsWorktree);
    assert_eq!(
        unmade.resolve_worktree(false, |_| "rt", || "caller"),
        Some("caller")
    );

    let checkout = wt_sessions.place(&name, Access::EditsCheckout);
    assert_eq!(
        checkout.resolve_worktree(false, |_| "rt", || "caller"),
        None
    );
    assert_eq!(
        checkout.resolve_worktree(true, |_| "rt", || "caller"),
        Some("caller")
    );

    let serving = ServingBackend;
    assert_eq!(serving.sessions().ignore(), None);
    assert_eq!(serving.model(Tier::LIGHT), None);
    assert_eq!(serving.observe()?, Vec::<Observed>::new());
    assert_eq!(serving.usage(&ServingBackend::session()), None);
    let launch = Launch::new(name, Access::EditsWorktree, Vec::new(), None, None);
    let launcher: &dyn Launcher = &serving;
    let id = launcher.placing(&launch).start(PathBuf::from("/repo"))?;
    assert_eq!(id, ServingBackend::session());
    assert_eq!(id.as_str(), "serving-0");
    serving.wake(&id)?;
    serving.park(&id)?;
    serving.retire(&id)?;
    serving.remove(&id)?;

    // Neither runtime wakes or parks a session it did not make the id of.
    let external = ExternalBackend;
    external.wake(&ExternalBackend::session(31))?;
    external.park(&ExternalBackend::session(31))?;
    for other in ["3f2a9c", "ext-", "ext-zz", "ext-01f"] {
        let other: SessionId = other.parse()?;
        for backend in [&serving as &dyn Backend, &external] {
            assert_eq!(
                backend.wake(&other).unwrap_err().failure(),
                Failure::NOT_FOUND
            );
            assert_eq!(
                backend.park(&other).unwrap_err().failure(),
                Failure::NOT_FOUND
            );
            backend.retire(&other)?;
        }
    }
    serving.forget(Path::new("/repo"))?;
    Ok(())
}

#[cfg(feature = "fake")]
#[test]
fn fake_backend_behavior() -> TestResult {
    use fair_agent::{Backends, Fake, Location};

    let fake = Fake::new();
    let launcher = fake.launcher(Path::new("/main"))?;
    let backend = fake.backend(Path::new("/main"));

    assert_eq!(
        backend.sessions().ignore(),
        Some(fair_base::fixed!(RepoDir, ".fake"))
    );
    assert!(backend.model(Tier::STANDARD).is_some());

    let wt_name: SessionName = "fair-job-wt".parse()?;
    let co_name: SessionName = "fair-job-co".parse()?;
    let wt_launch = Launch::new(
        wt_name.clone(),
        Access::EditsWorktree,
        Vec::new(),
        None,
        None,
    );
    let co_launch = Launch::new(
        co_name.clone(),
        Access::EditsCheckout,
        Vec::new(),
        None,
        None,
    );

    let wt_placing = launcher.placing(&wt_launch);
    assert_eq!(
        wt_placing
            .place()
            .resolve_worktree(false, |_| true, || false),
        Some(true)
    );
    let wt_id = wt_placing.start(PathBuf::from("/main"))?;

    let co_placing = launcher.placing(&co_launch);
    assert!(
        co_placing
            .place()
            .resolve_worktree(false, |_| true, || false)
            .is_none()
    );
    let co_id = co_placing.start(PathBuf::from("/main"))?;

    assert_eq!(fake.launched().len(), 2);
    assert_eq!(fake.launched_as(Access::EditsWorktree).len(), 1);
    assert_eq!(fake.launched_as(Access::EditsCheckout).len(), 1);

    let observed = backend.observe()?;
    assert_eq!(
        observed,
        vec![
            Observed {
                id: wt_id.clone(),
                location: Location::Inside(wt_name.clone()),
                state: SessionState::Working,
                usage: None,
                limit: None,
            },
            Observed {
                id: co_id.clone(),
                location: Location::Outside(Some(co_name.clone())),
                state: SessionState::Working,
                usage: None,
                limit: None,
            },
        ]
    );

    backend.park(&wt_id)?;
    let after_park = backend.observe()?;
    assert_eq!(after_park[0].state, SessionState::Stopped);
    assert_eq!(
        after_park[0].location,
        Location::Outside(Some(wt_name.clone()))
    );

    backend.wake(&wt_id)?;
    assert_eq!(fake.resumed(), vec![wt_id.clone()]);
    assert_eq!(fake.woken(), vec![wt_id.clone()]);

    fake.set_state(&wt_id, SessionState::Failed);
    backend.wake(&wt_id)?;
    assert_eq!(fake.resumed(), vec![wt_id.clone(), wt_id.clone()]);

    let unknown: SessionId = "unknown-id".parse()?;
    backend.retire(&unknown)?;
    backend.retire(&co_id)?;
    backend.remove(&co_id)?;
    assert_eq!(fake.removed(), vec![co_id.clone()]);
    let Err(err) = backend.wake(&co_id) else {
        return Err("expected removed session wake to fail".into());
    };
    assert_eq!(err.failure(), Failure::NOT_FOUND);

    fake.lose(&wt_id);
    let Err(err) = backend.park(&wt_id) else {
        return Err("expected lost session park to fail".into());
    };
    assert_eq!(err.failure(), Failure::NOT_FOUND);

    backend.forget(Path::new("/main/checkout"))?;
    assert_eq!(fake.forgotten(), vec![PathBuf::from("/main/checkout")]);
    Ok(())
}

#[cfg(feature = "fake")]
#[test]
fn fake_caller_worktrees_places_and_observes_outside() -> TestResult {
    use fair_agent::{Backends, Fake, Location};

    let wt_name: SessionName = "fair-job-wt".parse()?;
    let wt_launch = Launch::new(
        wt_name.clone(),
        Access::EditsWorktree,
        Vec::new(),
        None,
        None,
    );
    let caller_fake = Fake::new().in_caller_worktrees();
    assert_eq!(caller_fake.sessions().ignore(), None);
    let caller_launcher = caller_fake.launcher(Path::new("/main"))?;
    let caller_placing = caller_launcher.placing(&wt_launch);
    assert_eq!(
        caller_placing
            .place()
            .resolve_worktree(false, |_| "rt", || "caller"),
        Some("caller")
    );
    let caller_id = caller_placing.start(PathBuf::from("/main/wt"))?;
    let caller_seen = caller_fake.backend(Path::new("/main")).observe()?;
    assert_eq!(
        caller_seen,
        vec![Observed {
            id: caller_id,
            location: Location::Outside(Some(wt_name)),
            state: SessionState::Working,
            usage: None,
            limit: None,
        }]
    );
    Ok(())
}

#[cfg(feature = "fake")]
#[test]
fn fake_session_behavior() -> TestResult {
    use fair_agent::{FakeSession, SessionSide};

    let wt_id: SessionId = "fake-1".parse()?;
    let wt_name: SessionName = "fair-job-wt".parse()?;
    let session_side = FakeSession::new(Some(wt_id.clone()), Some(wt_name.clone())).replaced(true);
    assert_eq!(session_side.session(), Some(wt_id.clone()));
    assert_eq!(session_side.name(), Some(wt_name));
    let reported = session_side.report("session-end".parse()?)?;
    assert_eq!(
        reported,
        Hooked {
            session: wt_id,
            hook: Hook::Ended { replaced: true },
        }
    );
    session_side.deliver("line one")?;
    assert_eq!(session_side.delivered(), vec!["line one".to_owned()]);
    assert_ne!(
        session_side
            .answered(Some(HookAnswer::Note("hi".to_owned())))
            .out,
        ""
    );

    let missing_id_side = FakeSession::new(None, None);
    let Err(err) = missing_id_side.report("stop".parse()?) else {
        return Err("expected missing session id to fail".into());
    };
    assert_eq!(err.failure(), Failure::INVALID);
    Ok(())
}

#[cfg(feature = "fake")]
#[test]
fn downstream_surface_contracts() -> TestResult {
    use fair_agent::{Backend as _, Fake, GitAllowed, PluginHook};

    let fake = Fake::new();
    let bound = fake.at(Path::new("/repo"));
    let _ = bound.observe()?;
    let launched: Vec<(SessionId, fair_agent::Launch, fair_agent::Workdir)> = fake.launched();
    assert!(launched.is_empty());

    let plain = fair_base::Plainly(&GitAllowed).to_string();
    assert_ne!(plain, "");

    let answered = fair_agent::Answered {
        out: String::new(),
        err: String::new(),
        code: 0u8,
    };
    assert_eq!(
        std::process::ExitCode::from(answered.code),
        std::process::ExitCode::SUCCESS
    );
    assert_eq!(PluginHook::SESSION_START.to_string(), "session-start");
    assert_eq!(PluginHook::SESSION_END.to_string(), "session-end");
    Ok(())
}
