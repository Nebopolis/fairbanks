//! Task-local drafts. Only the host translates a worker's choices into stored tie rows.
mod inventory;

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{Cell, FieldsSchema, Files, NodeKey, RepoEntry, RepoPath};
use fair_lang::Design;
use fair_project::{StatedTie, StatedTies};
use fair_ties::{CodeRole, TestReason, TieRole};
use serde::{Deserialize, Serialize};

/// Inspect or edit a task's draft. Repeated puts replace the same link. An incomplete batch retains valid new links.
#[derive(Clone, Debug, Default, Serialize, Deserialize, FieldsSchema)]
#[serde(deny_unknown_fields)]
pub struct Ties {
    /// List available nodes, statements, and items in the task grant.
    #[serde(default)]
    pub pending: bool,
    /// Dry run layer acceptance after staging valid edits, or check the saved draft alone. Valid links survive a layer refusal.
    #[serde(default)]
    pub preflight: bool,
    /// Copy the snapshot returned by pending when using short references.
    pub snapshot: Option<Cell>,
    /// Implementation item references mapped to design node references.
    #[serde(default)]
    pub bind: BTreeMap<Cell, Vec<Cell>>,
    /// Accept the named suggestions from pending.
    #[serde(default)]
    pub confirm: Vec<Cell>,
    /// Associate discovered tests with their statements.
    #[serde(default)]
    pub claim: Vec<Claim>,
    /// Repository paths to inspect for exact declared symbols.
    #[serde(default)]
    pub files: Vec<RepoPath>,
    /// Design nodes to inspect for testable IDs.
    #[serde(default)]
    pub nodes: Vec<Cell>,
    /// Relationships to add or correct.
    #[serde(default)]
    pub put: Vec<Binding>,
    /// Existing relationships that no longer hold.
    #[serde(default)]
    pub remove: Vec<TieTarget>,
    /// Cancel pending changes to these links, leaving the underlying table alone.
    #[serde(default)]
    pub forget: Vec<TieTarget>,
    /// Discard all pending edits before applying these changes.
    #[serde(default)]
    pub clear: bool,
}

/// One test can establish statements of several design nodes.
#[derive(Clone, Debug, Serialize, Deserialize, FieldsSchema)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    /// Discovered test reference.
    pub test: Cell,
    /// Statement references from the same snapshot.
    pub exercises: Vec<Cell>,
    /// Why this test contributes coverage.
    pub tag: Tag,
    /// Describe what the assertions establish.
    pub why: Cell,
}

/// Identify a link without restating its rationale.
#[derive(Clone, Debug, Serialize, Deserialize, FieldsSchema)]
#[serde(deny_unknown_fields)]
pub struct TieTarget {
    /// Design name or key, or a dot for unassigned code.
    pub node: Cell,
    /// File or page heading, if any.
    pub place: Option<Cell>,
    /// Symbol, if any.
    pub item: Option<Cell>,
    /// The role of the link.
    #[schemars(with = "String")]
    pub role: TieRole,
}

/// The worker's judgement about why a test is needed.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, FieldsSchema)]
#[serde(rename_all = "snake_case")]
pub enum Tag {
    /// An edge case outside symbolic coverage.
    CornerCase,
    /// A choice between plausible behaviours.
    Decision,
    /// Other code depends on this behaviour.
    ReliedOn,
}

