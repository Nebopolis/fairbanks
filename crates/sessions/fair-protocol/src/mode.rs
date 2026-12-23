//! How a job's host is started: on background workers under a supervisor
//! session, in the session that serves the host through `step`, or driven by
//! an external orchestrator through `poll`, `bind`, and `unbind`. The host
//! side picks the runtime from it, the job's saved state records it, and a
//! restarted plugin starts the host in it again. Whether a worker is the
//! serving session is the runtime's own answer, which the host reads from it.

/// How a job's host is started, as the job's saved state records it.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    fair_base::WordSchema,
    fair_base::Leaf,
)]
#[serde(rename_all = "snake_case")]
pub enum HostMode {
    /// On background workers, which a supervisor session hears and wakes.
    #[default]
    Background,
    /// In the session that serves the host, one task at a time, through `step`.
    InSession,
    /// Driven by an external orchestrator through `poll`, `bind`, and `unbind`.
    External,
}

impl HostMode {
    /// The mode's word, as the state file and a carried server save it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            HostMode::Background => "background",
            HostMode::InSession => "in_session",
            HostMode::External => "external",
        }
    }

    /// The session calls `step` to move the job, so no supervisor session hears its questions, wakes or reviews.
    #[must_use]
    pub const fn serves_step(self) -> bool {
        match self {
            HostMode::Background | HostMode::External => false,
            HostMode::InSession => true,
        }
    }

    /// An external orchestrator binds work slots and drives workers through `poll`, `bind`, and `unbind`.
    #[must_use]
    pub const fn is_external(self) -> bool {
        matches!(self, HostMode::External)
    }
}

impl fair_base::Word for HostMode {
    fn word(&self) -> impl std::fmt::Display + '_ {
        self.name()
    }
}

impl std::str::FromStr for HostMode {
    type Err = fair_base::Unparsed;

    fn from_str(text: &str) -> Result<HostMode, fair_base::Unparsed> {
        match text {
            "background" => Ok(HostMode::Background),
            "in_session" => Ok(HostMode::InSession),
            "external" => Ok(HostMode::External),
            _ => Err(fair_base::Unparsed::new("host mode", text)),
        }
    }
}

/// A person reads where the job ran.
impl std::fmt::Display for HostMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            HostMode::Background => "on background workers",
            HostMode::InSession => "in the session that serves it",
            HostMode::External => "with an external orchestrator",
        })
    }
}
