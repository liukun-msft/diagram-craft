use crate::ir::{
    DiagramKind, Direction, NotePlacement, ParticipantKind, SequenceDiagram, SequenceItem,
};
use crate::layout::{
    round1, LayoutConfig, LayoutResult, Point, PositionedActivation, PositionedBlock,
    PositionedMessage, PositionedNote, PositionedParticipant, Rect,
};
use crate::metrics::measure_text;
use std::collections::BTreeMap;

pub fn layout_sequence(seq: &SequenceDiagram, config: &LayoutConfig) -> LayoutResult {
    let p_count = seq.participants.len();
    let title_metrics = seq
        .title
        .as_ref()
        .map(|t| measure_text(t, config.font_size + 4.0, true));
    let title_offset_y = title_metrics.as_ref().map_or(0.0, |m| m.height + 24.0);

    if p_count == 0 {
        let w = title_metrics
            .as_ref()
            .map_or(240.0, |m| m.width + config.canvas_padding * 2.0);
        let h = config.canvas_padding * 2.0 + title_offset_y + 80.0;
        let title_rect = title_metrics.map(|tm| {
            Rect::new(
                round1((w - tm.width) * 0.5),
                round1(config.canvas_padding * 0.6),
                round1(tm.width),
                round1(tm.height),
            )
        });
        return LayoutResult {
            kind: DiagramKind::Sequence,
            title: seq.title.clone(),
            title_rect,
            direction: Direction::TD,
            width: round1(w),
            height: round1(h),
            nodes: Vec::new(),
            groups: Vec::new(),
            edges: Vec::new(),
            classes: BTreeMap::new(),
            participants: Vec::new(),
            messages: Vec::new(),
            notes: Vec::new(),
            blocks: Vec::new(),
            activations: Vec::new(),
            layer_count: 0,
            crossing_count: 0,
        };
    }

    let p_index: BTreeMap<&str, usize> = seq
        .participants
        .iter()
        .enumerate()
        .map(|(i, p)| (p.id.as_str(), i))
        .collect();

    // 1. Measure participant header boxes.
    let mut box_sizes: Vec<(f64, f64, f64, f64)> = Vec::with_capacity(p_count);
    let mut max_header_h = 46.0f64;
    for p in &seq.participants {
        let tm = measure_text(&p.label, config.font_size, true);
        let w = (tm.width + 36.0).max(116.0).ceil();
        let h = if p.kind == ParticipantKind::Actor {
            (tm.height + 42.0).max(66.0).ceil()
        } else {
            (tm.height + 24.0).max(46.0).ceil()
        };
        max_header_h = max_header_h.max(h);
        box_sizes.push((w, h, tm.width, tm.height));
    }

    // 2. Compute minimum center-to-center lane gaps between adjacent participants
    //    accounting for header box widths, message labels, and notes!
    let mut adj_gap = vec![168.0f64; p_count.saturating_sub(1)];
    for i in 0..p_count.saturating_sub(1) {
        let min_by_boxes = (box_sizes[i].0 + box_sizes[i + 1].0) * 0.5 + 40.0;
        adj_gap[i] = adj_gap[i].max(min_by_boxes);
    }

    let mut left_margin_extra = 0.0f64;
    let mut right_margin_extra = 0.0f64;
    collect_lane_requirements(
        &seq.items,
        &p_index,
        &mut adj_gap,
        &mut left_margin_extra,
        &mut right_margin_extra,
        config,
    );

    // 3. Assign lifeline X coordinates.
    let mut lifeline_x = vec![0.0f64; p_count];
    let first_half = box_sizes[0].0 * 0.5;
    lifeline_x[0] = round1(config.canvas_padding + left_margin_extra + first_half + 24.0);
    for i in 1..p_count {
        lifeline_x[i] = round1(lifeline_x[i - 1] + adj_gap[i - 1]);
    }

    let top_y = round1(config.canvas_padding + title_offset_y);
    let lifeline_top = round1(top_y + max_header_h);

    // 4. Walk items vertically to position messages, notes, blocks, and activations.
    let mut ctx = SeqLayoutCtx {
        p_index: &p_index,
        lifeline_x: &lifeline_x,
        config,
        cursor_y: lifeline_top + 28.0,
        messages: Vec::new(),
        notes: Vec::new(),
        blocks: Vec::new(),
        activations: Vec::new(),
        active_stacks: BTreeMap::new(),
    };

    layout_items(&seq.items, 0, &mut ctx);

    let lifeline_bottom = round1(ctx.cursor_y + 24.0);

    // Close any activations still open at the end of the sequence.
    let remaining: Vec<(String, Vec<f64>)> = ctx
        .active_stacks
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    for (pid, starts) in remaining {
        if let Some(&pi) = p_index.get(pid.as_str()) {
            for (depth, sy) in starts.into_iter().enumerate() {
                let x = round1(lifeline_x[pi] - 6.0 + (depth as f64) * 4.0);
                let h = (lifeline_bottom - sy).max(16.0);
                ctx.activations.push(PositionedActivation {
                    participant: pid.clone(),
                    rect: Rect::new(x, round1(sy), 12.0, round1(h)),
                });
            }
        }
    }

    // 5. Build positioned participants (top header + bottom footer).
    let mut positioned_participants = Vec::with_capacity(p_count);
    for (i, p) in seq.participants.iter().enumerate() {
        let (bw, bh, tw, th) = box_sizes[i];
        let lx = lifeline_x[i];
        let top_rect = Rect::new(
            round1(lx - bw * 0.5),
            round1(top_y + (max_header_h - bh) * 0.5),
            bw,
            bh,
        );
        let bottom_rect = Rect::new(round1(lx - bw * 0.5), lifeline_bottom, bw, bh);
        let text_rect = Rect::new(
            round1(top_rect.center_x() - tw * 0.5),
            round1(top_rect.center_y() - th * 0.5),
            round1(tw),
            round1(th),
        );
        positioned_participants.push(PositionedParticipant {
            participant: p.clone(),
            top_rect,
            bottom_rect,
            text_rect,
            lifeline_x: lx,
            lifeline_top,
            lifeline_bottom,
        });
    }

    // 6. Compute canvas width/height including all notes, self-messages, blocks, and right margins.
    let mut min_x = f64::INFINITY;
    let mut max_x = 0.0f64;
    let mut max_y = lifeline_bottom + max_header_h;

    for pp in &positioned_participants {
        min_x = min_x.min(pp.top_rect.x);
        max_x = max_x.max(pp.top_rect.right());
        max_y = max_y.max(pp.bottom_rect.bottom());
    }
    for n in &ctx.notes {
        min_x = min_x.min(n.rect.x);
        max_x = max_x.max(n.rect.right());
        max_y = max_y.max(n.rect.bottom());
    }
    for b in &ctx.blocks {
        min_x = min_x.min(b.rect.x);
        max_x = max_x.max(b.rect.right());
        max_y = max_y.max(b.rect.bottom());
    }
    for m in &ctx.messages {
        for pt in &m.points {
            min_x = min_x.min(pt.x);
            max_x = max_x.max(pt.x);
        }
        if let Some(lr) = m.label_rect {
            min_x = min_x.min(lr.x);
            max_x = max_x.max(lr.right());
        }
    }

    // Shift right if any note/block went left of canvas_padding.
    let shift_x = if min_x < config.canvas_padding {
        round1(config.canvas_padding - min_x)
    } else {
        0.0
    };
    if shift_x > 0.0 {
        for pp in &mut positioned_participants {
            pp.top_rect.translate(shift_x, 0.0);
            pp.bottom_rect.translate(shift_x, 0.0);
            pp.text_rect.translate(shift_x, 0.0);
            pp.lifeline_x = round1(pp.lifeline_x + shift_x);
        }
        for m in &mut ctx.messages {
            m.from_x = round1(m.from_x + shift_x);
            m.to_x = round1(m.to_x + shift_x);
            for pt in &mut m.points {
                pt.x = round1(pt.x + shift_x);
            }
            if let Some(ref mut lr) = m.label_rect {
                lr.translate(shift_x, 0.0);
            }
        }
        for n in &mut ctx.notes {
            n.rect.translate(shift_x, 0.0);
            n.text_rect.translate(shift_x, 0.0);
        }
        for b in &mut ctx.blocks {
            b.rect.translate(shift_x, 0.0);
        }
        for a in &mut ctx.activations {
            a.rect.translate(shift_x, 0.0);
        }
        max_x += shift_x;
    }

    let mut width = round1(max_x + config.canvas_padding + right_margin_extra * 0.25);
    let height = round1(max_y + config.canvas_padding);

    let title_rect = title_metrics.map(|tm| {
        if tm.width + config.canvas_padding * 2.0 > width {
            width = round1(tm.width + config.canvas_padding * 2.0);
        }
        Rect::new(
            round1((width - tm.width) * 0.5),
            round1(config.canvas_padding * 0.6),
            round1(tm.width),
            round1(tm.height),
        )
    });

    LayoutResult {
        kind: DiagramKind::Sequence,
        title: seq.title.clone(),
        title_rect,
        direction: Direction::TD,
        width,
        height,
        nodes: Vec::new(),
        groups: Vec::new(),
        edges: Vec::new(),
        classes: BTreeMap::new(),
        participants: positioned_participants,
        messages: ctx.messages,
        notes: ctx.notes,
        blocks: ctx.blocks,
        activations: ctx.activations,
        layer_count: p_count,
        crossing_count: 0,
    }
}

