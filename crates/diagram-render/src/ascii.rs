use diagram_core::layout::LayoutResult;
use diagram_core::metrics::{char_display_cols, line_display_cols};
use diagram_core::{ArrowKind, DiagramKind, EdgeStyle, NodeShape};
use std::collections::BTreeMap;

/// Render a laid-out diagram as crisp Unicode Box-Drawing ASCII for terminals, PRs, and Markdown.
pub fn render_ascii(layout: &LayoutResult) -> String {
    match layout.kind {
        DiagramKind::Sequence => render_sequence_ascii(layout),
        DiagramKind::Flowchart | DiagramKind::Architecture | DiagramKind::Er => {
            render_graph_ascii(layout)
        }
    }
}

struct CharGrid {
    width: usize,
    height: usize,
    cells: Vec<Vec<char>>,
}

impl CharGrid {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            cells: vec![vec![' '; width]; height],
        }
    }

    fn set(&mut self, x: usize, y: usize, ch: char) {
        if y < self.height && x < self.width {
            self.cells[y][x] = ch;
        }
    }

    fn get(&self, x: usize, y: usize) -> char {
        if y < self.height && x < self.width {
            self.cells[y][x]
        } else {
            ' '
        }
    }

    /// Write a string honoring CJK double-width terminal display columns.
    fn write_str(&mut self, start_x: usize, y: usize, text: &str) {
        if y >= self.height {
            return;
        }
        let mut x = start_x;
        for ch in text.chars() {
            let w = char_display_cols(ch);
            if w == 0 || x >= self.width {
                continue;
            }
            if w == 2 && x + 1 < self.width {
                self.cells[y][x] = ch;
                // Mark trailing half of wide character with NUL sentinel so rendering doesn't double-pad.
                self.cells[y][x + 1] = '\0';
                x += 2;
            } else {
                self.cells[y][x] = ch;
                x += 1;
            }
        }
    }

    fn draw_box(&mut self, x: usize, y: usize, w: usize, h: usize, rounded: bool) {
        if w < 2 || h < 2 {
            return;
        }
        let (tl, tr, bl, br) = if rounded {
            ('╭', '╮', '╰', '╯')
        } else {
            ('┌', '┐', '└', '┘')
        };
        self.set(x, y, tl);
        self.set(x + w - 1, y, tr);
        self.set(x, y + h - 1, bl);
        self.set(x + w - 1, y + h - 1, br);
        for cx in (x + 1)..(x + w - 1) {
            self.set(cx, y, '─');
            self.set(cx, y + h - 1, '─');
        }
        for cy in (y + 1)..(y + h - 1) {
            self.set(x, cy, '│');
            self.set(x + w - 1, cy, '│');
        }
    }

    fn draw_hline(&mut self, x1: usize, x2: usize, y: usize, ch: char) {
        let (lo, hi) = if x1 <= x2 { (x1, x2) } else { (x2, x1) };
        for x in lo..=hi {
            if self.get(x, y) == ' ' || self.get(x, y) == '│' {
                let c = if self.get(x, y) == '│' { '┼' } else { ch };
                self.set(x, y, c);
            }
        }
    }

    fn draw_vline(&mut self, x: usize, y1: usize, y2: usize, ch: char) {
        let (lo, hi) = if y1 <= y2 { (y1, y2) } else { (y2, y1) };
        for y in lo..=hi {
            let cur = self.get(x, y);
            if cur == ' ' {
                self.set(x, y, ch);
            } else if cur == '─' || cur == '┄' {
                self.set(x, y, '┼');
            }
        }
    }

    fn render(&self) -> String {
        let mut lines: Vec<String> = Vec::with_capacity(self.height);
        for row in &self.cells {
            let mut s = String::with_capacity(row.len());
            for &ch in row {
                if ch != '\0' {
                    s.push(ch);
                }
            }
            lines.push(s.trim_end().to_string());
        }
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        while lines.first().is_some_and(String::is_empty) {
            lines.remove(0);
        }
        lines.join("\n")
    }
}

