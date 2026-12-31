use crate::theme::{Theme, ThemeName};
use diagram_core::layout::{
    LayoutResult, Point, PositionedBlock, PositionedEdge, PositionedGroup, PositionedMessage,
    PositionedNode, PositionedNote, PositionedParticipant, Rect,
};
use diagram_core::{ArrowKind, DiagramKind, EdgeStyle, IconBadge, NodeShape, ParticipantKind};
use std::fmt::Write;

#[derive(Debug, Clone)]
pub struct SvgOptions {
    pub theme: ThemeName,
    pub show_grid: bool,
}

impl Default for SvgOptions {
    fn default() -> Self {
        Self {
            theme: ThemeName::Editorial,
            show_grid: false,
        }
    }
}

/// Render a laid-out diagram to clean, deterministic, publication-grade SVG.
pub fn render_svg(layout: &LayoutResult, options: &SvgOptions) -> String {
    let theme = Theme::from_name(options.theme);
    let mut svg = String::with_capacity(8192);

    let w = fmt_f(layout.width);
    let h = fmt_f(layout.height);

    let _ = writeln!(
        svg,
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" font-family="{ff}">"#,
        ff = xml_escape(theme.font_family)
    );

    // Definitions: markers & optional subtle background grid pattern.
    svg.push_str("  <defs>\n");
    write_markers(&mut svg, &theme);
    if options.show_grid {
        if let Some(dot) = theme.grid_dot {
            let _ = writeln!(
                svg,
                r#"    <pattern id="dc-grid" width="20" height="20" patternUnits="userSpaceOnUse"><circle cx="1" cy="1" r="1" fill="{dot}"/></pattern>"#
            );
        }
    }
    svg.push_str("  </defs>\n");

    // Background
    let _ = writeln!(
        svg,
        r#"  <rect width="{w}" height="{h}" fill="{bg}" rx="8"/>"#,
        bg = theme.background
    );
    if options.show_grid && theme.grid_dot.is_some() {
        let _ = writeln!(
            svg,
            r#"  <rect width="{w}" height="{h}" fill="url(#dc-grid)" rx="8"/>"#
        );
    }

    // Optional Title
    if let (Some(title), Some(tr)) = (&layout.title, &layout.title_rect) {
        let _ = writeln!(
            svg,
            r#"  <text x="{x}" y="{y}" text-anchor="middle" font-size="18" font-weight="700" fill="{c}">{t}</text>"#,
            x = fmt_f(tr.center_x()),
            y = fmt_f(tr.y + 18.0),
            c = theme.title_color,
            t = xml_escape(title)
        );
    }

    if layout.kind == DiagramKind::Sequence {
        render_sequence_svg(&mut svg, layout, &theme);
    } else {
        render_graph_svg(&mut svg, layout, &theme);
    }

    svg.push_str("</svg>\n");
    svg
}

fn write_markers(svg: &mut String, theme: &Theme) {
    let stroke = theme.edge_stroke;
    let _ = writeln!(
        svg,
        r#"    <marker id="dc-arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M 0 1.5 L 9.5 5 L 0 8.5 z" fill="{stroke}"/></marker>"#
    );
    let _ = writeln!(
        svg,
        r#"    <marker id="dc-async" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="8" markerHeight="8" orient="auto-start-reverse"><path d="M 1 1.5 L 9 5 L 1 8.5" fill="none" stroke="{stroke}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></marker>"#
    );
    let _ = writeln!(
        svg,
        r#"    <marker id="dc-cross" viewBox="0 0 10 10" refX="5" refY="5" markerWidth="8" markerHeight="8" orient="auto"><path d="M 2 2 L 8 8 M 8 2 L 2 8" fill="none" stroke="{stroke}" stroke-width="1.8" stroke-linecap="round"/></marker>"#
    );
}

fn render_graph_svg(svg: &mut String, layout: &LayoutResult, theme: &Theme) {
    // 1. Groups / subgraphs (outermost first)
    if !layout.groups.is_empty() {
        svg.push_str("  <g class=\"dc-groups\">\n");
        for pg in &layout.groups {
            render_group(svg, pg, theme);
        }
        svg.push_str("  </g>\n");
    }

    // 2. Edges
    if !layout.edges.is_empty() {
        svg.push_str("  <g class=\"dc-edges\">\n");
        for pe in &layout.edges {
            render_edge(svg, pe, theme);
        }
        svg.push_str("  </g>\n");
    }

    // 3. Nodes
    if !layout.nodes.is_empty() {
        svg.push_str("  <g class=\"dc-nodes\">\n");
        for pn in &layout.nodes {
            render_node(svg, pn, layout, theme);
        }
        svg.push_str("  </g>\n");
    }

    // 4. Edge labels on top so they are always crisp and legible
    let has_labels = layout.edges.iter().any(|e| e.label_rect.is_some());
    if has_labels {
        svg.push_str("  <g class=\"dc-edge-labels\">\n");
        for pe in &layout.edges {
            if let (Some(lbl), Some(lr)) = (&pe.edge.label, &pe.label_rect) {
                render_label_pill(svg, lbl, lr, 12.0, theme);
            }
        }
        svg.push_str("  </g>\n");
    }
}

