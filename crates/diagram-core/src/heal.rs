use crate::ir::{
    ArrowKind, Diagram, DiagramKind, Direction, EdgeStyle, GraphDiagram, IconBadge, NodeShape,
    NotePlacement, ParseError, ParticipantKind, SequenceDiagram, SequenceItem,
};
use crate::layout::{layout_diagram, LayoutConfig};
use crate::metrics::{line_display_cols, wrap_text};
use crate::parser::parse_diagram;
use crate::verify::verify_diagram;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::Write;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealChange {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    pub description: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HealOptions {
    /// Wrap any label line longer than this many display columns (CJK = 2).
    pub wrap_cols: usize,
    /// Test TD <-> LR orientation when aspect ratio or crossings trigger warnings.
    pub optimize_direction: bool,
}

impl Default for HealOptions {
    fn default() -> Self {
        Self {
            wrap_cols: 26,
            optimize_direction: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealResult {
    pub source: String,
    pub changes: Vec<HealChange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub optimized_direction: Option<Direction>,
}

/// Repair common AI-generated Mermaid syntax issues, wrap overly long labels,
/// optionally optimize layout direction (TD <-> LR), and emit canonical source.
pub fn heal_diagram(input: &str, options: HealOptions) -> Result<HealResult, ParseError> {
    let mut changes: Vec<HealChange> = Vec::new();
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(ParseError::EmptyInput);
    }

    // 1. Strip accidental markdown fences (` ```mermaid ... ``` `)
    let stripped = strip_markdown_fences(trimmed, &mut changes);

    // 2. If JSON DSL, parse directly and apply label wrapping + direction optimization
    if stripped.trim_start().starts_with('{') {
        let mut diagram = parse_diagram(&stripped)?;
        wrap_diagram_labels(&mut diagram, options.wrap_cols, &mut changes);
        let optimized_direction = if options.optimize_direction {
            maybe_optimize_direction(&mut diagram, &mut changes)
        } else {
            None
        };
        let out = format_diagram(&diagram);
        return Ok(HealResult {
            source: out,
            changes,
            optimized_direction,
        });
    }

    // 3. Pre-repair common Mermaid syntax mistakes line by line
    let repaired = repair_mermaid_source(&stripped, &mut changes);
    let mut diagram = parse_diagram(&repaired)?;

    // 4. Wrap long labels cleanly using CJK-aware display columns
    wrap_diagram_labels(&mut diagram, options.wrap_cols, &mut changes);

    // 5. Auto-optimize flow direction (TD <-> LR) if aspect-ratio / crossings improve
    let optimized_direction = if options.optimize_direction {
        maybe_optimize_direction(&mut diagram, &mut changes)
    } else {
        None
    };

    let canonical = format_diagram(&diagram);
    Ok(HealResult {
        source: canonical,
        changes,
        optimized_direction,
    })
}

fn strip_markdown_fences(input: &str, changes: &mut Vec<HealChange>) -> String {
    let lines: Vec<&str> = input.lines().collect();
    if lines.len() >= 2 && lines[0].trim_start().starts_with("```") {
        let mut end = lines.len();
        if lines[end - 1].trim() == "```" {
            end -= 1;
        }
        changes.push(HealChange {
            kind: "strip-fence".to_string(),
            line: Some(1),
            description: "Stripped surrounding Markdown code fence".to_string(),
        });
        return lines[1..end].join("\n");
    }
    input.to_string()
}

fn repair_mermaid_source(input: &str, changes: &mut Vec<HealChange>) -> String {
    let mut out_lines = Vec::new();
    let mut is_flowchart = false;

    for (idx, raw_line) in input.lines().enumerate() {
        let line_no = idx + 1;
        let mut line = raw_line.to_string();

        // Replace smart quotes and Unicode arrows commonly produced by LLMs.
        let replaced_unicode = line
            .replace(['\u{201C}', '\u{201D}'], "\"")
            .replace(['\u{2018}', '\u{2019}'], "'")
            .replace('\u{2192}', "-->")
            .replace('\u{2014}', "--");
        if replaced_unicode != line {
            changes.push(HealChange {
                kind: "normalize-unicode".to_string(),
                line: Some(line_no),
                description: "Normalized smart quotes / Unicode arrows to ASCII Mermaid tokens"
                    .to_string(),
            });
            line = replaced_unicode;
        }

        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("%%") {
            out_lines.push(line);
            continue;
        }

        // Detect header (and fix missing default direction on bare `flowchart` / `graph`)
        if out_lines
            .iter()
            .all(|l: &String| l.trim().is_empty() || l.trim().starts_with("%%"))
        {
            if trimmed == "flowchart" || trimmed == "graph" {
                is_flowchart = true;
                changes.push(HealChange {
                    kind: "default-direction".to_string(),
                    line: Some(line_no),
                    description: "Added default direction 'TD' to bare flowchart header"
                        .to_string(),
                });
                out_lines.push("flowchart TD".to_string());
                continue;
            }
            if trimmed.starts_with("flowchart ") || trimmed.starts_with("graph ") {
                is_flowchart = true;
                out_lines.push(line);
                continue;
            }
        }

        if is_flowchart
            && !trimmed.starts_with("subgraph")
            && !trimmed.starts_with("classDef")
            && !trimmed.starts_with("class ")
            && !trimmed.starts_with("title ")
            && trimmed != "end"
        {
            // Fix arrow typos: `..->` or `-.>` -> `-.->`, single `->` -> `-->` (outside quotes)
            let fixed_arrows = fix_flowchart_arrows(&line);
            if fixed_arrows != line {
                changes.push(HealChange {
                    kind: "fix-arrow".to_string(),
                    line: Some(line_no),
                    description: "Fixed malformed flowchart arrow syntax".to_string(),
                });
                line = fixed_arrows;
            }

            // Quote unquoted node labels containing special chars like `(`, `)`, `/`, `:` inside `[...]`
            let fixed_quotes = quote_tricky_bracket_labels(&line);
            if fixed_quotes != line {
                changes.push(HealChange {
                    kind: "quote-label".to_string(),
                    line: Some(line_no),
                    description: "Quoted node label containing special characters".to_string(),
                });
                line = fixed_quotes;
            }
        }

        out_lines.push(line);
    }

    out_lines.join("\n")
}

fn fix_flowchart_arrows(line: &str) -> String {
    let mut out = String::with_capacity(line.len() + 4);
    let mut in_quotes = false;
    let mut quote_ch = '"';
    let mut i = 0;

    while i < line.len() {
        let ch = line[i..].chars().next().unwrap();
        if in_quotes {
            if ch == quote_ch {
                in_quotes = false;
            }
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        if ch == '"' || ch == '\'' {
            in_quotes = true;
            quote_ch = ch;
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }

        let rest = &line[i..];
        if rest.starts_with("..->") {
            out.push_str("-.->");
            i += 4;
        } else if rest.starts_with("-.>") {
            out.push_str("-.->");
            i += 3;
        } else if rest.starts_with("->")
            && !out.ends_with('-')
            && !out.ends_with('.')
            && !out.ends_with('<')
        {
            out.push_str("-->");
            i += 2;
        } else {
            out.push(ch);
            i += ch.len_utf8();
        }
    }

    out
}

/// Quotes labels inside `id[...]` if they contain inner parens/brackets/quotes/arrows that break Mermaid parsers.
fn quote_tricky_bracket_labels(line: &str) -> String {
    let mut out = String::with_capacity(line.len() + 8);
    let mut i = 0;

    while i < line.len() {
        let ch = line[i..].chars().next().unwrap();
        if ch == '[' {
            let prev = out.chars().last();
            let is_node_open = prev.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-');
            // Skip special 2-char shapes `[(` or `[[`
            let next_ch = line[i + 1..].chars().next();
            if is_node_open && !matches!(next_ch, Some('(' | '[' | '"')) {
                if let Some(rel_close) = find_matching_bracket(&line[i + 1..]) {
                    let inner = &line[i + 1..i + 1 + rel_close];
                    let needs_quotes = inner.contains('(')
                        || inner.contains(')')
                        || inner.contains('{')
                        || inner.contains('}')
                        || inner.contains("-->")
                        || inner.contains(';');
                    if needs_quotes {
                        out.push_str("[\"");
                        out.push_str(&inner.replace('"', "'"));
                        out.push_str("\"]");
                        i = i + 1 + rel_close + 1;
                        continue;
                    }
                }
            }
        }
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

fn find_matching_bracket(s: &str) -> Option<usize> {
    let mut depth = 0i32;
    for (idx, ch) in s.char_indices() {
        match ch {
            '[' => depth += 1,
            ']' => {
                if depth == 0 {
                    return Some(idx);
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    None
}

fn wrap_diagram_labels(diagram: &mut Diagram, max_cols: usize, changes: &mut Vec<HealChange>) {
    match diagram {
        Diagram::Graph(g) => {
            for n in &mut g.nodes {
                let worst = n
                    .label
                    .split('\n')
                    .map(line_display_cols)
                    .max()
                    .unwrap_or(0);
                if worst > max_cols {
                    let wrapped = wrap_text(&n.label, max_cols);
                    if wrapped != n.label {
                        changes.push(HealChange {
                            kind: "wrap-label".to_string(),
                            line: n.span.map(|s| s.line),
                            description: format!("Wrapped long label on node '{}'", n.id),
                        });
                        n.label = wrapped;
                    }
                }
            }
            for e in &mut g.edges {
                if let Some(ref mut lbl) = e.label {
                    let worst = lbl.split('\n').map(line_display_cols).max().unwrap_or(0);
                    if worst > max_cols {
                        let wrapped = wrap_text(lbl, max_cols);
                        if wrapped != *lbl {
                            changes.push(HealChange {
                                kind: "wrap-label".to_string(),
                                line: e.span.map(|s| s.line),
                                description: format!("Wrapped long label on edge '{}'", e.id),
                            });
                            *lbl = wrapped;
                        }
                    }
                }
            }
        }
        Diagram::Sequence(s) => {
            for p in &mut s.participants {
                let worst = p
                    .label
                    .split('\n')
                    .map(line_display_cols)
                    .max()
                    .unwrap_or(0);
                if worst > max_cols {
                    let wrapped = wrap_text(&p.label, max_cols);
                    if wrapped != p.label {
                        changes.push(HealChange {
                            kind: "wrap-label".to_string(),
                            line: p.span.map(|sp| sp.line),
                            description: format!("Wrapped long label on participant '{}'", p.id),
                        });
                        p.label = wrapped;
                    }
                }
            }
            wrap_seq_items(&mut s.items, max_cols, changes);
        }
    }
}

fn wrap_seq_items(items: &mut [SequenceItem], max_cols: usize, changes: &mut Vec<HealChange>) {
    for item in items {
        match item {
            SequenceItem::Message(m) => {
                let worst = m
                    .label
                    .split('\n')
                    .map(line_display_cols)
                    .max()
                    .unwrap_or(0);
                if worst > max_cols {
                    let wrapped = wrap_text(&m.label, max_cols);
                    if wrapped != m.label {
                        changes.push(HealChange {
                            kind: "wrap-label".to_string(),
                            line: m.span.map(|s| s.line),
                            description: format!(
                                "Wrapped long message label ({} -> {})",
                                m.from, m.to
                            ),
                        });
                        m.label = wrapped;
                    }
                }
            }
            SequenceItem::Note(n) => {
                let worst = n.text.split('\n').map(line_display_cols).max().unwrap_or(0);
                if worst > max_cols + 6 {
                    let wrapped = wrap_text(&n.text, max_cols + 6);
                    if wrapped != n.text {
                        changes.push(HealChange {
                            kind: "wrap-label".to_string(),
                            line: n.span.map(|s| s.line),
                            description: "Wrapped long sequence note text".to_string(),
                        });
                        n.text = wrapped;
                    }
                }
            }
            SequenceItem::Block(b) => {
                for br in &mut b.branches {
                    wrap_seq_items(&mut br.items, max_cols, changes);
                }
            }
            _ => {}
        }
    }
}

fn maybe_optimize_direction(
    diagram: &mut Diagram,
    changes: &mut Vec<HealChange>,
) -> Option<Direction> {
    let Diagram::Graph(ref mut g) = diagram else {
        return None;
    };
    let cfg = LayoutConfig::default();
    let cur_layout = layout_diagram(&Diagram::Graph(g.clone()), &cfg);
    let cur_report = verify_diagram(&Diagram::Graph(g.clone()), &cur_layout);

    let has_layout_issue = cur_report
        .diagnostics
        .iter()
        .any(|d| d.code == "aspect-ratio" || d.code == "excessive-crossings");
    if !has_layout_issue {
        return None;
    }

    let alt_dir = if g.direction.is_horizontal() {
        Direction::TD
    } else {
        Direction::LR
    };
    let mut candidate = g.clone();
    candidate.direction = alt_dir;
    let alt_layout = layout_diagram(&Diagram::Graph(candidate.clone()), &cfg);
    let alt_report = verify_diagram(&Diagram::Graph(candidate), &alt_layout);

    let cur_score = (
        cur_report.errors,
        cur_report.warnings,
        (cur_report.metrics.aspect_ratio * 100.0) as usize,
    );
    let alt_score = (
        alt_report.errors,
        alt_report.warnings,
        (alt_report.metrics.aspect_ratio * 100.0) as usize,
    );

    if alt_score < cur_score {
        let old_dir = g.direction;
        g.direction = alt_dir;
        changes.push(HealChange {
            kind: "optimize-direction".to_string(),
            line: Some(1),
            description: format!(
                "Changed direction from {} to {} (aspect ratio {:.2}:1 -> {:.2}:1)",
                old_dir.as_str(),
                alt_dir.as_str(),
                cur_report.metrics.aspect_ratio,
                alt_report.metrics.aspect_ratio
            ),
        });
        return Some(alt_dir);
    }
    None
}

/// Deterministic canonical formatter: emits clean, normalized Mermaid (for Flowchart/Sequence/ER)
/// or pretty canonical JSON DSL (for Architecture diagrams with layer hints/subtitles).
pub fn format_diagram(diagram: &Diagram) -> String {
    match diagram {
        Diagram::Graph(g) => match g.kind {
            DiagramKind::Er => format_er_mermaid(g),
            DiagramKind::Architecture => {
                // Use Mermaid if no explicit layer hints; otherwise pretty JSON DSL preserves all architecture metadata.
                let has_layer_hints = g.nodes.iter().any(|n| n.layer_hint.is_some());
                if has_layer_hints {
                    serde_json::to_string_pretty(g).unwrap_or_default()
                } else {
                    format_flow_mermaid(g)
                }
            }
            DiagramKind::Flowchart | DiagramKind::Sequence => format_flow_mermaid(g),
        },
        Diagram::Sequence(s) => format_sequence_mermaid(s),
    }
}

fn format_flow_mermaid(g: &GraphDiagram) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "flowchart {}", g.direction.as_str());
    if let Some(ref t) = g.title {
        let _ = writeln!(out, "    title {}", quote_if_needed(t));
    }

    // Track which nodes are printed inside groups
    let mut in_group: BTreeMap<&str, &str> = BTreeMap::new();
    for grp in &g.groups {
        for m in &grp.members {
            in_group.insert(m.as_str(), grp.id.as_str());
        }
    }

    // Emit root-level groups recursively
    for grp in g.groups.iter().filter(|gr| gr.parent.is_none()) {
        write_group_recursive(grp, g, 1, &mut out);
    }

    // Emit ungrouped nodes
    for node in &g.nodes {
        if !in_group.contains_key(node.id.as_str()) {
            let _ = writeln!(out, "    {}", format_flow_node(node));
        }
    }

    // Emit edges
    for edge in &g.edges {
        let op = match (edge.style, edge.arrow) {
            (EdgeStyle::Solid, ArrowKind::Arrow) => "-->",
            (EdgeStyle::Solid, ArrowKind::Open) => "---",
            (EdgeStyle::Solid, ArrowKind::Bidirectional) => "<-->",
            (EdgeStyle::Dashed, ArrowKind::Arrow) => "-.->",
            (EdgeStyle::Dashed, ArrowKind::Open) => "-.-",
            (EdgeStyle::Dashed, ArrowKind::Bidirectional) => "<-.->",
            (EdgeStyle::Thick, ArrowKind::Arrow) => "==>",
            (EdgeStyle::Thick, ArrowKind::Open) => "===",
            (EdgeStyle::Thick, ArrowKind::Bidirectional) => "<==>",
            _ => "-->",
        };
        if let Some(ref lbl) = edge.label {
            let escaped = lbl.replace('\n', "\\n");
            let _ = writeln!(out, "    {} {}|{}| {}", edge.from, op, escaped, edge.to);
        } else {
            let _ = writeln!(out, "    {} {} {}", edge.from, op, edge.to);
        }
    }

    // Emit class definitions and assignments
    for (name, cls) in &g.classes {
        let mut props = Vec::new();
        if let Some(ref f) = cls.fill {
            props.push(format!("fill:{f}"));
        }
        if let Some(ref s) = cls.stroke {
            props.push(format!("stroke:{s}"));
        }
        if let Some(ref c) = cls.color {
            props.push(format!("color:{c}"));
        }
        if let Some(w) = cls.stroke_width {
            props.push(format!("stroke-width:{w}px"));
        }
        if !props.is_empty() {
            let _ = writeln!(out, "    classDef {} {}", name, props.join(","));
        }
    }

    let mut by_class: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for node in &g.nodes {
        if let Some(ref cls) = node.class_name {
            by_class
                .entry(cls.as_str())
                .or_default()
                .push(node.id.as_str());
        }
    }
    for (cls, ids) in by_class {
        let _ = writeln!(out, "    class {} {}", ids.join(","), cls);
    }

    out
}

fn write_group_recursive(
    grp: &crate::ir::Group,
    g: &GraphDiagram,
    indent_lvl: usize,
    out: &mut String,
) {
    let indent = "    ".repeat(indent_lvl);
    let _ = writeln!(out, "{indent}subgraph {} [{}]", grp.id, grp.title);
    if let Some(dir) = grp.direction {
        let _ = writeln!(out, "{indent}    direction {}", dir.as_str());
    }
    for member_id in &grp.members {
        if let Some(node) = g.nodes.iter().find(|n| n.id == *member_id) {
            let _ = writeln!(out, "{indent}    {}", format_flow_node(node));
        }
    }
    for child in g
        .groups
        .iter()
        .filter(|c| c.parent.as_deref() == Some(grp.id.as_str()))
    {
        write_group_recursive(child, g, indent_lvl + 1, out);
    }
    let _ = writeln!(out, "{indent}end");
}

fn format_flow_node(node: &crate::ir::Node) -> String {
    let lbl = quote_if_needed(&node.label.replace('\n', "\\n"));
    let mut base = match node.shape {
        NodeShape::Rectangle | NodeShape::Entity => format!("{}[{}]", node.id, lbl),
        NodeShape::Rounded => format!("{}({})", node.id, lbl),
        NodeShape::Diamond => format!("{}{{{}}}", node.id, lbl),
        NodeShape::Cylinder => format!("{}[({})]", node.id, lbl),
        NodeShape::Stadium => format!("{}([{}])", node.id, lbl),
        NodeShape::Hexagon => format!("{}{{{{{}}}}}", node.id, lbl),
        NodeShape::Circle => format!("{}(({}))", node.id, lbl),
    };
    if node.badge != IconBadge::None || node.subtitle.is_some() {
        let mut meta = Vec::new();
        if node.badge != IconBadge::None {
            meta.push(format!(
                "icon: \"{}\"",
                node.badge.label().to_ascii_lowercase()
            ));
        }
        if let Some(ref sub) = node.subtitle {
            meta.push(format!("subtitle: \"{}\"", sub.replace('"', "'")));
        }
        base.push_str(&format!("@{{ {} }}", meta.join(", ")));
    }
    base
}

fn format_sequence_mermaid(s: &SequenceDiagram) -> String {
    let mut out = String::from("sequenceDiagram\n");
    if let Some(ref t) = s.title {
        let _ = writeln!(out, "    title {t}");
    }
    for p in &s.participants {
        let kw = match p.kind {
            ParticipantKind::Participant => "participant",
            ParticipantKind::Actor => "actor",
        };
        let lbl = p.label.replace('\n', "\\n");
        if lbl == p.id {
            let _ = writeln!(out, "    {kw} {}", p.id);
        } else {
            let _ = writeln!(out, "    {kw} {} as {}", p.id, lbl);
        }
    }
    write_seq_items(&s.items, 1, &mut out);
    out
}

fn write_seq_items(items: &[SequenceItem], indent_lvl: usize, out: &mut String) {
    let indent = "    ".repeat(indent_lvl);
    for item in items {
        match item {
            SequenceItem::Message(m) => {
                let arrow = match (m.style, m.arrow) {
                    (EdgeStyle::Dashed, ArrowKind::Arrow) => "-->>",
                    (EdgeStyle::Solid, ArrowKind::Arrow) => "->>",
                    (EdgeStyle::Dashed, ArrowKind::Cross) => "--x",
                    (EdgeStyle::Solid, ArrowKind::Cross) => "-x",
                    (EdgeStyle::Dashed, ArrowKind::Async) => "--)",
                    (EdgeStyle::Solid, ArrowKind::Async) => "-)",
                    (EdgeStyle::Dashed, ArrowKind::Open) => "-->",
                    _ => "->",
                };
                let act = if m.activate_target {
                    "+"
                } else if m.deactivate_source {
                    "-"
                } else {
                    ""
                };
                let lbl = m.label.replace('\n', "\\n");
                let _ = writeln!(out, "{indent}{}{arrow}{act}{}: {lbl}", m.from, m.to);
            }
            SequenceItem::Note(n) => {
                let place = match n.placement {
                    NotePlacement::LeftOf => "left of",
                    NotePlacement::RightOf => "right of",
                    NotePlacement::Over => "over",
                };
                let lbl = n.text.replace('\n', "\\n");
                let _ = writeln!(
                    out,
                    "{indent}Note {place} {}: {lbl}",
                    n.participants.join(",")
                );
            }
            SequenceItem::Block(b) => {
                let hdr = if let Some(ref c) = b.color {
                    c.as_str()
                } else {
                    b.label.as_str()
                };
                if hdr.is_empty() {
                    let _ = writeln!(out, "{indent}{}", b.kind.as_str());
                } else {
                    let _ = writeln!(out, "{indent}{} {hdr}", b.kind.as_str());
                }
                for (bi, br) in b.branches.iter().enumerate() {
                    if bi > 0 {
                        if br.label.is_empty() {
                            let _ = writeln!(out, "{indent}else");
                        } else {
                            let _ = writeln!(out, "{indent}else {}", br.label);
                        }
                    }
                    write_seq_items(&br.items, indent_lvl + 1, out);
                }
                let _ = writeln!(out, "{indent}end");
            }
            SequenceItem::Activate { participant, .. } => {
                let _ = writeln!(out, "{indent}activate {participant}");
            }
            SequenceItem::Deactivate { participant, .. } => {
                let _ = writeln!(out, "{indent}deactivate {participant}");
            }
        }
    }
}

fn format_er_mermaid(g: &GraphDiagram) -> String {
    let mut out = String::from("erDiagram\n");
    if let Some(ref t) = g.title {
        let _ = writeln!(out, "    title {t}");
    }
    if g.direction != Direction::LR {
        let _ = writeln!(out, "    direction {}", g.direction.as_str());
    }
    for e in &g.edges {
        let fc = unnormalize_card_left(e.from_cardinality.as_deref().unwrap_or("1"));
        let tc = unnormalize_card_right(e.to_cardinality.as_deref().unwrap_or("1"));
        let conn = if e.style == EdgeStyle::Dashed {
            ".."
        } else {
            "--"
        };
        let lbl = e.label.as_deref().unwrap_or("relates");
        let _ = writeln!(
            out,
            "    {} {fc}{conn}{tc} {} : {}",
            e.from,
            e.to,
            quote_if_needed(lbl)
        );
    }
    for n in &g.nodes {
        if !n.attributes.is_empty() {
            let _ = writeln!(out, "    {} {{", n.id);
            for a in &n.attributes {
                let mut line = format!("        {} {}", a.attr_type, a.name);
                if let Some(ref k) = a.key {
                    let _ = write!(line, " {k}");
                }
                if let Some(ref c) = a.comment {
                    let _ = write!(line, " \"{c}\"");
                }
                let _ = writeln!(out, "{line}");
            }
            out.push_str("    }\n");
        }
    }
    out
}

fn unnormalize_card_left(c: &str) -> &str {
    match c {
        "1" => "||",
        "0..1" => "|o",
        "1..*" => "}|",
        "0..*" => "}o",
        other => other,
    }
}

fn unnormalize_card_right(c: &str) -> &str {
    match c {
        "1" => "||",
        "0..1" => "o|",
        "1..*" => "|{",
        "0..*" => "o{",
        other => other,
    }
}

fn quote_if_needed(s: &str) -> String {
    let needs = s.contains('(')
        || s.contains(')')
        || s.contains('[')
        || s.contains(']')
        || s.contains('{')
        || s.contains('}')
        || s.contains(':')
        || s.contains('"')
        || s.contains("-->")
        || s.contains("\\n");
    if needs {
        format!("\"{}\"", s.replace('"', "'"))
    } else {
        s.to_string()
    }
}
