use crate::ir::{
    normalize_label, ArrowKind, BlockBranch, BlockKind, Diagram, EdgeStyle, Limits, NotePlacement,
    ParseError, Participant, ParticipantKind, SequenceBlock, SequenceDiagram, SequenceItem,
    SequenceMessage, SequenceNote, Span,
};
use std::collections::BTreeMap;

struct ActiveBlock {
    kind: BlockKind,
    label: String,
    color: Option<String>,
    branches: Vec<BlockBranch>,
    span: Span,
}

pub fn parse_mermaid_sequence(
    input: &str,
    start_line: usize,
    limits: Limits,
) -> Result<Diagram, ParseError> {
    let mut header_seen = false;
    let mut title: Option<String> = None;
    let mut participants: Vec<Participant> = Vec::new();
    let mut participant_idx: BTreeMap<String, usize> = BTreeMap::new();
    let mut root_items: Vec<SequenceItem> = Vec::new();
    let mut block_stack: Vec<ActiveBlock> = Vec::new();
    let mut message_count = 0usize;
    let warnings = Vec::new();

    let ensure_participant = |id: &str,
                              label: Option<String>,
                              kind: ParticipantKind,
                              span: Span,
                              participants: &mut Vec<Participant>,
                              participant_idx: &mut BTreeMap<String, usize>|
     -> Result<(), ParseError> {
        if let Some(&idx) = participant_idx.get(id) {
            if let Some(lbl) = label {
                participants[idx].label = lbl;
            }
            if kind == ParticipantKind::Actor {
                participants[idx].kind = ParticipantKind::Actor;
            }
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
        participant_idx.insert(id.to_string(), idx);
        participants.push(Participant {
            id: id.to_string(),
            label: label.unwrap_or_else(|| id.to_string()),
            kind,
            span: Some(span),
        });
        Ok(())
    };

    for (idx, raw_line) in input.lines().enumerate() {
        let line_no = start_line + idx;
        let line = raw_line.split("%%").next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let span = Span::new(line_no, 1);

        if !header_seen {
            if line != "sequenceDiagram" {
                return Err(ParseError::syntax(
                    line_no,
                    1,
                    format!("expected 'sequenceDiagram', found '{line}'"),
                ));
            }
            header_seen = true;
            continue;
        }

        if let Some(rest) = line.strip_prefix("title:") {
            title = Some(normalize_label(rest));
            continue;
        }
        if let Some(rest) = line.strip_prefix("title ") {
            title = Some(normalize_label(rest));
            continue;
        }
        if line == "autonumber" {
            continue;
        }

        if let Some(rest) = line.strip_prefix("participant ") {
            let (id, lbl) = parse_participant_decl(rest.trim(), line_no)?;
            ensure_participant(
                &id,
                lbl,
                ParticipantKind::Participant,
                span,
                &mut participants,
                &mut participant_idx,
            )?;
            continue;
        }
        if let Some(rest) = line.strip_prefix("actor ") {
            let (id, lbl) = parse_participant_decl(rest.trim(), line_no)?;
            ensure_participant(
                &id,
                lbl,
                ParticipantKind::Actor,
                span,
                &mut participants,
                &mut participant_idx,
            )?;
            continue;
        }

        if let Some(rest) = line.strip_prefix("activate ") {
            let p = rest.trim();
            ensure_participant(
                p,
                None,
                ParticipantKind::Participant,
                span,
                &mut participants,
                &mut participant_idx,
            )?;
            push_item(
                &mut root_items,
                &mut block_stack,
                SequenceItem::Activate {
                    participant: p.to_string(),
                    span: Some(span),
                },
            );
            continue;
        }
        if let Some(rest) = line.strip_prefix("deactivate ") {
            let p = rest.trim();
            push_item(
                &mut root_items,
                &mut block_stack,
                SequenceItem::Deactivate {
                    participant: p.to_string(),
                    span: Some(span),
                },
            );
            continue;
        }

        // Block openers
        if let Some((kind, label, color)) = try_parse_block_open(line) {
            if block_stack.len() >= limits.max_nesting_depth {
                return Err(ParseError::LimitExceeded {
                    kind: "nesting_depth",
                    actual: block_stack.len() + 1,
                    limit: limits.max_nesting_depth,
                });
            }
            block_stack.push(ActiveBlock {
                kind,
                label: label.clone(),
                color,
                branches: vec![BlockBranch {
                    label,
                    items: Vec::new(),
                }],
                span,
            });
            continue;
        }

        // Block branch separator (`else`, `and`, `option`)
        if let Some(branch_label) = try_parse_block_branch(line) {
            let Some(active) = block_stack.last_mut() else {
                return Err(ParseError::syntax(
                    line_no,
                    1,
                    "unexpected 'else'/'and' outside of a sequence block",
                ));
            };
            active.branches.push(BlockBranch {
                label: branch_label,
                items: Vec::new(),
            });
            continue;
        }

        if line == "end" {
            let Some(finished) = block_stack.pop() else {
                return Err(ParseError::syntax(
                    line_no,
                    1,
                    "unexpected 'end' without a matching block opener",
                ));
            };
            push_item(
                &mut root_items,
                &mut block_stack,
                SequenceItem::Block(SequenceBlock {
                    kind: finished.kind,
                    label: finished.label,
                    branches: finished.branches,
                    color: finished.color,
                    span: Some(finished.span),
                }),
            );
            continue;
        }

        // Notes: `Note left of A: text`, `Note right of A: text`, `Note over A,B: text`
        if line.starts_with("Note ") || line.starts_with("note ") {
            let note = parse_note(line, line_no, limits.max_label_chars)?;
            for p in &note.participants {
                ensure_participant(
                    p,
                    None,
                    ParticipantKind::Participant,
                    span,
                    &mut participants,
                    &mut participant_idx,
                )?;
            }
            push_item(&mut root_items, &mut block_stack, SequenceItem::Note(note));
            continue;
        }

        // Message: `A->>B: label`
        if let Some(msg) = try_parse_message(line, line_no, limits.max_label_chars)? {
            message_count += 1;
            if message_count > limits.max_edges {
                return Err(ParseError::LimitExceeded {
                    kind: "messages",
                    actual: message_count,
                    limit: limits.max_edges,
                });
            }
            ensure_participant(
                &msg.from,
                None,
                ParticipantKind::Participant,
                span,
                &mut participants,
                &mut participant_idx,
            )?;
            ensure_participant(
                &msg.to,
                None,
                ParticipantKind::Participant,
                span,
                &mut participants,
                &mut participant_idx,
            )?;
            push_item(
                &mut root_items,
                &mut block_stack,
                SequenceItem::Message(msg),
            );
            continue;
        }

        return Err(ParseError::syntax(
            line_no,
            1,
            format!("unrecognized sequence diagram statement '{line}'"),
        ));
    }

    if let Some(unclosed) = block_stack.last() {
        return Err(ParseError::syntax(
            unclosed.span.line,
            1,
            format!("unclosed '{}' block: missing 'end'", unclosed.kind.as_str()),
        ));
    }

    Ok(Diagram::Sequence(SequenceDiagram {
        title,
        participants,
        items: root_items,
        warnings,
    }))
}

fn push_item(root: &mut Vec<SequenceItem>, stack: &mut [ActiveBlock], item: SequenceItem) {
    if let Some(block) = stack.last_mut() {
        if let Some(branch) = block.branches.last_mut() {
            branch.items.push(item);
            return;
        }
    }
    root.push(item);
}

fn parse_participant_decl(
    rest: &str,
    line_no: usize,
) -> Result<(String, Option<String>), ParseError> {
    if rest.is_empty() {
        return Err(ParseError::syntax(
            line_no,
            1,
            "missing participant identifier",
        ));
    }
    if let Some((id, label)) = rest.split_once(" as ") {
        let id = id.trim();
        let lbl = normalize_label(label);
        if id.is_empty() {
            return Err(ParseError::syntax(
                line_no,
                1,
                "empty participant identifier",
            ));
        }
        Ok((id.to_string(), Some(lbl)))
    } else {
        Ok((rest.to_string(), None))
    }
}

fn try_parse_block_open(line: &str) -> Option<(BlockKind, String, Option<String>)> {
    let prefixes: &[(&str, BlockKind)] = &[
        ("alt", BlockKind::Alt),
        ("opt", BlockKind::Opt),
        ("loop", BlockKind::Loop),
        ("par", BlockKind::Par),
        ("rect", BlockKind::Rect),
        ("critical", BlockKind::Critical),
        ("break", BlockKind::Break),
    ];
    for &(kw, kind) in prefixes {
        if line == kw {
            return Some((kind, String::new(), None));
        }
        if let Some(rest) = line.strip_prefix(kw) {
            if rest.starts_with(char::is_whitespace) {
                let rest = rest.trim();
                if kind == BlockKind::Rect {
                    return Some((kind, String::new(), Some(rest.to_string())));
                }
                return Some((kind, normalize_label(rest), None));
            }
        }
    }
    None
}

fn try_parse_block_branch(line: &str) -> Option<String> {
    for kw in ["else", "and", "option"] {
        if line == kw {
            return Some(String::new());
        }
        if let Some(rest) = line.strip_prefix(kw) {
            if rest.starts_with(char::is_whitespace) {
                return Some(normalize_label(rest.trim()));
            }
        }
    }
    None
}

fn parse_note(
    line: &str,
    line_no: usize,
    max_label_chars: usize,
) -> Result<SequenceNote, ParseError> {
    let rest = line[4..].trim();
    let Some((header, text_raw)) = rest.split_once(':') else {
        return Err(ParseError::syntax(
            line_no,
            1,
            "Note requires ':' followed by note text (e.g. 'Note over A,B: message')",
        ));
    };
    let text = normalize_label(text_raw);
    if text.chars().count() > max_label_chars {
        return Err(ParseError::LimitExceeded {
            kind: "label_chars",
            actual: text.chars().count(),
            limit: max_label_chars,
        });
    }

    let lower = header.trim().to_ascii_lowercase();
    let (placement, target_part) = if lower.starts_with("left of ") {
        (NotePlacement::LeftOf, header.trim()[8..].trim())
    } else if lower.starts_with("right of ") {
        (NotePlacement::RightOf, header.trim()[9..].trim())
    } else if lower.starts_with("over ") {
        (NotePlacement::Over, header.trim()[5..].trim())
    } else {
        return Err(ParseError::syntax(
            line_no,
            1,
            format!(
                "invalid Note placement '{}'; expected 'left of', 'right of', or 'over'",
                header.trim()
            ),
        ));
    };

    let participants: Vec<String> = target_part
        .split(',')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    if participants.is_empty() {
        return Err(ParseError::syntax(
            line_no,
            1,
            "Note target participant is empty",
        ));
    }

    Ok(SequenceNote {
        placement,
        participants,
        text,
        span: Some(Span::new(line_no, 1)),
    })
}

fn try_parse_message(
    line: &str,
    line_no: usize,
    max_label_chars: usize,
) -> Result<Option<SequenceMessage>, ParseError> {
    // Arrows ordered longest first.
    let arrows: &[(&str, EdgeStyle, ArrowKind)] = &[
        ("-->>", EdgeStyle::Dashed, ArrowKind::Arrow),
        ("->>", EdgeStyle::Solid, ArrowKind::Arrow),
        ("--x", EdgeStyle::Dashed, ArrowKind::Cross),
        ("-x", EdgeStyle::Solid, ArrowKind::Cross),
        ("--)", EdgeStyle::Dashed, ArrowKind::Async),
        ("-)", EdgeStyle::Solid, ArrowKind::Async),
        ("-->", EdgeStyle::Dashed, ArrowKind::Open),
        ("->", EdgeStyle::Solid, ArrowKind::Open),
    ];

    let (header, label_raw) = match line.split_once(':') {
        Some((h, l)) => (h.trim(), l),
        None => (line.trim(), ""),
    };

    for &(pat, style, arrow) in arrows {
        if let Some(idx) = header.find(pat) {
            let from = header[..idx].trim();
            let mut to_part = header[idx + pat.len()..].trim();
            let mut activate_target = false;
            let mut deactivate_source = false;

            if let Some(stripped) = to_part.strip_prefix('+') {
                activate_target = true;
                to_part = stripped.trim();
            } else if let Some(stripped) = to_part.strip_prefix('-') {
                deactivate_source = true;
                to_part = stripped.trim();
            }

            if from.is_empty() || to_part.is_empty() {
                return Err(ParseError::syntax(
                    line_no,
                    idx + 1,
                    "sequence message requires both source and target participant",
                ));
            }
            let label = normalize_label(label_raw);
            if label.chars().count() > max_label_chars {
                return Err(ParseError::LimitExceeded {
                    kind: "label_chars",
                    actual: label.chars().count(),
                    limit: max_label_chars,
                });
            }

            return Ok(Some(SequenceMessage {
                from: from.to_string(),
                to: to_part.to_string(),
                label,
                style,
                arrow,
                activate_target,
                deactivate_source,
                span: Some(Span::new(line_no, 1)),
            }));
        }
    }

    Ok(None)
}