/// One relationship. The host supplies the canonical reason syntax.
#[derive(Clone, Debug, Serialize, Deserialize, FieldsSchema)]
#[serde(tag = "role", rename_all = "snake_case", deny_unknown_fields)]
pub enum Binding {
    /// An implementation, optionally a whole file.
    Carries {
        /// Design node.
        node: Cell,
        /// File in the deliverable.
        file: Cell,
        /// Declared symbol.
        item: Option<Cell>,
    },
    /// Where the node belongs.
    Places {
        /// Design node.
        node: Cell,
        /// File in the deliverable.
        file: Cell,
        /// Declared symbol.
        item: Option<Cell>,
    },
    /// A test and the specific design statements it covers.
    Tests {
        /// Design node.
        node: Cell,
        /// Repository path for a test in another deliverable.
        file: Cell,
        /// Test symbol.
        item: Option<Cell>,
        /// Category.
        tag: Tag,
        /// Exact statement IDs from the nodes inventory.
        #[serde(default)]
        statements: Vec<Cell>,
        /// Free text, without tag or IDs.
        why: Cell,
    },
    /// A node without code, or code carrying no node.
    None {
        /// Design node or a dot for unassigned code.
        node: Cell,
        /// File for unassigned code.
        file: Option<Cell>,
        /// Symbol for unassigned code.
        item: Option<Cell>,
        /// Explanation.
        why: Cell,
    },
    /// A page heading.
    Page {
        /// Design node.
        node: Cell,
        /// Page heading.
        heading: Cell,
    },
    /// A verification artifact.
    Verifies {
        /// Design node.
        node: Cell,
        /// Artifact path.
        file: Cell,
        /// Artifact item.
        item: Option<Cell>,
    },
}

impl TieTarget {
    fn row(self) -> StatedTie {
        StatedTie {
            node: self.node,
            place: self.place,
            item: self.item,
            role: self.role,
            reason: None,
        }
    }
}

fn matches_link(left: &StatedTie, right: &StatedTie) -> bool {
    left.node == right.node
        && left.role == right.role
        && left.place == right.place
        && left.item == right.item
}

fn forget(draft: &mut StatedTies, row: &StatedTie) {
    draft.add.retain(|old| !matches_link(old, row));
    draft.remove.retain(|old| !matches_link(old, row));
}

fn test_reason(tag: Tag, ids: &[Cell], why: &Cell) -> Result<Cell, String> {
    let tag = match tag {
        Tag::CornerCase => TestReason::CornerCase,
        Tag::Decision => TestReason::Decision,
        Tag::ReliedOn => TestReason::ReliedOn,
    };
    if why.as_str().starts_with('[') || TestReason::parse(why.as_str()).is_some() {
        return Err(
            "Give only the explanation in why. Supply tag and statements separately.".to_owned(),
        );
    }
    let mut reason = tag.as_str().to_owned();
    if !ids.is_empty() {
        reason.push_str(" [");
        reason.push_str(&ids.iter().map(Cell::as_str).collect::<Vec<_>>().join(" "));
        reason.push(']');
    }
    format!("{reason}: {}", why.as_str())
        .parse()
        .map_err(|_| "Invalid test explanation.".to_owned())
}

impl Binding {
    fn row<'a>(
        self,
        ids: impl FnOnce(&Cell) -> Result<BTreeSet<&'a str>, String>,
    ) -> Result<StatedTie, String> {
        let (node, role, place, item, reason) = match self {
            Self::Carries { node, file, item } => (
                node,
                TieRole::code(CodeRole::CARRIES),
                Some(file),
                item,
                None,
            ),
            Self::Places { node, file, item } => (
                node,
                TieRole::code(CodeRole::PLACES),
                Some(file),
                item,
                None,
            ),
            Self::Tests {
                node,
                file,
                item,
                tag,
                statements,
                why,
            } => {
                if !statements.is_empty() {
                    let allowed = ids(&node)?;
                    let mut seen = BTreeSet::new();
                    for id in &statements {
                        if !allowed.contains(id.as_str()) || !seen.insert(id.as_str()) {
                            return Err(format!(
                                "Invalid or repeated statement {} for {}. Inspect nodes for eligible IDs.",
                                id.as_str(),
                                node.as_str()
                            ));
                        }
                    }
                }
                (
                    node,
                    TieRole::code(CodeRole::TESTS),
                    Some(file),
                    item,
                    Some(test_reason(tag, &statements, &why)?),
                )
            }
            Self::None {
                node,
                file,
                item,
                why,
            } => (node, TieRole::NONE, file, item, Some(why)),
            Self::Page { node, heading } => (node, TieRole::PAGE, Some(heading), None, None),
            Self::Verifies { node, file, item } => {
                (node, TieRole::VERIFIES, Some(file), item, None)
            }
        };
        Ok(StatedTie {
            node,
            role,
            place,
            item,
            reason,
        })
    }
}

