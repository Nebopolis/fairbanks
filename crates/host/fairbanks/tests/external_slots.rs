//! End-to-end integration tests for [`fair_protocol::HostMode::External`]:
//! `poll`, `bind`, `unbind`, blocking `check`, parallel worktree isolation,
//! `SentBack` and `ask`/`answer` delivery, `keep_edits`, and `fairbanks serve`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]
#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use common::{FakeBackend, Plain as _, Shows as _};
use fair_carry::{JobStands, Tell, Verdict};
use fair_os::Disk;
use fair_protocol::calls::{self, Connection, HostCall as _};
use fair_protocol::events::{EventChoice, Fact, Ruling, Told};
use fair_protocol::statements::{ReviewEnd, ReviewOf, ReviewRange};
use fair_protocol::views::{Brief, CheckReply, PollReply, ReviewReply, Reviewing, SlotKind};
use fair_protocol::{CallRefused, Caller, EventId, HostMode, OnDisk, Service, SlotId};

const PROJECT: &str = "# fair 1.0\n";
const CODE_PROJECT: &str = "# fair 1.0\nvia deliver.code { path = \"..\" }\ndeliver.check smoke { program = \"true\", args = [] }\n";
const CODE_DESIGN: &str = "# fair\nconst max_items: int = 100\n";
const MANIFEST: &str =
    "[package]\nname = \"extitems\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n";
const CODE_BODY: &str =
    "//! External test crate.\n\n/// Maximum items.\npub const MAX_ITEMS: i64 = 100;\n";

const GUIDE_A: &str = "deliver.page guide_a { path = \"../docs/a.md\", reach = internals, polish = false, about = \"Guide A.\", covers = { alpha } }\n";
const GUIDE_B: &str = "deliver.page guide_b { path = \"../docs/b.md\", reach = internals, polish = false, about = \"Guide B.\", covers = { beta } }\n";
const ALPHA_FAIR: &str = "# fair\nconst alpha_max: int = 10\n";
const BETA_FAIR: &str = "# fair\nconst beta_max: int = 20\n";

struct Repo(PathBuf);

impl Repo {
    fn new(name: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "fair-host-external-{name}-{}-{n}",
            std::process::id()
        ));
        let _ = Disk::remove_dir(&dir);
        Disk::make_dir(&dir.join("design")).unwrap();
        let repo = Self(dir);
        repo.git(&["init", "--quiet", "-b", "main"]);
        repo.git(&["config", "user.name", "Test"]);
        repo.git(&["config", "user.email", "test@example.com"]);
        repo.git(&["config", "commit.gpgsign", "false"]);
        repo
    }

    fn git(&self, args: &[&str]) -> String {
        common::git_in(&self.0, args)
    }

    fn write(&self, path: &str, text: &str) {
        common::write_design(&self.0, path, text);
    }

    fn commit(&self, msg: &str) {
        self.git(&["add", "."]);
        self.git(&["commit", "--quiet", "-m", msg]);
    }

    fn file(&self, path: &str) -> String {
        common::text_of(self.0.join(path)).unwrap()
    }

    fn start_external(&self) -> std::sync::Arc<fair_host::Host> {
        let backend = FakeBackend::new();
        let options = common::options(backend.index(), false);
        let host = common::external(&self.0, options).unwrap();
        host.poke();
        host
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = Disk::remove_dir(&self.0);
    }
}

fn poll_until(
    host: &dyn Service,
    since: Option<EventId>,
    mut pred: impl FnMut(&PollReply) -> bool,
) -> PollReply {
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut seen_told: Vec<String> = Vec::new();
    let mut cursor = since;
    loop {
        let reply = host
            .poll(calls::Poll {
                since: cursor,
                wait_secs: Some(1),
            })
            .unwrap();
        cursor = reply.cursor;
        if pred(&reply) {
            return reply;
        }
        for active in &reply.active_slots {
            for notice in &active.told {
                seen_told.push(format!(
                    "{} (wakes={}): {}",
                    active.worker,
                    notice.wakes,
                    common::render_told(&notice.told)
                ));
            }
        }
        assert!(
            Instant::now() < deadline,
            "poll timed out waiting for condition;\nseen_told:\n{}\nlast reply: {reply:#?}",
            seen_told.join("\n")
        );
    }
}

