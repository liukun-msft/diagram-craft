use crate::ir::{GraphDiagram, IconBadge, Node, NodeShape};
use crate::layout::{
    round1, segment_intersects_rect, segments_cross, LayoutConfig, LayoutResult, Point,
    PositionedEdge, PositionedGroup, PositionedNode, Rect,
};
use crate::metrics::measure_text;
use std::collections::{BTreeMap, BTreeSet};

pub fn layout_graph(graph: &GraphDiagram, config: &LayoutConfig) -> LayoutResult {
    let n = graph.nodes.len();
    if n == 0 {
        let (title_rect, h) = match &graph.title {
            Some(t) => {
                let m = measure_text(t, config.font_size + 4.0, true);
                (
                    Some(Rect::new(
                        config.canvas_padding,
                        config.canvas_padding,
                        m.width,
                        m.height,
                    )),
                    config.canvas_padding * 2.0 + m.height + 20.0,
                )
            }
            None => (None, 120.0),
        };
        return LayoutResult {
            kind: graph.kind,
            title: graph.title.clone(),
            title_rect,
            direction: graph.direction,
            width: title_rect
                .map(|r| r.width + config.canvas_padding * 2.0)
                .unwrap_or(240.0),
            height: h,
            nodes: Vec::new(),
            groups: Vec::new(),
            edges: Vec::new(),
            classes: graph.classes.clone(),
            participants: Vec::new(),
            messages: Vec::new(),
            notes: Vec::new(),
            blocks: Vec::new(),
            activations: Vec::new(),
            layer_count: 0,
            crossing_count: 0,
        };
    }

    let node_index: BTreeMap<&str, usize> = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(i, node)| (node.id.as_str(), i))
        .collect();

    // 1. Measure every node deterministically.
    let mut node_sizes: Vec<(f64, f64, f64, f64)> = Vec::with_capacity(n); // (w, h, text_w, text_h)
    for node in &graph.nodes {
        node_sizes.push(measure_node(node, config));
    }

    // 2. Build indexed edges and detect cycles via deterministic DFS.
    let mut indexed_edges: Vec<(usize, usize, usize)> = Vec::new(); // (edge_idx, u, v)
    let mut adj: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n]; // (v, edge_idx)
    for (ei, edge) in graph.edges.iter().enumerate() {
        if let (Some(&u), Some(&v)) = (
            node_index.get(edge.from.as_str()),
            node_index.get(edge.to.as_str()),
        ) {
            indexed_edges.push((ei, u, v));
            if u != v {
                adj[u].push((v, ei));
            }
        }
    }

    let reversed_edges = detect_back_edges(n, &adj);

    // Build DAG adjacency (reversing back edges, skipping self loops).
    let mut dag_out: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut dag_in: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(ei, u, v) in &indexed_edges {
        if u == v {
            continue;
        }
        let (du, dv) = if reversed_edges.contains(&ei) {
            (v, u)
        } else {
            (u, v)
        };
        if !dag_out[du].contains(&dv) {
            dag_out[du].push(dv);
            dag_in[dv].push(du);
        }
    }

    // 3. Longest-path layer assignment (honoring explicit layer_hint).
    let mut layers = assign_layers(n, &dag_out, &dag_in, &graph.nodes);
    let max_layer = layers.iter().copied().max().unwrap_or(0);
    let layer_count = max_layer + 1;

    // 4. Crossing minimization (barycenter + group cohesion + adjacent swap).
    let group_root = compute_root_group_map(graph);
    let group_order: BTreeMap<String, usize> = graph
        .groups
        .iter()
        .enumerate()
        .map(|(i, g)| (g.id.clone(), i))
        .collect();

    let mut layer_nodes: Vec<Vec<usize>> = vec![Vec::new(); layer_count];
    for (i, &l) in layers.iter().enumerate() {
        layer_nodes[l].push(i);
    }

    // Initial ordering within each layer: cluster by top-level group, preserve input order.
    for l_vec in &mut layer_nodes {
        l_vec.sort_by_key(|&ni| {
            let gk = root_group_rank(ni, &graph.nodes, &group_root, &group_order);
            (gk, ni)
        });
    }

    // 4 sweeps of barycenter + adjacent swap (keeping same-group members contiguous).
    let mut pos_in_layer = vec![0usize; n];
    update_positions(&layer_nodes, &mut pos_in_layer);

    for _ in 0..4 {
        // Forward sweep (layer 1..layer_count)
        for l in 1..layer_count {
            sort_layer_by_barycenter(
                &mut layer_nodes[l],
                &dag_in,
                &pos_in_layer,
                &graph.nodes,
                &group_root,
                &group_order,
            );
            update_positions(&layer_nodes, &mut pos_in_layer);
        }
        // Backward sweep (layer_count-2..=0)
        if layer_count >= 2 {
            for l in (0..layer_count - 1).rev() {
                sort_layer_by_barycenter(
                    &mut layer_nodes[l],
                    &dag_out,
                    &pos_in_layer,
                    &graph.nodes,
                    &group_root,
                    &group_order,
                );
                update_positions(&layer_nodes, &mut pos_in_layer);
            }
        }
    }

    // Adjacent swap refinement within same-group runs.
    for l in 0..layer_count {
        let len = layer_nodes[l].len();
        if len < 2 {
            continue;
        }
        let mut improved = true;
        let mut passes = 0;
        while improved && passes < 6 {
            improved = false;
            passes += 1;
            for i in 0..len - 1 {
                let a = layer_nodes[l][i];
                let b = layer_nodes[l][i + 1];
                // Keep top-level groups contiguous so group bounding boxes don't tangle.
                let ga = root_group_rank(a, &graph.nodes, &group_root, &group_order);
                let gb = root_group_rank(b, &graph.nodes, &group_root, &group_order);
                if ga != gb {
                    continue;
                }
                let before = local_crossings(l, &layer_nodes, &dag_in, &dag_out, &pos_in_layer);
                layer_nodes[l].swap(i, i + 1);
                update_positions(&layer_nodes, &mut pos_in_layer);
                let after = local_crossings(l, &layer_nodes, &dag_in, &dag_out, &pos_in_layer);
                if after < before {
                    improved = true;
                } else {
                    layer_nodes[l].swap(i, i + 1);
                    update_positions(&layer_nodes, &mut pos_in_layer);
                }
            }
        }
    }

    // 5. Coordinate assignment (canonical top-down coordinates first, then transpose if LR/RL/BT).
    let horizontal = graph.direction.is_horizontal();
    let reversed_dir = graph.direction.is_reversed();

    // Determine main-axis size & cross-axis size of each node in canonical (rank = Y, cross = X) frame.
    let node_cross_dim = |ni: usize| -> f64 {
        if horizontal {
            node_sizes[ni].1
        } else {
            node_sizes[ni].0
        }
    };
    let node_main_dim = |ni: usize| -> f64 {
        if horizontal {
            node_sizes[ni].0
        } else {
            node_sizes[ni].1
        }
    };

    // Determine if extra spacing between layers is needed for edge labels or group boundaries.
    let mut layer_extra_gap = vec![0.0f64; layer_count];
    for &(ei, u, v) in &indexed_edges {
        if u == v {
            continue;
        }
        let (du, dv) = if reversed_edges.contains(&ei) {
            (v, u)
        } else {
            (u, v)
        };
        if layers[dv] == layers[du] + 1 {
            let card_extra = if graph.edges[ei].from_cardinality.is_some()
                || graph.edges[ei].to_cardinality.is_some()
            {
                46.0
            } else {
                0.0
            };
            if let Some(ref lbl) = graph.edges[ei].label {
                let lm = measure_text(lbl, config.edge_font_size, false);
                let needed = if horizontal {
                    lm.width + 30.0 + card_extra
                } else {
                    lm.height + 26.0 + card_extra * 0.6
                };
                if needed > config.layer_spacing {
                    layer_extra_gap[layers[du]] =
                        layer_extra_gap[layers[du]].max(needed - config.layer_spacing);
                }
            } else if card_extra > 0.0 {
                layer_extra_gap[layers[du]] = layer_extra_gap[layers[du]].max(24.0);
            }
        }
    }

    // Add extra gap between layers when group membership changes across layers.
    let mut layer_groups: Vec<BTreeSet<String>> = vec![BTreeSet::new(); layer_count];
    for (ni, &l) in layers.iter().enumerate() {
        if let Some(ref g) = graph.nodes[ni].group {
            layer_groups[l].insert(g.clone());
            if let Some(root) = group_root.get(g) {
                layer_groups[l].insert(root.clone());
            }
        }
    }
    for l in 0..layer_count.saturating_sub(1) {
        let entering = !layer_groups[l + 1].is_subset(&layer_groups[l]);
        let leaving = !layer_groups[l].is_subset(&layer_groups[l + 1]);
        if entering || leaving {
            let group_gap = if horizontal {
                config.group_padding * 2.0 + 18.0
            } else {
                config.group_header_height + config.group_padding * 2.0 + 16.0
            };
            layer_extra_gap[l] = layer_extra_gap[l].max(group_gap);
        }
    }

    // Compute cross-axis extent of each layer, adding group separation when adjacent nodes belong to different groups.
    let mut layer_cross_positions: Vec<Vec<f64>> = vec![Vec::new(); layer_count];
    let mut layer_total_cross: Vec<f64> = vec![0.0; layer_count];

    for l in 0..layer_count {
        let nodes_in_l = &layer_nodes[l];
        let mut cursor = 0.0f64;
        let mut prev_root: Option<Option<String>> = None;
        let mut prev_leaf: Option<Option<String>> = None;
        let mut positions = Vec::with_capacity(nodes_in_l.len());

        for &ni in nodes_in_l {
            let cur_leaf = graph.nodes[ni].group.clone();
            let cur_root = cur_leaf
                .as_ref()
                .and_then(|g| group_root.get(g).cloned().or_else(|| Some(g.clone())));

            if let Some(ref pr) = prev_root {
                let mut gap = config.node_spacing;
                if *pr != cur_root {
                    let extra = if horizontal {
                        config.group_header_height + config.group_padding * 2.0 + 16.0
                    } else {
                        config.group_padding * 2.0 + 22.0
                    };
                    gap += extra;
                } else if prev_leaf.as_ref() != Some(&cur_leaf) {
                    gap += config.group_padding * 1.5 + 10.0;
                }
                cursor += gap;
            }

            positions.push(cursor);
            cursor += node_cross_dim(ni);
            prev_root = Some(cur_root);
            prev_leaf = Some(cur_leaf);
        }

        layer_total_cross[l] = cursor;
        layer_cross_positions[l] = positions;
    }

    let max_cross_span = layer_total_cross.iter().copied().fold(0.0f64, f64::max);

    // Center each layer relative to max_cross_span, then gently align single-parent/single-child chains.
    let mut canonical_x = vec![0.0f64; n];
    let mut canonical_y = vec![0.0f64; n];

    for l in 0..layer_count {
        let offset = (max_cross_span - layer_total_cross[l]) * 0.5;
        for (idx, &ni) in layer_nodes[l].iter().enumerate() {
            canonical_x[ni] = offset + layer_cross_positions[l][idx];
        }
    }

    // Main-axis placement.
    let mut layer_main_start = vec![0.0f64; layer_count];
    let mut layer_main_max = vec![0.0f64; layer_count];
    let mut main_cursor = 0.0f64;
    for l in 0..layer_count {
        let max_d = layer_nodes[l]
            .iter()
            .map(|&ni| node_main_dim(ni))
            .fold(0.0f64, f64::max);
        layer_main_start[l] = main_cursor;
        layer_main_max[l] = max_d;
        for &ni in &layer_nodes[l] {
            // Vertically/horizontally center shorter nodes within their layer band.
            canonical_y[ni] = main_cursor + (max_d - node_main_dim(ni)) * 0.5;
        }
        main_cursor += max_d + config.layer_spacing + layer_extra_gap[l];
    }

    // Map canonical (cross, main) coordinates into final (x, y) rects.
    let mut node_rects: Vec<Rect> = Vec::with_capacity(n);
    for ni in 0..n {
        let (w, h, _, _) = node_sizes[ni];
        let (x, y) = if horizontal {
            (canonical_y[ni], canonical_x[ni])
        } else {
            (canonical_x[ni], canonical_y[ni])
        };
        node_rects.push(Rect::new(round1(x), round1(y), round1(w), round1(h)));
    }

    // Handle reversed directions (BT flips Y, RL flips X).
    if reversed_dir {
        if horizontal {
            let max_x = node_rects.iter().map(Rect::right).fold(0.0f64, f64::max);
            for r in &mut node_rects {
                r.x = round1(max_x - r.right());
            }
        } else {
            let max_y = node_rects.iter().map(Rect::bottom).fold(0.0f64, f64::max);
            for r in &mut node_rects {
                r.y = round1(max_y - r.bottom());
            }
        }
        for l in &mut layers {
            *l = max_layer - *l;
        }
    }

    // 6. Compute group bounding boxes and resolve any sibling group overlap deterministically.
    let mut positioned_groups = compute_group_rects(graph, &node_index, &node_rects, config);
    resolve_group_overlaps(
        graph,
        &node_index,
        &mut node_rects,
        &mut positioned_groups,
        horizontal,
        config,
    );

    // 7. Normalize coordinates to positive canvas padding + optional title header.
    let title_offset_y;
    let title_metrics = graph
        .title
        .as_ref()
        .map(|t| measure_text(t, config.font_size + 4.0, true));
    if let Some(ref tm) = title_metrics {
        title_offset_y = tm.height + 24.0;
    } else {
        title_offset_y = 0.0;
    }

    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    for r in &node_rects {
        min_x = min_x.min(r.x);
        min_y = min_y.min(r.y);
    }
    for g in &positioned_groups {
        min_x = min_x.min(g.rect.x);
        min_y = min_y.min(g.rect.y);
    }
    if !min_x.is_finite() {
        min_x = 0.0;
        min_y = 0.0;
    }

    let shift_x = round1(config.canvas_padding - min_x);
    let shift_y = round1(config.canvas_padding + title_offset_y - min_y);

    for r in &mut node_rects {
        r.translate(shift_x, shift_y);
        r.x = round1(r.x);
        r.y = round1(r.y);
    }
    for g in &mut positioned_groups {
        g.rect.translate(shift_x, shift_y);
        g.rect.x = round1(g.rect.x);
        g.rect.y = round1(g.rect.y);
        g.header_rect.translate(shift_x, shift_y);
        g.header_rect.x = round1(g.header_rect.x);
        g.header_rect.y = round1(g.header_rect.y);
    }

    // Build PositionedNode list with accurate text_rect.
    let mut positioned_nodes = Vec::with_capacity(n);
    for (ni, node) in graph.nodes.iter().enumerate() {
        let rect = node_rects[ni];
        let (_, _, tw, th) = node_sizes[ni];
        let text_rect = Rect::new(
            round1(rect.center_x() - tw * 0.5),
            round1(rect.center_y() - th * 0.5),
            round1(tw),
            round1(th),
        );
        positioned_nodes.push(PositionedNode {
            node: node.clone(),
            rect,
            text_rect,
            layer: layers[ni],
            order: pos_in_layer[ni],
        });
    }

    // 8. Route edges cleanly without crossing unrelated nodes, and place labels without collisions.
    let mut positioned_edges = route_edges(
        graph,
        &indexed_edges,
        &reversed_edges,
        &node_rects,
        &layers,
        horizontal,
        config,
    );

    // 9. Compute final canvas bounds (expanding if any edge/label extends past nodes/groups).
    let mut max_x = 0.0f64;
    let mut max_y = 0.0f64;
    let mut extra_min_x = f64::INFINITY;
    let mut extra_min_y = f64::INFINITY;

    for pn in &positioned_nodes {
        extra_min_x = extra_min_x.min(pn.rect.x);
        extra_min_y = extra_min_y.min(pn.rect.y);
        max_x = max_x.max(pn.rect.right());
        max_y = max_y.max(pn.rect.bottom());
    }
    for pg in &positioned_groups {
        extra_min_x = extra_min_x.min(pg.rect.x);
        extra_min_y = extra_min_y.min(pg.rect.y);
        max_x = max_x.max(pg.rect.right());
        max_y = max_y.max(pg.rect.bottom());
    }
    for pe in &positioned_edges {
        for pt in &pe.points {
            extra_min_x = extra_min_x.min(pt.x);
            extra_min_y = extra_min_y.min(pt.y);
            max_x = max_x.max(pt.x);
            max_y = max_y.max(pt.y);
        }
        if let Some(lr) = pe.label_rect {
            extra_min_x = extra_min_x.min(lr.x);
            extra_min_y = extra_min_y.min(lr.y);
            max_x = max_x.max(lr.right());
            max_y = max_y.max(lr.bottom());
        }
    }

    // If any routed edge went left of canvas_padding, shift everything right cleanly.
    let fix_x = if extra_min_x < config.canvas_padding {
        round1(config.canvas_padding - extra_min_x)
    } else {
        0.0
    };
    let fix_y = if extra_min_y < config.canvas_padding + title_offset_y {
        round1(config.canvas_padding + title_offset_y - extra_min_y)
    } else {
        0.0
    };
    if fix_x > 0.0 || fix_y > 0.0 {
        for pn in &mut positioned_nodes {
            pn.rect.translate(fix_x, fix_y);
            pn.text_rect.translate(fix_x, fix_y);
        }
        for pg in &mut positioned_groups {
            pg.rect.translate(fix_x, fix_y);
            pg.header_rect.translate(fix_x, fix_y);
        }
        for pe in &mut positioned_edges {
            for pt in &mut pe.points {
                pt.x = round1(pt.x + fix_x);
                pt.y = round1(pt.y + fix_y);
            }
            if let Some(ref mut lr) = pe.label_rect {
                lr.translate(fix_x, fix_y);
            }
        }
        max_x += fix_x;
        max_y += fix_y;
    }

    let mut width = round1(max_x + config.canvas_padding);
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

    // Count actual geometric edge-edge crossings.
    let crossing_count = count_geometric_crossings(&positioned_edges);

    LayoutResult {
        kind: graph.kind,
        title: graph.title.clone(),
        title_rect,
        direction: graph.direction,
        width,
        height,
        nodes: positioned_nodes,
        groups: positioned_groups,
        edges: positioned_edges,
        classes: graph.classes.clone(),
        participants: Vec::new(),
        messages: Vec::new(),
        notes: Vec::new(),
        blocks: Vec::new(),
        activations: Vec::new(),
        layer_count,
        crossing_count,
    }
}

