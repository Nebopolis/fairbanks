use std::collections::BTreeSet;

use fair_base::{NodeKey, Tier};
use fair_lang::LayerName;
use fair_ties::{Tie, TieRole};

use crate::{RowKind, TaskWhy};

/// How a layer runs in a project, which follows from whether it decides as a pass ([`crate::Layer::decides`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Runs {
    /// Its units are planned from the design and the carry record.
    Planned,
    /// It decides over each deliverable of its kind in batches, as a pass, alone or inside a cascade.
    Pass,
}

/// Work on a deliverable's own design that a layer's worker does, with no output written: a person's run asks for it, and a quiet tip starts it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesignWork {
    /// The design is written again to say the same in less, and what it came to is compared with the code after it.
    Rework,
    /// Its nodes are compared with their code, and the one that is wrong corrected or reported.
    Compare,
    /// Readers who did not write the design say what it cannot answer and what it lets through, each as a finding on a node, and write none of it.
    Critique,
    /// A worker changes the design so that the findings open on it no longer hold.
    BuildOn,
}

impl DesignWork {
    /// Whether its worker may write the design.
    #[must_use]
    pub const fn writes(self) -> bool {
        match self {
            DesignWork::Rework | DesignWork::Compare | DesignWork::BuildOn => true,
            DesignWork::Critique => false,
        }
    }

    /// Whether it writes the design to the code as it stands, so the code carries what it wrote. Code that stands behind any other work is carried on.
    #[must_use]
    pub const fn follows_code(self) -> bool {
        match self {
            DesignWork::Rework | DesignWork::Compare => true,
            DesignWork::Critique | DesignWork::BuildOn => false,
        }
    }
}

/// What a carry task's accepted result wakes of other units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultWakes {
    /// Nothing.
    Nothing,
    /// What its outputs and rows reach, unless the change's edits all stand.
    UnlessStanding,
    /// What its outputs and rows reach, in every change.
    Always,
}

impl ResultWakes {
    /// Whether a result wakes other units when `standing` says whether the change's edits all stand.
    #[must_use]
    pub const fn wakes(self, standing: bool) -> bool {
        match self {
            ResultWakes::Nothing => false,
            ResultWakes::UnlessStanding => !standing,
            ResultWakes::Always => true,
        }
    }
}

/// The roles of the ties table's rows a layer has to do with: those its units read, which stale them and wake them from another layer's result; those its positions write; those it judges, which it may write too; and those its worker may state with a result, each one it writes or judges. What a position sees of the rows is its deliverable's, whatever their role ([`crate::Over::rows`]). At most one layer of a kind judges a role. The contract's edge refuses roles that break either rule.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowRoles {
    /// The roles of the rows its units read, whose change stales them.
    pub reads: BTreeSet<TieRole>,
    /// The roles of the rows its positions write, beside those it judges.
    pub writes: BTreeSet<TieRole>,
    /// The roles of the rows it judges.
    pub judges: BTreeSet<TieRole>,
    /// The roles of the rows its worker may state with a result, each one it writes or judges; the engine refuses a stated row of any other role before the layer judges the result.
    pub states: BTreeSet<TieRole>,
}

impl RowRoles {
    /// Whether its positions may write a row of `role`: one it writes or judges.
    #[must_use]
    pub fn may_write(&self, role: TieRole) -> bool {
        self.writes.contains(&role) || self.judges.contains(&role)
    }

    /// Whether its worker may state a row of `role`: one it states, which the contract's edge held to those its positions may write.
    #[must_use]
    pub(crate) fn may_state(&self, role: TieRole) -> bool {
        self.states.contains(&role)
    }

    /// The first role it states that its positions may not write, which the contract's edge refuses.
    pub(crate) fn unwritable_state(&self) -> Option<TieRole> {
        self.states
            .iter()
            .copied()
            .find(|role| !self.may_write(*role))
    }

    /// Whether the layer, over the deliverable `deliverable`, judges `tie`: it judges the row's role, and the row is the deliverable's (`Tie::is_of`). The one rule that picks a row's judge.
    #[must_use]
    pub fn judges_over(&self, deliverable: NodeKey, tie: &Tie) -> bool {
        self.judges.contains(&tie.role()) && tie.is_of(deliverable)
    }
}

