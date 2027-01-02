//! The builds of the job's own commits, each a read through the engine's one
//! writer of trees onto the commit it read, and the moves that begin a
//! build's land and take how a land ended: each kind's record step, in the
//! one move that takes the journal's outcome.

use std::collections::BTreeMap;

use fair_base::{RepoEntry, RepoPath};
use fair_layer::engine::StatedUnit as _;
use fair_layer::{Writes, Written};
use fair_project::{
    Cause, LandRun, Landing, MovedLand, NewMessage, Repository, Snapshot, ViewCommit,
};
use fair_propagate::{CarryRecord, Rows};
use fair_run::Checks;

use crate::error::Carried;
use crate::job::{
    Begun, Build, BuildOf, Built, Flight, LandAsk, LandRan, LandReason, Leaving, Ran, Unbuilt,
};
use crate::land::KeptLand;
use crate::slot::{Action, Next, Said, SeatMove, TaskEnded, told};
use crate::state::StateRead;
use crate::trees::{self, WrittenBy};
use crate::{CarryError, Carrying, ChangeId, Engine, Rerun};

/// The message of a commit of the job's own: `subject`, with the trailer of `reason`.
fn message(subject: &str, reason: LandReason) -> NewMessage {
    NewMessage::new(subject).cause(&Cause::reason(reason))
}

/// The message of a commit that opens or closes rows: `subject`, then what `said` says of each row, a line apart.
fn message_of_rows(subject: &str, said: &[String]) -> NewMessage {
    let said: fair_base::CrateWords = fair_base::said!(&said.join("\n"));
    message(subject, LandReason(crate::job::LandReasonKind::Rows)).paragraph(&said)
}

/// A build that changes no file of `head`, which closes at its begin.
fn closes(head: &ViewCommit, leaving: Leaving, owed: Option<BuildOf>) -> Build {
    Build::Built(Box::new(Built {
        commit: head.clone().into(),
        onto: head.clone(),
        unchanged: true,
        leaving,
        opened: Vec::new(),
        closed: Vec::new(),
        owed,
    }))
}