fn measure_node(node: &Node, config: &LayoutConfig) -> (f64, f64, f64, f64) {
    if node.shape == NodeShape::Entity {
        let title_m = measure_text(&node.label, config.font_size, true);
        let header_h = (title_m.height + 16.0).max(34.0);
        let row_h = 24.0;
        let max_type_w = node
            .attributes
            .iter()
            .map(|a| measure_text(&a.attr_type, config.subtitle_font_size, false).width)
            .fold(52.0f64, f64::max);
        let mut max_row_w = title_m.width + 36.0;

        for attr in &node.attributes {
            let name_m = measure_text(&attr.name, config.subtitle_font_size, true);
            let key_w = attr
                .key
                .as_ref()
                .map(|k| measure_text(k, config.subtitle_font_size - 1.0, true).width + 20.0)
                .unwrap_or(0.0);
            let row_w = 14.0 + max_type_w + 16.0 + name_m.width + 16.0 + key_w + 14.0;
            max_row_w = max_row_w.max(row_w);
        }

        let w = max_row_w.max(184.0).ceil();
        let rows = node.attributes.len().max(1);
        let h = (header_h + rows as f64 * row_h + 12.0).ceil();
        return (w, h, title_m.width, title_m.height);
    }

    let label_m = measure_text(&node.label, config.font_size, true);
    let sub_m = node
        .subtitle
        .as_ref()
        .map(|s| measure_text(s, config.subtitle_font_size, false));
    let badge_h = if node.badge != IconBadge::None {
        20.0
    } else {
        0.0
    };
    let badge_w = if node.badge != IconBadge::None {
        measure_text(node.badge.label(), 10.0, true).width + 26.0
    } else {
        0.0
    };

    let content_w = label_m
        .width
        .max(sub_m.as_ref().map_or(0.0, |m| m.width))
        .max(badge_w);
    let content_h = label_m.height
        + sub_m.as_ref().map_or(0.0, |m| m.height + 5.0)
        + if badge_h > 0.0 { badge_h + 4.0 } else { 0.0 };

    let (w, h) = match node.shape {
        NodeShape::Diamond => (
            (content_w * 1.55 + 52.0).max(128.0),
            (content_h * 1.75 + 38.0).max(74.0),
        ),
        NodeShape::Hexagon => ((content_w + 62.0).max(134.0), (content_h + 28.0).max(52.0)),
        NodeShape::Cylinder => ((content_w + 46.0).max(130.0), (content_h + 46.0).max(68.0)),
        NodeShape::Circle => {
            let d = (content_w.max(content_h) * 1.28 + 30.0).max(72.0);
            (d, d)
        }
        NodeShape::Stadium => ((content_w + 54.0).max(128.0), (content_h + 26.0).max(48.0)),
        NodeShape::Rectangle | NodeShape::Rounded | NodeShape::Entity => {
            ((content_w + 44.0).max(126.0), (content_h + 28.0).max(50.0))
        }
    };

    (w.ceil(), h.ceil(), content_w.ceil(), content_h.ceil())
}

