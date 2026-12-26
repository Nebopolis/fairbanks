//! The engine's typed words of its decisions, facts, tells, refusals and status,
//! so every reader (the MCP edge, the command line, a feed) renders them through
//! [`fair_base::TypedText`] without matching any engine enum.

use fair_lang::FindingCites;

use crate::job::{JobCommitKind, UnbuiltKind};
use crate::reading::ReadingRefusedKind;
use crate::slot::{StuckOnKind, UnsubmittedSession};
use crate::state::StateFoundKind;
use crate::task::{NoticeKind, ReportRefusedKind};
use crate::{
    AnswerRefused, AskedWhy, Decided, Decision, JobCommit, JobStands, NoChange, Notice, Overrode,
    ReadingRefused, ReportOutcome, ReportRefused, ReviewRefused, Said, StateFound, StuckOn,
    TaskState, Unbuilt,
};

fair_base::words!(JobCommit(JobCommitKind): FindingCites {
    JobCommitKind::Change => ["change"],
    JobCommitKind::Drop => ["dropped change"],
    JobCommitKind::Rows => ["rows"],
    JobCommitKind::SettleChecks => ["settle checks"],
    JobCommitKind::Ids => ["ids"],
    JobCommitKind::Revert => ["revert"],
    JobCommitKind::Undo => ["undo"],
});

fair_base::words!(StuckOn(StuckOnKind): FindingCites {
    StuckOnKind::Broke { step, found } => [
        "step `", text(step), "` broke layer rules: ",
        each(found, "; ", |item| [then(item)]),
    ],
    StuckOnKind::Judged(refused) => [
        "result was refused: ",
        each(refused, "; ", |item| [then(item)]),
    ],
    StuckOnKind::Repeats(refused) => [
        "results were sent back too many times: ",
        each(refused, "; ", |item| [then(item)]),
    ],
    StuckOnKind::Failed { read, why } => ["read `", text(read), "` failed: ", then(why)],
    StuckOnKind::Ended { why: None } => ["session ended"],
    StuckOnKind::Ended { why: Some(why) } => ["session ended: ", then(why)],
    StuckOnKind::Unlaunched { why } => ["session could not launch or wake: ", then(why)],
    StuckOnKind::Unsubmitted(streak) if streak.refused.is_empty() => [
        text(streak.sessions.len()), " sessions in a row ended without a submit: ",
        each(&streak.sessions, "; ", |session| [then(session)]),
    ],
    StuckOnKind::Unsubmitted(streak) => [
        text(streak.sessions.len()), " sessions in a row ended without a submit: ",
        each(&streak.sessions, "; ", |session| [then(session)]),
        ". They did not get past what its last result was sent back with: ",
        each(&streak.refused, "; ", |item| [then(item)]),
    ],
});

fair_base::words!(UnsubmittedSession: FindingCites {
    UnsubmittedSession { why: Some(why), checks } => [
        then(why),
        each(checks, "", |(check, end)| [", ran `", text(check), "`: ", text(end)]),
    ],
    UnsubmittedSession { why: None, checks } => [
        "session ended",
        each(checks, "", |(check, end)| [", ran `", text(check), "`: ", text(end)]),
    ],
});

fair_base::words!(NoChange: FindingCites {
    NoChange::NoTask(direction) => ["nothing to ", text(direction)],
    NoChange::Unscoped(why) => [text(why)],
    NoChange::NoBatch => ["the pass found nothing to ask or land"],
    NoChange::Recut => ["the branch moved, so the work on the design is cut again"],
    NoChange::Unread(files) => [
        "design files do not read: ",
        each(files, ", ", |path| [cite(&fair_base::RepoPath::from(path))]),
    ],
});

