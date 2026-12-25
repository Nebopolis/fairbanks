//! What the settle of each story did, as a trace of the design's machine `hosting.changes.settle_moves`: written where `FAIR_TRACES` names a folder, and kept nowhere else.

use std::io::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use fair_project::ViewCommit;

use crate::Carrying;
use crate::job::BuildOf;
use crate::slot::{Came, Settling};

/// A host's settle as the design names it, with what tells one event of it from another.
#[derive(Clone, PartialEq, Eq)]
struct Stands {
    state: &'static str,
    /// The fields the code holds in that state, as JSON.
    fields: String,
    tip: Option<ViewCommit>,
    /// Whether the settle's evidence waits to land.
    evidence: bool,
    /// How many of the settle's outputs and rows wait for a person.
    open: usize,
}

impl Stands {
    fn of(carrying: &Carrying) -> Stands {
        let work = &carrying.state.work;
        let tip = (*carrying.state.tip).clone();
        // A settle of another commit says nothing of the tip.
        let (state, fields) = match &work.settle {
            Settling::Checking { tip: at, heard, .. } if tip.as_ref() == Some(at) => {
                let failed = heard.iter().any(|result| !result.outcome().passed());
                let fields = format!(r#""heard":{},"failed":{failed}"#, heard.len());
                ("checking", fields)
            }
            Settling::Settled { at, owing } if tip.as_ref() == Some(at) => {
                ("settled", format!(r#""owing":{owing}"#))
            }
            Settling::Unsettled | Settling::Checking { .. } | Settling::Settled { .. } => {
                ("unsettled", String::new())
            }
        };
        let owed = &carrying.state.lands.owed;
        Stands {
            state,
            fields,
            tip,
            evidence: (owed.iter()).any(|own| matches!(own, BuildOf::SettleChecks { .. })),
            open: work.followed.len()
                + work.departs.len()
                + work.unchanged.len()
                + work.outdated.len(),
        }
    }

    /// Whether `other` is the same settle, whatever else moved.
    fn settles_as(&self, other: &Stands) -> bool {
        (self.state, &self.fields) == (other.state, &other.fields)
    }
}

/// The trace of one job, across the hosts that ran it.
pub(super) struct Settles {
    to: Option<(PathBuf, String)>,
    was: Stands,
}

impl Settles {
    /// The trace of a new job, or the one before it gone on where `carrying` is a job restarted.
    pub(super) fn of(carrying: &Carrying) -> Settles {
        static JOBS: AtomicU32 = AtomicU32::new(0);
        let to = std::env::var_os("FAIR_TRACES").map(|folder| {
            let story = std::env::var("NEXTEST_TEST_NAME")
                .unwrap_or_else(|_| std::process::id().to_string());
            let job = if carrying.state.tip.is_some() {
                JOBS.load(Ordering::Relaxed)
            } else {
                JOBS.fetch_add(1, Ordering::Relaxed) + 1
            };
            let file = PathBuf::from(folder).join(format!("{}.jsonl", story.replace("::", ".")));
            (file, format!("{story}#{job}"))
        });
        Settles {
            to,
            was: Stands::of(carrying),
        }
    }

    /// The host took `came`, or a move that is no event the settle is told of.
    pub(super) fn took(&mut self, came: Option<Came>, carrying: &Carrying) {
        let now = Stands::of(carrying);
        let came = came.or_else(|| self.moved(&now));
        self.step(came, now);
    }

    /// The host took a land, which is of the settle's evidence where `owes_rows` says what that owes.
    pub(super) fn landed(&mut self, owes_rows: Option<bool>, carrying: &Carrying) {
        let now = Stands::of(carrying);
        let came = match owes_rows {
            // A land that git refused leaves its evidence owed.
            Some(owes) => (self.was.evidence && !now.evidence).then(|| {
                let brings = vec![("findings_moved", false), ("rows_owed", owes)];
                ("checks_landed", brings)
            }),
            None => None,
        };
        let came = came.or_else(|| self.moved(&now));
        self.step(came, now);
    }

    /// A story made a move of its own: a person's answer, where it closed what waited for one.
    pub(super) fn story_moved(&mut self, carrying: &Carrying) {
        let now = Stands::of(carrying);
        let answered = now.open < self.was.open && now.tip == self.was.tip;
        let came = if answered {
            Some(("person_answered", Vec::new()))
        } else if self.was.state == "checking" && now.state == "checking" {
            (!self.was.settles_as(&now)).then(|| ("result_heard", Vec::new()))
        } else {
            self.moved(&now)
        };
        self.step(came, now);
    }

    /// The event of a move that named none: the tip moved, or the settle did with it as it was.
    fn moved(&self, now: &Stands) -> Option<Came> {
        if self.was.tip != now.tip {
            Some(("tip_moved", Vec::new()))
        } else {
            (!self.was.settles_as(now)).then(|| ("commit_seen_past_tip", Vec::new()))
        }
    }

    /// The settle took `came`, if anything, and stands as `now`.
    fn step(&mut self, came: Option<Came>, now: Stands) {
        let was = std::mem::replace(&mut self.was, now);
        let (Some((event, brings)), Some((file, instance))) = (came, &self.to) else {
            return;
        };
        let brings: Vec<String> = (brings.iter())
            .map(|(name, value)| format!(r#""{name}":{value}"#))
            .collect();
        let line = format!(
            r#"{{"machine":"hosting.changes.settle_moves","instance":"{instance}","state":"{}","event":"hosting.changes.SettleEvent.{event}","next":"{}","fields":{{{}}},"inputs":{{{}}}}}"#,
            was.state,
            self.was.state,
            self.was.fields,
            brings.join(","),
        );
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(file)
            .unwrap();
        writeln!(file, "{line}").unwrap();
    }
}
