use crate::ir::{
    normalize_label, ArrowKind, Diagram, DiagramKind, Direction, Edge, EdgeStyle, EntityAttribute,
    GraphDiagram, Limits, Node, NodeShape, ParseError, Span,
};
use std::collections::BTreeMap;

pub fn parse_mermaid_er(
    input: &str,
    start_line: usize,
    limits: Limits,
) -> Result<Diagram, ParseError> {
    let mut header_seen = false;
    let mut title: Option<String> = None;
    let mut nodes: Vec<Node> = Vec::new();
    let mut node_idx: BTreeMap<String, usize> = BTreeMap::new();
    let mut edges: Vec<Edge> = Vec::new();
    let mut active_entity: Option<String> = None;
    let mut direction = Direction::LR;

    let ensure_entity = |name: &str,
                         span: Span,
                         nodes: &mut Vec<Node>,
                         node_idx: &mut BTreeMap<String, usize>|
     -> Result<usize, ParseError> {
        if let Some(&idx) = node_idx.get(name) {
            return Ok(idx);
        }
        if nodes.len() >= limits.max_nodes {
            return Err(ParseError::LimitExceeded {
                kind: "entities",
                actual: nodes.len() + 1,
                limit: limits.max_nodes,
            });
        }
        let idx = nodes.len();
        node_idx.insert(name.to_string(), idx);
        let mut node = Node::new(name.to_string(), name.to_string());
        node.shape = NodeShape::Entity;
        node.span = Some(span);
        nodes.push(node);
        Ok(idx)
    };

    for (idx, raw_line) in input.lines().enumerate() {
        let line_no = start_line + idx;
        let line = raw_line.split("%%").next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let span = Span::new(line_no, 1);

        if !header_seen {
            if line != "erDiagram" {
                return Err(ParseError::syntax(
                    line_no,
                    1,
                    format!("expected 'erDiagram', found '{line}'"),
                ));
            }
            header_seen = true;
            continue;
        }

        if let Some(ref entity_name) = active_entity {
            if line == "}" {
                active_entity = None;
                continue;
            }
            let attr = parse_entity_attribute(line, line_no)?;
            if let Some(&nidx) = node_idx.get(entity_name) {
                nodes[nidx].attributes.push(attr);
            }
            continue;
        }

        if let Some(rest) = line.strip_prefix("title ") {
            title = Some(normalize_label(rest));
            continue;
        }
        if let Some(rest) = line.strip_prefix("direction ") {
            direction = match rest.trim().to_ascii_uppercase().as_str() {
                "TD" | "TB" => Direction::TD,
                "LR" => Direction::LR,
                "BT" => Direction::BT,
                "RL" => Direction::RL,
                other => {
                    return Err(ParseError::syntax(
                        line_no,
                        1,
                        format!("invalid ER direction '{other}'"),
                    ));
                }
            };
            continue;
        }

        // Entity attribute block opener: `ORDER {`
        if let Some(before_brace) = line.strip_suffix('{') {
            let entity = before_brace.trim().trim_matches('"');
            if entity.is_empty() {
                return Err(ParseError::syntax(
                    line_no,
                    1,
                    "missing entity name before '{'",
                ));
            }
            ensure_entity(entity, span, &mut nodes, &mut node_idx)?;
            active_entity = Some(entity.to_string());
            continue;
        }

        // Relationship: `CUSTOMER ||--o{ ORDER : places`
        if let Some(rel) = try_parse_relationship(line, line_no, limits.max_label_chars)? {
            if edges.len() >= limits.max_edges {
                return Err(ParseError::LimitExceeded {
                    kind: "relationships",
                    actual: edges.len() + 1,
                    limit: limits.max_edges,
                });
            }
            ensure_entity(&rel.from, span, &mut nodes, &mut node_idx)?;
            ensure_entity(&rel.to, span, &mut nodes, &mut node_idx)?;
            let id = format!("r{}", edges.len() + 1);
            edges.push(Edge {
                id,
                from: rel.from,
                to: rel.to,
                label: rel.label,
                style: rel.style,
                arrow: ArrowKind::Open,
                from_cardinality: Some(rel.from_card),
                to_cardinality: Some(rel.to_card),
                span: Some(span),
            });
            continue;
        }

        // Bare entity declaration
        if !line.contains(char::is_whitespace) {
            ensure_entity(line.trim_matches('"'), span, &mut nodes, &mut node_idx)?;
            continue;
        }

        return Err(ParseError::syntax(
            line_no,
            1,
            format!("unrecognized ER diagram statement '{line}'"),
        ));
    }

    if let Some(entity) = active_entity {
        return Err(ParseError::syntax(
            start_line + input.lines().count(),
            1,
            format!("unclosed entity block '{entity}': missing '}}'"),
        ));
    }

    Ok(Diagram::Graph(GraphDiagram {
        kind: DiagramKind::Er,
        title,
        direction,
        nodes,
        edges,
        groups: Vec::new(),
        classes: BTreeMap::new(),
        warnings: Vec::new(),
    }))
}

