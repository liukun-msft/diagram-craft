use crate::ir::{Diagram, DiagramKind, NodeShape, SequenceItem};
use crate::layout::{segment_intersects_rect, segments_cross, LayoutResult, Point, Rect};
use crate::metrics::line_display_cols;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

impl Severity {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Info => "info",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub code: String,
    pub severity: Severity,
    pub message: String,
    pub elements: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bounds: Option<Rect>,
    pub suggestion: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VerifyMetrics {
    pub width: f64,
    pub height: f64,
    pub aspect_ratio: f64,
    pub node_count: usize,
    pub edge_count: usize,
    pub group_count: usize,
    pub layer_count: usize,
    pub crossing_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VerifyReport {
    pub passed: bool,
    pub strict_passed: bool,
    pub errors: usize,
    pub warnings: usize,
    pub infos: usize,
    pub metrics: VerifyMetrics,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VerifyConfig {
    pub max_aspect_ratio: f64,
    pub max_crossings_warning: usize,
    pub max_label_line_cols: usize,
}

impl Default for VerifyConfig {
    fn default() -> Self {
        Self {
            max_aspect_ratio: 4.0,
            max_crossings_warning: 3,
            max_label_line_cols: 34,
        }
    }
}

/// Run geometric visual lint and semantic hygiene checks on a diagram + its computed layout.
pub fn verify_diagram(diagram: &Diagram, layout: &LayoutResult) -> VerifyReport {
    verify_diagram_with_config(diagram, layout, VerifyConfig::default())
}

/// Run geometric visual lint and semantic hygiene checks with custom thresholds.
pub fn verify_diagram_with_config(
    diagram: &Diagram,
    layout: &LayoutResult,
    cfg: VerifyConfig,
) -> VerifyReport {
    let mut diagnostics = Vec::new();

    // 1. Geometric checks on the positioned layout
    verify_layout_geometry(layout, cfg, &mut diagnostics);

    // 2. Semantic & structural hygiene checks on the IR
    verify_semantics(diagram, cfg, &mut diagnostics);

    // Deterministic ordering: errors first, then warnings, then info, then code, then elements.
    diagnostics.sort_by(|a, b| {
        a.severity
            .cmp(&b.severity)
            .then_with(|| a.code.cmp(&b.code))
            .then_with(|| a.elements.cmp(&b.elements))
    });

    let errors = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    let warnings = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Warning)
        .count();
    let infos = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Info)
        .count();

    let aspect_ratio = if layout.width > 0.0 && layout.height > 0.0 {
        let r = (layout.width / layout.height).max(layout.height / layout.width);
        (r * 100.0).round() / 100.0
    } else {
        1.0
    };

    VerifyReport {
        passed: errors == 0,
        strict_passed: errors == 0 && warnings == 0,
        errors,
        warnings,
        infos,
        metrics: VerifyMetrics {
            width: layout.width,
            height: layout.height,
            aspect_ratio,
            node_count: diagram.node_count(),
            edge_count: diagram.edge_count(),
            group_count: layout.groups.len(),
            layer_count: layout.layer_count,
            crossing_count: layout.crossing_count,
        },
        diagnostics,
    }
}

/// Pure geometric checks on a `LayoutResult` (also usable standalone to validate custom layouts).
pub fn verify_layout_geometry(
    layout: &LayoutResult,
    cfg: VerifyConfig,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let canvas = Rect::new(0.0, 0.0, layout.width, layout.height);

    // A. Node-node overlaps (Graph / ER / Architecture)
    for i in 0..layout.nodes.len() {
        for j in (i + 1)..layout.nodes.len() {
            let a = &layout.nodes[i];
            let b = &layout.nodes[j];
            if a.rect.intersects(&b.rect) {
                let area = a.rect.intersection_area(&b.rect);
                let bounds = overlap_rect(a.rect, b.rect);
                diagnostics.push(Diagnostic {
                    code: "node-overlap".to_string(),
                    severity: Severity::Error,
                    message: format!(
                        "Nodes '{}' and '{}' overlap by {:.0} px²",
                        a.node.id, b.node.id, area
                    ),
                    elements: vec![a.node.id.clone(), b.node.id.clone()],
                    bounds: Some(bounds),
                    suggestion: "Increase node spacing, shorten node labels with '\\n', or adjust group membership.".to_string(),
                });
            }
        }
    }

    // B. Non-nested group-group overlaps
    let group_parent: BTreeMap<&str, Option<&str>> = layout
        .groups
        .iter()
        .map(|g| (g.group.id.as_str(), g.group.parent.as_deref()))
        .collect();
    for i in 0..layout.groups.len() {
        for j in (i + 1)..layout.groups.len() {
            let a = &layout.groups[i];
            let b = &layout.groups[j];
            if is_ancestor(&a.group.id, &b.group.id, &group_parent)
                || is_ancestor(&b.group.id, &a.group.id, &group_parent)
            {
                continue;
            }
            if a.rect.intersects(&b.rect) {
                diagnostics.push(Diagnostic {
                    code: "group-overlap".to_string(),
                    severity: Severity::Error,
                    message: format!(
                        "Subgraphs '{}' and '{}' overlap",
                        a.group.id, b.group.id
                    ),
                    elements: vec![a.group.id.clone(), b.group.id.clone()],
                    bounds: Some(overlap_rect(a.rect, b.rect)),
                    suggestion: "Keep nodes of each subgraph in distinct layers or switch diagram direction (TD <-> LR).".to_string(),
                });
            }
        }
    }

    // C. Text overflow / clipping inside nodes
    for pn in &layout.nodes {
        let (max_w, max_h) = match pn.node.shape {
            NodeShape::Diamond => (pn.rect.width * 0.78, pn.rect.height * 0.78),
            NodeShape::Cylinder => (pn.rect.width - 12.0, pn.rect.height - 20.0),
            NodeShape::Hexagon => (pn.rect.width - 20.0, pn.rect.height - 8.0),
            NodeShape::Entity => (pn.rect.width - 12.0, pn.rect.height - 8.0),
            _ => (pn.rect.width - 8.0, pn.rect.height - 6.0),
        };
        if pn.text_rect.width > max_w + 1.0 || pn.text_rect.height > max_h + 1.0 {
            diagnostics.push(Diagnostic {
                code: "text-overflow".to_string(),
                severity: Severity::Error,
                message: format!(
                    "Label in node '{}' ({:.0}x{:.0}px) overflows container capacity ({:.0}x{:.0}px)",
                    pn.node.id, pn.text_rect.width, pn.text_rect.height, max_w, max_h
                ),
                elements: vec![pn.node.id.clone()],
                bounds: Some(pn.rect),
                suggestion: format!(
                    "Wrap the label of '{}' into multiple lines using '\\n' or run `diagram-craft heal`.",
                    pn.node.id
                ),
            });
        }
        if !canvas.contains_rect(&pn.rect) {
            diagnostics.push(Diagnostic {
                code: "canvas-bounds".to_string(),
                severity: Severity::Error,
                message: format!("Node '{}' extends outside canvas bounds", pn.node.id),
                elements: vec![pn.node.id.clone()],
                bounds: Some(pn.rect),
                suggestion: "Increase canvas padding or re-run deterministic layout.".to_string(),
            });
        }
    }

    // D. Edges crossing unrelated nodes
    for pe in &layout.edges {
        let mut crossed_nodes = Vec::new();
        for pn in &layout.nodes {
            if pn.node.id == pe.edge.from || pn.node.id == pe.edge.to {
                continue;
            }
            let hits = pe
                .points
                .windows(2)
                .any(|seg| segment_intersects_rect(seg[0], seg[1], &pn.rect));
            if hits {
                crossed_nodes.push((pn.node.id.clone(), pn.rect));
            }
        }
        for (nid, nrect) in crossed_nodes {
            diagnostics.push(Diagnostic {
                code: "edge-crosses-node".to_string(),
                severity: Severity::Error,
                message: format!(
                    "Edge '{}' ({} -> {}) crosses unrelated node '{}'",
                    pe.edge.id, pe.edge.from, pe.edge.to, nid
                ),
                elements: vec![pe.edge.id.clone(), nid.clone()],
                bounds: Some(nrect),
                suggestion: format!(
                    "Reorder connections around '{}' or switch flow direction (TD <-> LR) to give edge '{}' a clear channel.",
                    nid, pe.edge.id
                ),
            });
        }

        if let Some(lr) = pe.label_rect {
            if !canvas.contains_rect(&lr) {
                diagnostics.push(Diagnostic {
                    code: "canvas-bounds".to_string(),
                    severity: Severity::Error,
                    message: format!(
                        "Edge label on '{}' extends outside canvas bounds",
                        pe.edge.id
                    ),
                    elements: vec![pe.edge.id.clone()],
                    bounds: Some(lr),
                    suggestion: "Shorten the edge label or increase canvas padding.".to_string(),
                });
            }
        }
    }

    // E. Excessive edge-edge crossings (with hotspot bounding box)
    if layout.edges.len() >= 2 {
        let mut crossing_pts: Vec<Point> = Vec::new();
        let mut crossing_pairs = 0usize;
        for i in 0..layout.edges.len() {
            for j in (i + 1)..layout.edges.len() {
                'pair: for s1 in layout.edges[i].points.windows(2) {
                    for s2 in layout.edges[j].points.windows(2) {
                        if segments_cross(s1[0], s1[1], s2[0], s2[1]) {
                            crossing_pairs += 1;
                            crossing_pts.push(Point::new(
                                (s1[0].x + s1[1].x + s2[0].x + s2[1].x) * 0.25,
                                (s1[0].y + s1[1].y + s2[0].y + s2[1].y) * 0.25,
                            ));
                            break 'pair;
                        }
                    }
                }
            }
        }
        let effective_crossings = crossing_pairs.max(layout.crossing_count);
        if effective_crossings > cfg.max_crossings_warning {
            let hotspot = if crossing_pts.is_empty() {
                None
            } else {
                let min_x = crossing_pts
                    .iter()
                    .map(|p| p.x)
                    .fold(f64::INFINITY, f64::min);
                let min_y = crossing_pts
                    .iter()
                    .map(|p| p.y)
                    .fold(f64::INFINITY, f64::min);
                let max_x = crossing_pts
                    .iter()
                    .map(|p| p.x)
                    .fold(f64::NEG_INFINITY, f64::max);
                let max_y = crossing_pts
                    .iter()
                    .map(|p| p.y)
                    .fold(f64::NEG_INFINITY, f64::max);
                Some(Rect::new(
                    min_x - 16.0,
                    min_y - 16.0,
                    (max_x - min_x) + 32.0,
                    (max_y - min_y) + 32.0,
                ))
            };
            diagnostics.push(Diagnostic {
                code: "excessive-crossings".to_string(),
                severity: Severity::Warning,
                message: format!(
                    "Detected {effective_crossings} edge crossings (threshold: {})",
                    cfg.max_crossings_warning
                ),
                elements: Vec::new(),
                bounds: hotspot,
                suggestion: "Group tightly coupled nodes into subgraphs, reorder source declarations, or toggle TD/LR direction.".to_string(),
            });
        }
    }

