pub mod sequence;
pub mod sugiyama;

use crate::ir::{
    BlockKind, Diagram, DiagramKind, Direction, Edge, Group, Node, Participant, SequenceMessage,
    SequenceNote, StyleClass,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }

    pub fn center_x(&self) -> f64 {
        self.x + self.width * 0.5
    }

    pub fn center_y(&self) -> f64 {
        self.y + self.height * 0.5
    }

    pub fn intersects(&self, other: &Rect) -> bool {
        self.x < other.right()
            && self.right() > other.x
            && self.y < other.bottom()
            && self.bottom() > other.y
    }

    pub fn intersection_area(&self, other: &Rect) -> f64 {
        let ox = (self.right().min(other.right()) - self.x.max(other.x)).max(0.0);
        let oy = (self.bottom().min(other.bottom()) - self.y.max(other.y)).max(0.0);
        ox * oy
    }

    pub fn contains_rect(&self, inner: &Rect) -> bool {
        inner.x >= self.x - 0.5
            && inner.y >= self.y - 0.5
            && inner.right() <= self.right() + 0.5
            && inner.bottom() <= self.bottom() + 0.5
    }

    pub fn expand(&self, pad: f64) -> Rect {
        Rect::new(
            self.x - pad,
            self.y - pad,
            self.width + pad * 2.0,
            self.height + pad * 2.0,
        )
    }

    pub fn translate(&mut self, dx: f64, dy: f64) {
        self.x += dx;
        self.y += dy;
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutConfig {
    pub canvas_padding: f64,
    pub node_spacing: f64,
    pub layer_spacing: f64,
    pub group_padding: f64,
    pub group_header_height: f64,
    pub font_size: f64,
    pub subtitle_font_size: f64,
    pub edge_font_size: f64,
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self {
            canvas_padding: 36.0,
            node_spacing: 42.0,
            layer_spacing: 68.0,
            group_padding: 20.0,
            group_header_height: 30.0,
            font_size: 14.0,
            subtitle_font_size: 11.5,
            edge_font_size: 12.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PositionedNode {
    pub node: Node,
    pub rect: Rect,
    pub text_rect: Rect,
    pub layer: usize,
    pub order: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PositionedGroup {
    pub group: Group,
    pub rect: Rect,
    pub header_rect: Rect,
    pub depth: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PositionedEdge {
    pub edge: Edge,
    pub points: Vec<Point>,
    pub label_rect: Option<Rect>,
    pub reversed: bool,
    pub is_self_loop: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PositionedParticipant {
    pub participant: Participant,
    pub top_rect: Rect,
    pub bottom_rect: Rect,
    pub text_rect: Rect,
    pub lifeline_x: f64,
    pub lifeline_top: f64,
    pub lifeline_bottom: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PositionedMessage {
    pub message: SequenceMessage,
    pub y: f64,
    pub from_x: f64,
    pub to_x: f64,
    pub points: Vec<Point>,
    pub label_rect: Option<Rect>,
    pub is_self: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PositionedNote {
    pub note: SequenceNote,
    pub rect: Rect,
    pub text_rect: Rect,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PositionedBlock {
    pub kind: BlockKind,
    pub label: String,
    pub color: Option<String>,
    pub rect: Rect,
    pub dividers: Vec<(f64, String)>,
    pub depth: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PositionedActivation {
    pub participant: String,
    pub rect: Rect,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutResult {
    pub kind: DiagramKind,
    pub title: Option<String>,
    pub title_rect: Option<Rect>,
    pub direction: Direction,
    pub width: f64,
    pub height: f64,
    pub nodes: Vec<PositionedNode>,
    pub groups: Vec<PositionedGroup>,
    pub edges: Vec<PositionedEdge>,
    pub classes: BTreeMap<String, StyleClass>,
    pub participants: Vec<PositionedParticipant>,
    pub messages: Vec<PositionedMessage>,
    pub notes: Vec<PositionedNote>,
    pub blocks: Vec<PositionedBlock>,
    pub activations: Vec<PositionedActivation>,
    pub layer_count: usize,
    pub crossing_count: usize,
}

/// Compute a fully deterministic geometric layout for any supported diagram.
pub fn layout_diagram(diagram: &Diagram, config: &LayoutConfig) -> LayoutResult {
    match diagram {
        Diagram::Graph(g) => sugiyama::layout_graph(g, config),
        Diagram::Sequence(s) => sequence::layout_sequence(s, config),
    }
}

/// Check if line segment `(a, b)` intersects interior of `rect` (shrunk slightly to ignore endpoint touches).
pub fn segment_intersects_rect(a: Point, b: Point, rect: &Rect) -> bool {
    let eps = 1.5;
    if rect.width <= eps * 2.0 || rect.height <= eps * 2.0 {
        return false;
    }
    let rx1 = rect.x + eps;
    let ry1 = rect.y + eps;
    let rx2 = rect.right() - eps;
    let ry2 = rect.bottom() - eps;

    // Liang-Barsky line clipping
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let mut t0 = 0.0f64;
    let mut t1 = 1.0f64;

    let checks = [
        (-dx, a.x - rx1),
        (dx, rx2 - a.x),
        (-dy, a.y - ry1),
        (dy, ry2 - a.y),
    ];

    for (p, q) in checks {
        if p.abs() < 1e-9 {
            if q < 0.0 {
                return false;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return false;
                }
                if r > t0 {
                    t0 = r;
                }
            } else {
                if r < t0 {
                    return false;
                }
                if r < t1 {
                    t1 = r;
                }
            }
        }
    }

    t0 <= t1
}

/// Check if two line segments strictly intersect (excluding shared endpoints).
pub fn segments_cross(a1: Point, a2: Point, b1: Point, b2: Point) -> bool {
    let eps = 1e-6;
    // Ignore shared endpoints
    if approx_eq_pt(a1, b1) || approx_eq_pt(a1, b2) || approx_eq_pt(a2, b1) || approx_eq_pt(a2, b2)
    {
        return false;
    }
    let d1 = cross(b1, b2, a1);
    let d2 = cross(b1, b2, a2);
    let d3 = cross(a1, a2, b1);
    let d4 = cross(a1, a2, b2);

    ((d1 > eps && d2 < -eps) || (d1 < -eps && d2 > eps))
        && ((d3 > eps && d4 < -eps) || (d3 < -eps && d4 > eps))
}

fn cross(o: Point, a: Point, b: Point) -> f64 {
    (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x)
}

fn approx_eq_pt(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1.0 && (a.y - b.y).abs() < 1.0
}

pub(crate) fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}
