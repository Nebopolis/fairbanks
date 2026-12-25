//! The mismatches a settle's runs find: steps the code was seen to take that
//! its design does not have. The code, the design or what was recorded may be
//! wrong, so a review is asked which. What was recorded or the code is written
//! again by its unit once, and a person decides the rest.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::RepoPath;
use fair_project::NonBlankWords;
use serde::{Deserialize, Serialize};

use crate::LayerWords;

/// A mismatch's id, minted in order by the job (`mismatch1`).
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    fair_base::Leaf,
    fair_base::Numbered,
    fair_base::TextSchema,
)]
#[numbered(prefix = "mismatch", what = "mismatch")]
pub struct MismatchId(u64);

/// What a reviewer says is wrong where the code was seen to depart from its design.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, fair_base::FieldsSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum WhatIsWrong {
    /// What was recorded or the code is wrong and the design is right: `files` are written again.
    Rewrite {
        /// Which of the two is wrong.
        wrong: Rewritten,
        /// The files to write again, as repository paths. A task writes each.
        files: Vec<RepoPath>,
        /// What is wrong in them, which the task that writes them again reads.
        why: NonBlankWords,
    },
    /// The design is wrong: a person decides on the edit.
    Design {
        /// The edit of the design you propose: the node, and what it should say.
        edit: NonBlankWords,
        /// Why the code is right.
        why: NonBlankWords,
    },
    /// You cannot tell which is wrong: a person decides.
    Unknown {
        /// What speaks for each side.
        why: NonBlankWords,
    },
}

impl WhatIsWrong {
    /// The files it says to write again.
    pub(crate) fn files(&self) -> &[RepoPath] {
        match self {
            WhatIsWrong::Rewrite { files, .. } => files,
            WhatIsWrong::Design { .. } | WhatIsWrong::Unknown { .. } => &[],
        }
    }
}

/// What a run writes again to clear a mismatch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, fair_base::FieldsSchema)]
#[serde(rename_all = "snake_case")]
pub enum Rewritten {
    /// What records the code's steps.
    Recording,
    /// The code.
    Code,
}

/// Why a review's answers on its mismatches were not taken.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerRefused {
    /// It was asked about these and says nothing of them.
    Unanswered(Vec<MismatchId>),
    /// It was not asked about these.
    NotAsked(Vec<MismatchId>),
    /// It says a file is wrong and names none.
    NamesNoFile(MismatchId),
}

/// Why `answers` do not answer a review asked about `asked`, if they do not.
pub(crate) fn answer_refused(
    asked: &BTreeSet<MismatchId>,
    answers: &BTreeMap<MismatchId, WhatIsWrong>,
) -> Option<AnswerRefused> {
    let unanswered: Vec<_> = (asked.iter().copied())
        .filter(|id| !answers.contains_key(id))
        .collect();
    if !unanswered.is_empty() {
        return Some(AnswerRefused::Unanswered(unanswered));
    }
    let not_asked: Vec<_> = (answers.keys().copied())
        .filter(|id| !asked.contains(id))
        .collect();
    if !not_asked.is_empty() {
        return Some(AnswerRefused::NotAsked(not_asked));
    }
    (answers.iter())
        .find(
            |(_, judged)| matches!(judged, WhatIsWrong::Rewrite { files, .. } if files.is_empty()),
        )
        .map(|(id, _)| AnswerRefused::NamesNoFile(*id))
}

/// Why a person decides a mismatch.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AskedWhy {
    /// A reviewer says the design is wrong.
    DesignWrong {
        /// The edit of the design it proposes.
        edit: LayerWords,
        /// Why the code is right.
        why: LayerWords,
    },
    /// A reviewer could not tell which side is wrong.
    NotTold {
        /// What speaks for each side.
        why: LayerWords,
    },
    /// The review it was asked ended with no answer, or could not run.
    ReviewLost,
    /// It is still there, or there again, after what was wrong was written again.
    NotCleared,
}

/// Where one mismatch stands.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum MismatchState {
    /// A review is asked which side is wrong.
    Asked,
    /// What was wrong is written again.
    Fixing,
    /// A person decides.
    WithPerson(AskedWhy),
    /// A person lets it stand.
    Stood,
    /// The last settle did not find it.
    Cleared,
}

/// One mismatch the job found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Held {
    id: MismatchId,
    /// What it keeps in every run that finds it.
    key: String,
    /// The line of the last run that found it.
    line: String,
    state: MismatchState,
    /// Whether what was wrong was written again since a review was last asked anew.
    fixed: bool,
}

/// A mismatch that waits on a person, as the decision on it shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WithPerson {
    pub(crate) id: MismatchId,
    pub(crate) line: String,
    pub(crate) asked: AskedWhy,
}

/// What a run writes again on a reviewer's word, for its brief.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Wrong {
    pub(crate) line: String,
    pub(crate) what: Rewritten,
    pub(crate) why: LayerWords,
}

/// What a review's answers ask of the job.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Answered {
    /// The files to write again, each once.
    pub(crate) files: BTreeSet<RepoPath>,
    /// What is wrong in them.
    pub(crate) wrong: Vec<Wrong>,
}