fair_base::words!(Unbuilt(UnbuiltKind): FindingCites {
    UnbuiltKind::Moved { paths, rows } if paths.is_empty() && !rows.is_empty() => [
        "commits moved the branch under the change, conflicting on ties for ",
        each(rows, ", ", |row| [text(row.node().map_or_else(|| "a row".to_owned(), |k| k.to_string()))]),
    ],
    UnbuiltKind::Moved { paths, .. } if paths.is_empty() => [
        "commits moved the branch under the change, conflicting on ties",
    ],
    UnbuiltKind::Moved { paths, .. } => [
        "commits moved the branch under the change, touching ",
        each(paths, ", ", |path| [cite(path)]),
    ],
    UnbuiltKind::Unreadable(lines) => [
        "the rows file holds unreadable lines: ",
        each(lines, "; ", |line| [then(line)]),
    ],
    UnbuiltKind::EditMoved(paths) => [
        "a kept edit moved in ",
        each(paths, ", ", |path| [cite(path)]),
    ],
    UnbuiltKind::TableEdited => ["the checkout holds an edit of the ties table"],
    UnbuiltKind::Gone(commit) => [text(commit), " is no longer on its line"],
    UnbuiltKind::Conflicts {
        commit: Some(commit),
        paths,
    } => [
        "reversing ",
        cite(commit),
        " conflicts with ",
        each(paths, ", ", |path| [cite(path)]),
    ],
    UnbuiltKind::Conflicts { commit: None, paths } => [
        "it conflicts with ",
        each(paths, ", ", |path| [cite(path)]),
    ],
    UnbuiltKind::NoEdit => ["no edit is under way to reverse"],
    UnbuiltKind::NotLanded(change) => [text(change), " did not land"],
    UnbuiltKind::Undone(change) => [text(change), " was undone already"],
});

fair_base::words!(Notice(NoticeKind): FindingCites {
    NoticeKind::Unindexed => ["a shape moved and the tip has no code index, so only names reached what refers to it"],
    NoticeKind::ShapesAgain(entries) => [
        "a shape came back to already-woken outputs: ",
        each(entries, ", ", |entry| [text(entry)]),
    ],
    NoticeKind::Undecided(nodes) => [
        "a pass left nodes without a row: ",
        each(nodes, ", ", |node| [cite(node)]),
    ],
    NoticeKind::DesignLeft(nodes) => [
        "the design was left as it is, since outputs of its deliverable owe work. Run it again once they are carried: ",
        each(nodes, ", ", |node| [cite(node)]),
    ],
    NoticeKind::DesignUnfinished { of, why } => [
        "no worker finished the work on ",
        each(of, ", ", |entry| [text(entry)]),
        ", so that design stays as it was: ", then(why),
    ],
    NoticeKind::Unnamed(nodes) => [
        "nodes have no id: ",
        each(nodes, ", ", |node| [cite(node)]),
    ],
    NoticeKind::Unreached(error) => ["could not read what a result reaches: ", then(error)],
});

fair_base::words!(ReportRefused(ReportRefusedKind): FindingCites {
    ReportRefusedKind::StaleEvidence => ["No matching whole check failure on the current task and tree. Run the check again."],
    ReportRefusedKind::NoTarget => ["a concrete edit needs a node or file in node, or file paths in targets"],
    ReportRefusedKind::UnexpectedTargets => ["targets are only for concrete edit needed"],
    ReportRefusedKind::NoPlace => ["the finding names no node, path or dot"],
    ReportRefusedKind::Folder(dir) => [cite(dir), " is a folder, not a file"],
    ReportRefusedKind::NotListed(row) => ["row `", text(row), "` is not listed in your brief as a row you judge"],
    ReportRefusedKind::Unclosable(row) => ["row `", text(row), "` is not open or cannot be closed by a reviewer"],
    ReportRefusedKind::Placed { node, path } => [text(node.to_string()), " is placed in ", cite(path), ", which this task writes, so this task writes what realizes it"],
});

fair_base::words!(ReviewRefused: FindingCites {
    ReviewRefused::Ended => ["your review ended"],
    ReviewRefused::WhileChange => ["a review while a change runs closes no row"],
    ReviewRefused::Answers(why) => [then(why)],
});

