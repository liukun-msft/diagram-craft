use crate::ir::{
    normalize_label, ArrowKind, BlockBranch, BlockKind, Diagram, DiagramKind, Direction, Edge,
    EdgeStyle, EntityAttribute, GraphDiagram, Group, IconBadge, Limits, Node, NodeShape,
    NotePlacement, ParseError, Participant, ParticipantKind, SequenceBlock, SequenceDiagram,
    SequenceItem, SequenceMessage, SequenceNote, StyleClass,
};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Deserialize)]
struct JsonDiagramInput {
    #[serde(default)]
    kind: Option<DiagramKind>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    direction: Direction,
    #[serde(default)]
    nodes: Vec<JsonNodeInput>,
    #[serde(default)]
    edges: Vec<JsonEdgeInput>,
    #[serde(default)]
    groups: Vec<JsonGroupInput>,
    #[serde(default)]
    classes: BTreeMap<String, StyleClass>,
    #[serde(default)]
    participants: Vec<JsonParticipantInput>,
    #[serde(default)]
    items: Vec<JsonSequenceItemInput>,
    #[serde(default)]
    messages: Vec<JsonSequenceMessageInput>,
}

#[derive(Debug, Deserialize)]
struct JsonNodeInput {
    id: String,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    subtitle: Option<String>,
    #[serde(default)]
    shape: Option<NodeShape>,
    #[serde(default, alias = "icon")]
    badge: Option<String>,
    #[serde(default)]
    group: Option<String>,
    #[serde(default, alias = "tier")]
    layer: Option<usize>,
    #[serde(default, alias = "class_name")]
    class: Option<String>,
    #[serde(default)]
    attributes: Vec<EntityAttribute>,
}

#[derive(Debug, Deserialize)]
struct JsonEdgeInput {
    #[serde(default)]
    id: Option<String>,
    from: String,
    to: String,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    style: EdgeStyle,
    #[serde(default)]
    arrow: ArrowKind,
    #[serde(default)]
    from_cardinality: Option<String>,
    #[serde(default)]
    to_cardinality: Option<String>,
}