    // F. Sequence diagram geometric checks (participants, notes, message labels)
    if layout.kind == DiagramKind::Sequence {
        for i in 0..layout.participants.len() {
            let p = &layout.participants[i];
            if p.text_rect.width > p.top_rect.width - 6.0 {
                diagnostics.push(Diagnostic {
                    code: "text-overflow".to_string(),
                    severity: Severity::Error,
                    message: format!(
                        "Participant '{}' label overflows header box",
                        p.participant.id
                    ),
                    elements: vec![p.participant.id.clone()],
                    bounds: Some(p.top_rect),
                    suggestion: "Shorten or wrap the participant label with '\\n'.".to_string(),
                });
            }
            for q in layout.participants.iter().skip(i + 1) {
                if p.top_rect.intersects(&q.top_rect) {
                    diagnostics.push(Diagnostic {
                        code: "node-overlap".to_string(),
                        severity: Severity::Error,
                        message: format!(
                            "Participant headers '{}' and '{}' overlap",
                            p.participant.id, q.participant.id
                        ),
                        elements: vec![p.participant.id.clone(), q.participant.id.clone()],
                        bounds: Some(overlap_rect(p.top_rect, q.top_rect)),
                        suggestion:
                            "Shorten participant names or increase horizontal lane spacing."
                                .to_string(),
                    });
                }
            }
        }

        for i in 0..layout.notes.len() {
            let n = &layout.notes[i];
            if n.text_rect.width > n.rect.width - 4.0 || n.text_rect.height > n.rect.height - 4.0 {
                diagnostics.push(Diagnostic {
                    code: "text-overflow".to_string(),
                    severity: Severity::Error,
                    message: "Sequence note text overflows note container".to_string(),
                    elements: n.note.participants.clone(),
                    bounds: Some(n.rect),
                    suggestion: "Wrap note text onto multiple lines using '\\n'.".to_string(),
                });
            }
            if !canvas.contains_rect(&n.rect) {
                diagnostics.push(Diagnostic {
                    code: "canvas-bounds".to_string(),
                    severity: Severity::Error,
                    message: "Sequence note extends outside canvas bounds".to_string(),
                    elements: n.note.participants.clone(),
                    bounds: Some(n.rect),
                    suggestion: "Wrap note text or place Note over the participant instead of left/right edge.".to_string(),
                });
            }
            for other in layout.notes.iter().skip(i + 1) {
                if n.rect.intersects(&other.rect) {
                    diagnostics.push(Diagnostic {
                        code: "node-overlap".to_string(),
                        severity: Severity::Error,
                        message: "Two sequence notes overlap vertically".to_string(),
                        elements: n.note.participants.clone(),
                        bounds: Some(overlap_rect(n.rect, other.rect)),
                        suggestion:
                            "Separate consecutive notes or combine them into one multi-line note."
                                .to_string(),
                    });
                }
            }
        }

        for (mi, pm) in layout.messages.iter().enumerate() {
            if let Some(lr) = pm.label_rect {
                if !pm.is_self {
                    let span = (pm.to_x - pm.from_x).abs();
                    if lr.width > span + 12.0 {
                        diagnostics.push(Diagnostic {
                            code: "text-overflow".to_string(),
                            severity: Severity::Error,
                            message: format!(
                                "Message #{} label ({:.0}px) exceeds lifeline span ({:.0}px)",
                                mi + 1,
                                lr.width,
                                span
                            ),
                            elements: vec![pm.message.from.clone(), pm.message.to.clone()],
                            bounds: Some(lr),
                            suggestion: "Shorten or wrap the message label using '\\n'."
                                .to_string(),
                        });
                    }
                }
                if !canvas.contains_rect(&lr) {
                    diagnostics.push(Diagnostic {
                        code: "canvas-bounds".to_string(),
                        severity: Severity::Error,
                        message: format!("Message #{} label extends outside canvas", mi + 1),
                        elements: vec![pm.message.from.clone(), pm.message.to.clone()],
                        bounds: Some(lr),
                        suggestion: "Shorten or wrap the message label.".to_string(),
                    });
                }
            }
        }
    }