fair_base::words!(AnswerRefused: FindingCites {
    AnswerRefused::Unanswered(ids) => [
        "`mismatches` says nothing of ", each(ids, ", ", |id| [text(id)]),
    ],
    AnswerRefused::NotAsked(ids) => [
        "your review was not asked about ", each(ids, ", ", |id| [text(id)]),
    ],
    AnswerRefused::NamesNoFile(id) => ["the answer on ", text(id), " names no file to write again"],
});

fair_base::words!(AskedWhy: FindingCites {
    AskedWhy::DesignWrong { edit, why } => [
        "a review says the design is wrong: ", then(why), ". The edit it proposes: ", then(edit),
    ],
    AskedWhy::NotTold { why } => [
        "a review could not tell which side is wrong: ", then(why),
    ],
    AskedWhy::ReviewLost => ["no review answered what is wrong"],
    AskedWhy::NotCleared => ["it is there after what a review said was wrong was written again"],
});

fair_base::words!(ReadingRefused(ReadingRefusedKind): FindingCites {
    ReadingRefusedKind::NoKinds => ["the reading gives no kinds, while the span changes files"],
    ReadingRefusedKind::NotInSpan(commit) => ["commit `", text(commit), "` is not in the span"],
});

fair_base::words!(ReportOutcome: FindingCites {
    ReportOutcome::Opened(id) => ["Finding saved as `", text(id), "`. It opens when the change lands."],
    ReportOutcome::Closes => ["Noted: the row closes when the change lands."],
    ReportOutcome::Woke => ["Noted: the node is placed where nothing realizes it, so no row opens and the tasks that write its file now carry the node."],
    ReportOutcome::Waits => ["The edit cannot be met; a person will decide how to proceed."],
    ReportOutcome::Refused(why) => ["Finding refused: ", then(why), "."],
    ReportOutcome::Gone => ["The task ended before the finding was taken."],
});

fair_base::words!(Overrode: FindingCites {
    Overrode::ReadsSo => ["Override recorded."],
    Overrode::ReadingDropped => ["Override recorded; current reading dropped."],
    Overrode::SetAside(change) => ["Override recorded; ", text(change), " set aside."],
    Overrode::RunsAgain { commit } => ["Override recorded; ", text(commit), " will run again."],
    Overrode::Stands { commit, undo } if undo.is_empty() => [
        "Override recorded; ", text(commit), " stands.",
    ],
    Overrode::Stands { commit, undo } => [
        "Override recorded; ", text(commit), " stands. Undo ",
        each(undo, ", ", |change| [text(change)]), " to restore its lines.",
    ],
});

fair_base::words!(Decided: FindingCites {
    Decided::Rebuild { change } => ["rebuild ", text(change)],
    Decided::SetAside { change } => ["set aside ", text(change)],
    Decided::Retry { change, task, model: Some(model) } => [
        "retry ", text(change), "/", text(task), " keeping any saved edits on ", text(model),
    ],
    Decided::Retry { change, task, model: None } => [
        "retry ", text(change), "/", text(task), " keeping any saved edits",
    ],
    Decided::StartOver { change, task, discard: _, model: Some(model) } => [
        "start over ", text(change), "/", text(task), " discarding saved edits on ", text(model),
    ],
    Decided::StartOver { change, task, discard: _, model: None } => [
        "start over ", text(change), "/", text(task), " discarding saved edits",
    ],
    Decided::Drop { change } => ["drop ", text(change)],
    Decided::LandAccepted { change } => ["land what ", text(change), " accepted"],
    Decided::RevertEdit { commit } => ["revert edit ", text(commit)],
    Decided::Continue { commit } => ["continue cascade for ", text(commit)],
    Decided::GoOn { change, task } => ["go on with ", text(change), "/", text(task)],
    Decided::FollowAgain { path } => ["follow ", cite(path), " again"],
    Decided::Agree { row, .. } => ["agree ", text(row)],
    Decided::Refuse { row, .. } => ["refuse ", text(row)],
    Decided::CloseOutdated { rows, .. } => [
        "close outdated ", each(rows, ", ", |row| [text(row)]),
    ],
    Decided::Investigate { mismatch } => ["investigate ", text(mismatch), " again"],
    Decided::LetStand { mismatch } => ["let ", text(mismatch), " stand"],
});