fn detect_back_edges(n: usize, adj: &[Vec<(usize, usize)>]) -> BTreeSet<usize> {
    let mut visited = vec![false; n];
    let mut on_stack = vec![false; n];
    let mut back_edges = BTreeSet::new();

    fn dfs(
        u: usize,
        adj: &[Vec<(usize, usize)>],
        visited: &mut [bool],
        on_stack: &mut [bool],
        back_edges: &mut BTreeSet<usize>,
    ) {
        visited[u] = true;
        on_stack[u] = true;
        for &(v, ei) in &adj[u] {
            if on_stack[v] {
                back_edges.insert(ei);
            } else if !visited[v] {
                dfs(v, adj, visited, on_stack, back_edges);
            }
        }
        on_stack[u] = false;
    }

    for u in 0..n {
        if !visited[u] {
            dfs(u, adj, &mut visited, &mut on_stack, &mut back_edges);
        }
    }
    back_edges
}

fn assign_layers(
    n: usize,
    dag_out: &[Vec<usize>],
    dag_in: &[Vec<usize>],
    nodes: &[Node],
) -> Vec<usize> {
    let mut in_deg: Vec<usize> = dag_in.iter().map(Vec::len).collect();
    let mut ready: BTreeSet<usize> = BTreeSet::new();
    for (i, &d) in in_deg.iter().enumerate() {
        if d == 0 {
            ready.insert(i);
        }
    }

    let mut layers = vec![0usize; n];
    for (i, node) in nodes.iter().enumerate() {
        if let Some(hint) = node.layer_hint {
            layers[i] = hint;
        }
    }

    let mut processed = 0usize;
    while let Some(u) = ready.pop_first() {
        processed += 1;
        for &v in &dag_out[u] {
            let candidate = layers[u] + 1;
            if nodes[v].layer_hint.is_none() && candidate > layers[v] {
                layers[v] = candidate;
            }
            in_deg[v] = in_deg[v].saturating_sub(1);
            if in_deg[v] == 0 {
                ready.insert(v);
            }
        }
    }

    // Fallback safety if anything remained unprocessed.
    if processed < n {
        for u in 0..n {
            for &v in &dag_out[u] {
                if nodes[v].layer_hint.is_none() && layers[u] + 1 > layers[v] {
                    layers[v] = layers[u] + 1;
                }
            }
        }
    }

    // Compact any empty layers if hints left gaps.
    let used: Vec<usize> = layers
        .iter()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let remap: BTreeMap<usize, usize> = used
        .into_iter()
        .enumerate()
        .map(|(new_l, old_l)| (old_l, new_l))
        .collect();
    for l in &mut layers {
        *l = remap[l];
    }

    layers
}