    // G. Extreme aspect ratio check
    let item_count = layout.nodes.len().max(layout.participants.len());
    if item_count >= 3 && layout.width > 0.0 && layout.height > 0.0 {
        let ratio = (layout.width / layout.height).max(layout.height / layout.width);
        if ratio > cfg.max_aspect_ratio {
            let alt = if layout.width > layout.height {
                "TD"
            } else {
                "LR"
            };
            diagnostics.push(Diagnostic {
                code: "aspect-ratio".to_string(),
                severity: Severity::Warning,
                message: format!(
                    "Canvas aspect ratio is extreme ({:.2}:1, {:.0}x{:.0}px)",
                    ratio, layout.width, layout.height
                ),
                elements: Vec::new(),
                bounds: Some(canvas),
                suggestion: format!(
                    "Switch diagram direction to '{alt}' or run `diagram-craft heal` to balance canvas proportions."
                ),
            });
        }
    }
}

fn verify_semantics(diagram: &Diagram, cfg: VerifyConfig, diagnostics: &mut Vec<Diagnostic>) {
    match diagram {
        Diagram::Graph(g) => {
            for w in &g.warnings {
                diagnostics.push(Diagnostic {
                    code: "undefined-reference".to_string(),
                    severity: Severity::Warning,
                    message: w.clone(),
                    elements: Vec::new(),
                    bounds: None,
                    suggestion:
                        "Declare the referenced node before assigning styles or classes to it."
                            .to_string(),
                });
            }

            let node_ids: BTreeSet<&str> = g.nodes.iter().map(|n| n.id.as_str()).collect();
            let mut degree: BTreeMap<&str, usize> = BTreeMap::new();
            let mut seen_edges: BTreeSet<(&str, &str, Option<&str>)> = BTreeSet::new();

            for e in &g.edges {
                if !node_ids.contains(e.from.as_str()) {
                    diagnostics.push(Diagnostic {
                        code: "undefined-reference".to_string(),
                        severity: Severity::Warning,
                        message: format!(
                            "Edge '{}' references undefined source node '{}'",
                            e.id, e.from
                        ),
                        elements: vec![e.id.clone(), e.from.clone()],
                        bounds: None,
                        suggestion: format!("Define node '{}' in the diagram.", e.from),
                    });
                }
                if !node_ids.contains(e.to.as_str()) {
                    diagnostics.push(Diagnostic {
                        code: "undefined-reference".to_string(),
                        severity: Severity::Warning,
                        message: format!(
                            "Edge '{}' references undefined target node '{}'",
                            e.id, e.to
                        ),
                        elements: vec![e.id.clone(), e.to.clone()],
                        bounds: None,
                        suggestion: format!("Define node '{}' in the diagram.", e.to),
                    });
                }

                *degree.entry(e.from.as_str()).or_insert(0) += 1;
                *degree.entry(e.to.as_str()).or_insert(0) += 1;

                let sig = (e.from.as_str(), e.to.as_str(), e.label.as_deref());
                if !seen_edges.insert(sig) {
                    diagnostics.push(Diagnostic {
                        code: "duplicate-edge".to_string(),
                        severity: Severity::Warning,
                        message: format!("Duplicate edge '{}' ({} -> {})", e.id, e.from, e.to),
                        elements: vec![e.id.clone(), e.from.clone(), e.to.clone()],
                        bounds: None,
                        suggestion:
                            "Remove the redundant edge or distinguish it with a distinct label."
                                .to_string(),
                    });
                }

                if let Some(ref lbl) = e.label {
                    check_long_label(&e.id, "Edge", lbl, cfg.max_label_line_cols, diagnostics);
                }
            }

            // Orphan nodes (only when >= 2 nodes exist)
            if g.nodes.len() > 1 {
                for n in &g.nodes {
                    if degree.get(n.id.as_str()).copied().unwrap_or(0) == 0 {
                        diagnostics.push(Diagnostic {
                            code: "orphan-node".to_string(),
                            severity: Severity::Warning,
                            message: format!(
                                "Node '{}' is disconnected (no incoming or outgoing edges)",
                                n.id
                            ),
                            elements: vec![n.id.clone()],
                            bounds: None,
                            suggestion: format!(
                                "Connect '{}' to the rest of the diagram or remove it if unused.",
                                n.id
                            ),
                        });
                    }
                    check_long_label(
                        &n.id,
                        "Node",
                        &n.label,
                        cfg.max_label_line_cols,
                        diagnostics,
                    );
                }
            } else if let Some(n) = g.nodes.first() {
                check_long_label(
                    &n.id,
                    "Node",
                    &n.label,
                    cfg.max_label_line_cols,
                    diagnostics,
                );
            }

            // Cycle detection (Info)
            if let Some(cycle_edge) = find_any_cycle_edge(g) {
                diagnostics.push(Diagnostic {
                    code: "cycle-detected".to_string(),
                    severity: Severity::Info,
                    message: format!(
                        "Graph contains a directed cycle involving edge '{}' ({} -> {})",
                        cycle_edge.id, cycle_edge.from, cycle_edge.to
                    ),
                    elements: vec![cycle_edge.id.clone(), cycle_edge.from.clone(), cycle_edge.to.clone()],
                    bounds: None,
                    suggestion: "Cycles are supported via automatic back-edge routing; label feedback loops clearly for readability.".to_string(),
                });
            }
        }
        Diagram::Sequence(s) => {
            let mut active: BTreeSet<&str> = BTreeSet::new();
            collect_seq_checks(&s.items, cfg.max_label_line_cols, &mut active, diagnostics);
            for p in &s.participants {
                check_long_label(
                    &p.id,
                    "Participant",
                    &p.label,
                    cfg.max_label_line_cols,
                    diagnostics,
                );
                if s.participants.len() > 1 && !active.contains(p.id.as_str()) {
                    diagnostics.push(Diagnostic {
                        code: "orphan-node".to_string(),
                        severity: Severity::Warning,
                        message: format!("Participant '{}' has no messages or notes", p.id),
                        elements: vec![p.id.clone()],
                        bounds: None,
                        suggestion: format!(
                            "Remove unused participant '{}' or add interactions involving it.",
                            p.id
                        ),
                    });
                }
            }
        }
    }
}

