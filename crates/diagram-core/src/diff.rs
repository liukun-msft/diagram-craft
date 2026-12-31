use crate::ir::{
    Diagram, DiagramKind, Direction, Edge, GraphDiagram, Node, SequenceDiagram, SequenceItem,
};
use serde::{Deserialize, Serialize};
use similar::{ChangeTag, TextDiff};
use std::collections::BTreeMap;
use std::fmt::Write;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldChange {
    pub field: String,
    pub old: String,
    pub new: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModifiedItem {
    pub id: String,
    pub changes: Vec<FieldChange>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EdgeSummary {
    pub from: String,
    pub to: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepDiff {
    pub tag: String, // "added" | "removed"
    pub step: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagramDiff {
    pub has_changes: bool,
    pub old_kind: DiagramKind,
    pub new_kind: DiagramKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_change: Option<(Option<String>, Option<String>)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction_change: Option<(Direction, Direction)>,
    pub added_nodes: Vec<String>,
    pub removed_nodes: Vec<String>,
    pub modified_nodes: Vec<ModifiedItem>,
    pub added_edges: Vec<EdgeSummary>,
    pub removed_edges: Vec<EdgeSummary>,
    pub modified_edges: Vec<ModifiedItem>,
    pub added_groups: Vec<String>,
    pub removed_groups: Vec<String>,
    pub modified_groups: Vec<ModifiedItem>,
    pub sequence_step_changes: Vec<StepDiff>,
}

/// Perform a semantic structural diff between two parsed diagrams.
pub fn diff_diagrams(old: &Diagram, new: &Diagram) -> DiagramDiff {
    let mut diff = DiagramDiff {
        has_changes: false,
        old_kind: old.kind(),
        new_kind: new.kind(),
        title_change: if old.title() != new.title() {
            Some((
                old.title().map(str::to_owned),
                new.title().map(str::to_owned),
            ))
        } else {
            None
        },
        direction_change: None,
        added_nodes: Vec::new(),
        removed_nodes: Vec::new(),
        modified_nodes: Vec::new(),
        added_edges: Vec::new(),
        removed_edges: Vec::new(),
        modified_edges: Vec::new(),
        added_groups: Vec::new(),
        removed_groups: Vec::new(),
        modified_groups: Vec::new(),
        sequence_step_changes: Vec::new(),
    };

    match (old, new) {
        (Diagram::Graph(g1), Diagram::Graph(g2)) => diff_graphs(g1, g2, &mut diff),
        (Diagram::Sequence(s1), Diagram::Sequence(s2)) => diff_sequences(s1, s2, &mut diff),
        _ => {
            diff.has_changes = true;
            return diff;
        }
    }

    diff.has_changes = diff.old_kind != diff.new_kind
        || diff.title_change.is_some()
        || diff.direction_change.is_some()
        || !diff.added_nodes.is_empty()
        || !diff.removed_nodes.is_empty()
        || !diff.modified_nodes.is_empty()
        || !diff.added_edges.is_empty()
        || !diff.removed_edges.is_empty()
        || !diff.modified_edges.is_empty()
        || !diff.added_groups.is_empty()
        || !diff.removed_groups.is_empty()
        || !diff.modified_groups.is_empty()
        || !diff.sequence_step_changes.is_empty();

    diff
}

fn diff_graphs(old: &GraphDiagram, new: &GraphDiagram, out: &mut DiagramDiff) {
    if old.direction != new.direction {
        out.direction_change = Some((old.direction, new.direction));
    }

    // 1. Nodes
    let old_nodes: BTreeMap<&str, &Node> = old.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let new_nodes: BTreeMap<&str, &Node> = new.nodes.iter().map(|n| (n.id.as_str(), n)).collect();

    for (&id, &n2) in &new_nodes {
        match old_nodes.get(id) {
            None => out
                .added_nodes
                .push(format!("{id} ({})", n2.label.replace('\n', " "))),
            Some(&n1) => {
                let mut changes = Vec::new();
                if n1.label != n2.label {
                    changes.push(FieldChange {
                        field: "label".to_string(),
                        old: n1.label.replace('\n', "\\n"),
                        new: n2.label.replace('\n', "\\n"),
                    });
                }
                if n1.subtitle != n2.subtitle {
                    changes.push(FieldChange {
                        field: "subtitle".to_string(),
                        old: n1.subtitle.clone().unwrap_or_default(),
                        new: n2.subtitle.clone().unwrap_or_default(),
                    });
                }
                if n1.shape != n2.shape {
                    changes.push(FieldChange {
                        field: "shape".to_string(),
                        old: format!("{:?}", n1.shape),
                        new: format!("{:?}", n2.shape),
                    });
                }
                if n1.badge != n2.badge {
                    changes.push(FieldChange {
                        field: "badge".to_string(),
                        old: format!("{:?}", n1.badge),
                        new: format!("{:?}", n2.badge),
                    });
                }
                if n1.group != n2.group {
                    changes.push(FieldChange {
                        field: "group".to_string(),
                        old: n1.group.clone().unwrap_or_else(|| "none".to_string()),
                        new: n2.group.clone().unwrap_or_else(|| "none".to_string()),
                    });
                }
                if n1.attributes != n2.attributes {
                    let old_cols: Vec<String> = n1
                        .attributes
                        .iter()
                        .map(|a| format!("{} {}", a.attr_type, a.name))
                        .collect();
                    let new_cols: Vec<String> = n2
                        .attributes
                        .iter()
                        .map(|a| format!("{} {}", a.attr_type, a.name))
                        .collect();
                    changes.push(FieldChange {
                        field: "attributes".to_string(),
                        old: old_cols.join(", "),
                        new: new_cols.join(", "),
                    });
                }
                if !changes.is_empty() {
                    out.modified_nodes.push(ModifiedItem {
                        id: id.to_string(),
                        changes,
                    });
                }
            }
        }
    }
    for (&id, &n1) in &old_nodes {
        if !new_nodes.contains_key(id) {
            out.removed_nodes
                .push(format!("{id} ({})", n1.label.replace('\n', " ")));
        }
    }

    // 2. Edges (grouped by `(from, to)` so label/style edits show up cleanly as modifications!)
    let mut old_by_pair: BTreeMap<(&str, &str), Vec<&Edge>> = BTreeMap::new();
    let mut new_by_pair: BTreeMap<(&str, &str), Vec<&Edge>> = BTreeMap::new();
    for e in &old.edges {
        old_by_pair
            .entry((e.from.as_str(), e.to.as_str()))
            .or_default()
            .push(e);
    }
    for e in &new.edges {
        new_by_pair
            .entry((e.from.as_str(), e.to.as_str()))
            .or_default()
            .push(e);
    }

    let all_pairs: std::collections::BTreeSet<(&str, &str)> = old_by_pair
        .keys()
        .chain(new_by_pair.keys())
        .copied()
        .collect();

    for (from, to) in all_pairs {
        let olds = old_by_pair.get(&(from, to)).cloned().unwrap_or_default();
        let news = new_by_pair.get(&(from, to)).cloned().unwrap_or_default();

        if olds.len() == 1 && news.len() == 1 {
            let e1 = olds[0];
            let e2 = news[0];
            let mut changes = Vec::new();
            if e1.label != e2.label {
                changes.push(FieldChange {
                    field: "label".to_string(),
                    old: e1.label.clone().unwrap_or_default(),
                    new: e2.label.clone().unwrap_or_default(),
                });
            }
            if e1.style != e2.style {
                changes.push(FieldChange {
                    field: "style".to_string(),
                    old: format!("{:?}", e1.style),
                    new: format!("{:?}", e2.style),
                });
            }
            if e1.arrow != e2.arrow {
                changes.push(FieldChange {
                    field: "arrow".to_string(),
                    old: format!("{:?}", e1.arrow),
                    new: format!("{:?}", e2.arrow),
                });
            }
            if e1.from_cardinality != e2.from_cardinality || e1.to_cardinality != e2.to_cardinality
            {
                changes.push(FieldChange {
                    field: "cardinality".to_string(),
                    old: format!(
                        "{}..{}",
                        e1.from_cardinality.as_deref().unwrap_or(""),
                        e1.to_cardinality.as_deref().unwrap_or("")
                    ),
                    new: format!(
                        "{}..{}",
                        e2.from_cardinality.as_deref().unwrap_or(""),
                        e2.to_cardinality.as_deref().unwrap_or("")
                    ),
                });
            }
            if !changes.is_empty() {
                out.modified_edges.push(ModifiedItem {
                    id: format!("{from} -> {to}"),
                    changes,
                });
            }
        } else {
            // Multi-edge or added/removed pair
            for e2 in &news {
                if !olds
                    .iter()
                    .any(|e1| e1.label == e2.label && e1.style == e2.style && e1.arrow == e2.arrow)
                {
                    out.added_edges.push(EdgeSummary {
                        from: e2.from.clone(),
                        to: e2.to.clone(),
                        label: e2.label.clone(),
                    });
                }
            }
            for e1 in &olds {
                if !news
                    .iter()
                    .any(|e2| e1.label == e2.label && e1.style == e2.style && e1.arrow == e2.arrow)
                {
                    out.removed_edges.push(EdgeSummary {
                        from: e1.from.clone(),
                        to: e1.to.clone(),
                        label: e1.label.clone(),
                    });
                }
            }
        }
    }

    // 3. Groups
    let old_groups: BTreeMap<&str, _> = old.groups.iter().map(|g| (g.id.as_str(), g)).collect();
    let new_groups: BTreeMap<&str, _> = new.groups.iter().map(|g| (g.id.as_str(), g)).collect();

    for (&id, &g2) in &new_groups {
        match old_groups.get(id) {
            None => out.added_groups.push(format!("{id} [{}]", g2.title)),
            Some(&g1) => {
                let mut changes = Vec::new();
                if g1.title != g2.title {
                    changes.push(FieldChange {
                        field: "title".to_string(),
                        old: g1.title.clone(),
                        new: g2.title.clone(),
                    });
                }
                let mut m1 = g1.members.clone();
                let mut m2 = g2.members.clone();
                m1.sort();
                m2.sort();
                if m1 != m2 {
                    changes.push(FieldChange {
                        field: "members".to_string(),
                        old: m1.join(", "),
                        new: m2.join(", "),
                    });
                }
                if !changes.is_empty() {
                    out.modified_groups.push(ModifiedItem {
                        id: id.to_string(),
                        changes,
                    });
                }
            }
        }
    }
    for (&id, &g1) in &old_groups {
        if !new_groups.contains_key(id) {
            out.removed_groups.push(format!("{id} [{}]", g1.title));
        }
    }
}

fn diff_sequences(old: &SequenceDiagram, new: &SequenceDiagram, out: &mut DiagramDiff) {
    let old_p: BTreeMap<&str, _> = old
        .participants
        .iter()
        .map(|p| (p.id.as_str(), p))
        .collect();
    let new_p: BTreeMap<&str, _> = new
        .participants
        .iter()
        .map(|p| (p.id.as_str(), p))
        .collect();

    for (&id, &p2) in &new_p {
        match old_p.get(id) {
            None => out
                .added_nodes
                .push(format!("{id} ({})", p2.label.replace('\n', " "))),
            Some(&p1) => {
                let mut changes = Vec::new();
                if p1.label != p2.label {
                    changes.push(FieldChange {
                        field: "label".to_string(),
                        old: p1.label.clone(),
                        new: p2.label.clone(),
                    });
                }
                if p1.kind != p2.kind {
                    changes.push(FieldChange {
                        field: "kind".to_string(),
                        old: format!("{:?}", p1.kind),
                        new: format!("{:?}", p2.kind),
                    });
                }
                if !changes.is_empty() {
                    out.modified_nodes.push(ModifiedItem {
                        id: id.to_string(),
                        changes,
                    });
                }
            }
        }
    }
    for (&id, &p1) in &old_p {
        if !new_p.contains_key(id) {
            out.removed_nodes
                .push(format!("{id} ({})", p1.label.replace('\n', " ")));
        }
    }

    // Use `similar::TextDiff` for clean LCS structural diff of sequence steps.
    let old_steps = flatten_seq_steps(&old.items, 0).join("\n");
    let new_steps = flatten_seq_steps(&new.items, 0).join("\n");
    let tdiff = TextDiff::from_lines(&old_steps, &new_steps);

    for change in tdiff.iter_all_changes() {
        let txt = change.value().trim_end_matches('\n').to_string();
        if txt.is_empty() {
            continue;
        }
        match change.tag() {
            ChangeTag::Insert => out.sequence_step_changes.push(StepDiff {
                tag: "added".to_string(),
                step: txt,
            }),
            ChangeTag::Delete => out.sequence_step_changes.push(StepDiff {
                tag: "removed".to_string(),
                step: txt,
            }),
            ChangeTag::Equal => {}
        }
    }
}

fn flatten_seq_steps(items: &[SequenceItem], depth: usize) -> Vec<String> {
    let mut out = Vec::new();
    let pad = "  ".repeat(depth);
    for item in items {
        match item {
            SequenceItem::Message(m) => {
                out.push(format!(
                    "{pad}{} -> {} : {}",
                    m.from,
                    m.to,
                    m.label.replace('\n', " ")
                ));
            }
            SequenceItem::Note(n) => {
                out.push(format!(
                    "{pad}Note ({}) : {}",
                    n.participants.join(","),
                    n.text.replace('\n', " ")
                ));
            }
            SequenceItem::Block(b) => {
                out.push(format!("{pad}{} [{}]", b.kind.as_str(), b.label));
                for (i, br) in b.branches.iter().enumerate() {
                    if i > 0 {
                        out.push(format!("{pad}else [{}]", br.label));
                    }
                    out.extend(flatten_seq_steps(&br.items, depth + 1));
                }
                out.push(format!("{pad}end"));
            }
            SequenceItem::Activate { participant, .. } => {
                out.push(format!("{pad}activate {participant}"));
            }
            SequenceItem::Deactivate { participant, .. } => {
                out.push(format!("{pad}deactivate {participant}"));
            }
        }
    }
    out
}

/// Format a semantic diff for human terminal display (optional ANSI colors).
pub fn format_diff_terminal(diff: &DiagramDiff, color: bool) -> String {
    let (green, red, yellow, bold, reset) = if color {
        ("\x1b[32m", "\x1b[31m", "\x1b[33m", "\x1b[1m", "\x1b[0m")
    } else {
        ("", "", "", "", "")
    };

    if !diff.has_changes {
        return format!("{bold}No semantic differences detected.{reset}\n");
    }

    let mut out = String::new();
    let _ = writeln!(
        out,
        "{bold}Semantic Diagram Diff ({} -> {}){reset}",
        diff.old_kind.as_str(),
        diff.new_kind.as_str()
    );

    if let Some((ref old_t, ref new_t)) = diff.title_change {
        let _ = writeln!(
            out,
            "{yellow}~ title:{reset} {:?} -> {:?}",
            old_t.as_deref().unwrap_or("(none)"),
            new_t.as_deref().unwrap_or("(none)")
        );
    }
    if let Some((d1, d2)) = diff.direction_change {
        let _ = writeln!(
            out,
            "{yellow}~ direction:{reset} {} -> {}",
            d1.as_str(),
            d2.as_str()
        );
    }

    let node_noun = if diff.new_kind == DiagramKind::Sequence {
        "Participants"
    } else {
        "Nodes"
    };
    if !diff.added_nodes.is_empty()
        || !diff.removed_nodes.is_empty()
        || !diff.modified_nodes.is_empty()
    {
        let _ = writeln!(out, "\n{bold}{node_noun}:{reset}");
        for n in &diff.added_nodes {
            let _ = writeln!(out, "  {green}+ {n}{reset}");
        }
        for n in &diff.removed_nodes {
            let _ = writeln!(out, "  {red}- {n}{reset}");
        }
        for m in &diff.modified_nodes {
            let desc: Vec<String> = m
                .changes
                .iter()
                .map(|c| format!("{}: '{}' -> '{}'", c.field, c.old, c.new))
                .collect();
            let _ = writeln!(out, "  {yellow}~ {}: {}{reset}", m.id, desc.join("; "));
        }
    }

    if !diff.added_edges.is_empty()
        || !diff.removed_edges.is_empty()
        || !diff.modified_edges.is_empty()
    {
        let _ = writeln!(out, "\n{bold}Edges:{reset}");
        for e in &diff.added_edges {
            let lbl = e
                .label
                .as_deref()
                .map(|l| format!(" |{l}|"))
                .unwrap_or_default();
            let _ = writeln!(out, "  {green}+ {} -> {}{lbl}{reset}", e.from, e.to);
        }
        for e in &diff.removed_edges {
            let lbl = e
                .label
                .as_deref()
                .map(|l| format!(" |{l}|"))
                .unwrap_or_default();
            let _ = writeln!(out, "  {red}- {} -> {}{lbl}{reset}", e.from, e.to);
        }
        for m in &diff.modified_edges {
            let desc: Vec<String> = m
                .changes
                .iter()
                .map(|c| format!("{}: '{}' -> '{}'", c.field, c.old, c.new))
                .collect();
            let _ = writeln!(out, "  {yellow}~ {}: {}{reset}", m.id, desc.join("; "));
        }
    }

    if !diff.added_groups.is_empty()
        || !diff.removed_groups.is_empty()
        || !diff.modified_groups.is_empty()
    {
        let _ = writeln!(out, "\n{bold}Groups:{reset}");
        for g in &diff.added_groups {
            let _ = writeln!(out, "  {green}+ {g}{reset}");
        }
        for g in &diff.removed_groups {
            let _ = writeln!(out, "  {red}- {g}{reset}");
        }
        for m in &diff.modified_groups {
            let desc: Vec<String> = m
                .changes
                .iter()
                .map(|c| format!("{}: '{}' -> '{}'", c.field, c.old, c.new))
                .collect();
            let _ = writeln!(out, "  {yellow}~ {}: {}{reset}", m.id, desc.join("; "));
        }
    }

    if !diff.sequence_step_changes.is_empty() {
        let _ = writeln!(out, "\n{bold}Sequence Steps:{reset}");
        for s in &diff.sequence_step_changes {
            if s.tag == "added" {
                let _ = writeln!(out, "  {green}+ {}{reset}", s.step);
            } else {
                let _ = writeln!(out, "  {red}- {}{reset}", s.step);
            }
        }
    }

    out
}

/// Format a semantic diff as a PR-friendly Markdown report.
pub fn format_diff_markdown(diff: &DiagramDiff) -> String {
    if !diff.has_changes {
        return "No semantic diagram changes detected.\n".to_string();
    }

    let mut out = String::new();
    let _ = writeln!(
        out,
        "### Semantic Diagram Diff (`{}` → `{}`)\n",
        diff.old_kind.as_str(),
        diff.new_kind.as_str()
    );
    let _ = writeln!(out, "| Category | Added | Removed | Modified |");
    let _ = writeln!(out, "|---|---:|---:|---:|");
    let _ = writeln!(
        out,
        "| Nodes / Participants | {} | {} | {} |",
        diff.added_nodes.len(),
        diff.removed_nodes.len(),
        diff.modified_nodes.len()
    );
    let _ = writeln!(
        out,
        "| Edges | {} | {} | {} |",
        diff.added_edges.len(),
        diff.removed_edges.len(),
        diff.modified_edges.len()
    );
    let _ = writeln!(
        out,
        "| Groups | {} | {} | {} |\n",
        diff.added_groups.len(),
        diff.removed_groups.len(),
        diff.modified_groups.len()
    );

    for n in &diff.added_nodes {
        let _ = writeln!(out, "- **Added node**: `{n}`");
    }
    for n in &diff.removed_nodes {
        let _ = writeln!(out, "- **Removed node**: `{n}`");
    }
    for m in &diff.modified_nodes {
        let desc: Vec<String> = m
            .changes
            .iter()
            .map(|c| format!("{} (`{}` → `{}`)", c.field, c.old, c.new))
            .collect();
        let _ = writeln!(out, "- **Modified node** `{}`: {}", m.id, desc.join(", "));
    }
    for e in &diff.added_edges {
        let lbl = e
            .label
            .as_deref()
            .map(|l| format!(" (`{l}`)"))
            .unwrap_or_default();
        let _ = writeln!(out, "- **Added edge**: `{}` → `{}`{lbl}", e.from, e.to);
    }
    for e in &diff.removed_edges {
        let lbl = e
            .label
            .as_deref()
            .map(|l| format!(" (`{l}`)"))
            .unwrap_or_default();
        let _ = writeln!(out, "- **Removed edge**: `{}` → `{}`{lbl}", e.from, e.to);
    }
    for m in &diff.modified_edges {
        let desc: Vec<String> = m
            .changes
            .iter()
            .map(|c| format!("{} (`{}` → `{}`)", c.field, c.old, c.new))
            .collect();
        let _ = writeln!(out, "- **Modified edge** `{}`: {}", m.id, desc.join(", "));
    }
    for s in &diff.sequence_step_changes {
        let sym = if s.tag == "added" { "+" } else { "-" };
        let _ = writeln!(out, "- `{sym}` {}", s.step);
    }

    out
}
