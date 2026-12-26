//! What the settle of each story did, as a trace of the design's machine `hosting.changes.settle_moves`: written where `FAIR_TRACES` names a folder, and kept nowhere else.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use fair_form::Whole;
use fair_os::{Env, LineLog as _};
use fair_project::ViewCommit;

use crate::job::BuildOf;
use crate::slot::{Came, Settling};
use crate::{Carrying, Head};

/// One line of the trace, as fair-lang reads it.
#[derive(serde::Serialize)]
struct Step<'s> {
    machine: &'static str,
    instance: &'s str,
    state: &'static str,
    event: String,
    next: &'static str,
    fields: &'s BTreeMap<&'static str, Held>,
    inputs: BTreeMap<&'static str, bool>,
}

/// What a field of the settle holds.
#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(untagged)]
enum Held {
    Count(usize),
    Is(bool),
}

/// A host's settle as the design names it, with what tells one event of it from another.
#[derive(Clone, PartialEq, Eq)]
struct Stands {
    state: &'static str,
    /// The fields the code holds in that state.
    fields: BTreeMap<&'static str, Held>,
    tip: Option<ViewCommit>,
    /// Whether the settle's evidence waits to land.
    evidence: bool,
    /// How many of the settle's outputs and rows wait for a person.
    open: usize,
    /// Whether the host saw a commit past the tip.
    passed: bool,
    /// Whether work on the design is owed.
    design: bool,
}

impl Stands {
    fn of(carrying: &Carrying) -> Stands {
        let work = &carrying.state.work;
        let tip = (*carrying.state.tip).clone();
        // A settle of another commit says nothing of the tip.
        let (state, fields) = match &work.settle {
            Settling::Checking { tip: at, heard, .. } if tip.as_ref() == Some(at) => {
                let failed = heard.iter().any(|result| !result.outcome().passed());
                let fields = [
                    ("heard", Held::Count(heard.len())),
                    ("failed", Held::Is(failed)),
                ];
                ("checking", BTreeMap::from(fields))
            }
            Settling::Settled { at, owing } if tip.as_ref() == Some(at) => {
                ("settled", BTreeMap::from([("owing", Held::Is(*owing))]))
            }
            Settling::Unsettled | Settling::Checking { .. } | Settling::Settled { .. } => {
                ("unsettled", BTreeMap::new())
            }
        };
        let owed = &carrying.state.lands.owed;
        Stands {
            state,
            fields,
            passed: matches!(&carrying.live.head, Some(Head::On(head)) if tip.as_ref() != Some(head)),
            design: carrying.state.owed().design().is_some(),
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
        let told = |name| Env::read::<Whole>(name).present().unwrap();
        let to = told("FAIR_TRACES").map(|Whole(folder)| {
            let Whole(story) = told("NEXTEST_TEST_NAME")
                .expect("only `cargo nextest` runs each story in a process of its own");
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
            // A land that git refused leaves its evidence owed, and findings that moved leave none to land.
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
        } else {
            self.moved(&now)
        };
        self.step(came, now);
    }

    /// The event of a move that named none, by what moved beside the settle. A move nothing here tells is `unnamed`, which is no event of the design, so the comparison reports it.
    fn moved(&self, now: &Stands) -> Option<Came> {
        let event = if self.was.tip != now.tip {
            "tip_moved"
        } else if self.was.settles_as(now) {
            return None;
        } else if now.passed {
            "commit_seen_past_tip"
        } else if now.design && !self.was.design {
            "rewrite_asked"
        } else {
            "unnamed"
        };
        Some((event, Vec::new()))
    }

    /// The settle took `came`, if anything, and stands as `now`.
    fn step(&mut self, came: Option<Came>, now: Stands) {
        let was = std::mem::replace(&mut self.was, now);
        let (Some((event, brings)), Some((file, instance))) = (came, &self.to) else {
            return;
        };
        let step = Step {
            machine: "hosting.changes.settle_moves",
            instance,
            state: was.state,
            event: format!("hosting.changes.SettleEvent.{event}"),
            next: self.was.state,
            fields: &self.was.fields,
            inputs: brings.into_iter().collect(),
        };
        Path::append_line(file, &step).unwrap();
    }
}
