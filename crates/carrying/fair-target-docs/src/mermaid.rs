//! Deterministic Mermaid diagram scaffold generation from `.fair` design structures
//! (`stateDiagram-v2`, `classDiagram`, `flowchart`) and pure-Rust structural validation
//! for GitHub-rendered Mermaid blocks.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use fair_base::NodeKey;
use fair_lang::{DocDiagrams, DocMachine, PartKind};

use crate::markdown::extract_fences;

/// One deterministic Mermaid diagram scaffold derived from the `.fair` design.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MermaidScaffold {
    /// Human-readable caption describing what the diagram illustrates.
    pub(crate) title: String,
    /// Mermaid diagram kind (`stateDiagram-v2`, `classDiagram`, or `flowchart LR`).
    pub(crate) kind: &'static str,
    /// `.fair` item keys backing this diagram.
    pub(crate) source_keys: BTreeSet<NodeKey>,
    /// Ready-to-refine Mermaid source (without enclosing ```` ```mermaid ```` fences).
    pub(crate) source: String,
}

/// GitHub-supported Mermaid diagram declaration prefixes.
const VALID_HEADERS: &[&str] = &[
    "flowchart",
    "graph",
    "sequenceDiagram",
    "stateDiagram-v2",
    "stateDiagram",
    "classDiagram",
    "erDiagram",
    "gantt",
    "pie",
    "gitGraph",
    "mindmap",
    "timeline",
    "journey",
    "quadrantChart",
    "requirementDiagram",
    "C4Context",
    "C4Container",
    "C4Component",
    "C4Dynamic",
    "C4Deployment",
    "sankey-beta",
    "xychart-beta",
    "block-beta",
    "packet-beta",
    "kanban",
    "architecture-beta",
];

/// Block-opening keywords in Mermaid diagrams closed by `end`.
const BLOCK_OPENERS: &[&str] = &[
    "subgraph", "alt", "opt", "loop", "par", "critical", "break", "rect", "box",
];

/// Raw HTML tag prefixes disallowed inside GitHub Mermaid labels for safety and rendering stability.
const FORBIDDEN_HTML: &[&str] = &["<script", "<iframe", "<div", "<span", "<img", "<a "];

/// Generates deterministic Mermaid scaffolds for `diagrams` filtered to `scope_keys`.
///
/// When `scope_keys` is `None`, generates scaffolds across all items in `diagrams`.
pub(crate) fn scaffolds_for(
    diagrams: &DocDiagrams,
    scope_keys: Option<&BTreeSet<NodeKey>>,
) -> Vec<MermaidScaffold> {
    let mut out = Vec::new();

    for machine in &diagrams.machines {
        if scope_keys.is_some_and(|keys| !keys.contains(&machine.key)) {
            continue;
        }
        if machine.spec.states.is_empty() && machine.spec.transitions.is_empty() {
            continue;
        }
        out.push(state_machine_scaffold(machine));
    }

    let types: Vec<_> = diagrams
        .types
        .iter()
        .filter(|ty| scope_keys.is_none_or(|keys| keys.contains(&ty.key)))
        .collect();
    let has_type_edges = types
        .iter()
        .any(|t| !t.spreads.is_empty() || !t.provides.is_empty() || !t.references.is_empty());
    if types.len() >= 2 && has_type_edges {
        out.push(class_diagram_scaffold(&types));
    }

    let flows: Vec<_> = diagrams
        .flows
        .iter()
        .filter(|edge| {
            scope_keys.is_none_or(|keys| keys.contains(&edge.from.0) || keys.contains(&edge.to.0))
        })
        .collect();
    if flows.len() >= 2 {
        out.push(flowchart_scaffold(&flows));
    }

    out
}

fn state_machine_scaffold(machine: &DocMachine) -> MermaidScaffold {
    let spec = &machine.spec;
    let mut src = String::from("stateDiagram-v2\n");
    for init in &spec.initial {
        let _ = writeln!(src, "    [*] --> {}", mermaid_ident(init));
    }
    let mut emitted = BTreeSet::new();
    for tr in &spec.transitions {
        let from = mermaid_ident(&tr.from);
        let to = mermaid_ident(&tr.to);
        let event = short_event(&tr.event);
        let label = if tr.guarded {
            format!("{event} [guarded]")
        } else {
            event.to_owned()
        };
        let line = format!("    {from} --> {to} : {label}");
        if emitted.insert(line.clone()) {
            src.push_str(&line);
            src.push('\n');
        }
    }
    for term in &spec.terminal {
        let _ = writeln!(src, "    {} --> [*]", mermaid_ident(term));
    }
    MermaidScaffold {
        title: format!("State machine `{}`", spec.name),
        kind: "stateDiagram-v2",
        source_keys: BTreeSet::from([machine.key]),
        source: src,
    }
}