impl Ties {
    /// Try the whole batch first. Only independent additions can be salvaged.
    /// Never clear or overwrite a prior choice as a side effect of a partial call.
    pub(crate) fn preview<E>(
        self,
        prior: &StatedTies,
        mut report: Vec<String>,
        errors: Vec<String>,
        mut apply: impl FnMut(Self, &mut Vec<String>) -> Result<Result<StatedTies, String>, E>,
    ) -> Result<Preview, E> {
        let inspect = self.inspect();
        let show = inspect && !self.pending;
        let additions = if (self.put.len() > 1 || !errors.is_empty())
            && self.remove.is_empty()
            && self.forget.is_empty()
            && !self.clear
            && self.nodes.is_empty()
            && self.files.is_empty()
        {
            self.put.clone()
        } else {
            Vec::new()
        };
        if !errors.is_empty() {
            let why = errors.join("\n");
            if additions.is_empty() {
                return Ok(Preview::Refused(format!("Draft unchanged. {why}")));
            }
            return Self::recover(&additions, prior, &why, errors, &mut apply);
        }
        if show {
            for (op, rows) in [("put", &prior.add), ("remove", &prior.remove)] {
                for row in rows {
                    report.push(format!(
                        "{op} {} {} {} {} {}",
                        row.role,
                        row.node,
                        row.place.as_ref().map_or(".", Cell::as_str),
                        row.item.as_ref().map_or(".", Cell::as_str),
                        row.reason.as_ref().map_or("", Cell::as_str)
                    ));
                }
            }
        }
        let advice = if self.preflight {
            ""
        } else {
            " Check layer acceptance with preflight=true before submit."
        };
        match apply(self, &mut report)? {
            Ok(next) => {
                report.push(format!(
                    "Draft has {} additions, {} removals.{advice}",
                    next.add.len(),
                    next.remove.len()
                ));
                let text = report.join("\n");
                Ok(if inspect || next == *prior {
                    Preview::Unchanged(text)
                } else {
                    Preview::Save(next, text)
                })
            }
            Err(why) if additions.is_empty() => {
                report.push(format!("Draft unchanged. {why}"));
                Ok(Preview::Refused(report.join("\n")))
            }
            Err(why) => Self::recover(&additions, prior, &why, Vec::new(), &mut apply),
        }
    }

    fn recover<E>(
        additions: &[Binding],
        prior: &StatedTies,
        why: &str,
        mut errors: Vec<String>,
        apply: &mut impl FnMut(Self, &mut Vec<String>) -> Result<Result<StatedTies, String>, E>,
    ) -> Result<Preview, E> {
        let batch = |put| Self {
            put,
            ..Self::default()
        };
        let mut pending = vec![(0, additions)];
        let mut accepted = Vec::new();
        while let Some((start, rows)) = pending.pop() {
            let attempt = if rows.len() == additions.len() && errors.is_empty() {
                Err(why.to_owned())
            } else {
                apply(batch(rows.to_vec()), &mut Vec::new())?
            };
            match attempt {
                Ok(candidate)
                    if prior.add.iter().all(|row| candidate.add.contains(row))
                        && prior.remove == candidate.remove =>
                {
                    accepted.extend_from_slice(rows);
                }
                _ if rows.len() > 1 => {
                    let mid = rows.len() / 2;
                    pending.push((start + mid, &rows[mid..]));
                    pending.push((start, &rows[..mid]));
                }
                Err(reason) => errors.push(format!("put[{start}] {reason}")),
                Ok(_) => errors.push(format!(
                    "put[{start}] replaces an existing choice. Resend separately."
                )),
            }
        }
        let refusal = || Preview::Refused(format!("Draft unchanged. {why}"));
        if accepted.is_empty() {
            return Ok(refusal());
        }
        // Recheck the combined set: some layer invariants span multiple rows.
        let Ok(next) = apply(batch(accepted), &mut Vec::new())? else {
            return Ok(refusal());
        };
        if next == *prior || errors.is_empty() {
            return Ok(refusal());
        }
        let report = format!(
            "Incomplete draft. Saved {} new links. Correct these entries before submitting:\n{}",
            next.add.len().saturating_sub(prior.add.len()),
            errors.join("\n")
        );
        Ok(Preview::Save(next, report))
    }