fair_base::words!(Decision: FindingCites {
    Decision::Conflict { change, paths } => [
        "conflict landing ", text(change), " over ",
        each(paths, ", ", |path| [cite(path)]),
        " [offers: rebuild, set_aside]",
    ],
    Decision::Stuck { change, task, on, reverts: Some(commit), lands_accepted: true } => [
        text(change), "/", text(task), " stuck (", then(on),
        ") [offers: retry, start_over (person only, show change for discard token), land_accepted, drop, revert_edit(", text(commit), ")]",
    ],
    Decision::Stuck { change, task, on, reverts: Some(commit), lands_accepted: false } => [
        text(change), "/", text(task), " stuck (", then(on),
        ") [offers: retry, start_over (person only, show change for discard token), drop, revert_edit(", text(commit), ")]",
    ],
    Decision::Stuck { change, task, on, reverts: None, lands_accepted: true } => [
        text(change), "/", text(task), " stuck (", then(on),
        ") [offers: retry, start_over (person only, show change for discard token), land_accepted, drop]",
    ],
    Decision::Stuck { change, task, on, reverts: None, lands_accepted: false } => [
        text(change), "/", text(task), " stuck (", then(on),
        ") [offers: retry, start_over (person only, show change for discard token), drop]",
    ],
    Decision::Uncarried { change, task, row, commits, departures } if departures.is_empty() => [
        text(change), "/", text(task), " cannot carry edit (",
        each(commits, ", ", |commit| [text(commit)]), "): ", then(row.text()),
        " [offers: go_on, revert_edit]",
    ],
    Decision::Uncarried { change, task, row, commits, departures } => [
        text(change), "/", text(task), " cannot carry edit (",
        each(commits, ", ", |commit| [text(commit)]), "): ", then(row.text()),
        "; departures: ", then(departures),
        " [offers: go_on, revert_edit]",
    ],
    Decision::Blast { nodes, tasks, commits, .. } => [
        "blast of ", each(commits, ", ", |commit| [text(commit)]), ": ",
        text(nodes.len()), " nodes, ", text(tasks.len()), " tasks [offers: continue, revert_edit]",
    ],
    Decision::Departs { path, what, commits } => [
        cite(path), " departs after ", each(commits, ", ", |commit| [text(commit)]),
        ": ", then(what), " [offers: follow_again, revert_edit]",
    ],
    Decision::Unchanged { row } => [
        text(row.id()), " answers its code carries a changed node as it stands: ",
        then(row.text()), " [offers a person: agree, refuse]",
    ],
    Decision::Outdated { rows } => [
        text(rows.len()), " reported rows whose place changed since the report: ",
        each(rows, "; ", |row| [text(row.id()), ": ", then(row.text())]),
        " [offers a person: close_outdated]",
    ],
    Decision::Mismatch { id, what, asked } => [
        "the code departs from its design (", text(id), "): ", text(what), "; ", then(asked),
        " [offers: investigate; a person also: let_stand]",
    ],
});

fair_base::words!(JobStands: FindingCites {
    JobStands::Finished => ["finished"],
    JobStands::OffBranch => ["off branch"],
    JobStands::Refused {
        kind: Some(kind),
        paths,
    } => [
        "land of ", then(kind), " refused over ",
        each(paths, ", ", |path| [cite(path)]),
        ". Put back or commit the edits to those paths",
    ],
    JobStands::Refused { kind: None, paths } => [
        "land refused over ",
        each(paths, ", ", |path| [cite(path)]),
        ". Put back or commit the edits to those paths",
    ],
    JobStands::Decides { kind } => ["waiting on decision (", text(kind), ")"],
    JobStands::Queued => ["queued"],
    JobStands::Working => ["working"],
    JobStands::NoTaskReady { change } => ["working on ", text(change), " (no task ready)"],
    JobStands::Paused => ["paused"],
    JobStands::Checking => ["checking"],
    JobStands::Settled => ["settled"],
    JobStands::Owing => ["not settled while rows stand on changed nodes"],
});