/// A build of what `tree` holds over `head`, as `subject` for `reason`, which leaves `leaving`.
fn built(
    repository: &Repository,
    (tree, head): (&Snapshot<'_>, &ViewCommit),
    message: &NewMessage,
    leaving: Leaving,
    owed: Option<BuildOf>,
) -> Result<Build, CarryError> {
    if tree.tree() == repository.at(head)?.tree() {
        return Ok(closes(head, leaving, owed));
    }
    let commit = repository.commit_of(tree, &[head], message)?;
    Ok(Build::Built(Box::new(Built {
        commit,
        onto: head.clone(),
        unchanged: false,
        leaving,
        opened: Vec::new(),
        closed: Vec::new(),
        owed,
    })))
}

impl StateRead<'_> {
    /// The build `of` asks over `head`, read off the owner.
    pub(crate) fn build_own(
        &self,
        engine: &Engine,
        repository: &Repository,
        checks: &Checks,
        of: &BuildOf,
        head: &ViewCommit,
    ) -> Result<Build, CarryError> {
        match of {
            BuildOf::Change => self.build_change(engine, repository, head, false),
            BuildOf::Drop => self.build_change(engine, repository, head, true),
            BuildOf::Rows => self.rows(engine, repository, checks, head),
            BuildOf::SettleChecks { at, heard, .. } => {
                if head == at
                    && let Some(done) = Self::resolve_diagnostics(repository, at, heard, of)?
                {
                    return Ok(done);
                }
                let unopened = match checks.design_of(at) {
                    Ok(design) if head == at => self.unopened(engine, repository, at, &design)?,
                    Ok(_) | Err(_) => Vec::new(),
                };
                if !unopened.is_empty() {
                    return Self::settle_rows(engine, repository, at, unopened, of);
                }
                Self::settle_checks(repository, at, Some(of.clone()))
            }
            BuildOf::Revert => self.revert_edit(repository, head),
            BuildOf::Undo(change) => Self::undo(repository, head, *change),
        }
    }

    /// The open rows that wait, written over the rows at `head` with its rows that recheck read again against `head`'s design check, which `checks` keeps or runs, and the hand edits a follow kept recorded at the blob the follow read.
    fn rows(
        &self,
        engine: &Engine,
        repository: &Repository,
        checks: &Checks,
        head: &ViewCommit,
    ) -> Result<Build, CarryError> {
        let waiting = self.waiting();
        let tree = repository.at(head)?;
        let read = Rows::at(&tree)?;
        if !read.bad.is_empty() {
            return Ok(Build::Unbuilt(Unbuilt(
                crate::job::UnbuiltKind::Unreadable(read.bad),
            )));
        }
        let moved: Vec<RepoPath> = {
            let mut moved = Vec::new();
            for (path, blob) in waiting.kept() {
                if tree.blob(path)? != *blob {
                    moved.push(path.clone());
                }
            }
            moved
        };
        if !moved.is_empty() {
            return Ok(Build::Unbuilt(Unbuilt(crate::job::UnbuiltKind::EditMoved(
                moved,
            ))));
        }
        let kinds = engine.row_kinds();
        let mut rows = read.rows.clone();
        let mut closed = waiting.leave(&mut rows, &kinds);
        let design = checks.design_of(head)?;
        let mut writes = Writes::new();
        let landed = self.waiting_landed(engine, (repository, head), &tree)?;
        // An edit this commit keeps is carried by it, so its row closes here.
        let (checked, record) = ((head, &design), &landed.record);
        let now = engine.recheck(repository, checked, record, &rows, self.found())?;
        closed.extend(rows.recheck(&now, &kinds));
        for row in landed.noted {
            rows.add(row, &kinds);
        }
        if landed.record != CarryRecord::at(&tree, engine.layers())? {
            let record =
                Written::of(&landed.record).map_err(|why| CarryError(Carried::Shared(why)))?;
            writes.insert(CarryRecord::path(), Some(record));
        }
        if rows != read.rows {
            let file = rows.file().map(Written::of).transpose();
            writes.insert(
                Rows::path(),
                file.map_err(|why| CarryError(Carried::Shared(why)))?,
            );
        }
        let leaving = Leaving::Rows(waiting.carried());
        let written = trees::files(&landed.tree, WrittenBy::Engine, &writes)?;
        let subject = if waiting.kept().is_empty() {
            "Update the open rows"
        } else {
            "Keep edits no layer carries back"
        };
        let said: Vec<String> = (closed.iter())
            .map(|row| format!("Close {}: {}", row.id(), fair_base::Plainly(row.text())))
            .collect();
        let mut build = built(
            repository,
            (&written, head),
            &message_of_rows(subject, &said),
            leaving,
            None,
        )?;
        if let Build::Built(built) = &mut build {
            built.opened = rows.opened_since(&read.rows);
            built.closed = closed;
        }
        Ok(build)
    }

    /// `tree`, which stands on `head`, with its rows stamped and what each layer writes where the hand edits that wait land, and its record with what waits counted in it.
    fn waiting_landed<'r>(
        &self,
        engine: &Engine,
        (repository, head): (&'r Repository, &ViewCommit),
        tree: &Snapshot<'r>,
    ) -> Result<KeptLand<'r>, CarryError> {
        let waiting = self.waiting();
        let mut fingerprints = BTreeMap::new();
        if !waiting.same().is_empty() {
            fingerprints = waiting.same().fingerprints(tree.design()?);
        }
        let stamped = trees::stamped(tree, waiting.agreed(), &fingerprints, tree.ties()?)?
            .map_or_else(|| repository.at(head), Ok)?;
        let was = CarryRecord::at(tree, engine.layers())?;
        if waiting.kept().is_empty() && waiting.agreed().is_empty() && waiting.same().is_empty() {
            return Ok(KeptLand {
                tree: stamped,
                record: was,
                noted: Vec::new(),
            });
        }
        let mut record = was.clone();
        let at = tree.at()?;
        record.agree(at.ties_at().map_err(trees::unreadable)?, waiting.agreed());
        let works = Engine::works(&engine.read(tree.at()?, self.found()))?;
        let moved = works.moved_by(
            &record,
            &at,
            &waiting.same().digests(at.design()),
            &waiting.same().derived(&works),
        );
        let mut kept = waiting.kept().clone();
        // A unit the edits made carries its files as they stand.
        for ((stage, unit), _) in &moved {
            let stated = works.get(stage).and_then(|work| work.units().get(unit));
            let outputs = stated.into_iter().flat_map(|unit| unit.stated().outputs());
            for path in outputs.filter_map(RepoEntry::as_file) {
                if !was.outputs().contains_key(path)
                    && let Some(blob) = tree.blob(path)?
                {
                    kept.insert(path.clone(), Some(blob));
                }
            }
        }
        let by = (record.outputs().iter())
            .filter_map(|(path, carried)| Some((path.clone(), carried.by()?.clone())))
            .collect();
        let record = record.carried(&moved, &kept, &by);
        let edits = (&was, &kept);
        self.land_kept(engine, (repository, head), edits, record, (stamped, &works))
    }

    // The settle machinery has matched each result to its ask on this tip. Never
    // reuse a worker run, a partial check or a result from before the branch moved.
    fn resolve_diagnostics(
        repository: &Repository,
        at: &ViewCommit,
        heard: &[fair_run::CheckResult],
        of: &BuildOf,
    ) -> Result<Option<Build>, CarryError> {
        let tree = repository.at(at)?;
        let mut read = Rows::at(&tree)?;
        if !read.bad.is_empty() {
            return Ok(None);
        }
        let mut closed = Vec::new();
        for result in heard {
            if result.outcome().passed()
                && let Some(key) = result.evidence_key()
            {
                closed.extend(read.rows.passed_check(key));
            }
        }
        if closed.is_empty() {
            return Ok(None);
        }
        let file = read
            .rows
            .file()
            .map(Written::of)
            .transpose()
            .map_err(|why| CarryError(Carried::Shared(why)))?;
        let written = trees::files(
            &tree,
            WrittenBy::Engine,
            &Writes::from([(Rows::path(), file)]),
        )?;
        let said: Vec<String> = (closed.iter())
            .map(|row| format!("Close {}", row.id()))
            .collect();
        let mut build = built(
            repository,
            (&written, at),
            &message_of_rows("Resolve diagnostics after passing checks", &said),
            Leaving::Rows(crate::waiting::Waiting::default().carried()),
            Some(of.clone()),
        )?;
        if let Build::Built(result) = &mut build {
            result.closed = closed;
        }
        Ok(Some(build))
    }

    /// The settle's checks at `at` passed, and its design check finds `rows` that no row holds: a commit that opens them, on which the tip settles, since no check reads the open rows.
    fn settle_rows(
        engine: &Engine,
        repository: &Repository,
        at: &ViewCommit,
        rows: Vec<crate::Row>,
        of: &BuildOf,
    ) -> Result<Build, CarryError> {
        let tree = repository.at(at)?;
        let mut open = Rows::at(&tree)?.rows;
        let kinds = engine.row_kinds();
        for row in &rows {
            open.add(row.clone(), &kinds);
        }
        let said: Vec<String> = (rows.iter())
            .map(|row| format!("Open {}: {}", row.id(), fair_base::Plainly(row.text())))
            .collect();
        let file = open.file().map(Written::of).transpose();
        let writes = Writes::from([(
            Rows::path(),
            file.map_err(|why| CarryError(Carried::Shared(why)))?,
        )]);
        let written = trees::files(&tree, WrittenBy::Engine, &writes)?;
        let leaving = Leaving::SettleChecks {
            at: at.clone(),
            owing: Box::new(Self::owing(repository, at, &tree)?),
        };
        let mut build = built(
            repository,
            (&written, at),
            &message_of_rows("Open the rows the settle's design check found", &said),
            leaving,
            Some(of.clone()),
        )?;
        if let Build::Built(result) = &mut build {
            result.opened = rows;
        }
        Ok(build)
    }

    /// Completes the settle's checks at `at` by checking what the tip still owes.
    fn settle_checks(
        repository: &Repository,
        at: &ViewCommit,
        owed: Option<BuildOf>,
    ) -> Result<Build, CarryError> {
        let tree = repository.at(at)?;
        let owing = Self::owing(repository, at, &tree)?;
        Ok(closes(
            at,
            Leaving::SettleChecks {
                at: at.clone(),
                owing: Box::new(owing),
            },
            owed,
        ))
    }

    /// What the tip owes when it would settle at `at`, whose tree is `tree`: the open rows [`crate::Rows::standing`] gives for the nodes [`fair_lang::Design::changed_nodes`] gives since the job's fork. Nothing where the design at either end does not read.
    pub(crate) fn owing(
        repository: &Repository,
        at: &ViewCommit,
        tree: &Snapshot<'_>,
    ) -> Result<Owing, CarryError> {
        let fork = repository.fork(at)?;
        let (Ok(now), Ok(design)) = (tree.at(), tree.design()) else {
            return Ok(Owing::default());
        };
        let Ok(ties) = now.ties_at() else {
            return Ok(Owing::default());
        };
        let open = Rows::at(tree)?.rows;
        let Some(fork) = fork.filter(|_| open.iter().any(|row| row.kind().disagrees())) else {
            return Ok(Owing::default());
        };
        let forked = repository.at(&fork)?;
        let Ok(origin) = forked.design() else {
            return Ok(Owing::default());
        };
        let standing = open.standing(&design.changed_nodes(origin), ties);
        Ok(Owing {
            rows: standing.iter().map(|row| row.id()).collect(),
        })
    }

    /// The commit of the ids rows the design at `head` lacks, with a key minted for each node that has none, its edited unnamed nodes keyed as the design at the tip `tip` had them; none when it lacks none, or a design that does not read leaves nothing to key.
    pub(crate) fn ids(
        repository: &Repository,
        tip: &ViewCommit,
        head: &ViewCommit,
    ) -> Result<Option<Built>, CarryError> {
        let tree = repository.at(head)?;
        let tip_tree = repository.at_if(tip)?;
        let since = tip_tree.as_ref().and_then(|tree| tree.design().ok());
        let Some(written) = tree.minted(since)? else {
            return Ok(None);
        };
        let build = built(
            repository,
            (&written, head),
            &message(
                "Add the ids rows a design edit left off",
                LandReason(crate::job::LandReasonKind::Ids),
            ),
            Leaving::Ids,
            None,
        )?;
        Ok(match build {
            Build::Built(ids) if !ids.unchanged => Some(*ids),
            Build::Built(_) | Build::Unbuilt(_) => None,
        })
    }

    /// The reverse of the edit under way's commits on `head`, which runs what it leaves stale.
    fn revert_edit(&self, repository: &Repository, head: &ViewCommit) -> Result<Build, CarryError> {
        let _ = self.slot();
        let commits = self.edit().editing.taken();
        let Some(oldest) = commits.first().cloned() else {
            return Ok(Build::Unbuilt(Unbuilt(crate::job::UnbuiltKind::NoEdit)));
        };
        let tree = repository.at(head)?;
        let reversed = match trees::reversed(repository, &commits, (&tree, head))? {
            Ok(reversed) => reversed,
            Err(why) => return Ok(Build::Unbuilt(why)),
        };
        let leaving = Leaving::Revert {
            run: Some(Rerun::stale(crate::RunNote::Reverted)),
        };
        built(
            repository,
            (&reversed, head),
            &message(
                "Revert the edit under way",
                LandReason(crate::job::LandReasonKind::Reverted(oldest)),
            ),
            leaving,
            Some(BuildOf::Revert),
        )
    }

    /// The revert of the landed change `change` on `head`: a three-way merge from what it landed to what it was built on, with the open rows it opened taken back and those it closed brought back.
    fn undo(
        repository: &Repository,
        head: &ViewCommit,
        change: ChangeId,
    ) -> Result<Build, CarryError> {
        let owed = Some(BuildOf::Undo(change));
        let marks = repository.marks()?;
        let key = fair_project::LandKey::of(&change);
        let Some(landed) = marks.landed.get(&key) else {
            return Ok(Build::Unbuilt(Unbuilt(crate::job::UnbuiltKind::NotLanded(
                change,
            ))));
        };
        if marks.undone.contains(&key) {
            return Ok(Build::Unbuilt(Unbuilt(crate::job::UnbuiltKind::Undone(
                change,
            ))));
        }
        let Some(onto) = repository.landed_onto(&key)? else {
            return Ok(Build::Unbuilt(Unbuilt(crate::job::UnbuiltKind::NotLanded(
                change,
            ))));
        };
        let tree = repository.at(head)?;
        let landed_id = landed.id().clone();
        let (landed, onto) = (repository.at(landed)?, repository.at(&onto)?);
        let merged = match trees::undone((&landed, &onto), &tree)? {
            Ok(merged) => merged,
            Err(paths) => {
                return Ok(Build::Unbuilt(Unbuilt(
                    crate::job::UnbuiltKind::Conflicts {
                        commit: Some(landed_id),
                        paths,
                    },
                )));
            }
        };
        let mut rows = Rows::at(&tree)?.rows;
        let (landed_rows, onto_rows) = (Rows::at(&landed)?.rows, Rows::at(&onto)?.rows);
        rows.undo_land(&landed_rows, &onto_rows);
        let file = rows.file().map(Written::of).transpose();
        let writes = Writes::from([(
            Rows::path(),
            file.map_err(|why| CarryError(Carried::Shared(why)))?,
        )]);
        let undone = trees::files(&merged, WrittenBy::Engine, &writes)?;
        built(
            repository,
            (&undone, head),
            &message(
                &format!("Undo {change}"),
                LandReason(crate::job::LandReasonKind::Undo(change)),
            ),
            Leaving::Undo(change),
            owed,
        )
    }
}