fn collect_lane_requirements(
    items: &[SequenceItem],
    p_index: &BTreeMap<&str, usize>,
    adj_gap: &mut [f64],
    left_extra: &mut f64,
    right_extra: &mut f64,
    config: &LayoutConfig,
) {
    let p_count = p_index.len();
    for item in items {
        match item {
            SequenceItem::Message(m) => {
                if let (Some(&fi), Some(&ti)) =
                    (p_index.get(m.from.as_str()), p_index.get(m.to.as_str()))
                {
                    let lm = measure_text(&m.label, config.edge_font_size, false);
                    if fi == ti {
                        let needed = lm.width + 72.0;
                        if fi + 1 < p_count {
                            adj_gap[fi] = adj_gap[fi].max(needed);
                        } else {
                            *right_extra = right_extra.max(needed);
                        }
                    } else {
                        let lo = fi.min(ti);
                        let hi = fi.max(ti);
                        let span_slots = hi - lo;
                        let per_slot = (lm.width + 44.0) / span_slots as f64;
                        for g in &mut adj_gap[lo..hi] {
                            *g = g.max(per_slot);
                        }
                    }
                }
            }
            SequenceItem::Note(n) => {
                let nm = measure_text(&n.text, config.edge_font_size, false);
                let nw = (nm.width + 28.0).max(96.0);
                if let Some(&first_i) = n
                    .participants
                    .first()
                    .and_then(|id| p_index.get(id.as_str()))
                {
                    match n.placement {
                        NotePlacement::LeftOf => {
                            if first_i == 0 {
                                *left_extra = left_extra.max(nw + 24.0);
                            } else {
                                adj_gap[first_i - 1] = adj_gap[first_i - 1].max(nw + 44.0);
                            }
                        }
                        NotePlacement::RightOf => {
                            if first_i + 1 >= p_count {
                                *right_extra = right_extra.max(nw + 24.0);
                            } else {
                                adj_gap[first_i] = adj_gap[first_i].max(nw + 44.0);
                            }
                        }
                        NotePlacement::Over => {
                            if n.participants.len() == 1 {
                                if first_i == 0 {
                                    *left_extra = left_extra.max(nw * 0.5);
                                }
                                if first_i + 1 >= p_count {
                                    *right_extra = right_extra.max(nw * 0.5);
                                }
                            }
                        }
                    }
                }
            }
            SequenceItem::Block(b) => {
                for br in &b.branches {
                    collect_lane_requirements(
                        &br.items,
                        p_index,
                        adj_gap,
                        left_extra,
                        right_extra,
                        config,
                    );
                }
            }
            _ => {}
        }
    }
}