fn collect_seq_checks<'a>(
    items: &'a [SequenceItem],
    max_cols: usize,
    active: &mut BTreeSet<&'a str>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for item in items {
        match item {
            SequenceItem::Message(m) => {
                active.insert(m.from.as_str());
                active.insert(m.to.as_str());
                check_long_label(
                    &format!("{}->{}", m.from, m.to),
                    "Message",
                    &m.label,
                    max_cols,
                    diagnostics,
                );
            }
            SequenceItem::Note(n) => {
                for p in &n.participants {
                    active.insert(p.as_str());
                }
                check_long_label("note", "Note", &n.text, max_cols + 10, diagnostics);
            }
            SequenceItem::Block(b) => {
                for br in &b.branches {
                    collect_seq_checks(&br.items, max_cols, active, diagnostics);
                }
            }
            _ => {}
        }
    }
}

fn check_long_label(
    id: &str,
    kind: &str,
    label: &str,
    max_cols: usize,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let worst = label.split('\n').map(line_display_cols).max().unwrap_or(0);
    if worst > max_cols {
        diagnostics.push(Diagnostic {
            code: "long-label".to_string(),
            severity: Severity::Warning,
            message: format!(
                "{kind} '{id}' has a single line of {worst} columns (recommended <= {max_cols})"
            ),
            elements: vec![id.to_string()],
            bounds: None,
            suggestion: format!(
                "Insert '\\n' line breaks in '{id}' or run `diagram-craft heal` to auto-wrap long labels."
            ),
        });
    }
}

