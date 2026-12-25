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
    todo!()
}

#[derive(Debug)]
struct SampleTool(&'static str);

impl McpTool for SampleTool {
    fn word(&self) -> &'static str {
        todo!()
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
        todo!()
    }

    fn branch(&self, name: &SessionName) -> BranchName {
        todo!()
    }

    fn ignore(&self) -> Option<RepoDir> {
        todo!()
    }
}

#[test]
fn session_id_and_name_validation_and_serde() -> TestResult {
    todo!()
}

#[test]
fn access_git_read_and_launch_invariants() -> TestResult {
    todo!()
}

#[test]
fn plugin_hooks_session_state_and_error_classification() -> TestResult {
    todo!()
}

#[test]
fn sessions_workplace_and_serving_backend() -> TestResult {
    todo!()
}

#[cfg(feature = "fake")]
#[test]
fn fake_backend_behavior() -> TestResult {
    todo!()
}

#[cfg(feature = "fake")]
#[test]
fn fake_caller_worktrees_places_and_observes_outside() -> TestResult {
    todo!()
}

#[cfg(feature = "fake")]
#[test]
fn fake_session_behavior() -> TestResult {
    todo!()
}

#[cfg(feature = "fake")]
#[test]
fn downstream_surface_contracts() -> TestResult {
    todo!()
}