fn compute_root_group_map(graph: &GraphDiagram) -> BTreeMap<String, String> {
    let parent_map: BTreeMap<&str, Option<&str>> = graph
        .groups
        .iter()
        .map(|g| (g.id.as_str(), g.parent.as_deref()))
        .collect();

    let mut out = BTreeMap::new();
    for g in &graph.groups {
        let mut cur = g.id.as_str();
        let mut steps = 0;
        while let Some(Some(p)) = parent_map.get(cur) {
            cur = p;
            steps += 1;
            if steps > 32 {
                break;
            }
        }
        out.insert(g.id.clone(), cur.to_string());
    }
    out
}

fn root_group_rank(
    ni: usize,
    nodes: &[Node],
    group_root: &BTreeMap<String, String>,
    group_order: &BTreeMap<String, usize>,
) -> usize {
    match nodes[ni].group.as_deref() {
        Some(g) => {
            let root = group_root.get(g).map(String::as_str).unwrap_or(g);
            *group_order.get(root).unwrap_or(&usize::MAX)
        }
        None => usize::MAX,
    }
}

fn update_positions(layer_nodes: &[Vec<usize>], pos_in_layer: &mut [usize]) {
    for l_vec in layer_nodes {
        for (pos, &ni) in l_vec.iter().enumerate() {
            pos_in_layer[ni] = pos;
        }
    }
}