fn find_any_cycle_edge(g: &crate::ir::GraphDiagram) -> Option<&crate::ir::Edge> {
    let mut adj: BTreeMap<&str, Vec<(&str, usize)>> = BTreeMap::new();
    for (i, e) in g.edges.iter().enumerate() {
        adj.entry(e.from.as_str())
            .or_default()
            .push((e.to.as_str(), i));
    }
    let mut state: BTreeMap<&str, u8> = BTreeMap::new(); // 0=unvisited, 1=visiting, 2=done

    fn dfs<'a>(
        u: &'a str,
        adj: &BTreeMap<&'a str, Vec<(&'a str, usize)>>,
        state: &mut BTreeMap<&'a str, u8>,
    ) -> Option<usize> {
        state.insert(u, 1);
        if let Some(nbrs) = adj.get(u) {
            for &(v, ei) in nbrs {
                match state.get(v).copied().unwrap_or(0) {
                    1 => return Some(ei),
                    0 => {
                        if let Some(found) = dfs(v, adj, state) {
                            return Some(found);
                        }
                    }
                    _ => {}
                }
            }
        }
        state.insert(u, 2);
        None
    }

    for n in &g.nodes {
        if state.get(n.id.as_str()).copied().unwrap_or(0) == 0 {
            if let Some(ei) = dfs(n.id.as_str(), &adj, &mut state) {
                return Some(&g.edges[ei]);
            }
        }
    }
    None
}

fn is_ancestor(a: &str, b: &str, parent: &BTreeMap<&str, Option<&str>>) -> bool {
    let mut cur = Some(b);
    let mut steps = 0;
    while let Some(id) = cur {
        if id == a {
            return true;
        }
        cur = parent.get(id).copied().flatten();
        steps += 1;
        if steps > 32 {
            break;
        }
    }
    false
}

fn overlap_rect(a: Rect, b: Rect) -> Rect {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let r = a.right().min(b.right());
    let bot = a.bottom().min(b.bottom());
    Rect::new(x, y, (r - x).max(0.0), (bot - y).max(0.0))
}