#[derive(Debug, Deserialize)]
struct JsonGroupInput {
    id: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    parent: Option<String>,
    #[serde(default)]
    direction: Option<Direction>,
    #[serde(default)]
    color: Option<String>,
    #[serde(default)]
    members: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct JsonParticipantInput {
    id: String,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    kind: ParticipantKind,
}

#[derive(Debug, Deserialize)]
struct JsonSequenceMessageInput {
    from: String,
    to: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    style: EdgeStyle,
    #[serde(default)]
    arrow: ArrowKind,
    #[serde(default)]
    activate_target: bool,
    #[serde(default)]
    deactivate_source: bool,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
enum JsonSequenceItemInput {
    Message(JsonSequenceMessageInput),
    Note {
        placement: NotePlacement,
        participants: Vec<String>,
        text: String,
    },
    Block {
        kind: BlockKind,
        #[serde(default)]
        label: String,
        #[serde(default)]
        color: Option<String>,
        branches: Vec<JsonBlockBranchInput>,
    },
    Activate {
        participant: String,
    },
    Deactivate {
        participant: String,
    },
}

#[derive(Debug, Deserialize)]
struct JsonBlockBranchInput {
    #[serde(default)]
    label: String,
    #[serde(default)]
    items: Vec<JsonSequenceItemInput>,
}

pub fn parse_json_dsl(input: &str, limits: Limits) -> Result<Diagram, ParseError> {
    let parsed: JsonDiagramInput =
        serde_json::from_str(input).map_err(|e| ParseError::InvalidJson(e.to_string()))?;

    let default_kind = if !parsed.participants.is_empty()
        || !parsed.items.is_empty()
        || !parsed.messages.is_empty()
    {
        DiagramKind::Sequence
    } else {
        DiagramKind::Architecture
    };
    let kind = parsed.kind.unwrap_or(default_kind);

    if kind == DiagramKind::Sequence {
        return build_sequence_from_json(parsed, limits);
    }

    if parsed.nodes.len() > limits.max_nodes {
        return Err(ParseError::LimitExceeded {
            kind: "nodes",
            actual: parsed.nodes.len(),
            limit: limits.max_nodes,
        });
    }
    if parsed.edges.len() > limits.max_edges {
        return Err(ParseError::LimitExceeded {
            kind: "edges",
            actual: parsed.edges.len(),
            limit: limits.max_edges,
        });
    }

    let mut groups: Vec<Group> = parsed
        .groups
        .into_iter()
        .map(|g| Group {
            title: normalize_label(g.title.as_deref().unwrap_or(&g.id)),
            id: g.id,
            parent: g.parent,
            direction: g.direction,
            color: g.color,
            members: g.members,
            span: None,
        })
        .collect();

    // Check group nesting depth.
    let parent_map: BTreeMap<String, Option<String>> = groups
        .iter()
        .map(|g| (g.id.clone(), g.parent.clone()))
        .collect();
    for g in &groups {
        let mut depth = 0usize;
        let mut cur = g.parent.as_deref();
        while let Some(p) = cur {
            depth += 1;
            if depth > limits.max_nesting_depth {
                return Err(ParseError::LimitExceeded {
                    kind: "nesting_depth",
                    actual: depth,
                    limit: limits.max_nesting_depth,
                });
            }
            cur = parent_map.get(p).and_then(|opt| opt.as_deref());
        }
    }

    let group_index: BTreeMap<String, usize> = groups
        .iter()
        .enumerate()
        .map(|(i, g)| (g.id.clone(), i))
        .collect();

    let mut nodes: Vec<Node> = Vec::with_capacity(parsed.nodes.len());
    let mut node_index: BTreeMap<String, usize> = BTreeMap::new();

    for n in parsed.nodes {
        let label = normalize_label(n.label.as_deref().unwrap_or(&n.id));
        if label.chars().count() > limits.max_label_chars {
            return Err(ParseError::LimitExceeded {
                kind: "label_chars",
                actual: label.chars().count(),
                limit: limits.max_label_chars,
            });
        }
        let default_shape = if kind == DiagramKind::Er {
            NodeShape::Entity
        } else {
            NodeShape::Rounded
        };
        let badge = n
            .badge
            .as_deref()
            .and_then(IconBadge::parse)
            .unwrap_or(IconBadge::None);

        if let Some(ref gid) = n.group {
            if let Some(&gidx) = group_index.get(gid) {
                if !groups[gidx].members.iter().any(|m| m == &n.id) {
                    groups[gidx].members.push(n.id.clone());
                }
            }
        }

        let idx = nodes.len();
        node_index.insert(n.id.clone(), idx);
        nodes.push(Node {
            id: n.id,
            label,
            subtitle: n.subtitle.map(|s| normalize_label(&s)),
            shape: n.shape.unwrap_or(default_shape),
            badge,
            group: n.group,
            layer_hint: n.layer,
            class_name: n.class,
            attributes: n.attributes,
            span: None,
        });
    }

    // Backfill node.group from group.members when node.group was omitted.
    for g in &groups {
        for member in &g.members {
            if let Some(&nidx) = node_index.get(member) {
                if nodes[nidx].group.is_none() {
                    nodes[nidx].group = Some(g.id.clone());
                }
            }
        }
    }

    let mut edges: Vec<Edge> = Vec::with_capacity(parsed.edges.len());
    for (i, e) in parsed.edges.into_iter().enumerate() {
        let label = e
            .label
            .map(|l| normalize_label(&l))
            .filter(|l| !l.is_empty());
        if let Some(ref l) = label {
            if l.chars().count() > limits.max_label_chars {
                return Err(ParseError::LimitExceeded {
                    kind: "label_chars",
                    actual: l.chars().count(),
                    limit: limits.max_label_chars,
                });
            }
        }
        // Auto-create referenced nodes if omitted from `nodes` array.
        for endpoint in [&e.from, &e.to] {
            if !node_index.contains_key(endpoint) {
                if nodes.len() >= limits.max_nodes {
                    return Err(ParseError::LimitExceeded {
                        kind: "nodes",
                        actual: nodes.len() + 1,
                        limit: limits.max_nodes,
                    });
                }
                let idx = nodes.len();
                node_index.insert(endpoint.clone(), idx);
                let mut auto = Node::new(endpoint.clone(), endpoint.clone());
                if kind == DiagramKind::Er {
                    auto.shape = NodeShape::Entity;
                }
                nodes.push(auto);
            }
        }
        edges.push(Edge {
            id: e.id.unwrap_or_else(|| format!("e{}", i + 1)),
            from: e.from,
            to: e.to,
            label,
            style: e.style,
            arrow: e.arrow,
            from_cardinality: e.from_cardinality,
            to_cardinality: e.to_cardinality,
            span: None,
        });
    }

    Ok(Diagram::Graph(GraphDiagram {
        kind,
        title: parsed.title.map(|t| normalize_label(&t)),
        direction: parsed.direction,
        nodes,
        edges,
        groups,
        classes: parsed.classes,
        warnings: Vec::new(),
    }))
}

fn build_sequence_from_json(
    parsed: JsonDiagramInput,
    limits: Limits,
) -> Result<Diagram, ParseError> {
    if parsed.participants.len() > limits.max_nodes {
        return Err(ParseError::LimitExceeded {
            kind: "participants",
            actual: parsed.participants.len(),
            limit: limits.max_nodes,
        });
    }

    let mut participants: Vec<Participant> = parsed
        .participants
        .into_iter()
        .map(|p| Participant {
            label: normalize_label(p.label.as_deref().unwrap_or(&p.id)),
            id: p.id,
            kind: p.kind,
            span: None,
        })
        .collect();
    let mut part_idx: BTreeMap<String, usize> = participants
        .iter()
        .enumerate()
        .map(|(i, p)| (p.id.clone(), i))
        .collect();

    let mut items = Vec::new();
    let mut msg_count = 0usize;

    for m in parsed.messages {
        msg_count += 1;
        if msg_count > limits.max_edges {
            return Err(ParseError::LimitExceeded {
                kind: "messages",
                actual: msg_count,
                limit: limits.max_edges,
            });
        }
        ensure_seq_part(&m.from, &mut participants, &mut part_idx, limits)?;
        ensure_seq_part(&m.to, &mut participants, &mut part_idx, limits)?;
        items.push(SequenceItem::Message(SequenceMessage {
            from: m.from,
            to: m.to,
            label: normalize_label(&m.label),
            style: m.style,
            arrow: m.arrow,
            activate_target: m.activate_target,
            deactivate_source: m.deactivate_source,
            span: None,
        }));
    }

    for item in parsed.items {
        items.push(convert_seq_item(
            item,
            0,
            &mut msg_count,
            &mut participants,
            &mut part_idx,
            limits,
        )?);
    }

    Ok(Diagram::Sequence(SequenceDiagram {
        title: parsed.title.map(|t| normalize_label(&t)),
        participants,
        items,
        warnings: Vec::new(),
    }))
}

fn ensure_seq_part(
    id: &str,
    participants: &mut Vec<Participant>,
    part_idx: &mut BTreeMap<String, usize>,
    limits: Limits,
) -> Result<(), ParseError> {
    if part_idx.contains_key(id) {
        return Ok(());
    }
    if participants.len() >= limits.max_nodes {
        return Err(ParseError::LimitExceeded {
            kind: "participants",
            actual: participants.len() + 1,
            limit: limits.max_nodes,
        });
    }
    let idx = participants.len();
    part_idx.insert(id.to_string(), idx);
    participants.push(Participant {
        id: id.to_string(),
        label: id.to_string(),
        kind: ParticipantKind::Participant,
        span: None,
    });
    Ok(())
}

fn convert_seq_item(
    item: JsonSequenceItemInput,
    depth: usize,
    msg_count: &mut usize,
    participants: &mut Vec<Participant>,
    part_idx: &mut BTreeMap<String, usize>,
    limits: Limits,
) -> Result<SequenceItem, ParseError> {
    if depth > limits.max_nesting_depth {
        return Err(ParseError::LimitExceeded {
            kind: "nesting_depth",
            actual: depth,
            limit: limits.max_nesting_depth,
        });
    }
    match item {
        JsonSequenceItemInput::Message(m) => {
            *msg_count += 1;
            if *msg_count > limits.max_edges {
                return Err(ParseError::LimitExceeded {
                    kind: "messages",
                    actual: *msg_count,
                    limit: limits.max_edges,
                });
            }
            ensure_seq_part(&m.from, participants, part_idx, limits)?;
            ensure_seq_part(&m.to, participants, part_idx, limits)?;
            Ok(SequenceItem::Message(SequenceMessage {
                from: m.from,
                to: m.to,
                label: normalize_label(&m.label),
                style: m.style,
                arrow: m.arrow,
                activate_target: m.activate_target,
                deactivate_source: m.deactivate_source,
                span: None,
            }))
        }
        JsonSequenceItemInput::Note {
            placement,
            participants: note_parts,
            text,
        } => {
            for p in &note_parts {
                ensure_seq_part(p, participants, part_idx, limits)?;
            }
            Ok(SequenceItem::Note(SequenceNote {
                placement,
                participants: note_parts,
                text: normalize_label(&text),
                span: None,
            }))
        }
        JsonSequenceItemInput::Block {
            kind,
            label,
            color,
            branches,
        } => {
            let mut out_branches = Vec::with_capacity(branches.len());
            for br in branches {
                let mut out_items = Vec::with_capacity(br.items.len());
                for it in br.items {
                    out_items.push(convert_seq_item(
                        it,
                        depth + 1,
                        msg_count,
                        participants,
                        part_idx,
                        limits,
                    )?);
                }
                out_branches.push(BlockBranch {
                    label: normalize_label(&br.label),
                    items: out_items,
                });
            }
            Ok(SequenceItem::Block(SequenceBlock {
                kind,
                label: normalize_label(&label),
                branches: out_branches,
                color,
                span: None,
            }))
        }
        JsonSequenceItemInput::Activate { participant } => {
            ensure_seq_part(&participant, participants, part_idx, limits)?;
            Ok(SequenceItem::Activate {
                participant,
                span: None,
            })
        }
        JsonSequenceItemInput::Deactivate { participant } => {
            ensure_seq_part(&participant, participants, part_idx, limits)?;
            Ok(SequenceItem::Deactivate {
                participant,
                span: None,
            })
        }
    }
}
