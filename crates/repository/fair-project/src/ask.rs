//! The design tool's reads that join the design with its ties and code: a
//! node's rows, the nodes a code file ties, what a node's code states, how
//! a node is carried, a render beside a code file, and what a change
//! reaches; and the text the tool prints of each.

use std::collections::BTreeSet;
use std::fmt;
use std::num::NonZeroU32;

use fair_base::{NodeKey, Word as _};
use fair_lang::{Design, NodeAt, NodeName, Notes, Query};
use fair_ties::{CodeAt, FileAt, Link, ResolvedRow, TieRows as _};

use crate::{
    Fact, ProjectAnswer, ProjectAt, ProjectError, ProjectQuery, ProjectReach, RowAtLine, TieLine,
    TraceStage, TraceStep,
};

impl ProjectAt<'_> {
    /// The node `key` as a read heads it.
    fn node_at(&self, key: NodeKey) -> NodeAt {
        self.design.node_at(key)
    }

    /// The rows that tie a node to the code `at` names, as the ties resolve
    /// each row.
    pub(crate) fn code_rows(&self, at: &CodeAt) -> Result<Vec<RowAtLine<TieLine>>, ProjectError> {
        let ties = self.ties_in(&at.file)?;
        Ok((ties.of_code(at))
            .filter_map(|row| {
                let (key, link) = row.tie().node_link()?;
                Some(RowAtLine {
                    row: TieLine {
                        node: self.node_at(key),
                        link: link.clone(),
                    },
                    line: line_of(&row),
                })
            })
            .collect())
    }

    /// What the code each of `key`'s code rows names states.
    fn facts_of(&self, key: NodeKey) -> Result<Vec<Fact>, ProjectError> {
        let ties = self.ties_of(key)?;
        Ok((ties.of_node(key))
            .filter_map(|row| {
                let (_, link) = row.tie().node_link()?;
                let path = row.tie().file().and_then(|file| self.file_path(file));
                Some(Fact {
                    link: link.clone(),
                    place: path.map(|path| match line_of(&row) {
                        Some(at) => format!("{path}:{at}"),
                        None => path.to_string(),
                    }),
                    facts: row.facts()?,
                })
            })
            .collect())
    }

    /// The steps of `key`'s trace that the language knows: its intent, the
    /// rules on it, what discharges them, and their marks.
    fn design_steps(&self, key: NodeKey) -> Vec<TraceStep> {
        let traced = self.design.trace(key, &self.notes());
        (traced.steps.into_iter())
            .map(|step| TraceStep {
                holds: step.holds,
                stage: TraceStage::Design,
                subject: step.subject.cited().to_string(),
                what: fair_base::Plainly(&step.what).to_string(),
            })
            .collect()
    }

    /// How `key` is carried, step by step: what the language knows, then
    /// its row in the ids table, the rows that tie it, and their code.
    fn trace(&self, key: NodeKey) -> Result<Vec<TraceStep>, ProjectError> {
        let resolved = self.ties_of(key)?;
        let subject = self.design.shown(key).cited().to_string();
        let step = |holds: bool, stage: TraceStage, what: String| TraceStep {
            holds,
            stage,
            subject: subject.clone(),
            what,
        };
        let mut steps = self.design_steps(key);
        let tied = self.design.tied_nodes().get(&key).copied();
        steps.push(match tied {
            Some(_) => step(
                true,
                TraceStage::Ids,
                "it has a row in meta/ids.tsv".to_owned(),
            ),
            None => step(
                false,
                TraceStage::Ids,
                "it has no row in meta/ids.tsv; run fmt on the design to mint one".to_owned(),
            ),
        });
        let rows: Vec<(&Link, Option<NonZeroU32>)> = (resolved.of_node(key))
            .filter_map(|row| Some((row.tie().node_link()?.1, line_of(&row))))
            .collect();
        if rows.is_empty() {
            steps.push(step(false, TraceStage::Ties, "no row ties it".to_owned()));
        }
        for (link, line) in &rows {
            steps.push(step(true, TraceStage::Ties, lined(*line, link)));
        }
        let carried: Vec<(ResolvedRow<'_>, &Link)> = (resolved.of_node(key))
            .filter_map(|row| {
                let (_, link) = row.tie().node_link()?;
                Some((row, link))
            })
            .filter(|(_, link)| link.holds_node())
            .collect();
        if carried.is_empty() {
            steps.push(step(
                false,
                TraceStage::Code,
                "no code carries it".to_owned(),
            ));
        }
        for (row, link) in carried {
            steps.push(match row.fallen() {
                Some(why) => step(false, TraceStage::Code, format!("{link}: {why}")),
                None => step(true, TraceStage::Code, link.to_string()),
            });
        }
        Ok(steps)
    }

    /// Answers a read of the design tool.
    ///
    /// # Errors
    /// What it asks for is not there, or a code file a row names does not
    /// read.
    pub(crate) fn ask(&self, query: &ProjectQuery) -> Result<ProjectAnswer, ProjectError> {
        Ok(match query {
            ProjectQuery::Design(query) => {
                let notes = if query.needs_notes() {
                    self.notes()
                } else {
                    Notes::default()
                };
                ProjectAnswer::Design(self.design.ask(query, &notes)?)
            }
            ProjectQuery::Ties(key) => ProjectAnswer::Ties {
                node: self.node_at(*key),
                rows: (self.ties_of(*key)?.of_node(*key))
                    .map(|row| RowAtLine {
                        row: row.tie().clone(),
                        line: line_of(&row),
                    })
                    .collect(),
            },
            ProjectQuery::CodeTies(at) => ProjectAnswer::CodeTies(self.code_rows(at)?),
            ProjectQuery::Facts(key) => ProjectAnswer::Facts {
                node: self.node_at(*key),
                items: self.facts_of(*key)?,
            },
            ProjectQuery::Trace(key) => ProjectAnswer::Trace {
                node: self.node_at(*key),
                steps: self.trace(*key)?,
            },
            ProjectQuery::RenderCode { nodes, view, file } => {
                let mut nodes = nodes.clone();
                let whole = CodeAt {
                    file: file.clone(),
                    item: None,
                };
                for tie in self.code_rows(&whole)? {
                    if !nodes.contains(&tie.row.node.key) {
                        nodes.push(tie.row.node.key);
                    }
                }
                let nodes = nodes.into_iter().map(NodeName::from).collect();
                let extra = if view.needs_notes() {
                    self.notes()
                } else {
                    Notes::default()
                };
                let query = Query::Render {
                    nodes,
                    view: view.clone(),
                };
                ProjectAnswer::Design(self.design.ask(&query, &extra)?)
            }
        })
    }

    /// What the change from `before` to `after` reaches, with the rows of
    /// this revision that tie it and the code files they name.
    #[must_use]
    pub(crate) fn reach(&self, before: &Design, after: &Design) -> ProjectReach {
        let design = after.reach(before);
        let mut ties = Vec::new();
        let mut files: Vec<FileAt> = Vec::new();
        let mut seen: BTreeSet<NodeKey> = BTreeSet::new();
        for node in &design.nodes {
            if !seen.insert(node.key) {
                continue;
            }
            for (tie, link) in self.ties.of_node(node.key) {
                if let Some(file) = tie.file()
                    && !files.contains(file)
                {
                    files.push(file.clone());
                }
                ties.push(TieLine {
                    node: node.clone(),
                    link: link.clone(),
                });
            }
        }
        ProjectReach {
            design,
            ties,
            files,
        }
    }
}

