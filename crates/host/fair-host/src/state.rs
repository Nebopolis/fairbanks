//! The host's runtime state under the project's runtime folder, which stays
//! on this machine: its JSON files and logs, each written and read through
//! `fair-os`.

use std::path::{Path, PathBuf};

use fair_base::RuntimeDir;

/// An entry the host keeps inside a checkout's runtime folder (`.fairbanks/`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RuntimeEntry {
    /// The host's event log (`events.jsonl`).
    Events,
    /// The host's saved state (`state.jsonl`).
    State,
    /// The folder of parked hostless turn notes (`hostless`).
    Hostless,
    /// The folder where a tooled finish resolves design merge conflicts (`design-merge`).
    DesignMerge,
    /// The folder holding host-made worker checkouts (`clones`).
    Clones,
    /// The saved state of a pair a start set aside.
    StateAside(Aside),
    /// The event log of a pair a start set aside.
    EventsAside(Aside),
}

/// A saved state and its event log a start set aside together, since the state names the log's events by number: `state.v<version>.jsonl` and `events.v<version>.jsonl`, or with `.<k>` before `.jsonl` when that name is taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Aside {
    /// The version the state file's first line names, 0 when it names none.
    version: u32,
    /// Which of the pairs of that version, none for the first.
    k: Option<u32>,
}

impl Aside {
    /// Where the state went.
    pub(crate) fn state(self) -> RuntimeEntry {
        RuntimeEntry::StateAside(self)
    }

    /// Where the event log went.
    pub(crate) fn events(self) -> RuntimeEntry {
        RuntimeEntry::EventsAside(self)
    }

    /// `<stem>.v<version>.jsonl`, or `<stem>.v<version>.<k>.jsonl` for a later pair of that version.
    fn name(self, stem: &str) -> String {
        let version = self.version.to_string();
        match self.k {
            None => [stem, ".v", &version, ".jsonl"].concat(),
            Some(k) => [stem, ".v", &version, ".", &k.to_string(), ".jsonl"].concat(),
        }
    }
}

impl RuntimeEntry {
    /// Its file or folder name inside `.fairbanks/`.
    pub(crate) fn name(self) -> String {
        match self {
            RuntimeEntry::Events => "events.jsonl".to_owned(),
            RuntimeEntry::State => "state.jsonl".to_owned(),
            RuntimeEntry::Hostless => "hostless".to_owned(),
            RuntimeEntry::DesignMerge => "design-merge".to_owned(),
            RuntimeEntry::Clones => "clones".to_owned(),
            RuntimeEntry::StateAside(aside) => aside.name("state"),
            RuntimeEntry::EventsAside(aside) => aside.name("events"),
        }
    }
}

/// The runtime directory of one project.
#[derive(Clone, Debug)]
pub(crate) struct Runtime {
    dir: RuntimeDir,
}

impl Runtime {
    /// The runtime directory under `root`, which the claim on the checkout made.
    pub(crate) fn open(root: &Path) -> Self {
        Self {
            dir: RuntimeDir::of(root),
        }
    }

    /// The path of a typed entry in the runtime directory.
    pub(crate) fn entry(&self, entry: RuntimeEntry) -> PathBuf {
        self.dir.path().join(entry.name())
    }

    /// The names a state file whose first line names `version` is set aside under, with its log: the first pair whose two names are free.
    pub(crate) fn aside(&self, version: u32) -> Aside {
        let taken = |aside: Aside| {
            fair_os::Disk::exists(&self.entry(aside.state()))
                || fair_os::Disk::exists(&self.entry(aside.events()))
        };
        let mut aside = Aside { version, k: None };
        let mut k = 0;
        while taken(aside) {
            k += 1;
            aside = Aside {
                version,
                k: Some(k),
            };
        }
        aside
    }
}