/// Every answer of a layer that is one value: one row of the table of layers, each a question the engine asks of it. Whether a layer runs as a pass is its [`crate::Layer::decides`] capability's. The contract's edge checks each across the kinds in use once ([`crate::engine::InUse::new`]).
#[derive(Clone, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one yes-or-no question the engine asks of a layer"
)]
#[non_exhaustive]
pub struct LayerFacts {
    /// Its name, unique among the kinds in use, written here once.
    pub name: LayerName,
    /// How much its tasks ask of a model, when it has a tier of its own.
    pub tier: Option<Tier>,
    /// How much its critic audit tasks ask of a model, when they use a different tier than [`Self::tier`].
    pub critic_tier: Option<Tier>,
    /// Launch its sessions without project-level instruction files (such as `CLAUDE.md`) and never reuse a session that loaded them.
    pub omit_project_instructions: bool,
    /// The layers of its kind whose outputs it reads, whose tiles its tiles wait on, each run before it.
    pub upstream: Vec<LayerName>,
    /// The roles of the ties table's rows its units read, it writes and it judges.
    pub rows: RowRoles,
    /// The size one tile of its work holds; of a pass, the nodes one batch asks about.
    pub room: usize,
    /// The nodes one carry task of it newly writes at most, counted by [`crate::Unrealized::to_write`]: a tile's stale units past it go to more tasks, each of whole units.
    pub task_room: usize,
    /// What a result of it wakes.
    pub result_wakes: ResultWakes,
    /// Why a unit a stated row wakes holds work.
    pub rows_wake_as: TaskWhy,
    /// A worker's finding that asks for an edit of one of its outputs wakes the unit that writes it.
    pub takes_findings: bool,
    /// A worker's finding at one of its outputs disputes the judgement its run gave that worker's result: the unit rules on it ahead of the worker's task, which waits on the ruling, though the unit reads what that task writes.
    pub rules_ahead: bool,
    /// Its outputs are what an edit that stands leaves as it is: a cascade that stands counts its units carried, and a worker's change of a path that stands opens a row unless another layer writes the path.
    pub stands_with_edit: bool,
    /// Its outputs land as a commit of their own after the change that wrote them, where the layout allows.
    pub lands_apart: bool,
    /// Its units take their work in steps: a result that moves the inputs of a unit it carried, which still lacks work, wakes that unit in the same change, so its next step starts once this one is accepted.
    pub steps_in_change: bool,
    /// It runs its deliverable's checks before it accepts a result.
    pub runs_checks: bool,
    /// Each result it is handed meets the declared checks of every deliverable whose files the result changes, before the layer takes it and with no wait on other open tasks. A failure in a file the result changes or its units write sends the result back to its worker.
    pub checks_written: bool,
    /// It enforces strict rustdoc (`cargo doc --no-deps` with `-D warnings` and zero unresolved `[<code>` links) and doctests (`cargo test --doc`) before accepting a result and at settle.
    pub runs_docs: bool,
    /// It runs a compile-only build check (`cargo check` with capped lints) on submit: at the end of a skeleton layer that seeded stubs, or on intermediate tiles of a check-running layer while sibling tiles remain open.
    pub runs_compile: bool,
    /// It defers documentation lints (`crate::DEFERRED_DOC_LINTS`) on `cargo clippy` checks during its tasks and consolidation, leaving doc-lint enforcement to a later comments pass and settle.
    pub defers_doc_lints: bool,
    /// Its worker's rows of a file name an item of the layer's own copy of that file, under its stage's part of the kept folder ([`crate::Over::kept`]), which the engine reads them against in place of the deliverable's file.
    pub states_in_kept: bool,
    /// Its units read files or ties of other deliverables whose covered nodes overlap its own, so an accepted result mutating such a deliverable re-evaluates its work in-change.
    pub reads_covered_inputs: bool,
    /// The kinds of rows whose suggested edit a run of it applies, each a kind its own kind declares; at most one layer in use applies a kind.
    pub applies: Vec<&'static RowKind>,
    /// The work on the design its batches do, which the engine cuts for each deliverable that takes it ([`crate::Decides::takes_design_work`]); none for a pass that decides rows.
    pub design_work: Option<DesignWork>,
}

impl LayerFacts {
    /// The facts of the layer `name`, with no tier or critic tier of its own, project-level instructions enabled, and no upstream layer, which reads, writes and judges no row, whose one tile holds its whole work in one carry task, and which takes no unnamed hold or finding, wakes nothing, stands with no edit, lands with its change, takes each unit's work in one step a change, runs no check on its own deliverable or the files it writes, does not defer doc lints, states rows of its deliverable's files, applies no row and does no work on the design; set a field to say otherwise.
    #[must_use]
    pub fn new(name: LayerName) -> LayerFacts {
        LayerFacts {
            name,
            tier: None,
            critic_tier: None,
            omit_project_instructions: false,
            upstream: Vec::new(),
            rows: RowRoles::default(),
            room: usize::MAX,
            task_room: usize::MAX,
            result_wakes: ResultWakes::Nothing,
            rows_wake_as: TaskWhy::Stated,
            takes_findings: false,
            rules_ahead: false,
            stands_with_edit: false,
            lands_apart: false,
            steps_in_change: false,
            runs_checks: false,
            checks_written: false,
            runs_docs: false,
            runs_compile: false,
            defers_doc_lints: false,
            states_in_kept: false,
            reads_covered_inputs: false,
            applies: Vec::new(),
            design_work: None,
        }
    }
}