fn sort_layer_by_barycenter(
    layer: &mut [usize],
    neighbors: &[Vec<usize>],
    pos_in_layer: &[usize],
    nodes: &[Node],
    group_root: &BTreeMap<String, String>,
    group_order: &BTreeMap<String, usize>,
) {
    // Compute node barycenters first.
    let mut node_bc: BTreeMap<usize, f64> = BTreeMap::new();
    let mut group_sums: BTreeMap<usize, (f64, usize)> = BTreeMap::new();

    for &ni in layer.iter() {
        let nbrs = &neighbors[ni];
        let bc = if nbrs.is_empty() {
            pos_in_layer[ni] as f64
        } else {
            let sum: f64 = nbrs.iter().map(|&nb| pos_in_layer[nb] as f64).sum();
            sum / nbrs.len() as f64
        };
        node_bc.insert(ni, bc);
        let gr = root_group_rank(ni, nodes, group_root, group_order);
        let entry = group_sums.entry(gr).or_insert((0.0, 0));
        entry.0 += bc;
        entry.1 += 1;
    }

    layer.sort_by(|&a, &b| {
        let ga = root_group_rank(a, nodes, group_root, group_order);
        let gb = root_group_rank(b, nodes, group_root, group_order);

        // If nodes are in different top-level groups, order groups by their average barycenter (keeping groups intact).
        if ga != gb && ga != usize::MAX && gb != usize::MAX {
            let (sa, ca) = group_sums[&ga];
            let (sb, cb) = group_sums[&gb];
            let avg_a = sa / ca.max(1) as f64;
            let avg_b = sb / cb.max(1) as f64;
            return avg_a
                .partial_cmp(&avg_b)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| ga.cmp(&gb));
        }

        let ba = node_bc[&a];
        let bb = node_bc[&b];
        ba.partial_cmp(&bb)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| ga.cmp(&gb))
            .then_with(|| a.cmp(&b))
    });
}

fn local_crossings(
    layer_idx: usize,
    layer_nodes: &[Vec<usize>],
    dag_in: &[Vec<usize>],
    dag_out: &[Vec<usize>],
    pos_in_layer: &[usize],
) -> usize {
    let mut total = 0usize;
    let cur = &layer_nodes[layer_idx];

    if layer_idx > 0 {
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        for &v in cur {
            for &u in &dag_in[v] {
                pairs.push((pos_in_layer[u], pos_in_layer[v]));
            }
        }
        total += count_inversions(&pairs);
    }
    if layer_idx + 1 < layer_nodes.len() {
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        for &u in cur {
            for &v in &dag_out[u] {
                pairs.push((pos_in_layer[u], pos_in_layer[v]));
            }
        }
        total += count_inversions(&pairs);
    }
    total
}

fn count_inversions(pairs: &[(usize, usize)]) -> usize {
    let mut c = 0;
    for i in 0..pairs.len() {
        for j in (i + 1)..pairs.len() {
            let (u1, v1) = pairs[i];
            let (u2, v2) = pairs[j];
            if (u1 < u2 && v1 > v2) || (u1 > u2 && v1 < v2) {
                c += 1;
            }
        }
    }
    c
}

fn compute_group_rects(
    graph: &GraphDiagram,
    node_index: &BTreeMap<&str, usize>,
    node_rects: &[Rect],
    config: &LayoutConfig,
) -> Vec<PositionedGroup> {
    if graph.groups.is_empty() {
        return Vec::new();
    }

    let parent_map: BTreeMap<&str, Option<&str>> = graph
        .groups
        .iter()
        .map(|g| (g.id.as_str(), g.parent.as_deref()))
        .collect();

    // Compute nesting depth for each group.
    let mut depths: Vec<usize> = Vec::with_capacity(graph.groups.len());
    for g in &graph.groups {
        let mut d = 0usize;
        let mut cur = g.parent.as_deref();
        while let Some(p) = cur {
            d += 1;
            if d > 32 {
                break;
            }
            cur = parent_map.get(p).copied().flatten();
        }
        depths.push(d);
    }

    // Compute rects bottom-up (deepest groups first).
    let mut order: Vec<usize> = (0..graph.groups.len()).collect();
    order.sort_by(|&a, &b| depths[b].cmp(&depths[a]).then_with(|| a.cmp(&b)));

    let mut group_rects: Vec<Option<Rect>> = vec![None; graph.groups.len()];
    let mut header_rects: Vec<Option<Rect>> = vec![None; graph.groups.len()];

    for gi in order {
        let g = &graph.groups[gi];
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;

        for member_id in &g.members {
            if let Some(&ni) = node_index.get(member_id.as_str()) {
                let r = node_rects[ni];
                min_x = min_x.min(r.x);
                min_y = min_y.min(r.y);
                max_x = max_x.max(r.right());
                max_y = max_y.max(r.bottom());
            }
        }

        // Also include direct child group rects.
        for (cj, child) in graph.groups.iter().enumerate() {
            if child.parent.as_deref() == Some(g.id.as_str()) {
                if let Some(cr) = group_rects[cj] {
                    min_x = min_x.min(cr.x);
                    min_y = min_y.min(cr.y);
                    max_x = max_x.max(cr.right());
                    max_y = max_y.max(cr.bottom());
                }
            }
        }

        if !min_x.is_finite() {
            continue;
        }

        let pad = config.group_padding;
        let title_m = measure_text(&g.title, config.font_size - 1.0, true);
        let min_w = (title_m.width + pad * 2.0 + 16.0).max(max_x - min_x + pad * 2.0);
        let gx = round1(min_x - pad);
        let gy = round1(min_y - pad - config.group_header_height);
        let gw = round1(min_w);
        let gh = round1((max_y - min_y) + pad * 2.0 + config.group_header_height);

        group_rects[gi] = Some(Rect::new(gx, gy, gw, gh));
        header_rects[gi] = Some(Rect::new(
            round1(gx + 12.0),
            round1(gy + 7.0),
            round1(title_m.width),
            round1(title_m.height),
        ));
    }

    let mut out = Vec::new();
    for (gi, g) in graph.groups.iter().enumerate() {
        if let (Some(rect), Some(header_rect)) = (group_rects[gi], header_rects[gi]) {
            out.push(PositionedGroup {
                group: g.clone(),
                rect,
                header_rect,
                depth: depths[gi],
            });
        }
    }
    // Render outermost groups first (ascending depth).
    out.sort_by_key(|pg| pg.depth);
    out
}