fn render_group(svg: &mut String, pg: &PositionedGroup, theme: &Theme) {
    let r = pg.rect;
    let fill = pg.group.color.as_deref().unwrap_or(theme.group_fill);
    let _ = writeln!(
        svg,
        r#"    <g data-group-id="{id}">"#,
        id = xml_escape(&pg.group.id)
    );
    let _ = writeln!(
        svg,
        r#"      <rect x="{x}" y="{y}" width="{w}" height="{h}" rx="10" fill="{fill}" stroke="{stroke}" stroke-width="1.3" stroke-dasharray="5 4"/>"#,
        x = fmt_f(r.x),
        y = fmt_f(r.y),
        w = fmt_f(r.width),
        h = fmt_f(r.height),
        stroke = theme.group_stroke
    );
    let _ = writeln!(
        svg,
        r#"      <text x="{tx}" y="{ty}" font-size="12" font-weight="700" letter-spacing="0.4" fill="{tc}">{title}</text>"#,
        tx = fmt_f(pg.header_rect.x),
        ty = fmt_f(pg.header_rect.y + 13.0),
        tc = theme.group_title,
        title = xml_escape(&pg.group.title)
    );
    svg.push_str("    </g>\n");
}

fn render_edge(svg: &mut String, pe: &PositionedEdge, theme: &Theme) {
    if pe.points.len() < 2 {
        return;
    }
    let d = rounded_polyline_path(&pe.points, 8.0);
    let stroke_w = match pe.edge.style {
        EdgeStyle::Thick => "2.8",
        EdgeStyle::Solid | EdgeStyle::Dashed => "1.6",
    };
    let dash = match pe.edge.style {
        EdgeStyle::Dashed => r#" stroke-dasharray="6 4""#,
        _ => "",
    };
    let markers = match pe.edge.arrow {
        ArrowKind::Arrow => r#" marker-end="url(#dc-arrow)""#,
        ArrowKind::Bidirectional => r#" marker-start="url(#dc-arrow)" marker-end="url(#dc-arrow)""#,
        ArrowKind::Cross => r#" marker-end="url(#dc-cross)""#,
        ArrowKind::Async => r#" marker-end="url(#dc-async)""#,
        ArrowKind::Open => "",
    };

    let _ = writeln!(
        svg,
        r#"    <path data-edge-id="{id}" d="{d}" fill="none" stroke="{stroke}" stroke-width="{stroke_w}" stroke-linecap="round" stroke-linejoin="round"{dash}{markers}/>"#,
        id = xml_escape(&pe.edge.id),
        stroke = theme.edge_stroke
    );

    // ER cardinality annotations near endpoints
    if let Some(ref fc) = pe.edge.from_cardinality {
        let p0 = pe.points[0];
        let p1 = pe.points[1];
        let (cx, cy) = nudge_along(p0, p1, 16.0);
        let _ = writeln!(
            svg,
            r#"    <text x="{x}" y="{y}" text-anchor="middle" font-size="11" font-weight="600" fill="{c}">{t}</text>"#,
            x = fmt_f(cx),
            y = fmt_f(cy - 4.0),
            c = theme.edge_label_text,
            t = xml_escape(fc)
        );
    }
    if let Some(ref tc) = pe.edge.to_cardinality {
        let n = pe.points.len();
        let p0 = pe.points[n - 1];
        let p1 = pe.points[n - 2];
        let (cx, cy) = nudge_along(p0, p1, 16.0);
        let _ = writeln!(
            svg,
            r#"    <text x="{x}" y="{y}" text-anchor="middle" font-size="11" font-weight="600" fill="{c}">{t}</text>"#,
            x = fmt_f(cx),
            y = fmt_f(cy - 4.0),
            c = theme.edge_label_text,
            t = xml_escape(tc)
        );
    }
}

