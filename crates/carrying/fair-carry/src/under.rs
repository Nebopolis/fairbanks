//! Commits that move the job branch under a running change: the look reads
//! them against what the change writes. Commits that change any of it set
//! the change aside at once, and the edit is carried again on top of them;
//! commits that change none of it stand, and a person may put them in the
//! change's later briefs. Either way the change lands on top of them, and
//! the look reads them once it has. Work on a design gives way to any commit
//! that gives the job work, and is asked again once that is done.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use fair_base::{DesignFile, RepoPath};
use fair_project::{OnLine, Repository, ViewCommit};

use crate::error::Carried;
use crate::slot::{Next, Said, TaskEnded, UnderSeen, told};
use crate::state::{StateFoundKind, StateRead};
use crate::{Ask, CarryError, Carrying, ChangeId, Engine, StateFound};

/// What the look read under a running change: the commits from where it reads up to HEAD, and what they change of what the change writes.
#[derive(Debug)]
pub(crate) struct Under {
    change: ChangeId,
    from: ViewCommit,
    head: ViewCommit,
    commits: Vec<OnLine>,
    touched: Vec<RepoPath>,
}

impl StateRead<'_> {
    /// The paths the running change writes, read off the owner: the outputs of its tasks' units at its parent and what its accepted results wrote; none when no change runs.
    pub(crate) fn writes(
        &self,
        engine: &Engine,
        repository: &Repository,
    ) -> Result<BTreeSet<RepoPath>, CarryError> {
        let Ok(slot) = self.in_slot_all() else {
            return Ok(BTreeSet::new());
        };
        let change = slot.change;
        let parent = repository.at(&change.parent)?;
        let works = Engine::works(&engine.read(parent.at()?, self.found()))?;
        let units = change.plan.stale_units(slot.tasks);
        let mut writes: BTreeSet<RepoPath> = BTreeSet::new();
        for (_, run) in slot.tasks.iter() {
            writes.extend(run.written().iter().cloned());
        }
        writes.extend(
            (works.outputs_of(&units).iter()).filter_map(|output| output.as_file().cloned()),
        );
        let carry_units: BTreeSet<fair_propagate::LayerUnit> = slot
            .tasks
            .iter()
            .filter(|(_, run)| run.entry().direction().is_carry() && run.entry().batch().is_none())
            .flat_map(|(id, _)| {
                let stage = change.stage_of(id, slot.tasks).cloned();
                change
                    .plan
                    .units_of(id, slot.tasks)
                    .into_iter()
                    .filter_map(move |unit| {
                        stage
                            .as_ref()
                            .map(|s| fair_propagate::LayerUnit::of(s, unit))
                    })
            })
            .collect();
        writes.extend(
            (works.extra_grants_of(&carry_units).iter())
                .filter_map(|grant| grant.as_file().cloned()),
        );
        Ok(writes)
    }

    /// Reads the commits from `from` up to `head` under the running change, off the owner: what they change of what the change writes, the outputs of its tasks' units at its parent and what its accepted results wrote; under work on a design, each design file and each unit's output they change.
    pub(crate) fn under(
        &self,
        engine: &Engine,
        repository: &Repository,
        from: &ViewCommit,
        head: &ViewCommit,
    ) -> Result<Under, CarryError> {
        let change = self
            .in_slot_all()
            .map_err(|why| CarryError(Carried::Nothing(why)))?
            .change;
        let commits = (repository.unread_since(from, head)?.commits.into_iter())
            .map(|logged| logged.commit)
            .collect();
        let moved = repository.at(head)?.since(&repository.at(from)?)?;
        let writes = self.writes(engine, repository)?;
        let works = if matches!(change.ask(), Ask::Design(_)) {
            let head = repository.at(head)?;
            Some(Engine::works(&engine.read(head.at()?, self.found()))?)
        } else {
            None
        };
        let gives_work = |path: &RepoPath| {
            works.as_ref().is_some_and(|works| {
                DesignFile::in_repo(path).is_some() || !works.writers(path).is_empty()
            })
        };
        let touched = (moved.into_keys())
            .filter(|path| writes.contains(path) || gives_work(path))
            .collect();
        Ok(Under {
            change: change.id,
            from: from.clone(),
            head: head.clone(),
            commits,
            touched,
        })
    }
}