/// Beginning a build's land, and taking how it ended.
impl Carrying {
    /// Takes what a build of `of` gave: begins the land of a commit, or answers why there is none.
    pub(crate) fn take_build(&mut self, next: &mut Next, of: &BuildOf, gave: Build) {
        match gave {
            Build::Built(built) => self.begin_land(next, *built),
            Build::Unbuilt(why) => self.unbuilt(next, of, why),
        }
    }

    /// Begins `built`'s land, read while the land machine was free over the parts its kind reads as they stand, or closes now one that changes no file.
    pub(crate) fn begin_land(&mut self, next: &mut Next, built: Built) {
        let unchanged = built.unchanged;
        let begun = Begun::of(built);
        if unchanged {
            self.record(next, begun, None);
            return;
        }
        let state = &mut self.state;
        state.lands.edit(&mut state.clock).flight = Flight::UnderWay(Box::new(begun.clone()));
        next.act(Action::Land(LandAsk::begin(begun)));
    }

    /// Answers a build that gave no commit.
    fn unbuilt(&mut self, next: &mut Next, of: &BuildOf, why: Unbuilt) {
        let kind = of.kind();
        let state = &mut self.state;
        match (of, &why.0) {
            (BuildOf::Change | BuildOf::Drop, crate::job::UnbuiltKind::Moved { paths, .. }) => {
                if let Some((change, seats)) = self.aside() {
                    next.say(Said::Moved {
                        change,
                        commits: Vec::new(),
                        paths: paths.clone(),
                    });
                    told(next, &seats, TaskEnded::SetAside);
                    next.say(Said::SetAside(change));
                }
            }
            (BuildOf::Rows, crate::job::UnbuiltKind::Unreadable(lines)) => {
                next.say(Said::RowsWait(lines.clone()));
                return;
            }
            (BuildOf::Rows, crate::job::UnbuiltKind::EditMoved(paths)) => {
                state.waiting.edit(&mut state.clock).unkeep(paths);
                return;
            }
            (BuildOf::Change | BuildOf::Drop | BuildOf::Rows, _) => {}
            (BuildOf::SettleChecks { .. } | BuildOf::Revert | BuildOf::Undo(_), _) => {
                if let BuildOf::SettleChecks { at, .. } = of {
                    self.live.settling_asked = Some(at.clone());
                }
                state
                    .lands
                    .edit(&mut state.clock)
                    .owed
                    .retain(|owed| owed != of);
            }
        }
        next.say(Said::Unbuilt { kind, why });
    }