    /// Resolve shorthand only when there is exactly one possible file in the grant.
    /// An explicit repository path always disambiguates crates with matching layouts.
    fn resolve_tests<'a>(
        &mut self,
        design: &Design,
        own: NodeKey,
        grant: &[RepoEntry],
        files: &dyn Files,
        ids: impl Fn(&Cell) -> Result<BTreeSet<&'a str>, String>,
    ) -> Result<(), String> {
        let Some(deliverable) = design.deliverables().get(&own) else {
            return Ok(());
        };
        if deliverable.kind != fair_base::fixed!(fair_lang::KindName, "verify") {
            return Ok(());
        }
        let code = fair_base::fixed!(fair_lang::KindName, "code");
        let roots: Vec<_> = design
            .deliverables()
            .iter()
            .filter(|d| d.kind == code)
            .filter_map(|d| match d.entry() {
                RepoEntry::Dir(dir) => Some(dir),
                RepoEntry::File(_) => None,
            })
            .collect();
        for binding in &mut self.put {
            let Binding::Tests {
                node,
                file,
                statements,
                item,
                ..
            } = binding
            else {
                continue;
            };
            if statements.is_empty()
                && let Some(test) = item
                && ids(node)?.is_empty()
            {
                return Err(format!(
                    "{node} has no statement a test can name. Check which rule `{test}` in {file} exercises. If no statement applies, follow your task brief."
                ));
            }
            if statements.is_empty() || item.is_none() {
                return Err(format!(
                    "Name the test item and its statements for {file}. Inspect files and nodes for exact names."
                ));
            }
            let path: RepoPath = file
                .as_str()
                .parse()
                .map_err(|_| format!("Invalid file {file}."))?;
            let exists =
                |p: &RepoPath| files.is_file(p).map_err(|_| format!("Cannot inspect {p}."));
            if roots.iter().any(|dir| dir.holds(&path).is_some()) && exists(&path)? {
                continue;
            }
            let mut candidates = BTreeSet::new();
            for root in &roots {
                let candidate = root.join(&path);
                if grant.iter().any(|entry| entry.covers(&candidate)) && exists(&candidate)? {
                    candidates.insert(candidate);
                }
            }
            if candidates.len() != 1 {
                let choices = candidates
                    .iter()
                    .map(RepoPath::as_str)
                    .collect::<Vec<_>>()
                    .join(", ");
                return Err(format!(
                    "Cannot resolve {path} uniquely. Give the repository path. Matching files [{choices}]"
                ));
            }
            if let Some(candidate) = candidates.first() {
                *file = candidate
                    .as_str()
                    .parse()
                    .map_err(|_| format!("Invalid path {candidate}."))?;
            }
        }
        Ok(())
    }

    pub(crate) fn edit(
        mut self,
        design: &Design,
        own: NodeKey,
        grant: &[RepoEntry],
        files: &dyn Files,
        mut draft: StatedTies,
        report: &mut Vec<String>,
    ) -> Result<StatedTies, String> {
        let obligations = std::cell::OnceCell::new();
        let ids = |node: &Cell| {
            let name = node
                .as_str()
                .parse::<fair_lang::NodeName>()
                .ok()
                .and_then(|name| design.resolve(&name).ok())
                .ok_or_else(|| format!("Unknown node {}.", node.as_str()))?;
            let all = obligations.get_or_init(|| design.derived_obligations(&BTreeSet::new()));
            Ok(all
                .iter()
                .filter(|s| {
                    s.kind.is_test_nameable()
                        && s.key.is_none_or(|key| design.declared_in(key, name))
                })
                .map(|s| s.id.as_str())
                .collect::<BTreeSet<_>>())
        };
        self.resolve_tests(design, own, grant, files, ids)?;
        for node in self.nodes {
            report.push(format!(
                "{} [{}]",
                node.as_str(),
                ids(&node)?.into_iter().collect::<Vec<_>>().join(" ")
            ));
        }
        if self.clear {
            draft = StatedTies::default();
        }
        for target in self.forget {
            forget(&mut draft, &target.row());
        }
        for target in self.remove {
            let row = target.row();
            forget(&mut draft, &row);
            draft.remove.push(row);
        }
        let mut staged = Vec::new();
        for binding in self.put {
            let row = binding.row(ids)?;
            if staged
                .iter()
                .any(|other| matches_link(other, &row) && *other != row)
            {
                return Err(format!(
                    "Conflicting choices for {}. Supply one explanation and all its statements.",
                    row.node
                ));
            }
            staged.push(row.clone());
            forget(&mut draft, &row);
            draft.add.push(row);
        }
        Ok(draft)
    }
}