fn render_graph_ascii(layout: &LayoutResult) -> String {
    if layout.nodes.is_empty() {
        return layout.title.clone().unwrap_or_default();
    }

    // Group nodes by layer in deterministic order.
    let mut by_layer: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (idx, pn) in layout.nodes.iter().enumerate() {
        by_layer.entry(pn.layer).or_default().push(idx);
    }
    for list in by_layer.values_mut() {
        list.sort_by_key(|&i| layout.nodes[i].order);
    }

    // Compute box lines & terminal dimensions for each node.
    let mut node_lines: Vec<Vec<String>> = Vec::with_capacity(layout.nodes.len());
    let mut node_dims: Vec<(usize, usize)> = Vec::with_capacity(layout.nodes.len());

    for pn in &layout.nodes {
        let mut lines = Vec::new();
        if pn.node.shape == NodeShape::Entity {
            lines.push(pn.node.label.clone());
            lines.push("──DIV──".to_string());
            if pn.node.attributes.is_empty() {
                lines.push("(no columns)".to_string());
            } else {
                for attr in &pn.node.attributes {
                    let key_s = attr
                        .key
                        .as_deref()
                        .map(|k| format!(" [{k}]"))
                        .unwrap_or_default();
                    lines.push(format!("{} {}{}", attr.attr_type, attr.name, key_s));
                }
            }
        } else {
            if pn.node.badge != diagram_core::IconBadge::None {
                lines.push(format!("[{}]", pn.node.badge.label()));
            }
            for l in pn.node.label.split('\n') {
                lines.push(l.to_string());
            }
            if let Some(ref sub) = pn.node.subtitle {
                lines.push(sub.clone());
            }
        }
        let max_cols = lines
            .iter()
            .filter(|l| l.as_str() != "──DIV──")
            .map(|l| line_display_cols(l))
            .max()
            .unwrap_or(4);
        let box_w = (max_cols + 4).max(10);
        let box_h = lines.len() + 2;
        node_lines.push(lines);
        node_dims.push((box_w, box_h));
    }

    let h_gap = 4usize;
    let v_gap = 3usize;
    let mut layer_widths: Vec<usize> = Vec::new();
    let mut layer_heights: Vec<usize> = Vec::new();
    let ordered_layers: Vec<Vec<usize>> = by_layer.into_values().collect();

    for l_nodes in &ordered_layers {
        let tw: usize = l_nodes.iter().map(|&i| node_dims[i].0).sum::<usize>()
            + l_nodes.len().saturating_sub(1) * h_gap;
        let th: usize = l_nodes.iter().map(|&i| node_dims[i].1).max().unwrap_or(3);
        layer_widths.push(tw);
        layer_heights.push(th);
    }

    let title_cols = layout.title.as_deref().map(line_display_cols).unwrap_or(0);
    let max_w = layer_widths
        .iter()
        .copied()
        .max()
        .unwrap_or(20)
        .max(title_cols + 4)
        + 6;
    let title_h = if layout.title.is_some() { 2 } else { 0 };
    let total_h: usize = title_h
        + layer_heights.iter().sum::<usize>()
        + ordered_layers.len().saturating_sub(1) * v_gap
        + 4;

    let mut grid = CharGrid::new(max_w + 8, total_h + 2);

    if let Some(ref title) = layout.title {
        let tx = max_w.saturating_sub(title_cols) / 2;
        grid.write_str(tx, 0, title);
    }

    // Place node boxes and record (x, y, w, h)
    let mut box_pos: Vec<(usize, usize, usize, usize)> = vec![(0, 0, 0, 0); layout.nodes.len()];
    let mut y_cursor = title_h + 1;

    for (li, l_nodes) in ordered_layers.iter().enumerate() {
        let lw = layer_widths[li];
        let mut x_cursor = (max_w.saturating_sub(lw)) / 2;
        for &ni in l_nodes {
            let (bw, bh) = node_dims[ni];
            let rounded = matches!(
                layout.nodes[ni].node.shape,
                NodeShape::Rounded | NodeShape::Stadium | NodeShape::Circle
            );
            grid.draw_box(x_cursor, y_cursor, bw, bh, rounded);
            if layout.nodes[ni].node.shape == NodeShape::Diamond {
                grid.set(x_cursor, y_cursor, '◇');
                grid.set(x_cursor + bw - 1, y_cursor, '◇');
            }
            for (row_idx, text) in node_lines[ni].iter().enumerate() {
                let ry = y_cursor + 1 + row_idx;
                if text == "──DIV──" {
                    grid.set(x_cursor, ry, '├');
                    grid.set(x_cursor + bw - 1, ry, '┤');
                    for cx in (x_cursor + 1)..(x_cursor + bw - 1) {
                        grid.set(cx, ry, '─');
                    }
                } else {
                    let cols = line_display_cols(text);
                    let pad = (bw - 2).saturating_sub(cols) / 2;
                    grid.write_str(x_cursor + 1 + pad, ry, text);
                }
            }
            box_pos[ni] = (x_cursor, y_cursor, bw, bh);
            x_cursor += bw + h_gap;
        }
        y_cursor += layer_heights[li] + v_gap;
    }

    let id_to_idx: BTreeMap<&str, usize> = layout
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.node.id.as_str(), i))
        .collect();

    // Draw connectors between adjacent layers in the grid, and append summary lines for complex/labeled edges.
    let mut edge_legend: Vec<String> = Vec::new();
    for pe in &layout.edges {
        let (Some(&u), Some(&v)) = (
            id_to_idx.get(pe.edge.from.as_str()),
            id_to_idx.get(pe.edge.to.as_str()),
        ) else {
            continue;
        };
        let (ux, uy, uw, uh) = box_pos[u];
        let (vx, vy, vw, _vh) = box_pos[v];
        let u_cx = ux + uw / 2;
        let v_cx = vx + vw / 2;

        let line_ch_h = match pe.edge.style {
            EdgeStyle::Dashed => '┄',
            EdgeStyle::Thick => '═',
            EdgeStyle::Solid => '─',
        };
        let line_ch_v = match pe.edge.style {
            EdgeStyle::Dashed => '┆',
            EdgeStyle::Thick => '║',
            EdgeStyle::Solid => '│',
        };

        if vy > uy + uh && vy <= uy + uh + v_gap + 2 {
            let start_y = uy + uh;
            let end_y = vy - 1;
            let mid_y = (start_y + end_y) / 2;
            grid.draw_vline(u_cx, start_y, mid_y, line_ch_v);
            if u_cx != v_cx {
                grid.draw_hline(u_cx, v_cx, mid_y, line_ch_h);
            }
            grid.draw_vline(v_cx, mid_y, end_y, line_ch_v);
            if pe.edge.arrow != ArrowKind::Open {
                grid.set(v_cx, end_y, '▼');
            }
        }

        if let Some(ref lbl) = pe.edge.label {
            let arrow_txt = match pe.edge.style {
                EdgeStyle::Dashed => "-.->",
                EdgeStyle::Thick => "==>",
                EdgeStyle::Solid => "-->",
            };
            edge_legend.push(format!(
                "  {} {} {} : {}",
                pe.edge.from,
                arrow_txt,
                pe.edge.to,
                lbl.replace('\n', " ")
            ));
        }
    }

    let mut out = grid.render();
    if !edge_legend.is_empty() {
        out.push_str("\n\nEdges:\n");
        out.push_str(&edge_legend.join("\n"));
    }
    out
}