struct SeqLayoutCtx<'a> {
    p_index: &'a BTreeMap<&'a str, usize>,
    lifeline_x: &'a [f64],
    config: &'a LayoutConfig,
    cursor_y: f64,
    messages: Vec<PositionedMessage>,
    notes: Vec<PositionedNote>,
    blocks: Vec<PositionedBlock>,
    activations: Vec<PositionedActivation>,
    active_stacks: BTreeMap<String, Vec<f64>>,
}

fn layout_items(
    items: &[SequenceItem],
    depth: usize,
    ctx: &mut SeqLayoutCtx<'_>,
) -> (usize, usize) {
    let mut min_p = usize::MAX;
    let mut max_p = 0usize;
    let mut touched = false;

    for item in items {
        match item {
            SequenceItem::Activate { participant, .. } => {
                ctx.active_stacks
                    .entry(participant.clone())
                    .or_default()
                    .push(ctx.cursor_y);
            }
            SequenceItem::Deactivate { participant, .. } => {
                close_activation(participant, ctx.cursor_y, ctx);
            }
            SequenceItem::Message(msg) => {
                let Some(&fi) = ctx.p_index.get(msg.from.as_str()) else {
                    continue;
                };
                let Some(&ti) = ctx.p_index.get(msg.to.as_str()) else {
                    continue;
                };
                min_p = min_p.min(fi).min(ti);
                max_p = max_p.max(fi).max(ti);
                touched = true;

                let lm = measure_text(&msg.label, ctx.config.edge_font_size, false);
                let is_self = fi == ti;
                let from_x = ctx.lifeline_x[fi];
                let to_x = ctx.lifeline_x[ti];

                if is_self {
                    let y1 = round1(ctx.cursor_y + 12.0);
                    let loop_h = (lm.height + 16.0).max(32.0);
                    let y2 = round1(y1 + loop_h);
                    let loop_x = round1(from_x + 42.0);
                    let points = vec![
                        Point::new(from_x, y1),
                        Point::new(loop_x, y1),
                        Point::new(loop_x, y2),
                        Point::new(from_x, y2),
                    ];
                    let label_rect = if msg.label.is_empty() {
                        None
                    } else {
                        Some(Rect::new(
                            round1(loop_x + 8.0),
                            round1((y1 + y2) * 0.5 - lm.height * 0.5),
                            round1(lm.width + 6.0),
                            round1(lm.height),
                        ))
                    };
                    ctx.messages.push(PositionedMessage {
                        message: msg.clone(),
                        y: y1,
                        from_x,
                        to_x,
                        points,
                        label_rect,
                        is_self: true,
                    });
                    ctx.cursor_y = round1(y2 + 24.0);
                } else {
                    let label_h = if msg.label.is_empty() {
                        0.0
                    } else {
                        lm.height + 6.0
                    };
                    let y = round1(ctx.cursor_y + label_h + 8.0);
                    let points = vec![Point::new(from_x, y), Point::new(to_x, y)];
                    let label_rect = if msg.label.is_empty() {
                        None
                    } else {
                        let mid_x = (from_x + to_x) * 0.5;
                        Some(Rect::new(
                            round1(mid_x - lm.width * 0.5 - 4.0),
                            round1(y - lm.height - 7.0),
                            round1(lm.width + 8.0),
                            round1(lm.height + 2.0),
                        ))
                    };
                    ctx.messages.push(PositionedMessage {
                        message: msg.clone(),
                        y,
                        from_x,
                        to_x,
                        points,
                        label_rect,
                        is_self: false,
                    });

                    if msg.activate_target {
                        ctx.active_stacks.entry(msg.to.clone()).or_default().push(y);
                    }
                    if msg.deactivate_source {
                        close_activation(&msg.from, y, ctx);
                    }

                    ctx.cursor_y = round1(y + 28.0);
                }
            }
            SequenceItem::Note(note) => {
                let idxs: Vec<usize> = note
                    .participants
                    .iter()
                    .filter_map(|id| ctx.p_index.get(id.as_str()).copied())
                    .collect();
                if idxs.is_empty() {
                    continue;
                }
                let lo = *idxs.iter().min().unwrap();
                let hi = *idxs.iter().max().unwrap();
                min_p = min_p.min(lo);
                max_p = max_p.max(hi);
                touched = true;

                let nm = measure_text(&note.text, ctx.config.edge_font_size, false);
                let nw = (nm.width + 26.0).max(96.0).ceil();
                let nh = (nm.height + 18.0).max(34.0).ceil();
                let y = round1(ctx.cursor_y + 4.0);

                let nx = match note.placement {
                    NotePlacement::LeftOf => round1(ctx.lifeline_x[lo] - nw - 16.0),
                    NotePlacement::RightOf => round1(ctx.lifeline_x[lo] + 16.0),
                    NotePlacement::Over => {
                        let span_mid = (ctx.lifeline_x[lo] + ctx.lifeline_x[hi]) * 0.5;
                        let span_w = (ctx.lifeline_x[hi] - ctx.lifeline_x[lo]).abs();
                        let actual_w = nw.max(span_w + 32.0);
                        let rect =
                            Rect::new(round1(span_mid - actual_w * 0.5), y, round1(actual_w), nh);
                        let text_rect = Rect::new(
                            round1(rect.center_x() - nm.width * 0.5),
                            round1(rect.center_y() - nm.height * 0.5),
                            round1(nm.width),
                            round1(nm.height),
                        );
                        ctx.notes.push(PositionedNote {
                            note: note.clone(),
                            rect,
                            text_rect,
                        });
                        ctx.cursor_y = round1(y + nh + 20.0);
                        continue;
                    }
                };

                let rect = Rect::new(nx, y, nw, nh);
                let text_rect = Rect::new(
                    round1(rect.center_x() - nm.width * 0.5),
                    round1(rect.center_y() - nm.height * 0.5),
                    round1(nm.width),
                    round1(nm.height),
                );
                ctx.notes.push(PositionedNote {
                    note: note.clone(),
                    rect,
                    text_rect,
                });
                ctx.cursor_y = round1(y + nh + 20.0);
            }
            SequenceItem::Block(block) => {
                let block_top = round1(ctx.cursor_y + 4.0);
                ctx.cursor_y = round1(block_top + 32.0);

                let mut dividers = Vec::new();
                let mut b_min = usize::MAX;
                let mut b_max = 0usize;
                let mut b_touched = false;

                for (bi, branch) in block.branches.iter().enumerate() {
                    if bi > 0 {
                        let div_y = round1(ctx.cursor_y + 4.0);
                        dividers.push((div_y, branch.label.clone()));
                        ctx.cursor_y = round1(div_y + 26.0);
                    }
                    let (sub_min, sub_max) = layout_items(&branch.items, depth + 1, ctx);
                    if sub_min != usize::MAX {
                        b_min = b_min.min(sub_min);
                        b_max = b_max.max(sub_max);
                        b_touched = true;
                    }
                }

                if !b_touched {
                    b_min = 0;
                    b_max = ctx.lifeline_x.len().saturating_sub(1);
                }
                min_p = min_p.min(b_min);
                max_p = max_p.max(b_max);
                touched = true;

                let block_bottom = round1(ctx.cursor_y + 8.0);
                let pad_x = (52.0 - (depth as f64) * 10.0).max(20.0);
                let bx = round1(ctx.lifeline_x[b_min] - pad_x);
                let br = round1(ctx.lifeline_x[b_max] + pad_x);

                // Ensure block is wide enough for its header label.
                let header_w = measure_text(
                    &format!("{} {}", block.kind.as_str(), block.label),
                    12.0,
                    true,
                )
                .width
                    + 56.0;
                let bw = (br - bx).max(header_w);

                ctx.blocks.push(PositionedBlock {
                    kind: block.kind,
                    label: block.label.clone(),
                    color: block.color.clone(),
                    rect: Rect::new(bx, block_top, round1(bw), round1(block_bottom - block_top)),
                    dividers,
                    depth,
                });

                ctx.cursor_y = round1(block_bottom + 20.0);
            }
        }
    }

    if touched {
        (min_p, max_p)
    } else {
        (usize::MAX, 0)
    }
}

fn close_activation(participant: &str, end_y: f64, ctx: &mut SeqLayoutCtx<'_>) {
    if let Some(stack) = ctx.active_stacks.get_mut(participant) {
        if let Some(start_y) = stack.pop() {
            let depth = stack.len();
            if let Some(&pi) = ctx.p_index.get(participant) {
                let x = round1(ctx.lifeline_x[pi] - 6.0 + (depth as f64) * 4.0);
                let h = (end_y - start_y).max(16.0);
                ctx.activations.push(PositionedActivation {
                    participant: participant.to_string(),
                    rect: Rect::new(x, round1(start_y), 12.0, round1(h)),
                });
            }
        }
    }
}