fn class_diagram_scaffold(types: &[&fair_lang::DocTypeRelation]) -> MermaidScaffold {
    let mut src = String::from("classDiagram\n");
    let mut keys = BTreeSet::new();
    let mut id_map = std::collections::BTreeMap::new();
    for ty in types {
        keys.insert(ty.key);
        let id = mermaid_ident(&ty.name);
        id_map.insert(ty.key, id.clone());
        let stereotype = match ty.kind {
            PartKind::Enum => "enumeration",
            PartKind::Interface => "interface",
            _ => "record",
        };
        let _ = writeln!(
            src,
            "    class {id}[\"{}\"] {{",
            escape_mermaid_label(&ty.name)
        );
        let _ = writeln!(src, "        <<{stereotype}>>");
        src.push_str("    }\n");
    }
    let mut edges = BTreeSet::new();
    for ty in types {
        let Some(from_id) = id_map.get(&ty.key) else {
            continue;
        };
        for (target, _) in &ty.spreads {
            if let Some(to_id) = id_map.get(target) {
                edges.insert(format!("    {to_id} <|-- {from_id} : spreads"));
            }
        }
        for (target, _) in &ty.provides {
            if let Some(to_id) = id_map.get(target) {
                edges.insert(format!("    {to_id} <|.. {from_id} : provides"));
            }
        }
        for (target, _) in &ty.references {
            if let Some(to_id) = id_map.get(target) {
                edges.insert(format!("    {from_id} --> {to_id}"));
            }
        }
    }
    for edge in edges {
        src.push_str(&edge);
        src.push('\n');
    }
    MermaidScaffold {
        title: "Data types and interfaces".to_owned(),
        kind: "classDiagram",
        source_keys: keys,
        source: src,
    }
}

fn flowchart_scaffold(flows: &[&fair_lang::DocFlowEdge]) -> MermaidScaffold {
    let mut src = String::from("flowchart LR\n");
    let mut keys = BTreeSet::new();
    let mut declared = BTreeSet::new();
    for edge in flows {
        keys.insert(edge.from.0);
        keys.insert(edge.to.0);
        for (key, name) in [&edge.from, &edge.to] {
            if declared.insert(*key) {
                let id = mermaid_ident(name);
                let _ = writeln!(src, "    {id}[\"{}\"]", escape_mermaid_label(name));
            }
        }
    }
    for edge in flows {
        let from_id = mermaid_ident(&edge.from.1);
        let to_id = mermaid_ident(&edge.to.1);
        let label = escape_mermaid_label(&edge.label);
        let _ = writeln!(src, "    {from_id} -->|\"{label}\"| {to_id}");
    }
    MermaidScaffold {
        title: "Component and call flow".to_owned(),
        kind: "flowchart LR",
        source_keys: keys,
        source: src,
    }
}

/// Validates every ```` ```mermaid ```` fenced block in `markdown` for GitHub rendering safety
/// and structural correctness.
pub(crate) fn validate_mermaid_blocks(file: &str, markdown: &str) -> Vec<String> {
    let mut problems = Vec::new();
    for fence in extract_fences(markdown) {
        let lang = fence.info.split_whitespace().next().unwrap_or("");
        if !lang.eq_ignore_ascii_case("mermaid") {
            continue;
        }
        validate_one_block(file, fence.line, &fence.body, &mut problems);
    }
    problems
}

fn validate_one_block(file: &str, start_line: usize, body: &str, problems: &mut Vec<String>) {
    let meaningful: Vec<(usize, &str)> = body
        .lines()
        .enumerate()
        .map(|(offset, line)| (start_line + 1 + offset, line.trim()))
        .filter(|(_, line)| !line.is_empty() && !line.starts_with("%%"))
        .collect();

    let Some((header_line, header)) = meaningful.first().copied() else {
        problems.push(format!(
            "{file}:{start_line}: empty `mermaid` diagram block; add a valid diagram or remove the empty fence"
        ));
        return;
    };

    let header_word = header.split_whitespace().next().unwrap_or("");
    if !VALID_HEADERS.contains(&header_word) {
        problems.push(format!(
            "{file}:{header_line}: unsupported Mermaid diagram type `{header_word}`; use a GitHub-supported header such as `flowchart LR`, `stateDiagram-v2`, `sequenceDiagram`, `classDiagram`, or `erDiagram`"
        ));
        return;
    }

    if meaningful.len() < 2 {
        problems.push(format!(
            "{file}:{header_line}: Mermaid `{header_word}` block has a header but no diagram content"
        ));
        return;
    }

    let is_flowchart = matches!(header_word, "flowchart" | "graph");
    let mut open_blocks: usize = 0;
    let mut brace_depth: isize = 0;

    for &(line_no, line) in &meaningful[1..] {
        let lower = line.to_ascii_lowercase();
        for tag in FORBIDDEN_HTML {
            if lower.contains(tag) {
                problems.push(format!(
                    "{file}:{line_no}: Mermaid diagram contains raw HTML `{tag}`; use plain text labels instead"
                ));
            }
        }

        if has_unbalanced_quotes(line) {
            problems.push(format!(
                "{file}:{line_no}: unbalanced double quote in Mermaid diagram line"
            ));
        }

        let first_word = line.split_whitespace().next().unwrap_or("");
        if BLOCK_OPENERS.contains(&first_word) {
            open_blocks += 1;
        } else if first_word == "end" {
            if open_blocks == 0 {
                problems.push(format!(
                    "{file}:{line_no}: unexpected `end` in Mermaid diagram with no matching block opener"
                ));
            } else {
                open_blocks -= 1;
            }
        }

        brace_depth += brace_delta(line);
        if brace_depth < 0 {
            problems.push(format!(
                "{file}:{line_no}: unexpected closing `}}` in Mermaid diagram"
            ));
            brace_depth = 0;
        }

        if is_flowchart && has_unquoted_parens_in_node_label(line) {
            problems.push(format!(
                "{file}:{line_no}: Mermaid flowchart label has unquoted parentheses inside `[...]`; quote the label like `id[\"Label (info)\"]` so GitHub renders it"
            ));
        }
    }

    if open_blocks > 0 {
        problems.push(format!(
            "{file}:{start_line}: Mermaid diagram is missing {open_blocks} closing `end` line(s)"
        ));
    }
    if brace_depth > 0 {
        problems.push(format!(
            "{file}:{start_line}: Mermaid diagram has {brace_depth} unclosed `{{` brace(s)"
        ));
    }
}