fair_base::words!(TaskState: FindingCites {
    TaskState::Waiting => ["waiting"],
    TaskState::Settled { .. } => ["settled"],
    TaskState::NeedsSeat { .. } => ["needs a seat"],
    TaskState::Working { .. } => ["working"],
    TaskState::Handed { .. } => ["handed back"],
    TaskState::Accepted => ["accepted"],
    TaskState::Unfinished => ["unfinished; its change lands what it accepted"],
    TaskState::Stuck(on) => ["stuck (", then(on), ")"],
});

fair_base::words!(StateFound(StateFoundKind): FindingCites {
    StateFoundKind::NoChange => ["no change is in the slot"],
    StateFoundKind::ChangeRuns => ["a change is already running"],
    StateFoundKind::NotDone => ["the change's tasks are not all accepted"],
    StateFoundKind::NoneAccepted => ["no task of the change has an accepted result"],
    StateFoundKind::LandsWhole => [
        "the change lands whole or is dropped, since its land records all its tasks as one",
    ],
    StateFoundKind::Landing => ["a land is under way"],
    StateFoundKind::Dropped => ["the change is dropped, its files discarded, and its land holds only rows"],
    StateFoundKind::Conflicted => ["the change's land met a conflict"],
    StateFoundKind::EditClean => ["no edit is under way"],
    StateFoundKind::EditReading => ["the edit's commits are being read"],
    StateFoundKind::NoTask => ["the change has no such task"],
    StateFoundKind::Task(state) => ["the task is ", then(state)],
    StateFoundKind::Moved => ["the state moved past the read"],
    StateFoundKind::NoBlast => ["no cascade waits on a blast decision"],
    StateFoundKind::NoDeparture => ["no decision on that departing output is open"],
    StateFoundKind::NoUnchanged => ["no decision on that unchanged row is open"],
    StateFoundKind::NoOutdated => ["a row it names is not among the outdated rows open"],
    StateFoundKind::NoMismatch => ["no decision on that mismatch is open"],
    StateFoundKind::PersonDecides => ["only a person makes this choice"],
    StateFoundKind::NoTaskDecision => ["no decision on that task is open"],
    StateFoundKind::Unmoved => ["no commit moved the branch under the running change"],
    StateFoundKind::Touches(paths) => [
        "commits under the change touched ",
        each(paths, ", ", |path| [cite(path)]),
    ],
    StateFoundKind::OtherChange(change) => [text(change), " is not the change in the slot"],
    StateFoundKind::OtherEdit(commit) => [text(commit), " is not the edit under way"],
});