fn resolve_group_overlaps(
    graph: &GraphDiagram,
    node_index: &BTreeMap<&str, usize>,
    node_rects: &mut [Rect],
    positioned_groups: &mut Vec<PositionedGroup>,
    horizontal: bool,
    config: &LayoutConfig,
) {
    if positioned_groups.len() < 2 {
        return;
    }

    let gap = 24.0;
    for _pass in 0..8 {
        let mut moved = false;
        let len = positioned_groups.len();
        'outer: for i in 0..len {
            for j in (i + 1)..len {
                let gi = &positioned_groups[i];
                let gj = &positioned_groups[j];
                // Skip ancestor/descendant relationships.
                if is_group_ancestor(&gi.group.id, &gj.group.id, graph)
                    || is_group_ancestor(&gj.group.id, &gi.group.id, graph)
                {
                    continue;
                }
                if gi.rect.intersects(&gj.rect) {
                    let target_group_id = gj.group.id.clone();
                    let (dx, dy) = if horizontal {
                        (0.0, round1(gi.rect.bottom() + gap - gj.rect.y))
                    } else {
                        (round1(gi.rect.right() + gap - gj.rect.x), 0.0)
                    };
                    let affected = collect_group_descendant_nodes(&target_group_id, graph);
                    for nid in affected {
                        if let Some(&ni) = node_index.get(nid.as_str()) {
                            node_rects[ni].translate(dx, dy);
                        }
                    }
                    *positioned_groups = compute_group_rects(graph, node_index, node_rects, config);
                    moved = true;
                    break 'outer;
                }
            }
        }
        if !moved {
            break;
        }
    }
}

fn is_group_ancestor(ancestor: &str, descendant: &str, graph: &GraphDiagram) -> bool {
    let mut cur = Some(descendant);
    let mut steps = 0;
    while let Some(id) = cur {
        if id == ancestor {
            return true;
        }
        cur = graph
            .groups
            .iter()
            .find(|g| g.id == id)
            .and_then(|g| g.parent.as_deref());
        steps += 1;
        if steps > 32 {
            break;
        }
    }
    false
}

fn collect_group_descendant_nodes(group_id: &str, graph: &GraphDiagram) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for g in &graph.groups {
        if is_group_ancestor(group_id, &g.id, graph) {
            for m in &g.members {
                out.insert(m.clone());
            }
        }
    }
    out
}