fn render_node(svg: &mut String, pn: &PositionedNode, layout: &LayoutResult, theme: &Theme) {
    let r = pn.rect;
    let cls = pn
        .node
        .class_name
        .as_deref()
        .and_then(|c| layout.classes.get(c));

    let fill = cls
        .and_then(|c| c.fill.as_deref())
        .unwrap_or(theme.node_fill);
    let stroke = cls
        .and_then(|c| c.stroke.as_deref())
        .unwrap_or(theme.node_stroke);
    let text_color = cls
        .and_then(|c| c.color.as_deref())
        .unwrap_or(theme.node_text);
    let stroke_w = cls.and_then(|c| c.stroke_width).unwrap_or(1.6);
    let dash_attr = cls
        .and_then(|c| c.stroke_dasharray.as_deref())
        .map(|d| format!(r#" stroke-dasharray="{d}""#))
        .unwrap_or_default();

    let _ = writeln!(
        svg,
        r#"    <g data-node-id="{id}">"#,
        id = xml_escape(&pn.node.id)
    );

    if pn.node.shape == NodeShape::Entity {
        render_entity_card(svg, pn, fill, stroke, theme);
        svg.push_str("    </g>\n");
        return;
    }

    let has_shadow = theme.shadow_opacity != "0.0";

    match pn.node.shape {
        NodeShape::Rectangle => {
            if has_shadow {
                let _ = writeln!(
                    svg,
                    r#"      <rect x="{x}" y="{y}" width="{w}" height="{h}" rx="6" fill="{sc}" opacity="{so}"/>"#,
                    x = fmt_f(r.x),
                    y = fmt_f(r.y + 2.5),
                    w = fmt_f(r.width),
                    h = fmt_f(r.height),
                    sc = theme.shadow_color,
                    so = theme.shadow_opacity
                );
            }
            let _ = writeln!(
                svg,
                r#"      <rect x="{x}" y="{y}" width="{w}" height="{h}" rx="6" fill="{fill}" stroke="{stroke}" stroke-width="{sw}"{dash_attr}/>"#,
                x = fmt_f(r.x),
                y = fmt_f(r.y),
                w = fmt_f(r.width),
                h = fmt_f(r.height),
                sw = fmt_f(stroke_w)
            );
        }
        NodeShape::Rounded => {
            if has_shadow {
                let _ = writeln!(
                    svg,
                    r#"      <rect x="{x}" y="{y}" width="{w}" height="{h}" rx="12" fill="{sc}" opacity="{so}"/>"#,
                    x = fmt_f(r.x),
                    y = fmt_f(r.y + 2.5),
                    w = fmt_f(r.width),
                    h = fmt_f(r.height),
                    sc = theme.shadow_color,
                    so = theme.shadow_opacity
                );
            }
            let _ = writeln!(
                svg,
                r#"      <rect x="{x}" y="{y}" width="{w}" height="{h}" rx="12" fill="{fill}" stroke="{stroke}" stroke-width="{sw}"{dash_attr}/>"#,
                x = fmt_f(r.x),
                y = fmt_f(r.y),
                w = fmt_f(r.width),
                h = fmt_f(r.height),
                sw = fmt_f(stroke_w)
            );
        }
        NodeShape::Stadium => {
            let rx = fmt_f(r.height * 0.5);
            if has_shadow {
                let _ = writeln!(
                    svg,
                    r#"      <rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{rx}" fill="{sc}" opacity="{so}"/>"#,
                    x = fmt_f(r.x),
                    y = fmt_f(r.y + 2.5),
                    w = fmt_f(r.width),
                    h = fmt_f(r.height),
                    sc = theme.shadow_color,
                    so = theme.shadow_opacity
                );
            }
            let _ = writeln!(
                svg,
                r#"      <rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{rx}" fill="{fill}" stroke="{stroke}" stroke-width="{sw}"{dash_attr}/>"#,
                x = fmt_f(r.x),
                y = fmt_f(r.y),
                w = fmt_f(r.width),
                h = fmt_f(r.height),
                sw = fmt_f(stroke_w)
            );
        }
        NodeShape::Diamond => {
            let cx = fmt_f(r.center_x());
            let cy = fmt_f(r.center_y());
            let pts = format!(
                "{cx},{y} {rx},{cy} {cx},{by} {x},{cy}",
                y = fmt_f(r.y),
                rx = fmt_f(r.right()),
                by = fmt_f(r.bottom()),
                x = fmt_f(r.x)
            );
            if has_shadow {
                let spts = format!(
                    "{cx},{y} {rx},{cy} {cx},{by} {x},{cy}",
                    y = fmt_f(r.y + 2.5),
                    rx = fmt_f(r.right()),
                    cy = fmt_f(r.center_y() + 2.5),
                    by = fmt_f(r.bottom() + 2.5),
                    x = fmt_f(r.x)
                );
                let _ = writeln!(
                    svg,
                    r#"      <polygon points="{spts}" fill="{sc}" opacity="{so}"/>"#,
                    sc = theme.shadow_color,
                    so = theme.shadow_opacity
                );
            }
            let _ = writeln!(
                svg,
                r#"      <polygon points="{pts}" fill="{fill}" stroke="{stroke}" stroke-width="{sw}" stroke-linejoin="round"{dash_attr}/>"#,
                sw = fmt_f(stroke_w)
            );
        }
        NodeShape::Hexagon => {
            let inset = (r.height * 0.28).min(20.0);
            let pts = format!(
                "{x1},{y} {x2},{y} {rx},{cy} {x2},{by} {x1},{by} {x},{cy}",
                x1 = fmt_f(r.x + inset),
                x2 = fmt_f(r.right() - inset),
                rx = fmt_f(r.right()),
                x = fmt_f(r.x),
                y = fmt_f(r.y),
                cy = fmt_f(r.center_y()),
                by = fmt_f(r.bottom())
            );
            let _ = writeln!(
                svg,
                r#"      <polygon points="{pts}" fill="{fill}" stroke="{stroke}" stroke-width="{sw}" stroke-linejoin="round"{dash_attr}/>"#,
                sw = fmt_f(stroke_w)
            );
        }
        NodeShape::Circle => {
            let rad = fmt_f(r.width.min(r.height) * 0.5);
            let _ = writeln!(
                svg,
                r#"      <circle cx="{cx}" cy="{cy}" r="{rad}" fill="{fill}" stroke="{stroke}" stroke-width="{sw}"{dash_attr}/>"#,
                cx = fmt_f(r.center_x()),
                cy = fmt_f(r.center_y()),
                sw = fmt_f(stroke_w)
            );
        }
        NodeShape::Cylinder => {
            let rx = r.width * 0.5;
            let ry = (r.height * 0.14).clamp(7.0, 12.0);
            let cx = r.center_x();
            let top_y = r.y + ry;
            let bot_y = r.bottom() - ry;
            let body_path = format!(
                "M {x} {ty} L {x} {by} A {rx} {ry} 0 0 0 {xr} {by} L {xr} {ty}",
                x = fmt_f(r.x),
                xr = fmt_f(r.right()),
                ty = fmt_f(top_y),
                by = fmt_f(bot_y),
                rx = fmt_f(rx),
                ry = fmt_f(ry)
            );
            let _ = writeln!(
                svg,
                r#"      <path d="{body_path}" fill="{fill}" stroke="{stroke}" stroke-width="{sw}"{dash_attr}/>"#,
                sw = fmt_f(stroke_w)
            );
            let _ = writeln!(
                svg,
                r#"      <ellipse cx="{cx}" cy="{ty}" rx="{rx}" ry="{ry}" fill="{fill}" stroke="{stroke}" stroke-width="{sw}"{dash_attr}/>"#,
                cx = fmt_f(cx),
                ty = fmt_f(top_y),
                rx = fmt_f(rx),
                ry = fmt_f(ry),
                sw = fmt_f(stroke_w)
            );
        }
        NodeShape::Entity => unreachable!(),
    }

    // Text + optional icon badge + optional subtitle
    render_node_content(svg, pn, text_color, theme);
    svg.push_str("    </g>\n");
}

fn render_node_content(svg: &mut String, pn: &PositionedNode, text_color: &str, theme: &Theme) {
    let r = pn.rect;
    let lines: Vec<&str> = pn.node.label.split('\n').collect();
    let label_line_h = 19.0;
    let label_h = lines.len() as f64 * label_line_h;

    let has_badge = pn.node.badge != IconBadge::None;
    let badge_h = if has_badge { 18.0 } else { 0.0 };
    let sub_lines: Vec<&str> = pn
        .node
        .subtitle
        .as_deref()
        .map(|s| s.split('\n').collect())
        .unwrap_or_default();
    let sub_h = if sub_lines.is_empty() {
        0.0
    } else {
        sub_lines.len() as f64 * 15.0 + 4.0
    };

    let total_h = label_h + sub_h + if has_badge { badge_h + 5.0 } else { 0.0 };
    let cyl_offset = if pn.node.shape == NodeShape::Cylinder {
        5.0
    } else {
        0.0
    };
    let mut y_cursor = r.center_y() - total_h * 0.5 + cyl_offset;

    if has_badge {
        let (bfill, btext) = theme.badge_colors(pn.node.badge);
        let blbl = pn.node.badge.label();
        let bw = (blbl.len() as f64 * 7.0 + 14.0).max(38.0);
        let bx = r.center_x() - bw * 0.5;
        let _ = writeln!(
            svg,
            r#"      <rect x="{bx}" y="{by}" width="{bw}" height="17" rx="8.5" fill="{bfill}"/>"#,
            bx = fmt_f(bx),
            by = fmt_f(y_cursor),
            bw = fmt_f(bw)
        );
        let _ = writeln!(
            svg,
            r#"      <text x="{cx}" y="{ty}" text-anchor="middle" font-size="9.5" font-weight="700" letter-spacing="0.6" fill="{btext}">{blbl}</text>"#,
            cx = fmt_f(r.center_x()),
            ty = fmt_f(y_cursor + 12.0)
        );
        y_cursor += badge_h + 5.0;
    }

    for (i, line) in lines.iter().enumerate() {
        let ly = y_cursor + (i as f64) * label_line_h + 14.0;
        let _ = writeln!(
            svg,
            r#"      <text x="{cx}" y="{ly}" text-anchor="middle" font-size="14" font-weight="600" fill="{text_color}">{t}</text>"#,
            cx = fmt_f(r.center_x()),
            ly = fmt_f(ly),
            t = xml_escape(line)
        );
    }
    y_cursor += label_h;

    if !sub_lines.is_empty() {
        y_cursor += 3.0;
        for (i, line) in sub_lines.iter().enumerate() {
            let sy = y_cursor + (i as f64) * 15.0 + 11.5;
            let _ = writeln!(
                svg,
                r#"      <text x="{cx}" y="{sy}" text-anchor="middle" font-size="11.5" font-weight="400" fill="{sc}">{t}</text>"#,
                cx = fmt_f(r.center_x()),
                sy = fmt_f(sy),
                sc = theme.node_subtitle,
                t = xml_escape(line)
            );
        }
    }
}

fn render_entity_card(
    svg: &mut String,
    pn: &PositionedNode,
    fill: &str,
    stroke: &str,
    theme: &Theme,
) {
    let r = pn.rect;
    let header_h = 34.0;

    if theme.shadow_opacity != "0.0" {
        let _ = writeln!(
            svg,
            r#"      <rect x="{x}" y="{y}" width="{w}" height="{h}" rx="8" fill="{sc}" opacity="{so}"/>"#,
            x = fmt_f(r.x),
            y = fmt_f(r.y + 2.5),
            w = fmt_f(r.width),
            h = fmt_f(r.height),
            sc = theme.shadow_color,
            so = theme.shadow_opacity
        );
    }

    // Outer card
    let _ = writeln!(
        svg,
        r#"      <rect x="{x}" y="{y}" width="{w}" height="{h}" rx="8" fill="{fill}" stroke="{stroke}" stroke-width="1.5"/>"#,
        x = fmt_f(r.x),
        y = fmt_f(r.y),
        w = fmt_f(r.width),
        h = fmt_f(r.height)
    );

    // Header band (rounded top corners)
    let hdr_path = format!(
        "M {x} {hy} L {x} {ry} Q {x} {y} {rx} {y} L {rx2} {y} Q {xr} {y} {xr} {ry} L {xr} {hy} Z",
        x = fmt_f(r.x),
        xr = fmt_f(r.right()),
        y = fmt_f(r.y),
        ry = fmt_f(r.y + 8.0),
        rx = fmt_f(r.x + 8.0),
        rx2 = fmt_f(r.right() - 8.0),
        hy = fmt_f(r.y + header_h)
    );
    let _ = writeln!(
        svg,
        r#"      <path d="{hdr_path}" fill="{hf}"/>"#,
        hf = theme.entity_header_fill
    );
    let _ = writeln!(
        svg,
        r#"      <text x="{cx}" y="{ty}" text-anchor="middle" font-size="13.5" font-weight="700" fill="{ht}">{t}</text>"#,
        cx = fmt_f(r.center_x()),
        ty = fmt_f(r.y + 22.0),
        ht = theme.entity_header_text,
        t = xml_escape(&pn.node.label)
    );

    let max_type_w = pn
        .node
        .attributes
        .iter()
        .map(|a| diagram_core::metrics::measure_text(&a.attr_type, 11.5, false).width)
        .fold(52.0f64, f64::max);
    let name_x = r.x + 14.0 + max_type_w + 16.0;

    let row_h = 24.0;
    for (idx, attr) in pn.node.attributes.iter().enumerate() {
        let row_y = r.y + header_h + idx as f64 * row_h;
        if idx % 2 == 1 {
            let _ = writeln!(
                svg,
                r#"      <rect x="{x}" y="{y}" width="{w}" height="{rh}" fill="{alt}"/>"#,
                x = fmt_f(r.x + 1.0),
                y = fmt_f(row_y),
                w = fmt_f(r.width - 2.0),
                rh = fmt_f(row_h),
                alt = theme.entity_row_alt
            );
        }
        let baseline = row_y + 16.0;
        let _ = writeln!(
            svg,
            r#"      <text x="{x}" y="{by}" font-size="11.5" fill="{sub}">{t}</text>"#,
            x = fmt_f(r.x + 14.0),
            by = fmt_f(baseline),
            sub = theme.node_subtitle,
            t = xml_escape(&attr.attr_type)
        );
        let _ = writeln!(
            svg,
            r#"      <text x="{x}" y="{by}" font-size="12" font-weight="600" fill="{tc}">{n}</text>"#,
            x = fmt_f(name_x),
            by = fmt_f(baseline),
            tc = theme.node_text,
            n = xml_escape(&attr.name)
        );
        if let Some(ref key) = attr.key {
            let kw = (key.len() as f64 * 7.2 + 12.0).max(26.0);
            let kx = r.right() - kw - 10.0;
            let _ = writeln!(
                svg,
                r#"      <rect x="{kx}" y="{ky}" width="{kw}" height="16" rx="4" fill="{kf}"/>"#,
                kx = fmt_f(kx),
                ky = fmt_f(row_y + 4.0),
                kw = fmt_f(kw),
                kf = theme.entity_key_fill
            );
            let _ = writeln!(
                svg,
                r#"      <text x="{cx}" y="{by}" text-anchor="middle" font-size="10" font-weight="700" fill="{kt}">{k}</text>"#,
                cx = fmt_f(kx + kw * 0.5),
                by = fmt_f(row_y + 15.5),
                kt = theme.entity_key_text,
                k = xml_escape(key)
            );
        }
    }
}

fn render_sequence_svg(svg: &mut String, layout: &LayoutResult, theme: &Theme) {
    // 1. Blocks behind everything (outermost first)
    if !layout.blocks.is_empty() {
        svg.push_str("  <g class=\"dc-seq-blocks\">\n");
        let mut sorted: Vec<&PositionedBlock> = layout.blocks.iter().collect();
        sorted.sort_by_key(|b| b.depth);
        for b in sorted {
            render_seq_block(svg, b, theme);
        }
        svg.push_str("  </g>\n");
    }

    // 2. Lifelines
    svg.push_str("  <g class=\"dc-lifelines\">\n");
    for pp in &layout.participants {
        let _ = writeln!(
            svg,
            r#"    <line x1="{x}" y1="{y1}" x2="{x}" y2="{y2}" stroke="{c}" stroke-width="1.4" stroke-dasharray="5 5"/>"#,
            x = fmt_f(pp.lifeline_x),
            y1 = fmt_f(pp.lifeline_top),
            y2 = fmt_f(pp.lifeline_bottom),
            c = theme.lifeline_stroke
        );
    }
    svg.push_str("  </g>\n");

    // 3. Activation bars
    if !layout.activations.is_empty() {
        svg.push_str("  <g class=\"dc-activations\">\n");
        for act in &layout.activations {
            let r = act.rect;
            let _ = writeln!(
                svg,
                r#"    <rect x="{x}" y="{y}" width="{w}" height="{h}" rx="3" fill="{f}" stroke="{s}" stroke-width="1.3"/>"#,
                x = fmt_f(r.x),
                y = fmt_f(r.y),
                w = fmt_f(r.width),
                h = fmt_f(r.height),
                f = theme.activation_fill,
                s = theme.activation_stroke
            );
        }
        svg.push_str("  </g>\n");
    }

    // 4. Participant headers & footers
    svg.push_str("  <g class=\"dc-participants\">\n");
    for pp in &layout.participants {
        render_participant_box(svg, pp, pp.top_rect, theme);
        render_participant_box(svg, pp, pp.bottom_rect, theme);
    }
    svg.push_str("  </g>\n");

    // 5. Messages
    svg.push_str("  <g class=\"dc-messages\">\n");
    for pm in &layout.messages {
        render_seq_message(svg, pm, theme);
    }
    svg.push_str("  </g>\n");

    // 6. Notes
    if !layout.notes.is_empty() {
        svg.push_str("  <g class=\"dc-notes\">\n");
        for pn in &layout.notes {
            render_seq_note(svg, pn, theme);
        }
        svg.push_str("  </g>\n");
    }
}

fn render_participant_box(svg: &mut String, pp: &PositionedParticipant, r: Rect, theme: &Theme) {
    if pp.participant.kind == ParticipantKind::Actor {
        let cx = r.center_x();
        let head_y = r.y + 11.0;
        let _ = writeln!(
            svg,
            r#"    <circle cx="{cx}" cy="{hy}" r="7" fill="{f}" stroke="{s}" stroke-width="1.6"/>"#,
            cx = fmt_f(cx),
            hy = fmt_f(head_y),
            f = theme.node_fill,
            s = theme.node_stroke
        );
        let _ = writeln!(
            svg,
            r#"    <path d="M {cx} {b1} L {cx} {b2} M {a1} {ay} L {a2} {ay} M {cx} {b2} L {l1} {ly} M {cx} {b2} L {l2} {ly}" fill="none" stroke="{s}" stroke-width="1.6" stroke-linecap="round"/>"#,
            cx = fmt_f(cx),
            b1 = fmt_f(head_y + 7.0),
            b2 = fmt_f(head_y + 21.0),
            a1 = fmt_f(cx - 10.0),
            a2 = fmt_f(cx + 10.0),
            ay = fmt_f(head_y + 13.0),
            l1 = fmt_f(cx - 8.0),
            l2 = fmt_f(cx + 8.0),
            ly = fmt_f(head_y + 31.0),
            s = theme.node_stroke
        );
        let _ = writeln!(
            svg,
            r#"    <text x="{cx}" y="{ty}" text-anchor="middle" font-size="13.5" font-weight="600" fill="{tc}">{t}</text>"#,
            cx = fmt_f(cx),
            ty = fmt_f(r.bottom() - 8.0),
            tc = theme.node_text,
            t = xml_escape(&pp.participant.label)
        );
        return;
    }

    if theme.shadow_opacity != "0.0" {
        let _ = writeln!(
            svg,
            r#"    <rect x="{x}" y="{y}" width="{w}" height="{h}" rx="8" fill="{sc}" opacity="{so}"/>"#,
            x = fmt_f(r.x),
            y = fmt_f(r.y + 2.0),
            w = fmt_f(r.width),
            h = fmt_f(r.height),
            sc = theme.shadow_color,
            so = theme.shadow_opacity
        );
    }
    let _ = writeln!(
        svg,
        r#"    <rect x="{x}" y="{y}" width="{w}" height="{h}" rx="8" fill="{f}" stroke="{s}" stroke-width="1.6"/>"#,
        x = fmt_f(r.x),
        y = fmt_f(r.y),
        w = fmt_f(r.width),
        h = fmt_f(r.height),
        f = theme.node_fill,
        s = theme.node_stroke
    );
    let lines: Vec<&str> = pp.participant.label.split('\n').collect();
    let lh = 18.0;
    let start_y = r.center_y() - (lines.len() as f64 * lh) * 0.5 + 13.5;
    for (i, line) in lines.iter().enumerate() {
        let _ = writeln!(
            svg,
            r#"    <text x="{cx}" y="{ty}" text-anchor="middle" font-size="13.5" font-weight="600" fill="{tc}">{t}</text>"#,
            cx = fmt_f(r.center_x()),
            ty = fmt_f(start_y + i as f64 * lh),
            tc = theme.node_text,
            t = xml_escape(line)
        );
    }
}

fn render_seq_message(svg: &mut String, pm: &PositionedMessage, theme: &Theme) {
    let d = rounded_polyline_path(&pm.points, 6.0);
    let dash = if pm.message.style == EdgeStyle::Dashed {
        r#" stroke-dasharray="6 4""#
    } else {
        ""
    };
    let marker = match pm.message.arrow {
        ArrowKind::Arrow | ArrowKind::Open => r#" marker-end="url(#dc-arrow)""#,
        ArrowKind::Cross => r#" marker-end="url(#dc-cross)""#,
        ArrowKind::Async => r#" marker-end="url(#dc-async)""#,
        ArrowKind::Bidirectional => r#" marker-start="url(#dc-arrow)" marker-end="url(#dc-arrow)""#,
    };
    let _ = writeln!(
        svg,
        r#"    <path d="{d}" fill="none" stroke="{s}" stroke-width="1.6" stroke-linecap="round"{dash}{marker}/>"#,
        s = theme.edge_stroke
    );

    if let Some(lr) = &pm.label_rect {
        let lines: Vec<&str> = pm.message.label.split('\n').collect();
        let lh = 16.0;
        let _ = writeln!(
            svg,
            r#"    <rect x="{x}" y="{y}" width="{w}" height="{h}" rx="4" fill="{bg}" opacity="0.92"/>"#,
            x = fmt_f(lr.x),
            y = fmt_f(lr.y),
            w = fmt_f(lr.width),
            h = fmt_f(lr.height),
            bg = theme.background
        );
        for (i, line) in lines.iter().enumerate() {
            let _ = writeln!(
                svg,
                r#"    <text x="{cx}" y="{ty}" text-anchor="middle" font-size="12" font-weight="500" fill="{c}">{t}</text>"#,
                cx = fmt_f(lr.center_x()),
                ty = fmt_f(lr.y + 13.0 + i as f64 * lh),
                c = theme.edge_label_text,
                t = xml_escape(line)
            );
        }
    }
}

fn render_seq_note(svg: &mut String, pn: &PositionedNote, theme: &Theme) {
    let r = pn.rect;
    let fold = 10.0;
    let pts = format!(
        "{x},{y} {fx},{y} {xr},{fy} {xr},{by} {x},{by}",
        x = fmt_f(r.x),
        y = fmt_f(r.y),
        fx = fmt_f(r.right() - fold),
        xr = fmt_f(r.right()),
        fy = fmt_f(r.y + fold),
        by = fmt_f(r.bottom())
    );
    let _ = writeln!(
        svg,
        r#"    <polygon points="{pts}" fill="{f}" stroke="{s}" stroke-width="1.3" stroke-linejoin="round"/>"#,
        f = theme.note_fill,
        s = theme.note_stroke
    );
    let _ = writeln!(
        svg,
        r#"    <polyline points="{fx},{y} {fx},{fy} {xr},{fy}" fill="none" stroke="{s}" stroke-width="1.2"/>"#,
        fx = fmt_f(r.right() - fold),
        y = fmt_f(r.y),
        fy = fmt_f(r.y + fold),
        xr = fmt_f(r.right()),
        s = theme.note_stroke
    );
    let lines: Vec<&str> = pn.note.text.split('\n').collect();
    let lh = 16.0;
    let start_y = r.center_y() - (lines.len() as f64 * lh) * 0.5 + 12.0;
    for (i, line) in lines.iter().enumerate() {
        let _ = writeln!(
            svg,
            r#"    <text x="{cx}" y="{ty}" text-anchor="middle" font-size="12" fill="{c}">{t}</text>"#,
            cx = fmt_f(r.center_x()),
            ty = fmt_f(start_y + i as f64 * lh),
            c = theme.note_text,
            t = xml_escape(line)
        );
    }
}

fn render_seq_block(svg: &mut String, b: &PositionedBlock, theme: &Theme) {
    let r = b.rect;
    let fill = b.color.as_deref().unwrap_or(theme.block_fill);
    let _ = writeln!(
        svg,
        r#"    <rect x="{x}" y="{y}" width="{w}" height="{h}" rx="6" fill="{fill}" fill-opacity="0.55" stroke="{s}" stroke-width="1.3"/>"#,
        x = fmt_f(r.x),
        y = fmt_f(r.y),
        w = fmt_f(r.width),
        h = fmt_f(r.height),
        s = theme.block_stroke
    );
    // Corner keyword tab
    let kw = b.kind.as_str();
    let tab_w = (kw.len() as f64 * 8.5 + 22.0).max(46.0);
    let tab_h = 22.0;
    let tab_pts = format!(
        "{x},{y} {tx},{y} {tx},{ty1} {tx2},{ty2} {x},{ty2}",
        x = fmt_f(r.x),
        y = fmt_f(r.y),
        tx = fmt_f(r.x + tab_w),
        ty1 = fmt_f(r.y + tab_h - 6.0),
        tx2 = fmt_f(r.x + tab_w - 6.0),
        ty2 = fmt_f(r.y + tab_h)
    );
    let _ = writeln!(
        svg,
        r#"    <polygon points="{tab_pts}" fill="{tf}" stroke="{s}" stroke-width="1.1"/>"#,
        tf = theme.block_tab_fill,
        s = theme.block_stroke
    );
    let _ = writeln!(
        svg,
        r#"    <text x="{cx}" y="{ty}" text-anchor="middle" font-size="11" font-weight="700" fill="{tt}">{kw}</text>"#,
        cx = fmt_f(r.x + (tab_w - 3.0) * 0.5),
        ty = fmt_f(r.y + 15.0),
        tt = theme.block_tab_text
    );
    if !b.label.is_empty() {
        let _ = writeln!(
            svg,
            r#"    <text x="{lx}" y="{ty}" font-size="11.5" font-weight="600" fill="{tt}">[{lbl}]</text>"#,
            lx = fmt_f(r.x + tab_w + 10.0),
            ty = fmt_f(r.y + 15.5),
            tt = theme.group_title,
            lbl = xml_escape(&b.label)
        );
    }

    for (div_y, div_label) in &b.dividers {
        let _ = writeln!(
            svg,
            r#"    <line x1="{x1}" y1="{y}" x2="{x2}" y2="{y}" stroke="{s}" stroke-width="1.2" stroke-dasharray="6 4"/>"#,
            x1 = fmt_f(r.x),
            x2 = fmt_f(r.right()),
            y = fmt_f(*div_y),
            s = theme.block_stroke
        );
        if !div_label.is_empty() {
            let _ = writeln!(
                svg,
                r#"    <text x="{lx}" y="{ty}" font-size="11.5" font-weight="600" fill="{tt}">[{lbl}]</text>"#,
                lx = fmt_f(r.x + 12.0),
                ty = fmt_f(*div_y + 16.0),
                tt = theme.group_title,
                lbl = xml_escape(div_label)
            );
        }
    }
}

fn render_label_pill(svg: &mut String, label: &str, lr: &Rect, font_size: f64, theme: &Theme) {
    let _ = writeln!(
        svg,
        r#"    <rect x="{x}" y="{y}" width="{w}" height="{h}" rx="5" fill="{bg}" stroke="{bd}" stroke-width="1"/>"#,
        x = fmt_f(lr.x),
        y = fmt_f(lr.y),
        w = fmt_f(lr.width),
        h = fmt_f(lr.height),
        bg = theme.edge_label_bg,
        bd = theme.edge_label_border
    );
    let lines: Vec<&str> = label.split('\n').collect();
    let lh = font_size * 1.35;
    let start_y = lr.center_y() - (lines.len() as f64 * lh) * 0.5 + font_size * 0.96;
    for (i, line) in lines.iter().enumerate() {
        let _ = writeln!(
            svg,
            r#"    <text x="{cx}" y="{ty}" text-anchor="middle" font-size="{fs}" font-weight="500" fill="{c}">{t}</text>"#,
            cx = fmt_f(lr.center_x()),
            ty = fmt_f(start_y + i as f64 * lh),
            fs = fmt_f(font_size),
            c = theme.edge_label_text,
            t = xml_escape(line)
        );
    }
}

/// Convert a polyline into a crisp SVG path with smooth quadratic Bézier corners.
fn rounded_polyline_path(points: &[Point], radius: f64) -> String {
    if points.is_empty() {
        return String::new();
    }
    if points.len() == 2 {
        return format!(
            "M {} {} L {} {}",
            fmt_f(points[0].x),
            fmt_f(points[0].y),
            fmt_f(points[1].x),
            fmt_f(points[1].y)
        );
    }

    let mut d = format!("M {} {}", fmt_f(points[0].x), fmt_f(points[0].y));
    for i in 1..points.len() - 1 {
        let prev = points[i - 1];
        let curr = points[i];
        let next = points[i + 1];

        let v1x = prev.x - curr.x;
        let v1y = prev.y - curr.y;
        let len1 = (v1x * v1x + v1y * v1y).sqrt();

        let v2x = next.x - curr.x;
        let v2y = next.y - curr.y;
        let len2 = (v2x * v2x + v2y * v2y).sqrt();

        if len1 < 1.0 || len2 < 1.0 {
            let _ = write!(d, " L {} {}", fmt_f(curr.x), fmt_f(curr.y));
            continue;
        }

        let r = radius.min(len1 * 0.45).min(len2 * 0.45);
        let p1x = curr.x + (v1x / len1) * r;
        let p1y = curr.y + (v1y / len1) * r;
        let p2x = curr.x + (v2x / len2) * r;
        let p2y = curr.y + (v2y / len2) * r;

        let _ = write!(
            d,
            " L {} {} Q {} {} {} {}",
            fmt_f(p1x),
            fmt_f(p1y),
            fmt_f(curr.x),
            fmt_f(curr.y),
            fmt_f(p2x),
            fmt_f(p2y)
        );
    }

    let last = points[points.len() - 1];
    let _ = write!(d, " L {} {}", fmt_f(last.x), fmt_f(last.y));
    d
}

fn nudge_along(from: Point, toward: Point, dist: f64) -> (f64, f64) {
    let dx = toward.x - from.x;
    let dy = toward.y - from.y;
    let len = (dx * dx + dy * dy).sqrt().max(1.0);
    (from.x + (dx / len) * dist, from.y + (dy / len) * dist)
}

fn fmt_f(v: f64) -> String {
    let r = (v * 10.0).round() / 10.0;
    if (r - r.round()).abs() < 1e-6 {
        format!("{}", r.round() as i64)
    } else {
        format!("{r:.1}")
    }
}

pub fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}