/// Completes one code-layer task (`module_map`, `Cargo.toml`, `skeleton`, `bodies`, or `comments`)
/// in `worktree`, returning `true` when it exercised a blocking `check` call on the bodies task.
fn complete_code_task(
    host: &dyn Service,
    caller: &Caller,
    worktree: &Path,
    brief_text: &str,
) -> bool {
    let mut ran_check = false;
    if brief_text.contains("placed nowhere yet") {
        let report = host
            .ties(
                caller,
                fair_carry::toolbox::Ties {
                    put: vec![fair_carry::toolbox::Binding::Places {
                        node: "max_items".parse().unwrap(),
                        file: "src/lib.rs".parse().unwrap(),
                        item: None,
                    }],
                    preflight: true,
                    ..fair_carry::toolbox::Ties::default()
                },
            )
            .unwrap();
        assert_ne!(report, "");
    } else if brief_text.contains("Cargo.toml")
        && !brief_text.contains("src/lib.rs`, the copy of")
        && !brief_text.contains("src/lib.rs`, from its copy")
        && !brief_text.contains("Review the comments")
    {
        common::write(worktree.join("Cargo.toml"), MANIFEST);
    } else if brief_text.contains("src/lib.rs`, the copy of") {
        let copy_path = brief_text
            .lines()
            .find_map(|line| {
                let first = line.split('`').nth(1)?;
                (line.contains(", the copy of ") && first.ends_with("src/lib.rs")).then_some(first)
            })
            .expect("skeleton copy path in brief");
        let abs = worktree.join(copy_path);
        if let Some(parent) = abs.parent() {
            Disk::make_dir(parent).unwrap();
        }
        common::write(abs, CODE_BODY);
        let report = host
            .ties(
                caller,
                fair_carry::toolbox::Ties {
                    put: vec![fair_carry::toolbox::Binding::Carries {
                        node: "max_items".parse().unwrap(),
                        file: "src/lib.rs".parse().unwrap(),
                        item: Some("MAX_ITEMS".parse().unwrap()),
                    }],
                    preflight: true,
                    ..fair_carry::toolbox::Ties::default()
                },
            )
            .unwrap();
        assert_ne!(report, "");
    } else if brief_text.contains("src/lib.rs`, from its copy") {
        Disk::make_dir(&worktree.join("src")).unwrap();
        common::write(worktree.join("src/lib.rs"), CODE_BODY);
        let ties_report = host
            .ties(
                caller,
                fair_carry::toolbox::Ties {
                    preflight: true,
                    ..fair_carry::toolbox::Ties::default()
                },
            )
            .unwrap();
        assert_ne!(ties_report, "");

        let check_reply = host.check(caller, common::check_call("smoke")).unwrap();
        match check_reply {
            CheckReply::Ran { result, .. } => {
                assert!(result.outcome().passed(), "{result:?}");
                ran_check = true;
            }
            CheckReply::Queued(status) => {
                panic!("external worker check must block and return Ran, got Queued({status:?})");
            }
        }
    } else if !brief_text.contains("Review the comments")
        && Disk::exists(&worktree.join("src/lib.rs"))
    {
        common::write(worktree.join("src/lib.rs"), CODE_BODY);
    }
    host.submit(
        caller,
        calls::Submit {
            summary: fair_base::SentWords::for_test("completed task"),
            ..calls::Submit::default()
        },
    )
    .unwrap();
    ran_check
}

#[test]
fn external_multi_layer_code_carry_ties_blocking_check_and_settle() {
    let repo = Repo::new("code-carry");
    repo.write("design/project.fair", CODE_PROJECT);
    repo.write("design/items.fair", CODE_DESIGN);
    repo.commit("Initial code design");

    let host = repo.start_external();
    assert_eq!(host.status(calls::Status {}).mode, HostMode::External);

    let mut cursor: Option<EventId> = None;
    let mut saw_blocking_check = false;
    let mut completed_tasks = 0usize;

    for _ in 0..24 {
        let poll = poll_until(host.as_ref(), cursor, |reply| {
            !reply.open_slots.is_empty()
                || reply.active_slots.iter().any(|slot| !slot.told.is_empty())
                || (reply.stands == JobStands::Settled && reply.checks_running == 0)
        });
        cursor = poll.cursor;

        if poll.stands == JobStands::Settled
            && poll.open_slots.is_empty()
            && poll.checks_running == 0
        {
            break;
        }

        for open in &poll.open_slots {
            assert_eq!(open.kind, SlotKind::Task);
            assert_ne!(open.tools, Vec::<String>::new());
            let bound = host
                .bind(calls::Bind {
                    slot: open.slot,
                    worker: None,
                    include_brief: false,
                })
                .unwrap();
            assert!(bound.brief.is_none());
            assert!(Disk::exists(&bound.worktree));
            let caller = Caller::worker(&bound.worker);
            let Brief::Task(task_brief) = host.brief(&caller, calls::Brief {}).unwrap() else {
                panic!("expected task brief");
            };
            saw_blocking_check |= complete_code_task(
                host.as_ref(),
                &caller,
                &bound.worktree,
                &task_brief.task.to_string(),
            );
            completed_tasks += 1;
        }

        for active in &poll.active_slots {
            for notice in &active.told {
                assert!(
                    !matches!(
                        notice.told,
                        Told::Engine(Tell::Judged {
                            verdict: Verdict::SentBack { .. } | Verdict::Stuck { .. },
                            ..
                        })
                    ),
                    "unexpected refusal on {}: {}",
                    active.worker,
                    common::render_told(&notice.told)
                );
                if notice.wakes && matches!(notice.told, Told::NewTask) {
                    let caller = Caller::worker(&active.worker);
                    let brief = host.brief(&caller, calls::Brief {}).unwrap().as_str();
                    saw_blocking_check |=
                        complete_code_task(host.as_ref(), &caller, &active.worktree, &brief);
                    completed_tasks += 1;
                }
            }
        }
    }

    let final_poll = host
        .poll(calls::Poll {
            since: cursor,
            wait_secs: Some(0),
        })
        .unwrap();
    assert_eq!(final_poll.stands, JobStands::Settled, "{final_poll:#?}");
    assert!(
        final_poll.active_slots.iter().all(|slot| !slot.working),
        "all retained seats must be idle after settle: {final_poll:#?}"
    );
    assert!(
        completed_tasks >= 2,
        "expected multiple layers, ran {completed_tasks}"
    );
    assert!(saw_blocking_check, "expected blocking check on bodies task");
    assert_eq!(repo.file("src/lib.rs"), CODE_BODY);

    host.finish(calls::Finish {
        design: fair_project::DesignAtFinish::Merge,
    })
    .unwrap();
}