fn route_edges(
    graph: &GraphDiagram,
    indexed_edges: &[(usize, usize, usize)],
    reversed_edges: &BTreeSet<usize>,
    node_rects: &[Rect],
    layers: &[usize],
    horizontal: bool,
    config: &LayoutConfig,
) -> Vec<PositionedEdge> {
    // Count outgoing and incoming edges per node for clean port distribution.
    let mut out_list: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut in_list: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for &(ei, u, v) in indexed_edges {
        if u != v {
            out_list.entry(u).or_default().push(ei);
            in_list.entry(v).or_default().push(ei);
        }
    }

    // Sort ports by opposite endpoint cross-coordinate to avoid local port crossings.
    for list in out_list.values_mut() {
        list.sort_by(|&a, &b| {
            let va = indexed_edges.iter().find(|x| x.0 == a).unwrap().2;
            let vb = indexed_edges.iter().find(|x| x.0 == b).unwrap().2;
            let ca = if horizontal {
                node_rects[va].center_y()
            } else {
                node_rects[va].center_x()
            };
            let cb = if horizontal {
                node_rects[vb].center_y()
            } else {
                node_rects[vb].center_x()
            };
            ca.partial_cmp(&cb)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.cmp(&b))
        });
    }
    for list in in_list.values_mut() {
        list.sort_by(|&a, &b| {
            let ua = indexed_edges.iter().find(|x| x.0 == a).unwrap().1;
            let ub = indexed_edges.iter().find(|x| x.0 == b).unwrap().1;
            let ca = if horizontal {
                node_rects[ua].center_y()
            } else {
                node_rects[ua].center_x()
            };
            let cb = if horizontal {
                node_rects[ub].center_y()
            } else {
                node_rects[ub].center_x()
            };
            ca.partial_cmp(&cb)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.cmp(&b))
        });
    }

    let mut placed_labels: Vec<Rect> = Vec::new();
    let mut routed: Vec<PositionedEdge> = Vec::with_capacity(indexed_edges.len());
    let mut margin_lane_idx = 0usize;

    let global_max_x = node_rects.iter().map(Rect::right).fold(0.0f64, f64::max);
    let global_max_y = node_rects.iter().map(Rect::bottom).fold(0.0f64, f64::max);

    for &(ei, u, v) in indexed_edges {
        let edge = &graph.edges[ei];
        let is_reversed = reversed_edges.contains(&ei);

        if u == v {
            let r = node_rects[u];
            let loop_w = 34.0;
            let y1 = round1(r.y + r.height * 0.30);
            let y2 = round1(r.y + r.height * 0.72);
            let x_out = round1(r.right() + loop_w);
            let pts = vec![
                Point::new(r.right(), y1),
                Point::new(x_out, y1),
                Point::new(x_out, y2),
                Point::new(r.right(), y2),
            ];
            let label_rect = edge.label.as_ref().map(|lbl| {
                let lm = measure_text(lbl, config.edge_font_size, false);
                let lr = Rect::new(
                    round1(x_out + 8.0),
                    round1((y1 + y2) * 0.5 - lm.height * 0.5 - 2.0),
                    round1(lm.width + 10.0),
                    round1(lm.height + 4.0),
                );
                placed_labels.push(lr);
                lr
            });
            routed.push(PositionedEdge {
                edge: edge.clone(),
                points: pts,
                label_rect,
                reversed: false,
                is_self_loop: true,
            });
            continue;
        }

        let ur = node_rects[u];
        let vr = node_rects[v];

        let out_pos = port_fraction(&out_list[&u], ei);
        let in_pos = port_fraction(&in_list[&v], ei);

        let same_layer = layers[u] == layers[v];
        let layer_diff = layers[v].abs_diff(layers[u]);

        let (start, end, points) = if !horizontal {
            // Vertical primary flow (TD / BT)
            let going_down = vr.center_y() >= ur.center_y();
            let sx = round1(ur.x + ur.width * out_pos);
            let ex = round1(vr.x + vr.width * in_pos);
            let sy = if same_layer || going_down {
                round1(ur.bottom())
            } else {
                round1(ur.y)
            };
            let ey = if same_layer {
                round1(vr.bottom())
            } else if going_down {
                round1(vr.y)
            } else {
                round1(vr.bottom())
            };
            let start = Point::new(sx, sy);
            let end = Point::new(ex, ey);

            if same_layer {
                // Route below the layer cleanly.
                let under_y = round1(ur.bottom().max(vr.bottom()) + 22.0);
                (
                    start,
                    end,
                    vec![start, Point::new(sx, under_y), Point::new(ex, under_y), end],
                )
            } else if layer_diff == 1 && !is_reversed {
                let offset = ((out_pos - 0.5) * 14.0).round();
                let mid_y = round1((sy + ey) * 0.5 + offset);
                let candidate = if (sx - ex).abs() < 2.0 {
                    vec![start, end]
                } else {
                    vec![start, Point::new(sx, mid_y), Point::new(ex, mid_y), end]
                };
                if polyline_hits_any_other(&candidate, u, v, node_rects) {
                    let channel_x = find_clear_vertical_channel(
                        sx,
                        ex,
                        sy.min(ey),
                        sy.max(ey),
                        u,
                        v,
                        node_rects,
                        global_max_x,
                        &mut margin_lane_idx,
                    );
                    let exit_y = if going_down { sy + 16.0 } else { sy - 16.0 };
                    let entry_y = if going_down { ey - 16.0 } else { ey + 16.0 };
                    (
                        start,
                        end,
                        vec![
                            start,
                            Point::new(sx, round1(exit_y)),
                            Point::new(channel_x, round1(exit_y)),
                            Point::new(channel_x, round1(entry_y)),
                            Point::new(ex, round1(entry_y)),
                            end,
                        ],
                    )
                } else {
                    (start, end, candidate)
                }
            } else {
                // Multi-layer skip edge or back-edge: route through a guaranteed obstacle-free vertical channel!
                let direct_mid = round1((sy + ey) * 0.5);
                let simple = if (sx - ex).abs() < 2.0 {
                    vec![start, end]
                } else {
                    vec![
                        start,
                        Point::new(sx, direct_mid),
                        Point::new(ex, direct_mid),
                        end,
                    ]
                };
                if !is_reversed && !polyline_hits_any_other(&simple, u, v, node_rects) {
                    (start, end, simple)
                } else {
                    let channel_x = find_clear_vertical_channel(
                        sx,
                        ex,
                        sy.min(ey),
                        sy.max(ey),
                        u,
                        v,
                        node_rects,
                        global_max_x,
                        &mut margin_lane_idx,
                    );
                    let exit_y = if going_down { sy + 16.0 } else { sy - 16.0 };
                    let entry_y = if going_down { ey - 16.0 } else { ey + 16.0 };
                    (
                        start,
                        end,
                        vec![
                            start,
                            Point::new(sx, round1(exit_y)),
                            Point::new(channel_x, round1(exit_y)),
                            Point::new(channel_x, round1(entry_y)),
                            Point::new(ex, round1(entry_y)),
                            end,
                        ],
                    )
                }
            }
        } else {
            // Horizontal primary flow (LR / RL)
            let going_right = vr.center_x() >= ur.center_x();
            let sy = round1(ur.y + ur.height * out_pos);
            let ey = round1(vr.y + vr.height * in_pos);
            let sx = if same_layer || going_right {
                round1(ur.right())
            } else {
                round1(ur.x)
            };
            let ex = if same_layer {
                round1(vr.right())
            } else if going_right {
                round1(vr.x)
            } else {
                round1(vr.right())
            };
            let start = Point::new(sx, sy);
            let end = Point::new(ex, ey);

            if same_layer {
                let right_x = round1(ur.right().max(vr.right()) + 22.0);
                (
                    start,
                    end,
                    vec![start, Point::new(right_x, sy), Point::new(right_x, ey), end],
                )
            } else if layer_diff == 1 && !is_reversed {
                let offset = ((out_pos - 0.5) * 14.0).round();
                let mid_x = round1((sx + ex) * 0.5 + offset);
                let candidate = if (sy - ey).abs() < 2.0 {
                    vec![start, end]
                } else {
                    vec![start, Point::new(mid_x, sy), Point::new(mid_x, ey), end]
                };
                if polyline_hits_any_other(&candidate, u, v, node_rects) {
                    let channel_y = find_clear_horizontal_channel(
                        sy,
                        ey,
                        sx.min(ex),
                        sx.max(ex),
                        u,
                        v,
                        node_rects,
                        global_max_y,
                        &mut margin_lane_idx,
                    );
                    let exit_x = if going_right { sx + 16.0 } else { sx - 16.0 };
                    let entry_x = if going_right { ex - 16.0 } else { ex + 16.0 };
                    (
                        start,
                        end,
                        vec![
                            start,
                            Point::new(round1(exit_x), sy),
                            Point::new(round1(exit_x), channel_y),
                            Point::new(round1(entry_x), channel_y),
                            Point::new(round1(entry_x), ey),
                            end,
                        ],
                    )
                } else {
                    (start, end, candidate)
                }
            } else {
                let direct_mid = round1((sx + ex) * 0.5);
                let simple = if (sy - ey).abs() < 2.0 {
                    vec![start, end]
                } else {
                    vec![
                        start,
                        Point::new(direct_mid, sy),
                        Point::new(direct_mid, ey),
                        end,
                    ]
                };
                if !is_reversed && !polyline_hits_any_other(&simple, u, v, node_rects) {
                    (start, end, simple)
                } else {
                    let channel_y = find_clear_horizontal_channel(
                        sy,
                        ey,
                        sx.min(ex),
                        sx.max(ex),
                        u,
                        v,
                        node_rects,
                        global_max_y,
                        &mut margin_lane_idx,
                    );
                    let exit_x = if going_right { sx + 16.0 } else { sx - 16.0 };
                    let entry_x = if going_right { ex - 16.0 } else { ex + 16.0 };
                    (
                        start,
                        end,
                        vec![
                            start,
                            Point::new(round1(exit_x), sy),
                            Point::new(round1(exit_x), channel_y),
                            Point::new(round1(entry_x), channel_y),
                            Point::new(round1(entry_x), ey),
                            end,
                        ],
                    )
                }
            }
        };

        let _ = (start, end);
        let label_rect = edge.label.as_ref().map(|lbl| {
            let lm = measure_text(lbl, config.edge_font_size, false);
            let lw = round1(lm.width + 12.0);
            let lh = round1(lm.height + 6.0);
            let anchor = pick_label_anchor(&points);
            let mut candidate = Rect::new(
                round1(anchor.x - lw * 0.5),
                round1(anchor.y - lh * 0.5),
                lw,
                lh,
            );
            // Nudge away from any node rect or previously placed label.
            for attempt in 0..8 {
                let hits_node = node_rects.iter().any(|nr| candidate.intersects(nr));
                let hits_label = placed_labels.iter().any(|pl| candidate.intersects(pl));
                if !hits_node && !hits_label {
                    break;
                }
                let dir = if attempt % 2 == 0 { 1.0 } else { -1.0 };
                let step = ((attempt / 2 + 1) as f64) * (lh + 4.0) * dir;
                if horizontal {
                    candidate.y = round1(anchor.y - lh * 0.5 + step);
                } else {
                    candidate.x = round1(anchor.x - lw * 0.5 + step * 1.4);
                }
            }
            placed_labels.push(candidate);
            candidate
        });

        routed.push(PositionedEdge {
            edge: edge.clone(),
            points,
            label_rect,
            reversed: is_reversed,
            is_self_loop: false,
        });
    }

    routed
}