fn has_unbalanced_quotes(line: &str) -> bool {
    let mut in_quotes = false;
    let mut escaped = false;
    for ch in line.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
        }
    }
    in_quotes
}

fn brace_delta(line: &str) -> isize {
    let mut delta: isize = 0;
    let mut in_quotes = false;
    let mut escaped = false;
    for ch in line.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
            continue;
        }
        if !in_quotes {
            match ch {
                '{' => delta += 1,
                '}' => delta -= 1,
                _ => {}
            }
        }
    }
    delta
}

/// Detects `id[Label (extra)]` where `(` or `)` appears inside an unquoted `[...]` flowchart
/// node label (not double-brackets `[[subroutine]]` or `[(database)]` cylinder shapes).
fn has_unquoted_parens_in_node_label(line: &str) -> bool {
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut in_quotes = false;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            in_quotes = !in_quotes;
            i += 1;
            continue;
        }
        if !in_quotes && b == b'[' {
            // Skip cylinder `[(...)]`, subroutine `[[...]]`, or quoted `["..."]` shapes.
            if bytes
                .get(i + 1)
                .is_some_and(|&next| matches!(next, b'"' | b'[' | b'('))
            {
                i += 2;
                continue;
            }
            // Scan until matching `]` or end of line.
            let mut j = i + 1;
            let mut inner_quotes = false;
            let mut saw_paren = false;
            while j < bytes.len() {
                if bytes[j] == b'"' {
                    inner_quotes = !inner_quotes;
                } else if !inner_quotes {
                    if matches!(bytes[j], b'(' | b')') {
                        saw_paren = true;
                    } else if bytes[j] == b']' {
                        if saw_paren {
                            return true;
                        }
                        break;
                    }
                }
                j += 1;
            }
            i = j + 1;
            continue;
        }
        i += 1;
    }
    false
}

fn mermaid_ident(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() || out.as_bytes()[0].is_ascii_digit() {
        out.insert(0, 'n');
    }
    out
}

fn escape_mermaid_label(raw: &str) -> String {
    raw.replace('"', "'")
}

fn short_event(event: &str) -> &str {
    event.rsplit('.').next().unwrap_or(event)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validator_accepts_valid_mermaid_and_rejects_broken_blocks() {
        let valid = "# Arch\n\n```mermaid\nstateDiagram-v2\n    [*] --> queued\n    queued --> running : start\n    running --> done : finish\n    done --> [*]\n```\n\n```mermaid\nflowchart LR\n    a[\"Scheduler (core)\"] --> b[\"Worker\"]\n```\n";
        assert_eq!(
            validate_mermaid_blocks("arch.md", valid),
            Vec::<String>::new()
        );

        let unquoted_parens =
            "# Arch\n\n```mermaid\nflowchart LR\n    a[Scheduler (core)] --> b[Worker]\n```\n";
        let probs = validate_mermaid_blocks("arch.md", unquoted_parens);
        assert!(
            probs.iter().any(|p| p.contains("unquoted parentheses")),
            "{probs:?}"
        );

        let missing_end =
            "# Arch\n\n```mermaid\nflowchart LR\n    subgraph Core\n        a --> b\n```\n";
        let probs = validate_mermaid_blocks("arch.md", missing_end);
        assert!(
            probs.iter().any(|p| p.contains("closing `end`")),
            "{probs:?}"
        );

        let bad_header = "# Arch\n\n```mermaid\nnotADiagram\n    a --> b\n```\n";
        let probs = validate_mermaid_blocks("arch.md", bad_header);
        assert!(
            probs.iter().any(|p| p.contains("unsupported Mermaid")),
            "{probs:?}"
        );
    }
}