#[test]
fn external_parallel_seats_isolate_worktrees_and_deliver_sent_back() {
    let repo = Repo::new("parallel-sentback");
    repo.write(
        "design/project.fair",
        &format!("{PROJECT}{GUIDE_A}{GUIDE_B}"),
    );
    repo.write("design/alpha/alpha.fair", ALPHA_FAIR);
    repo.write("design/beta/beta.fair", BETA_FAIR);
    repo.commit("Two independent guides");

    let host = repo.start_external();
    let poll = poll_until(host.as_ref(), None, |reply| reply.open_slots.len() == 2);
    assert_eq!(poll.open_slots.len(), 2);
    assert_ne!(poll.open_slots[0].slot, poll.open_slots[1].slot);
    assert_ne!(poll.open_slots[0].worktree, poll.open_slots[1].worktree);

    let b0 = host
        .bind(calls::Bind {
            slot: poll.open_slots[0].slot,
            worker: None,
            include_brief: true,
        })
        .unwrap();
    let b1 = host
        .bind(calls::Bind {
            slot: poll.open_slots[1].slot,
            worker: None,
            include_brief: true,
        })
        .unwrap();
    assert_ne!(b0.worker, b1.worker);
    assert_ne!(b0.worktree, b1.worktree);
    assert!(Disk::exists(&b0.worktree));
    assert!(Disk::exists(&b1.worktree));

    // Confirm second bind on an already-bound slot is refused.
    assert!(
        host.bind(calls::Bind {
            slot: b0.slot,
            worker: None,
            include_brief: false,
        })
        .is_err()
    );

    let b0_brief = b0.brief.as_ref().expect("inline brief requested").as_str();
    let (page0, text0, page1, text1) = if b0_brief.contains("docs/a.md") {
        (
            "docs/a.md",
            "# Guide A\n\nGuide A.\n\n## Alpha\n\nAlpha max is 10. Valid guide zero.\n",
            "docs/b.md",
            "# Guide B\n\nGuide B.\n\n## Beta\n\nBeta max is 20. Valid guide one.\n",
        )
    } else {
        (
            "docs/b.md",
            "# Guide B\n\nGuide B.\n\n## Beta\n\nBeta max is 20. Valid guide zero.\n",
            "docs/a.md",
            "# Guide A\n\nGuide A.\n\n## Alpha\n\nAlpha max is 10. Valid guide one.\n",
        )
    };

    // Submit an out-of-grant file from worker 0 to trigger SentBack.
    common::write(b0.worktree.join("outside.txt"), "not allowed\n");
    host.submit(
        &Caller::worker(&b0.worker),
        calls::Submit {
            summary: fair_base::SentWords::for_test("bad write"),
            ..calls::Submit::default()
        },
    )
    .unwrap();

    // Poll must deliver SentBack with wakes=true on worker 0.
    let mut cursor = poll.cursor;
    let sent_back_poll = poll_until(host.as_ref(), cursor, |reply| {
        reply.active_slots.iter().any(|slot| {
            slot.worker == b0.worker
                && slot.told.iter().any(|notice| {
                    notice.wakes
                        && matches!(
                            notice.told,
                            Told::Engine(Tell::Judged {
                                verdict: Verdict::SentBack { .. },
                                ..
                            })
                        )
                })
        })
    });
    cursor = sent_back_poll.cursor;

    // Remove the out-of-grant file, then write valid outputs in both isolated worktrees and submit both concurrently.
    Disk::remove_file(&b0.worktree.join("outside.txt")).unwrap();
    submit_page(host.as_ref(), &b0.worker, &b0.worktree, page0, text0);
    submit_page(host.as_ref(), &b1.worker, &b1.worktree, page1, text1);

    let settled = poll_until(host.as_ref(), cursor, |reply| {
        reply.stands == JobStands::Settled && reply.checks_running == 0
    });
    assert_eq!(settled.stands, JobStands::Settled);
    assert!(settled.active_slots.iter().all(|slot| !slot.working));
    assert!(repo.file("docs/a.md").contains("Valid guide"));
    assert!(repo.file("docs/b.md").contains("Valid guide"));
}

fn ask_and_answer(
    host: &dyn Service,
    worker: &fair_agent::SessionId,
    cursor: Option<EventId>,
) -> PollReply {
    let ask_event = host
        .ask(
            &Caller::worker(worker),
            calls::Ask {
                question: fair_base::SentWords::for_test("Use concise headings?"),
            },
        )
        .unwrap();
    let asked_poll = poll_until(host, cursor, |reply| reply.open_events.contains(&ask_event));
    assert!(
        asked_poll
            .events
            .iter()
            .any(|ev| { ev.id() == ask_event && matches!(ev.fact(), Fact::Asked(_)) })
    );
    host.answer(
        &Caller::default(),
        calls::Answer {
            id: ask_event,
            text: fair_base::SentWords::for_test("Yes, keep headings concise."),
            reverses: None,
        },
    )
    .unwrap();
    poll_until(host, asked_poll.cursor, |reply| {
        reply.active_slots.iter().any(|active| {
            active.worker == *worker
                && active.told.iter().any(|notice| {
                    notice.wakes
                        && matches!(
                            notice.told,
                            Told::Ruled(Ruling::Answered { event, .. }) if event == ask_event
                        )
                })
        })
    })
}