fair_base::words!(Said: FindingCites {
    Said::Notice(notice) => [then(notice)],
    Said::Stuck { change, task, on } => [text(change), "/", text(task), " stuck: ", then(on)],
    Said::Uncarried { change, task } => [
        text(change), "/", text(task), " cannot carry the edit under way",
    ],
    Said::Departs(path) => [cite(path), " still departs from the design after a follow"],
    Said::Conflicted(change) => ["conflict landing ", text(change)],
    Said::BlastAsked { commit } => ["cascade blast decision asked for edit ", text(commit)],
    Said::Opened(rows) => [
        "opened ", text(rows.len()), " row(s): ",
        each(rows, "; ", |row| [text(row.id()), ": ", then(row.text())]),
    ],
    Said::Closed(rows) => [
        "closed ", text(rows.len()), " row(s): ",
        each(rows, ", ", |row| [text(row.id())]),
    ],
    Said::Accepted(task) => ["accepted ", text(task)],
    Said::Began { change, tasks, .. } => [
        "began ", text(change), " (", text(tasks.len()), " task(s))",
    ],
    Said::Landed { kind, at, change: Some(change), .. } => [
        "landed ", then(kind), " ", text(change), " at ", cite(at.id()),
    ],
    Said::Landed { kind, at, change: None, .. } => [
        "landed ", then(kind), " at ", cite(at.id()),
    ],
    Said::Unchanged(kind) => [then(kind), " changed no file"],
    Said::Unbuilt { kind, why } => ["could not build ", then(kind), ": ", then(why)],
    Said::Refused { kind, paths, git } => [
        "land of ", then(kind), " refused over ",
        each(paths, ", ", |path| [cite(path)]), ": ", then(git),
    ],
    Said::Unrestored { kind, paths, git } => [
        "land of ", then(kind), " did not restore ",
        each(paths, ", ", |path| [cite(path)]), ": ", then(git),
    ],
    Said::LandFailed(error) => ["land failed: ", then(error)],
    Said::SetAside(change) => ["set aside ", text(change)],
    Said::Moved { change, paths, .. } if paths.is_empty() => [
        "branch moved under ", text(change),
    ],
    Said::Moved { change, paths, .. } => [
        "branch moved under ", text(change), ", touching ",
        each(paths, ", ", |path| [cite(path)]),
    ],
    Said::Extended { change, commits } => [
        "extended ", text(change), " with ", text(commits.len()), " commit(s)",
    ],
    Said::Dropped(change) => ["dropped ", text(change)],
    Said::LandsAccepted(change) => ["ended ", text(change), ", landing what it accepted"],
    Said::Lost(change) => ["lost ", text(change), " on restart"],
    Said::ReadingDropped => ["reading dropped. Resume the job to read the commits again"],
    Said::Overridden(overrode) => [then(overrode)],
    Said::Ended { tip: Some(tip), dropped: Some(change) } => [
        "job ended at ", cite(tip.id()), ", dropping ", text(change),
    ],
    Said::Ended { tip: Some(tip), dropped: None } => ["job ended at ", cite(tip.id())],
    Said::Ended { tip: None, dropped: Some(change) } => [
        "job ended, dropping ", text(change),
    ],
    Said::Ended { tip: None, dropped: None } => ["job ended"],
    Said::Unplanned(why) => ["no change: ", then(why)],
    Said::Stale(outputs) => [
        "stale outputs: ", each(outputs, ", ", |entry| [text(entry)]),
    ],
    Said::Settled(at) => ["settled at ", cite(at.id())],
    Said::Gaps { at, gaps } if gaps.is_empty() => [
        "no gap holds at ", cite(at.id()), " now",
    ],
    Said::Gaps { at, gaps } => [
        text(gaps.len()), " gap(s), what nothing checks, hold at ", cite(at.id()), ", which fail nothing: ",
        each(gaps.shown(), "; ", |line| [text(line)]),
        each((gaps.left() > 0).then_some(gaps.left()), "", |left| [
            "; and ", text(left), " more",
        ]),
    ],
    Said::ChecksFailed { at, failed, .. } => [
        "settled at ", cite(at.id()), " where ",
        each(failed, ", ", |result| [text(result.check())]),
        " did not pass",
    ],
    Said::LooksInto(found) => [
        "a review looks into what departs from its design: ",
        each(found, "; ", |(id, what)| [text(id), ": ", text(what)]),
    ],
    Said::Mismatched { id, what, asked } => [
        "the code departs from its design (", text(id), "): ", text(what), "; ", then(asked),
    ],
    Said::Owed { at, rows, .. } => [
        "not settled at ", cite(at.id()), ":",
        each(rows.first(), "", |_| [
            " rows stand on changed nodes: ",
            each(rows, ", ", |row| [text(row)]),
            ".",
        ]),
    ],
    Said::PassSaid(said) => ["pass: ", each(said, "; ", |item| [then(item)])],
    Said::PassEnded(open) => ["pass ended with ", text(open), " open decision(s)"],
    Said::RowsWait(lines) => [
        "rows wait on unreadable lines: ",
        each(lines, "; ", |line| [then(line)]),
    ],
    Said::Failed { read, error } => ["read `", text(read), "` failed: ", then(error)],
});