fn parse_entity_attribute(line: &str, line_no: usize) -> Result<EntityAttribute, ParseError> {
    // Optional trailing quoted comment `"..."`
    let (main_part, comment) = if let Some(q_start) = line.find('"') {
        let rest = &line[q_start + 1..];
        if let Some(q_end) = rest.rfind('"') {
            (&line[..q_start], Some(rest[..q_end].to_string()))
        } else {
            (line, None)
        }
    } else {
        (line, None)
    };

    let parts: Vec<&str> = main_part.split_whitespace().collect();
    if parts.len() < 2 {
        return Err(ParseError::syntax(
            line_no,
            1,
            format!("ER attribute must have '<type> <name> [PK|FK]', found '{line}'"),
        ));
    }
    let attr_type = parts[0].to_string();
    let name = parts[1].to_string();
    let key = if parts.len() >= 3 {
        Some(parts[2..].join(", "))
    } else {
        None
    };

    Ok(EntityAttribute {
        attr_type,
        name,
        key,
        comment,
    })
}

struct ParsedRel {
    from: String,
    to: String,
    from_card: String,
    to_card: String,
    style: EdgeStyle,
    label: Option<String>,
}

fn try_parse_relationship(
    line: &str,
    line_no: usize,
    max_label_chars: usize,
) -> Result<Option<ParsedRel>, ParseError> {
    let (rel_part, label_part) = match line.split_once(':') {
        Some((r, l)) => (r.trim(), Some(normalize_label(l))),
        None => (line.trim(), None),
    };

    if let Some(ref lbl) = label_part {
        if lbl.chars().count() > max_label_chars {
            return Err(ParseError::LimitExceeded {
                kind: "label_chars",
                actual: lbl.chars().count(),
                limit: max_label_chars,
            });
        }
    }

    // Find connector `--` or `..` inside `rel_part`.
    let (conn_idx, style) = if let Some(i) = rel_part.find("--") {
        (i, EdgeStyle::Solid)
    } else if let Some(i) = rel_part.find("..") {
        (i, EdgeStyle::Dashed)
    } else {
        return Ok(None);
    };

    let left_raw = rel_part[..conn_idx].trim();
    let right_raw = rel_part[conn_idx + 2..].trim();

    // Split left into `<ENTITY> <CARD>` (cardinality chars are `|`, `o`, `}`, `{`).
    let (from_entity, from_card) = split_entity_and_left_card(left_raw);
    let (to_card, to_entity) = split_right_card_and_entity(right_raw);

    if from_entity.is_empty() || to_entity.is_empty() {
        return Err(ParseError::syntax(
            line_no,
            1,
            format!("invalid ER relationship '{line}'"),
        ));
    }

    Ok(Some(ParsedRel {
        from: from_entity,
        to: to_entity,
        from_card: normalize_card(&from_card),
        to_card: normalize_card(&to_card),
        style,
        label: label_part.filter(|s| !s.is_empty()),
    }))
}

fn is_card_char(ch: char) -> bool {
    matches!(ch, '|' | 'o' | 'O' | '}' | '{')
}

fn split_entity_and_left_card(s: &str) -> (String, String) {
    let trimmed = s.trim();
    let card_start = trimmed
        .char_indices()
        .rev()
        .take_while(|&(_, ch)| is_card_char(ch))
        .last()
        .map(|(i, _)| i)
        .unwrap_or(trimmed.len());
    let entity = trimmed[..card_start].trim().trim_matches('"').to_string();
    let card = trimmed[card_start..].trim().to_string();
    (entity, card)
}

fn split_right_card_and_entity(s: &str) -> (String, String) {
    let trimmed = s.trim();
    let mut card_end = 0;
    for (i, ch) in trimmed.char_indices() {
        if is_card_char(ch) {
            card_end = i + ch.len_utf8();
        } else {
            break;
        }
    }
    let card = trimmed[..card_end].trim().to_string();
    let entity = trimmed[card_end..].trim().trim_matches('"').to_string();
    (card, entity)
}

fn normalize_card(card: &str) -> String {
    match card {
        "||" => "1".to_string(),
        "|o" | "o|" => "0..1".to_string(),
        "}|" | "|{" => "1..*".to_string(),
        "}o" | "o{" => "0..*".to_string(),
        other if !other.is_empty() => other.to_string(),
        _ => "1".to_string(),
    }
}