#[test]
fn external_ask_answer_and_unbind_keep_edits_roundtrip() {
    let repo = Repo::new("ask-unbind-keep");
    repo.write("design/project.fair", &format!("{PROJECT}{GUIDE_A}"));
    repo.write("design/alpha/alpha.fair", ALPHA_FAIR);
    repo.commit("Single guide");

    let host = repo.start_external();
    let poll = poll_until(host.as_ref(), None, |reply| !reply.open_slots.is_empty());
    let slot = poll.open_slots[0].slot;
    let bound1 = host
        .bind(calls::Bind {
            slot,
            worker: None,
            include_brief: false,
        })
        .unwrap();
    let w1 = bound1.worker.clone();
    let _ = host.brief(&Caller::worker(&w1), calls::Brief {}).unwrap();

    // 1. Worker asks a question; orchestrator sees it in open_events and answers it.
    let answered_poll = ask_and_answer(host.as_ref(), &w1, poll.cursor);

    // 2. Worker writes partial uncommitted edits, then orchestrator unbinds with keep_edits=true.
    let draft_text = "# Guide A\n\nGuide A.\n\n## Alpha\n\nAlpha max is 10; work-in-progress edit saved across unbind.\n";
    Disk::make_dir(&bound1.worktree.join("docs")).unwrap();
    common::write(bound1.worktree.join("docs/a.md"), draft_text);

    host.unbind(calls::Unbind {
        worker: w1,
        keep_edits: true,
        reason: Some(fair_base::SentWords::for_test("context limit reached")),
    })
    .unwrap();

    // 3. Slot re-opens with kept=true; binding a fresh worker preserves the uncommitted edit on disk.
    let reopened = poll_until(host.as_ref(), answered_poll.cursor, |reply| {
        reply.open_slots.iter().any(|open| open.kept)
    });
    let kept_slot = reopened
        .open_slots
        .iter()
        .find(|open| open.kept)
        .expect("reopened kept slot");
    assert_eq!(
        reopened.retired,
        Vec::new(),
        "orchestrator unbind should not echo back in poll.retired"
    );
    let bound2 = host
        .bind(calls::Bind {
            slot: kept_slot.slot,
            worker: None,
            include_brief: false,
        })
        .unwrap();
    assert_ne!(bound2.worker, bound1.worker);
    assert!(bound2.brief.is_none());
    assert_eq!(
        common::text_of(bound2.worktree.join("docs/a.md")).unwrap(),
        draft_text,
        "replacement worktree must hold worker 1's saved edits right after bind"
    );
    let Brief::Task(task_brief) = host
        .brief(&Caller::worker(&bound2.worker), calls::Brief {})
        .unwrap()
    else {
        panic!("expected task brief");
    };
    assert!(task_brief.kept, "replacement brief must mark kept=true");

    // 4. Worker 2 finishes and submits; job settles and finish cleans up.
    host.submit(
        &Caller::worker(&bound2.worker),
        calls::Submit {
            summary: fair_base::SentWords::for_test("finished from kept edits"),
            ..calls::Submit::default()
        },
    )
    .unwrap();
    let settled = poll_until(host.as_ref(), reopened.cursor, |reply| {
        reply.stands == JobStands::Settled && reply.checks_running == 0
    });
    assert_eq!(settled.stands, JobStands::Settled);
    assert_eq!(repo.file("docs/a.md"), draft_text);

    host.finish(calls::Finish {
        design: fair_project::DesignAtFinish::Merge,
    })
    .unwrap();
    assert!(!Disk::exists(&bound2.worktree));
}

#[test]
fn serve_subcommand_binds_custom_socket_and_exits_on_finish() {
    let repo = Repo::new("serve-cli");
    repo.write("design/project.fair", &format!("{PROJECT}{GUIDE_A}"));
    repo.write("design/alpha/alpha.fair", ALPHA_FAIR);
    repo.commit("Guide for serve CLI test");

    let sock_dir = fair_os::Scratch::new().unwrap();
    let sock_path = sock_dir.path().join("custom/fair.sock");
    let sock_for_thread = sock_path.clone();
    let repo_for_thread = repo.0.clone();

    let serve_thread = std::thread::spawn(move || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_fairbanks"));
        cmd.args(["serve", "-C"])
            .arg(&repo_for_thread)
            .arg("--socket")
            .arg(&sock_for_thread)
            .args(["--deliverables", "page,design"]);
        fair_os::Runner::wait(
            &fair_os::Processes,
            fair_os::Run::new(cmd, Duration::from_secs(30)),
        )
        .unwrap()
    });

    let deadline = Instant::now() + Duration::from_secs(10);
    let client = loop {
        if let Some(client) = OnDisk
            .standing_at(&sock_path, Caller::default())
            .client()
            .unwrap()
        {
            break client;
        }
        assert!(
            Instant::now() < deadline,
            "fairbanks serve did not bind {}",
            sock_path.display()
        );
        std::thread::sleep(Duration::from_millis(25));
    };
    let conn = Connection::Socket(client);

    let status = calls::Status {}.on(&conn).answered().expect("status");
    assert_eq!(status.mode, HostMode::External);
    assert_eq!(
        status.deliverables.map(|active| active.to_string()),
        Some("design, page".to_owned())
    );

    let deadline = Instant::now() + Duration::from_secs(15);
    let mut cursor = None;
    loop {
        let poll = calls::Poll {
            since: cursor,
            wait_secs: Some(1),
        }
        .on(&conn)
        .unwrap();
        cursor = poll.cursor;
        if !poll.open_slots.is_empty() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "serve did not expose an open slot: {poll:#?}"
        );
    }

    calls::Finish {
        design: fair_project::DesignAtFinish::Merge,
    }
    .on(&conn)
    .unwrap();

    let end = serve_thread.join().expect("serve thread joined");
    assert!(end.succeeded(), "serve failed: {end}");
    assert_eq!(Path::new(end.printed().out().to_string().trim()), sock_path);
}