fn port_fraction(list: &[usize], edge_idx: usize) -> f64 {
    let count = list.len();
    if count <= 1 {
        return 0.5;
    }
    let pos = list.iter().position(|&e| e == edge_idx).unwrap_or(0);
    let span = 0.64; // distribute within [0.18, 0.82]
    0.18 + span * (pos as f64 / (count - 1) as f64)
}

fn polyline_hits_any_other(pts: &[Point], u: usize, v: usize, rects: &[Rect]) -> bool {
    for seg in pts.windows(2) {
        for (i, r) in rects.iter().enumerate() {
            if i == u || i == v {
                continue;
            }
            if segment_intersects_rect(seg[0], seg[1], r) {
                return true;
            }
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn find_clear_vertical_channel(
    sx: f64,
    ex: f64,
    y_min: f64,
    y_max: f64,
    u: usize,
    v: usize,
    rects: &[Rect],
    global_max_x: f64,
    margin_lane_idx: &mut usize,
) -> f64 {
    let mid = (sx + ex) * 0.5;
    // Candidate X channels: midpoint, offsets around midpoint, midpoints between adjacent nodes, and outer right margin.
    let mut candidates = vec![mid, sx, ex];
    let mut xs: Vec<f64> = rects
        .iter()
        .flat_map(|r| [r.x - 16.0, r.right() + 16.0])
        .collect();
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    candidates.extend(xs);
    candidates.sort_by(|a, b| {
        (a - mid)
            .abs()
            .partial_cmp(&(b - mid).abs())
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    for cand_x in candidates {
        let a = Point::new(cand_x, y_min + 2.0);
        let b = Point::new(cand_x, y_max - 2.0);
        let blocked = rects
            .iter()
            .enumerate()
            .any(|(i, r)| i != u && i != v && segment_intersects_rect(a, b, &r.expand(6.0)));
        if !blocked {
            return round1(cand_x);
        }
    }

    *margin_lane_idx += 1;
    round1(global_max_x + 24.0 + (*margin_lane_idx as f64) * 16.0)
}

#[allow(clippy::too_many_arguments)]
fn find_clear_horizontal_channel(
    sy: f64,
    ey: f64,
    x_min: f64,
    x_max: f64,
    u: usize,
    v: usize,
    rects: &[Rect],
    global_max_y: f64,
    margin_lane_idx: &mut usize,
) -> f64 {
    let mid = (sy + ey) * 0.5;
    let mut candidates = vec![mid, sy, ey];
    let mut ys: Vec<f64> = rects
        .iter()
        .flat_map(|r| [r.y - 16.0, r.bottom() + 16.0])
        .collect();
    ys.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    candidates.extend(ys);
    candidates.sort_by(|a, b| {
        (a - mid)
            .abs()
            .partial_cmp(&(b - mid).abs())
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    for cand_y in candidates {
        let a = Point::new(x_min + 2.0, cand_y);
        let b = Point::new(x_max - 2.0, cand_y);
        let blocked = rects
            .iter()
            .enumerate()
            .any(|(i, r)| i != u && i != v && segment_intersects_rect(a, b, &r.expand(6.0)));
        if !blocked {
            return round1(cand_y);
        }
    }

    *margin_lane_idx += 1;
    round1(global_max_y + 24.0 + (*margin_lane_idx as f64) * 16.0)
}

fn pick_label_anchor(pts: &[Point]) -> Point {
    if pts.len() < 2 {
        return pts.first().copied().unwrap_or_default();
    }
    // Prefer middle segment if >= 3 segments, else longest segment.
    if pts.len() == 4 {
        let a = pts[1];
        let b = pts[2];
        let seg_len = ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt();
        if seg_len >= 28.0 {
            return Point::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5);
        }
    }
    let mut best_mid = Point::new((pts[0].x + pts[1].x) * 0.5, (pts[0].y + pts[1].y) * 0.5);
    let mut best_len = -1.0f64;
    for seg in pts.windows(2) {
        let len = ((seg[1].x - seg[0].x).powi(2) + (seg[1].y - seg[0].y).powi(2)).sqrt();
        if len > best_len {
            best_len = len;
            best_mid = Point::new((seg[0].x + seg[1].x) * 0.5, (seg[0].y + seg[1].y) * 0.5);
        }
    }
    best_mid
}

fn count_geometric_crossings(edges: &[PositionedEdge]) -> usize {
    let mut crossings = 0usize;
    for i in 0..edges.len() {
        for j in (i + 1)..edges.len() {
            let e1 = &edges[i];
            let e2 = &edges[j];
            if e1.edge.from == e2.edge.from
                || e1.edge.from == e2.edge.to
                || e1.edge.to == e2.edge.from
                || e1.edge.to == e2.edge.to
            {
                // Still count true interior crossings of non-incident segments below.
            }
            let mut crossed = false;
            'seg: for s1 in e1.points.windows(2) {
                for s2 in e2.points.windows(2) {
                    if segments_cross(s1[0], s1[1], s2[0], s2[1]) {
                        crossed = true;
                        break 'seg;
                    }
                }
            }
            if crossed {
                crossings += 1;
            }
        }
    }
    crossings
}