/// A draft is only offered for persistence when every change checks out.
pub enum Preview {
    /// Inspection or idempotent call.
    Unchanged(String),
    /// A worker-correctable preflight failure.
    Refused(String),
    /// All links resolve.
    Save(StatedTies, String),
    /// Valid links survive a layer refusal, which is returned to the worker.
    Blocked(StatedTies, String),
}

impl Preview {
    pub(crate) fn checked<E>(
        self,
        prior: &StatedTies,
        check: impl FnOnce(&StatedTies) -> Result<Result<String, String>, E>,
    ) -> Result<Self, E> {
        Ok(match self {
            Self::Save(draft, report) => match check(&draft)? {
                Ok(delta) => Self::Save(draft, format!("{report}\n{delta}")),
                Err(why) => Self::Blocked(
                    draft,
                    format!("Draft saved. Layer preflight failed.\n{report}\n{why}"),
                ),
            },
            Self::Unchanged(report) => match check(prior)? {
                Ok(delta) => Self::Unchanged(format!("{report}\n{delta}")),
                Err(why) => Self::Refused(format!("Layer preflight failed.\n{report}\n{why}")),
            },
            refused => refused,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_reasons_are_built_from_separate_choices() {
        let why = "the empty list".parse().unwrap();
        let ids = [
            "branch:a.ops@0.1".parse().unwrap(),
            "rule:a.r".parse().unwrap(),
        ];
        assert_eq!(
            test_reason(Tag::CornerCase, &ids, &why).unwrap().as_str(),
            "corner_case [branch:a.ops@0.1 rule:a.r]: the empty list"
        );
        assert_eq!(
            test_reason(Tag::Decision, &[], &why).unwrap().as_str(),
            "decision: the empty list"
        );
        for invalid in ["[rule:b]: detail", "corner_case: detail"] {
            assert!(test_reason(Tag::ReliedOn, &[], &invalid.parse().unwrap()).is_err());
        }
    }

    #[test]
    #[ignore = "scripts/replay-toolbox supplies historical inputs"]
    fn replay_worker_tie_rows() {
        use fair_form::{Format as _, Json, Whole};
        use fair_os::{Disk, Env};

        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Replay {
            Add { put: Binding, expected: StatedTie },
            Remove { remove: TieTarget },
            Invalid { invalid: String },
        }
        let Whole(path) = Env::read::<Whole>("FAIR_TOOLBOX_REPLAY")
            .present()
            .unwrap()
            .expect("Run scripts/replay-toolbox with a projects directory");
        let Json(cases) = Disk::read::<Json<Vec<Replay>>>(std::path::Path::new(&path))
            .unwrap()
            .present()
            .unwrap()
            .unwrap();
        assert!(!cases.is_empty());
        for (index, case) in cases.into_iter().enumerate() {
            match case {
                Replay::Add { put, expected } => {
                    let available = match &put {
                        Binding::Tests { statements, .. } => statements.clone(),
                        _ => Vec::new(),
                    };
                    let actual = put
                        .row(|_| Ok(available.iter().map(Cell::as_str).collect()))
                        .unwrap();
                    assert_eq!(actual, expected, "row {index}");
                }
                Replay::Invalid { invalid } => {
                    assert!(
                        Json::<Binding>::read_bytes(invalid.as_bytes()).is_err(),
                        "expected rejection for row {index}"
                    );
                }
                Replay::Remove { remove } => {
                    let mut draft = StatedTies {
                        remove: vec![remove.clone().row()],
                        ..Default::default()
                    };
                    forget(&mut draft, &remove.row());
                    assert_eq!(draft, StatedTies::default());
                }
            }
        }
    }
}