fn submit_page(
    host: &dyn Service,
    worker: &fair_agent::SessionId,
    worktree: &Path,
    rel: &str,
    text: &str,
) {
    let full = worktree.join(rel);
    if let Some(parent) = full.parent() {
        Disk::make_dir(parent).unwrap();
    }
    common::write(full, text);
    host.submit(
        &Caller::worker(worker),
        calls::Submit {
            summary: fair_base::SentWords::for_test("wrote guide"),
            ..calls::Submit::default()
        },
    )
    .unwrap();
}

fn run_external_review(host: &dyn Service, cursor: Option<EventId>) {
    let review_reply = host
        .review(calls::Review {
            of: ReviewOf::Reviewer(ReviewRange::Next),
        })
        .unwrap();
    let ReviewReply::Reviewer(Reviewing::Open {
        slot: review_slot, ..
    }) = review_reply
    else {
        panic!("expected Reviewing::Open, got {review_reply:?}");
    };
    assert!(matches!(review_slot, SlotId::Reviewer(_)));
    // Calling `review` again while the reviewer slot is still open must return `Reviewing::Open`, not `Reviewing::Read`.
    let repeat_reply = host
        .review(calls::Review {
            of: ReviewOf::Reviewer(ReviewRange::Next),
        })
        .unwrap();
    assert!(
        matches!(
            repeat_reply,
            ReviewReply::Reviewer(Reviewing::Open { slot, .. }) if slot == review_slot
        ),
        "second review while slot open must return Reviewing::Open, got {repeat_reply:?}"
    );
    let review_poll = poll_until(host, cursor, |r| {
        r.open_slots.iter().any(|s| s.slot == review_slot)
    });
    assert!(
        review_poll
            .open_slots
            .iter()
            .any(|s| s.slot == review_slot && s.kind == SlotKind::Reviewer)
    );
    let rev_bound = host
        .bind(calls::Bind {
            slot: review_slot,
            worker: None,
            include_brief: false,
        })
        .unwrap();
    assert!(rev_bound.brief.is_none());
    let rev_caller = Caller::worker(&rev_bound.worker);
    assert!(matches!(
        host.brief(&rev_caller, calls::Brief {}).unwrap(),
        Brief::Review(_)
    ));
    host.reviewed(
        &rev_caller,
        calls::Reviewed {
            end: ReviewEnd::default(),
        },
    )
    .unwrap();
    let after_review = host
        .poll(calls::Poll {
            since: review_poll.cursor,
            wait_secs: Some(0),
        })
        .unwrap();
    assert_eq!(after_review.open_slots, Vec::new());
    assert!(
        after_review
            .retired
            .iter()
            .any(|r| r.slot == review_slot && r.worker == rev_bound.worker),
        "completed reviewer must appear in poll.retired: {after_review:#?}"
    );
}

fn take_task_slot(host: &dyn Service, poll: &PollReply) -> (fair_agent::SessionId, PathBuf) {
    if let Some(open) = poll.open_slots.iter().find(|s| s.kind == SlotKind::Task) {
        let bound = host
            .bind(calls::Bind {
                slot: open.slot,
                worker: None,
                include_brief: false,
            })
            .unwrap();
        let _ = host
            .brief(&Caller::worker(&bound.worker), calls::Brief {})
            .unwrap();
        return (bound.worker, bound.worktree);
    }
    let active = poll
        .active_slots
        .iter()
        .find(|a| {
            a.told
                .iter()
                .any(|n| n.wakes && matches!(n.told, Told::NewTask))
        })
        .expect("reused active seat");
    let _ = host
        .brief(&Caller::worker(&active.worker), calls::Brief {})
        .unwrap();
    (active.worker.clone(), active.worktree.clone())
}