    /// Takes how the land in flight ran: its kind's record step when it moved, a person's decision when git refused it over a person's edits, a build again when it did not move, or the journal's read again at the next look.
    pub(crate) fn land_ran(&mut self, ran: LandRan) -> Next {
        let mut next = Next::default();
        let (of, ran, refused_facts) = match ran.0 {
            Ran::Ended(Ok(())) => return next,
            Ran::Ended(Err(error)) => {
                next.say(Said::LandFailed(fair_base::SaidFailure::of(&error)));
                return next;
            }
            Ran::Land {
                of,
                ran,
                refused_facts,
            } => (of, ran, refused_facts),
        };
        let Some(begun) = self.state.lands.flight.begun().cloned() else {
            return next;
        };
        if of != (begun.commit.clone(), begun.onto.clone()) {
            return next;
        }
        match ran {
            Ok(run) => match run {
                LandRun::Unmoved => {
                    let state = &mut self.state;
                    state.lands.edit(&mut state.clock).flight = Flight::Free;
                }
                LandRun::Land(landing) => match landing {
                    Landing::Landed(moved) => {
                        self.record(&mut next, begun, Some(&moved));
                        next.act(Action::Land(LandAsk::end(moved)));
                    }
                    Landing::Refused(refusal) => {
                        let paths = refusal.paths().to_vec();
                        let kind = begun.leaving.kind();
                        let state = &mut self.state;
                        let lands = state.lands.edit(&mut state.clock);
                        if begun.leaving.lands_change() {
                            lands.flight = Flight::Free;
                            self.conflicted(paths.clone(), &mut next);
                        } else {
                            lands.flight = Flight::RefusedAt {
                                at: begun.onto.clone(),
                                kind: Some(kind),
                                paths: paths.clone(),
                                facts: Some(refused_facts),
                            };
                        }
                        next.say(Said::Refused {
                            kind,
                            paths,
                            git: fair_base::SaidFailure::of(&refusal),
                        });
                    }
                    Landing::Stale => {
                        let state = &mut self.state;
                        state.lands.edit(&mut state.clock).flight = Flight::Free;
                        // The branch moved past the HEAD the land was built on, so nothing builds until HEAD is read again.
                        if self.live.head == Some(crate::Head::On(begun.onto.clone())) {
                            self.live.head = None;
                        }
                        next.act(Action::Head);
                    }
                    Landing::Unrestored(refusal) => {
                        let state = &mut self.state;
                        state.lands.edit(&mut state.clock).flight =
                            Flight::Unrestored(Box::new(begun.clone()));
                        next.say(Said::Unrestored {
                            kind: begun.leaving.kind(),
                            paths: refusal.paths().to_vec(),
                            git: fair_base::SaidFailure::of(&refusal),
                        });
                    }
                },
            },
            Err(error) => {
                let state = &mut self.state;
                state.lands.edit(&mut state.clock).flight = Flight::Unrestored(Box::new(begun));
                next.say(Said::LandFailed(fair_base::SaidFailure::of(&error)));
            }
        }
        next
    }