/// Every mismatch the job found, in the order found: a cleared one stays, so one that comes back after a fix goes to a person.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Mismatches(Vec<Held>);

impl Mismatches {
    /// Whether the job found none.
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Takes what a settle found, each as its key and its line. One it did not find is cleared where `whole`, which says every run gave its judgement. Gives those that now wait on a person.
    pub(crate) fn found(&mut self, found: &[(&str, &str)], whole: bool) -> Vec<WithPerson> {
        let mut moved = Vec::new();
        for held in &mut self.0 {
            let Some((_, line)) = found.iter().find(|(key, _)| *key == held.key) else {
                if whole && held.state != MismatchState::Stood {
                    held.state = MismatchState::Cleared;
                }
                continue;
            };
            (*line).clone_into(&mut held.line);
            match held.state {
                MismatchState::Cleared if !held.fixed => held.state = MismatchState::Asked,
                MismatchState::Cleared | MismatchState::Fixing => {
                    moved.push(held.ask(AskedWhy::NotCleared));
                }
                MismatchState::Asked | MismatchState::WithPerson(_) | MismatchState::Stood => {}
            }
        }
        for (key, line) in found {
            if self.0.iter().any(|held| held.key == *key) {
                continue;
            }
            let id = MismatchId(self.0.last().map_or(0, |held| held.id.0) + 1);
            self.0.push(Held {
                id,
                key: (*key).to_owned(),
                line: (*line).to_owned(),
                state: MismatchState::Asked,
                fixed: false,
            });
        }
        moved
    }

    /// Those a review is asked about.
    pub(crate) fn asked(&self) -> BTreeSet<MismatchId> {
        (self.0.iter())
            .filter(|held| held.state == MismatchState::Asked)
            .map(|held| held.id)
            .collect()
    }

    /// Whether one is looked into, written again or waits on a person, so the tip has not settled.
    pub(crate) fn hold_the_settle(&self) -> bool {
        self.0.iter().any(|held| match held.state {
            MismatchState::Asked | MismatchState::Fixing | MismatchState::WithPerson(_) => true,
            MismatchState::Stood | MismatchState::Cleared => false,
        })
    }

    /// Those that wait on a person.
    pub(crate) fn with_person(&self) -> impl Iterator<Item = WithPerson> + '_ {
        self.0.iter().filter_map(|held| match &held.state {
            MismatchState::WithPerson(asked) => Some(held.shown(asked.clone())),
            MismatchState::Asked
            | MismatchState::Fixing
            | MismatchState::Stood
            | MismatchState::Cleared => None,
        })
    }

    /// The line of `id`, as the last run that found it said it.
    pub(crate) fn line(&self, id: MismatchId) -> Option<&str> {
        (self.0.iter().find(|held| held.id == id)).map(|held| held.line.as_str())
    }

    /// Takes a review's `answers`: what they ask to write again, and those that now wait on a person. An answer on one that no longer waits on a review says nothing.
    pub(crate) fn judged(
        &mut self,
        answers: BTreeMap<MismatchId, WhatIsWrong>,
    ) -> (Answered, Vec<WithPerson>) {
        let mut answered = Answered::default();
        let mut moved = Vec::new();
        for (id, judged) in answers {
            let Some(held) = self.asked_mut(id) else {
                continue;
            };
            let words = |sent: NonBlankWords| LayerWords::from(fair_base::SentWords::from(sent));
            match judged {
                WhatIsWrong::Rewrite { wrong, files, why } => {
                    held.state = MismatchState::Fixing;
                    held.fixed = true;
                    answered.files.extend(files);
                    answered.wrong.push(Wrong {
                        line: held.line.clone(),
                        what: wrong,
                        why: words(why),
                    });
                }
                WhatIsWrong::Design { edit, why } => moved.push(held.ask(AskedWhy::DesignWrong {
                    edit: words(edit),
                    why: words(why),
                })),
                WhatIsWrong::Unknown { why } => {
                    moved.push(held.ask(AskedWhy::NotTold { why: words(why) }));
                }
            }
        }
        (answered, moved)
    }

    /// The review asked about `ids` ended with no answer or cannot run: those that still wait on it go to a person.
    pub(crate) fn lost(&mut self, ids: &BTreeSet<MismatchId>) -> Vec<WithPerson> {
        let mut moved = Vec::new();
        for id in ids {
            if let Some(held) = self.asked_mut(*id) {
                moved.push(held.ask(AskedWhy::ReviewLost));
            }
        }
        moved
    }

    /// Whether `id` waits on a person.
    pub(crate) fn waits(&self, id: MismatchId) -> bool {
        self.with_person().any(|held| held.id == id)
    }

    /// A person decided `id`, which waits on them: a review is asked `again`, or it stands.
    pub(crate) fn decided(&mut self, id: MismatchId, again: bool) {
        let waits =
            |held: &&mut Held| held.id == id && matches!(held.state, MismatchState::WithPerson(_));
        if let Some(held) = self.0.iter_mut().find(waits) {
            held.fixed = false;
            held.state = if again {
                MismatchState::Asked
            } else {
                MismatchState::Stood
            };
        }
    }

    fn asked_mut(&mut self, id: MismatchId) -> Option<&mut Held> {
        (self.0.iter_mut()).find(|held| held.id == id && held.state == MismatchState::Asked)
    }
}