#[test]
fn external_reader_and_reviewer_slots_complete_end_to_end() {
    let repo = Repo::new("reader-reviewer");
    repo.write("design/project.fair", &format!("{PROJECT}{GUIDE_A}"));
    repo.write("design/alpha/alpha.fair", ALPHA_FAIR);
    repo.commit("Initial guide");

    let host = repo.start_external();
    let p1 = poll_until(host.as_ref(), None, |r| !r.open_slots.is_empty());
    let (w1, wt1) = take_task_slot(host.as_ref(), &p1);
    submit_page(
        host.as_ref(),
        &w1,
        &wt1,
        "docs/a.md",
        "# Guide A\n\nGuide A.\n\n## Alpha\n\nAlpha max is 10.\n",
    );
    let settled1 = poll_until(host.as_ref(), p1.cursor, |r| {
        r.stands == JobStands::Settled && r.checks_running == 0
    });

    // Commit a design change so the host opens a SlotKind::Reading slot.
    repo.write(
        "design/alpha/alpha.fair",
        "# fair\nconst alpha_max: int = 12\n",
    );
    repo.commit("Raise alpha_max to 12");
    host.poke();

    let reader_poll = poll_until(host.as_ref(), settled1.cursor, |r| {
        r.open_slots.iter().any(|s| s.kind == SlotKind::Reader)
    });
    let reader_open = reader_poll
        .open_slots
        .iter()
        .find(|s| s.kind == SlotKind::Reader)
        .expect("reading slot");
    assert!(matches!(reader_open.slot, SlotId::Reader(_)));
    let reader_bound = host
        .bind(calls::Bind {
            slot: reader_open.slot,
            worker: None,
            include_brief: false,
        })
        .unwrap();
    let reader_caller = Caller::worker(&reader_bound.worker);
    let Brief::Task(reader_brief) = host.brief(&reader_caller, calls::Brief {}).unwrap() else {
        panic!("expected reader brief");
    };
    assert_eq!(reader_brief.workspace, Some(reader_bound.worktree.clone()));
    let given = common::reading(
        "raise alpha_max to 12",
        &[(
            "design/alpha/alpha.fair",
            fair_base::EditKind::TechnicalChange,
        )],
    );
    let none = common::reading("Nothing changed.", &[]);
    host.reading(&reader_caller, calls::Reading { given: none })
        .unwrap();
    let numbered = |told: &Told| {
        matches!(told, Told::Engine(Tell::Refused(said))
            if said.of.is_some_and(|of| of.to_string() == "1"))
    };
    poll_until(host.as_ref(), reader_poll.cursor, |r| {
        (r.active_slots.iter())
            .any(|slot| (slot.told.iter()).any(|notice| notice.wakes && numbered(&notice.told)))
    });
    host.reading(&reader_caller, calls::Reading { given })
        .unwrap();

    let mut saw_reader_retired = false;
    let task_poll = poll_until(host.as_ref(), reader_poll.cursor, |r| {
        if r.retired
            .iter()
            .any(|ret| ret.slot == reader_open.slot && ret.worker == reader_bound.worker)
        {
            saw_reader_retired = true;
        }
        r.open_slots.iter().any(|s| s.kind == SlotKind::Task)
            || r.active_slots.iter().any(|a| {
                a.told
                    .iter()
                    .any(|n| n.wakes && matches!(n.told, Told::NewTask))
            })
    });
    assert!(
        saw_reader_retired,
        "completed reader must appear in poll.retired"
    );
    let (worker_id, worktree) = take_task_slot(host.as_ref(), &task_poll);
    submit_page(
        host.as_ref(),
        &worker_id,
        &worktree,
        "docs/a.md",
        "# Guide A\n\nGuide A.\n\n## Alpha\n\nAlpha max is 12.\n",
    );
    let settled2 = poll_until(host.as_ref(), task_poll.cursor, |r| {
        r.stands == JobStands::Settled && r.checks_running == 0
    });
    assert!(repo.file("docs/a.md").contains("12"));

    run_external_review(host.as_ref(), settled2.cursor);
}

#[test]
fn external_mode_refusals_and_safe_keep_edits_unbind() {
    // 1. Background host refuses poll/bind/unbind with NotExternal.
    let bg_repo = Repo::new("bg-not-external");
    bg_repo.write("design/project.fair", &format!("{PROJECT}{GUIDE_A}"));
    bg_repo.write("design/alpha/alpha.fair", ALPHA_FAIR);
    bg_repo.commit("Single guide for bg refusal");
    let backend = FakeBackend::new();
    let bg_host = common::background(
        &bg_repo.0,
        &backend,
        common::options(backend.index(), false),
    )
    .unwrap();
    assert!(matches!(
        bg_host.poll(calls::Poll::default()),
        Err(fair_protocol::Error::Refused(CallRefused::NotExternal))
    ));
    assert!(matches!(
        bg_host.bind(calls::Bind {
            slot: "s0".parse().unwrap(),
            worker: None,
            include_brief: false,
        }),
        Err(fair_protocol::Error::Refused(CallRefused::NotExternal))
    ));
    assert!(matches!(
        bg_host.unbind(calls::Unbind {
            worker: "w1".parse().unwrap(),
            keep_edits: false,
            reason: None,
        }),
        Err(fair_protocol::Error::Refused(CallRefused::NotExternal))
    ));
    drop(bg_host);

    // 2. External host refuses `step` with NotInSession(External), enforces WorkerAlreadyBound,
    //    and leaves the worker bound if keep_edits fails.
    let repo = Repo::new("refusals-and-unbind");
    repo.write(
        "design/project.fair",
        &format!("{PROJECT}{GUIDE_A}{GUIDE_B}"),
    );
    repo.write("design/alpha/alpha.fair", ALPHA_FAIR);
    repo.write("design/beta/beta.fair", BETA_FAIR);
    repo.commit("Two guides for external refusal checks");

    let host = repo.start_external();
    assert!(matches!(
        host.step(calls::Step {}),
        Err(fair_protocol::Error::Refused(CallRefused::NotInSession(
            HostMode::External
        )))
    ));

    let poll = poll_until(host.as_ref(), None, |r| r.open_slots.len() == 2);
    let b0 = host
        .bind(calls::Bind {
            slot: poll.open_slots[0].slot,
            worker: Some("fixed-w".parse().unwrap()),
            include_brief: false,
        })
        .unwrap();
    assert!(matches!(
        host.bind(calls::Bind {
            slot: poll.open_slots[1].slot,
            worker: Some("fixed-w".parse().unwrap()),
            include_brief: false,
        }),
        Err(fair_protocol::Error::Refused(
            CallRefused::WorkerAlreadyBound(_)
        ))
    ));

    // Deleting b0's worktree makes unbind(keep_edits: true) fail without removing b0 from active_slots.
    Disk::remove_dir(&b0.worktree).unwrap();
    assert!(
        host.unbind(calls::Unbind {
            worker: b0.worker.clone(),
            keep_edits: true,
            reason: Some(fair_base::SentWords::for_test("missing worktree")),
        })
        .is_err()
    );
    let after_failed_unbind = host
        .poll(calls::Poll {
            since: poll.cursor,
            wait_secs: Some(0),
        })
        .unwrap();
    assert!(
        after_failed_unbind
            .active_slots
            .iter()
            .any(|slot| slot.worker == b0.worker),
        "failed keep_edits unbind must leave worker bound: {after_failed_unbind:#?}"
    );
    // Unbinding with keep_edits: false succeeds and reopens the slot.
    host.unbind(calls::Unbind {
        worker: b0.worker.clone(),
        keep_edits: false,
        reason: None,
    })
    .unwrap();
    let reopened = poll_until(host.as_ref(), after_failed_unbind.cursor, |r| {
        r.open_slots.len() == 2
    });
    assert_eq!(reopened.open_slots.len(), 2);
}