fn render_sequence_ascii(layout: &LayoutResult) -> String {
    if layout.participants.is_empty() {
        return layout.title.clone().unwrap_or_default();
    }

    let p_count = layout.participants.len();
    let p_idx: BTreeMap<&str, usize> = layout
        .participants
        .iter()
        .enumerate()
        .map(|(i, p)| (p.participant.id.as_str(), i))
        .collect();

    // Compute box widths and lane center X columns.
    let box_ws: Vec<usize> = layout
        .participants
        .iter()
        .map(|p| (line_display_cols(&p.participant.label) + 4).max(10))
        .collect();

    let mut gaps = vec![18usize; p_count.saturating_sub(1)];
    for i in 0..p_count.saturating_sub(1) {
        gaps[i] = gaps[i].max((box_ws[i] + box_ws[i + 1]) / 2 + 4);
    }
    for pm in &layout.messages {
        if let (Some(&fi), Some(&ti)) = (
            p_idx.get(pm.message.from.as_str()),
            p_idx.get(pm.message.to.as_str()),
        ) {
            let cols = line_display_cols(&pm.message.label.replace('\n', " "));
            if fi != ti {
                let lo = fi.min(ti);
                let hi = fi.max(ti);
                let per = (cols + 6).div_ceil(hi - lo);
                for g in &mut gaps[lo..hi] {
                    *g = (*g).max(per);
                }
            }
        }
    }

    let mut lane_x = vec![0usize; p_count];
    lane_x[0] = box_ws[0] / 2 + 2;
    for i in 1..p_count {
        lane_x[i] = lane_x[i - 1] + gaps[i - 1];
    }

    let total_w = lane_x[p_count - 1] + box_ws[p_count - 1] / 2 + 26;
    let title_h = if layout.title.is_some() { 2 } else { 0 };
    let msg_rows = layout.messages.len() * 3 + layout.notes.len() * 3 + 6;
    let total_h = title_h + 3 + msg_rows + 4;

    let mut grid = CharGrid::new(total_w, total_h);

    if let Some(ref title) = layout.title {
        grid.write_str(2, 0, title);
    }

    let header_y = title_h;
    for (i, pp) in layout.participants.iter().enumerate() {
        let bw = box_ws[i];
        let bx = lane_x[i].saturating_sub(bw / 2);
        grid.draw_box(bx, header_y, bw, 3, true);
        let cols = line_display_cols(&pp.participant.label);
        let pad = (bw - 2).saturating_sub(cols) / 2;
        grid.write_str(bx + 1 + pad, header_y + 1, &pp.participant.label);
    }

    let mut y = header_y + 3;
    let lifeline_start = y;

    // Draw lifelines first, then messages over them.
    let est_bottom = lifeline_start + layout.messages.len() * 3;
    for &lx in &lane_x {
        grid.draw_vline(lx, lifeline_start, est_bottom.saturating_sub(1), '│');
    }

    for pm in &layout.messages {
        let (Some(&fi), Some(&ti)) = (
            p_idx.get(pm.message.from.as_str()),
            p_idx.get(pm.message.to.as_str()),
        ) else {
            continue;
        };
        let label = pm.message.label.replace('\n', " ");
        let ch = if pm.message.style == EdgeStyle::Dashed {
            '┄'
        } else {
            '─'
        };
        if fi == ti {
            let lx = lane_x[fi];
            grid.write_str(lx + 1, y, &format!("──┐ {label}"));
            grid.write_str(lx + 1, y + 1, "◄─┘");
            y += 3;
        } else {
            let fx = lane_x[fi];
            let tx = lane_x[ti];
            let (lo, hi) = if fx < tx { (fx, tx) } else { (tx, fx) };
            let lcols = line_display_cols(&label);
            let mid = (lo + hi) / 2;
            let lstart = mid.saturating_sub(lcols / 2).max(lo + 1);
            grid.write_str(lstart, y, &label);
            for cx in (lo + 1)..hi {
                grid.set(cx, y + 1, ch);
            }
            if fx < tx {
                grid.set(hi - 1, y + 1, '►');
            } else {
                grid.set(lo + 1, y + 1, '◄');
            }
            y += 3;
        }
    }

    grid.render()
}