    /// The record step of `begun`'s land, which moved the branch as `moved`, or closed at its begin with none: the land machine frees, the tip moves, and what the land leaves stands by its kind.
    fn record(&mut self, next: &mut Next, begun: Begun, moved: Option<&MovedLand>) {
        let Begun {
            onto,
            leaving,
            opened,
            closed,
            owed,
            ..
        } = begun;
        let lands = self.state.lands.edit(&mut self.state.clock);
        // A build that moves no branch ran no land, so a refusal of an own land stands until HEAD or its files move.
        if moved.is_some() {
            lands.flight = Flight::Free;
        }
        if let Some(owed) = &owed {
            lands.owed.retain(|own| own != owed);
        }
        let at = moved.map_or_else(|| onto.clone(), |moved| moved.landed().clone());
        // An answer or a move that unsettled the tip as its checks' land ran leaves it unsettled.
        let settles = matches!(&leaving, Leaving::SettleChecks { at, .. } if self.settles_by(at));
        if moved.is_some() {
            self.record_moved(&at, &onto);
        }
        let kind = leaving.kind();
        let change = leaving.change();
        let by = match &leaving {
            Leaving::Change { leaves, .. } | Leaving::Drop { leaves, .. } => leaves.by,
            _ => None,
        };
        match leaving {
            Leaving::Change { leaves, .. } | Leaving::Drop { leaves, .. } => {
                for seat in self.change_landed(*leaves) {
                    next.act(Action::Seat(SeatMove::Free(seat)));
                }
            }
            Leaving::Rows(carried) => {
                self.state
                    .waiting
                    .edit(&mut self.state.clock)
                    .landed(&carried);
            }
            Leaving::SettleChecks { owing, .. } => {
                if settles {
                    self.stand(&at, *owing, (Vec::new(), None), next);
                }
            }
            Leaving::Revert { run } => {
                let carries = (self.in_slot()).is_some_and(|slot| slot.change.ask().carries_edit());
                if carries && let Some((change, seats)) = self.aside() {
                    told(next, &seats, TaskEnded::SetAside);
                    next.say(Said::SetAside(change));
                }
                let state = &mut self.state;
                state.edit_owed().reverted();
                state.edit.edit(&mut state.clock).owed = None;
                self.edit_ended();
                if let Some(run) = run {
                    self.state.edit_owed().queue(run);
                }
            }
            Leaving::Undo(_) => self.state.work.edit(&mut self.state.clock).undone = true,
            Leaving::Ids => {}
        }
        if moved.is_some() || !opened.is_empty() || !closed.is_empty() {
            if !opened.is_empty() {
                next.say(Said::Opened(opened));
            }
            if !closed.is_empty() {
                next.say(Said::Closed(closed));
            }
        }
        if moved.is_some() {
            next.say(Said::Landed {
                kind,
                at,
                change,
                by,
            });
        } else {
            next.say(Said::Unchanged(kind));
        }
    }

    /// Updates tip, live head and settle state after a land moved the job branch onto `at` from `onto`.
    fn record_moved(&mut self, at: &ViewCommit, onto: &ViewCommit) {
        if let Some(crate::Head::On(_)) = &self.live.head {
            self.live.head = Some(crate::Head::On(at.clone()));
        }
        let state = &mut self.state;
        if let Some(tip) = state.tip.as_ref().filter(|tip| **tip != *onto) {
            let from = (state.work.under.as_ref()).map_or(tip, |under| &under.from);
            let under = crate::slot::UnderLand {
                from: from.clone(),
                to: onto.clone(),
            };
            state.work.edit(&mut state.clock).under = Some(under);
        }
        state.tip.set(Some(at.clone()), &mut state.clock);
        self.unsettle();
    }
}

/// What a tip owes when it would settle, which [`Carrying::stand`] acts on.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Owing {
    /// The major disagreement rows that stand on a node the job added or changed.
    pub(crate) rows: Vec<crate::RowId>,
}