impl Carrying {
    /// The paths the running change writes, read off the owner: the outputs of its tasks' units at its parent and what its accepted results wrote; none when no change runs.
    ///
    /// # Errors
    /// Git or a layer fails.
    pub fn writes(
        &self,
        engine: &Engine,
        repository: &Repository,
    ) -> Result<BTreeSet<RepoPath>, CarryError> {
        StateRead::new(&self.state).writes(engine, repository)
    }

    /// What a dry run over `snapshot` with `changed` files would adopt on import and which changed outputs depart from the design, read over one revision with the findings the job's pages show.
    ///
    /// # Errors
    /// A layer or the record fails.
    pub fn preview_look(
        &self,
        engine: &Engine,
        snapshot: &fair_project::Snapshot<'_>,
        changed: &[RepoPath],
    ) -> Result<(Vec<fair_base::RepoEntry>, Vec<crate::Departing>), CarryError> {
        let (look, departing) = engine.look_departing(snapshot, changed, &self.state.found)?;
        Ok((look.adopted(), departing))
    }

    /// Takes what the look read under the running change, while that change still runs: it says the commits moved the branch, and sets the change aside when they change what it writes.
    pub(crate) fn take_under(&mut self, next: &mut Next, under: Under) {
        let running = self.in_slot().map(|slot| slot.change.id);
        if running != Some(under.change) {
            return;
        }
        let Under {
            change,
            from,
            head,
            commits,
            touched,
        } = under;
        next.say(Said::Moved {
            change,
            commits: commits.clone(),
            paths: touched.clone(),
        });
        let aside = !touched.is_empty();
        let state = &mut self.state;
        state.work.edit(&mut state.clock).under_read = Some(UnderSeen {
            change,
            from,
            head,
            commits,
            touched,
            extended: false,
        });
        if aside && let Some((change, seats)) = self.aside() {
            told(next, &seats, TaskEnded::SetAside);
            next.say(Said::SetAside(change));
        }
    }

    /// Puts the commits the look last read under the running change in its later briefs, and gives the change and the commits.
    ///
    /// # Errors
    /// No change runs; no commit moved the branch under it; or they changed what it writes, so it was set aside.
    pub(crate) fn extend(&mut self) -> Result<(ChangeId, Vec<OnLine>), StateFound> {
        let running = self.in_slot().map(|slot| slot.change.id);
        let state = &mut self.state;
        let seen = state
            .work
            .under_read
            .as_ref()
            .ok_or(StateFound(StateFoundKind::Unmoved))?;
        if !seen.touched.is_empty() {
            return Err(StateFound(StateFoundKind::Touches(seen.touched.clone())));
        }
        let change = running.ok_or(StateFound(StateFoundKind::NoChange))?;
        if seen.change != change {
            return Err(StateFound(StateFoundKind::Unmoved));
        }
        let commits = seen.commits.clone();
        if let Some(seen) = &mut state.work.edit(&mut state.clock).under_read {
            seen.extended = true;
        }
        Ok((change, commits))
    }

    /// The lines a brief of the running change gives of the commits a person put in its later briefs: each with its author and subject, and their diff.
    pub(crate) fn extended_lines(&self, repository: &Repository) -> Result<String, CarryError> {
        let running = self.in_slot().map(|slot| slot.change.id);
        let Some(seen) = (self.state.work.under_read.as_ref())
            .filter(|seen| seen.extended && Some(seen.change) == running)
        else {
            return Ok(String::new());
        };
        let mut out = String::from(
            "\nThese commits moved the branch under your change, and it lands on top of them; they change nothing it writes:\n",
        );
        for logged in repository.unread_since(&seen.from, &seen.head)?.commits {
            let subject = logged.message.subject();
            let _ = writeln!(out, "- {} by {}: {subject}", logged.commit, logged.author);
        }
        let diff = (repository.at(&seen.from)?).patch_to(&repository.at(&seen.head)?)?;
        let _ = writeln!(out, "\n```diff\n{}\n```", diff.to_string().trim_end());
        Ok(out)
    }
}