#[test]
fn external_session_ended_skips_parking_and_observe_checks_without_stalling_workers() {
    let repo = Repo::new("session-ended-and-observe");
    repo.write("design/project.fair", &format!("{PROJECT}{GUIDE_A}"));
    repo.write("design/alpha/alpha.fair", ALPHA_FAIR);
    repo.commit("Single guide for observe and session_ended checks");

    let host = repo.start_external();
    let poll = poll_until(host.as_ref(), None, |r| !r.open_slots.is_empty());
    // Observing while a slot is open must not raise a false idle fault or stall.
    host.observe_workers().unwrap();
    let _bound = host
        .bind(calls::Bind {
            slot: poll.open_slots[0].slot,
            worker: None,
            include_brief: false,
        })
        .unwrap();
    host.observe_workers().unwrap();
    let after_observe = host
        .poll(calls::Poll {
            since: poll.cursor,
            wait_secs: Some(0),
        })
        .unwrap();
    assert_eq!(
        after_observe.open_events,
        Vec::new(),
        "external observe must not raise stall or idle faults: {after_observe:#?}"
    );

    // Dropping the external host and running Hostless::session_ended must not park the job.
    drop(host);
    let resolved = Disk::resolved(&repo.0).unwrap().unwrap();
    let jobs = common::jobs(&FakeBackend::new());
    fair_protocol::Hostless::session_ended(&jobs, std::slice::from_ref(&resolved)).unwrap();
    assert!(
        matches!(
            OnDisk.standing(&resolved, Caller::default()),
            fair_protocol::JobStanding::Idle
        ),
        "external job must remain Idle after session_ended, not Parked"
    );
}

/// A repository with a check `built` that builds, and the folder its jobs build in, held as by a build of another job.
fn building(name: &str) -> (Repo, Option<fair_os::FileLock>) {
    let repo = Repo::new(name);
    let built = "deliver.check built { program = \"cargo\", args = [\"--version\"] }\n";
    repo.write("design/project.fair", &format!("{PROJECT}{built}{GUIDE_A}"));
    repo.write("design/alpha/alpha.fair", ALPHA_FAIR);
    repo.commit("A guide and a check that builds");
    let target = repo.0.join(".git/fair-target");
    Disk::make_dir(&target).unwrap();
    let held = fair_os::FileLock::take(&target.join("fair-built"), Duration::ZERO).unwrap();
    (repo, held)
}

#[test]
fn a_host_ends_only_after_the_calls_that_wait_on_a_check_so_the_next_tells_nothing_twice() {
    let (repo, held) = building("ending-call");
    let host = repo.start_external();
    let poll = poll_until(host.as_ref(), None, |r| !r.open_slots.is_empty());
    let bound = host
        .bind(calls::Bind {
            slot: poll.open_slots[0].slot,
            worker: None,
            include_brief: true,
        })
        .unwrap();
    let caller = Caller::worker(&bound.worker);
    let calls = std::sync::Arc::clone(&host);
    let call = std::thread::spawn(move || calls.check(&caller, common::check_call("built")));
    let until = Instant::now() + Duration::from_secs(20);
    while host.status(calls::Status {}).checks.is_empty() {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(25));
    }
    drop(host);
    drop(held);
    assert!(matches!(call.join().unwrap(), Ok(CheckReply::Ran { .. })));

    let host = repo.start_external();
    let reply = poll_until(host.as_ref(), None, |reply| !reply.active_slots.is_empty());
    let told = (reply.active_slots.iter()).flat_map(|slot| &slot.told);
    assert_eq!(
        told.filter(|notice| matches!(notice.told, Told::CheckEnded(_)))
            .count(),
        0
    );
}

#[test]
fn an_external_workers_call_on_a_check_that_stands_still_ends_and_its_result_reaches_the_poll() {
    let (repo, held) = building("standing-check");
    let host = repo.start_external();
    let poll = poll_until(host.as_ref(), None, |r| !r.open_slots.is_empty());
    let bound = host
        .bind(calls::Bind {
            slot: poll.open_slots[0].slot,
            worker: None,
            include_brief: true,
        })
        .unwrap();
    let caller = Caller::worker(&bound.worker);
    std::thread::scope(|scope| {
        let call = scope.spawn(|| host.check(&caller, common::check_call("built")));
        while !call.is_finished() {
            host.observe_checks_at(Instant::now() + Duration::from_hours(1))
                .unwrap();
            std::thread::sleep(Duration::from_millis(25));
        }
        let why = call.join().unwrap().unwrap_err().to_string();
        assert!(why.contains("Its run goes on"), "{why}");
    });
    drop(held);
    poll_until(host.as_ref(), poll.cursor, |reply| {
        reply
            .active_slots
            .iter()
            .any(|slot| (slot.told.iter()).any(|notice| matches!(notice.told, Told::CheckEnded(_))))
    });
}