impl Held {
    /// A person decides it, for `asked`.
    fn ask(&mut self, asked: AskedWhy) -> WithPerson {
        self.state = MismatchState::WithPerson(asked.clone());
        self.shown(asked)
    }

    fn shown(&self, asked: AskedWhy) -> WithPerson {
        WithPerson {
            id: self.id,
            line: self.line.clone(),
            asked,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCKS: (&str, &str) = ("door:open:lock", "door.sh:2: it locks an open door");

    fn words(text: &str) -> NonBlankWords {
        NonBlankWords::try_from(fair_base::SentWords::for_test(text)).unwrap()
    }

    fn rewrite() -> WhatIsWrong {
        WhatIsWrong::Rewrite {
            wrong: Rewritten::Code,
            files: vec!["src/door.rs".parse().unwrap()],
            why: words("It does not look at the bolt."),
        }
    }

    /// The mismatches of a job whose first settle found [`LOCKS`], and its id.
    fn found() -> (Mismatches, MismatchId) {
        let mut mismatches = Mismatches::default();
        assert_eq!(mismatches.found(&[LOCKS], true), []);
        let asked: Vec<_> = mismatches.asked().into_iter().collect();
        assert_eq!(asked, [MismatchId(1)]);
        (mismatches, asked[0])
    }

    /// As [`found`], once its code was written again and a settle found it gone.
    fn cleared() -> (Mismatches, MismatchId) {
        let (mut mismatches, id) = found();
        let (answered, waits) = mismatches.judged([(id, rewrite())].into());
        assert_eq!((answered.files.len(), waits), (1, Vec::new()));
        assert!(mismatches.hold_the_settle());
        assert_eq!(mismatches.found(&[], true), []);
        assert!(!mismatches.hold_the_settle());
        (mismatches, id)
    }

    #[test]
    fn one_that_comes_back_after_its_fix_goes_to_a_person_and_one_never_fixed_to_a_review() {
        let (mut fixed, id) = cleared();
        let waits = fixed.found(&[LOCKS], true);
        assert_eq!((waits[0].id, &waits[0].asked), (id, &AskedWhy::NotCleared));

        let (mut gone, id) = found();
        assert_eq!(gone.found(&[], true), []);
        assert_eq!(gone.found(&[LOCKS], true), []);
        assert_eq!(gone.asked(), [id].into());
    }

    #[test]
    fn a_settle_whose_run_gave_no_judgement_clears_none() {
        let (mut mismatches, id) = found();
        assert_eq!(mismatches.found(&[], false), []);
        assert_eq!(mismatches.asked(), [id].into());
    }

    #[test]
    fn one_a_person_lets_stand_stays_so_and_one_investigated_again_may_be_fixed_again() {
        let (mut mismatches, id) = cleared();
        let _ = mismatches.found(&[LOCKS], true);
        let mut again = mismatches.clone();
        mismatches.decided(id, false);
        for found in [&[LOCKS][..], &[], &[LOCKS]] {
            assert_eq!(mismatches.found(found, true), []);
            assert!(!mismatches.hold_the_settle() && mismatches.asked().is_empty());
        }

        again.decided(id, true);
        assert_eq!(again.found(&[LOCKS], true), []);
        let (answered, _) = again.judged([(id, rewrite())].into());
        assert_eq!(answered.wrong.len(), 1);
    }

    #[test]
    fn an_answer_or_a_loss_that_comes_after_a_settle_cleared_it_says_nothing() {
        let (mut mismatches, id) = found();
        assert_eq!(mismatches.found(&[], true), []);
        let before = mismatches.clone();
        let (answered, waits) = mismatches.judged([(id, rewrite())].into());
        assert_eq!((answered, waits), (Answered::default(), Vec::new()));
        assert_eq!(mismatches.lost(&[id].into()), []);
        assert_eq!(mismatches, before);
    }

    #[test]
    fn an_end_answers_each_mismatch_it_was_asked_about_and_no_other() {
        let (one, two) = (MismatchId(1), MismatchId(2));
        let refused = |answers: &[(MismatchId, WhatIsWrong)]| {
            answer_refused(&[one].into(), &answers.iter().cloned().collect())
        };
        let no_file = WhatIsWrong::Rewrite {
            wrong: Rewritten::Recording,
            files: Vec::new(),
            why: words("It names nothing."),
        };
        assert_eq!(refused(&[(one, rewrite())]), None);
        assert_eq!(refused(&[]), Some(AnswerRefused::Unanswered(vec![one])));
        assert_eq!(
            refused(&[(one, rewrite()), (two, rewrite())]),
            Some(AnswerRefused::NotAsked(vec![two]))
        );
        let named = Some(AnswerRefused::NamesNoFile(one));
        assert_eq!(refused(&[(one, no_file)]), named);
    }
}