/// The line of the item `row` names, where it stands and has one.
fn line_of(row: &ResolvedRow<'_>) -> Option<NonZeroU32> {
    row.item()?.line()
}

/// `shown`, led by the line of its item as `line N: ` when it has one.
fn lined(line: Option<NonZeroU32>, shown: impl fmt::Display) -> String {
    match line {
        Some(line) => format!("line {line}: {shown}"),
        None => shown.to_string(),
    }
}

/// A trace's stage as its line names it.
fn stage_word(stage: TraceStage) -> &'static str {
    match stage {
        TraceStage::Design => "design",
        TraceStage::Ids => "ids",
        TraceStage::Ties => "ties",
        TraceStage::Code => "code",
    }
}

/// What a row's code states, on one line: its link, where its code is and what the code states.
impl fmt::Display for Fact {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.link)?;
        if let Some(place) = &self.place {
            write!(f, " ({place})")?;
        }
        write!(f, ": {}", self.facts)
    }
}

/// The text the design tool prints of an answer.
impl fmt::Display for ProjectAnswer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProjectAnswer::Design(answer) => answer.fmt(f),
            ProjectAnswer::Ties { node, rows } => {
                f.write_str(&node.to_string())?;
                // The line leads the row, which stays as meta/ties.tsv saves it.
                rows.iter()
                    .try_for_each(|at| write!(f, "\n{}", lined(at.line, at.row.word())))?;
                f.write_str("\n")
            }
            ProjectAnswer::CodeTies(lines) => {
                for (at, tie) in lines.iter().enumerate() {
                    if at > 0 {
                        f.write_str("\n")?;
                    }
                    let shown = format!("{} {}", tie.row.node, tie.row.link);
                    f.write_str(&lined(tie.line, shown))?;
                }
                Ok(())
            }
            ProjectAnswer::Facts { node, items } => {
                write!(f, "{node}")?;
                for item in items {
                    write!(f, "\n{item}")?;
                }
                Ok(())
            }
            ProjectAnswer::Trace { node, steps } => {
                write!(f, "{node}")?;
                for step in steps {
                    let shown = if step.holds { "ok" } else { "break" };
                    let stage = stage_word(step.stage);
                    write!(f, "\n{shown} {stage} {}: {}", step.subject, step.what)?;
                }
                Ok(())
            }
            ProjectAnswer::Outlines { outlines, unstated } => {
                for outlined in outlines {
                    write!(f, "== {}\n{}", outlined.of, outlined.sections)?;
                }
                for named in unstated {
                    writeln!(f, "`{named}`: no outline states it")?;
                }
                Ok(())
            }
        }
    }
}