/// A runner whose indexer says that it began and then runs until the test drops the other end of `until`.
struct HeldIndexer {
    began: std::sync::mpsc::Sender<()>,
    until: std::sync::Mutex<std::sync::mpsc::Receiver<()>>,
}

impl fair_os::Runner for HeldIndexer {
    fn wait(&self, run: fair_os::Run) -> Result<fair_os::End, fair_os::OsError> {
        if run.command().get_program() != "rust-analyzer" {
            return common::cargo::CannedCargo::passing().wait(run);
        }
        self.began.send(()).unwrap();
        let _ = self.until.lock().unwrap().recv();
        let indexed = fair_os::Run::new(Command::new("true"), Duration::from_secs(20));
        fair_os::Processes.wait(indexed)
    }

    fn detach(&self, run: fair_os::Run) -> Result<(), fair_os::OsError> {
        fair_os::Processes.detach(run)
    }
}

#[test]
fn an_unbind_answers_while_the_host_still_indexes_the_code() {
    let repo = Repo::new("unbind-in-index");
    repo.write("design/project.fair", CODE_PROJECT);
    repo.write("design/items.fair", CODE_DESIGN);
    common::write(repo.0.join("Cargo.toml"), MANIFEST);
    repo.commit("A crate whose design has no code yet");
    let (began, begins) = std::sync::mpsc::channel();
    let (go_on, until) = std::sync::mpsc::channel();
    let mut options = common::options(fair_carry::IndexSource::Indexers, false);
    options.check_runner = std::sync::Arc::new(HeldIndexer {
        began,
        until: until.into(),
    });
    options.testing.slow = None;
    let host = common::external(&repo.0, options).unwrap();
    host.poke();

    let mut cursor = None;
    let worker = loop {
        let poll = poll_until(host.as_ref(), cursor, |poll| !poll.open_slots.is_empty());
        cursor = poll.cursor;
        let (worker, worktree) = take_task_slot(host.as_ref(), &poll);
        let caller = Caller::worker(&worker);
        let brief = host.brief(&caller, calls::Brief {}).unwrap().as_str();
        if !brief.contains("placed nowhere yet") {
            break worker;
        }
        complete_code_task(host.as_ref(), &caller, &worktree, &brief);
    };
    begins.recv_timeout(Duration::from_secs(20)).unwrap();

    let (answer, answered) = std::sync::mpsc::channel();
    let calls = std::sync::Arc::clone(&host);
    let call = std::thread::spawn(move || {
        let unbound = calls.unbind(calls::Unbind {
            worker,
            keep_edits: true,
            reason: None,
        });
        answer.send(unbound).unwrap();
    });
    let unbound = answered.recv_timeout(Duration::from_secs(10));
    drop(go_on);
    call.join().unwrap();
    unbound
        .expect("the unbind waited for the index")
        .expect("the worker is let go");
}

#[test]
fn a_poll_names_a_worker_let_go_with_edits_that_do_not_read() {
    let repo = Repo::new("retired-unread");
    repo.write("design/project.fair", &format!("{PROJECT}{GUIDE_A}"));
    repo.write("design/alpha/alpha.fair", ALPHA_FAIR);
    repo.commit("Single guide for a worker let go");
    let host = repo.start_external();
    let poll = poll_until(host.as_ref(), None, |poll| !poll.open_slots.is_empty());
    let bound = host
        .bind(calls::Bind {
            slot: poll.open_slots[0].slot,
            worker: None,
            include_brief: true,
        })
        .unwrap();
    Disk::remove_dir(&bound.worktree).unwrap();
    host.submit(&Caller::worker(&bound.worker), calls::Submit::default())
        .unwrap_err();
    let (event, _) = (host.status(calls::Status {}).open.into_iter())
        .map(|id| (id, host.event_choices(&id.to_string())))
        .find(|(_, choices)| choices.contains(&"relaunch".to_owned()))
        .expect("the stall offers a relaunch");
    host.decide(
        &Caller::default(),
        calls::Decide {
            decides: calls::Decides::Event {
                id: event,
                choice: EventChoice::Relaunch { model: None },
            },
            why: "Its worktree is gone.".to_owned().try_into().unwrap(),
            reverses: None,
        },
    )
    .unwrap();
    poll_until(host.as_ref(), poll.cursor, |reply| {
        reply.retired.iter().any(|gone| gone.worker == bound.worker)
    });
}

#[test]
fn serve_ends_with_the_finish_it_resumed() {
    let repo = Repo::new("resumed-finish");
    repo.write("design/project.fair", &format!("{PROJECT}{GUIDE_A}"));
    repo.write("design/alpha/alpha.fair", ALPHA_FAIR);
    repo.commit("Guide for a finish a crash split");
    let host = repo.start_external();
    poll_until(host.as_ref(), None, |poll| !poll.open_slots.is_empty());
    drop(host);
    fair_host::StateEdit::Finishing.apply(&repo.0).unwrap();
    let state = fair_base::RuntimeDir::of(&repo.0)
        .path()
        .join("state.jsonl");
    let mut serve = Command::new(env!("CARGO_BIN_EXE_fairbanks"));
    serve.args(["serve", "-C"]).arg(&repo.0);
    let end = fair_os::Runner::wait(
        &fair_os::Processes,
        fair_os::Run::new(serve, Duration::from_secs(60)),
    )
    .unwrap();
    assert!(end.succeeded(), "{end}");
    assert!(!Disk::exists(&state));
}
