use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

/// Safety limits enforced by parsers and layout engines to prevent pathological inputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    pub max_input_bytes: usize,
    pub max_nodes: usize,
    pub max_edges: usize,
    pub max_nesting_depth: usize,
    pub max_label_chars: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_input_bytes: 256 * 1024,
            max_nodes: 500,
            max_edges: 2000,
            max_nesting_depth: 16,
            max_label_chars: 1000,
        }
    }
}

/// 1-based source location for diagnostics and parse errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Span {
    pub line: usize,
    pub column: usize,
}

impl Span {
    pub const fn new(line: usize, column: usize) -> Self {
        Self { line, column }
    }
}

/// Structured parse errors with 1-based line and column numbers.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ParseError {
    #[error("input is empty; provide a Mermaid diagram or diagram-craft JSON DSL")]
    EmptyInput,
    #[error("input exceeds safety limit ({kind}: {actual} > {limit})")]
    LimitExceeded {
        kind: &'static str,
        actual: usize,
        limit: usize,
    },
    #[error("syntax error at line {line}, column {column}: {message}")]
    Syntax {
        line: usize,
        column: usize,
        message: String,
    },
    #[error("invalid JSON DSL: {0}")]
    InvalidJson(String),
}

impl ParseError {
    pub fn syntax(line: usize, column: usize, message: impl Into<String>) -> Self {
        Self::Syntax {
            line,
            column,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiagramKind {
    Flowchart,
    Architecture,
    Sequence,
    Er,
}

impl DiagramKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Flowchart => "flowchart",
            Self::Architecture => "architecture",
            Self::Sequence => "sequence",
            Self::Er => "er",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Direction {
    #[default]
    #[serde(alias = "TB", alias = "top-down", alias = "td")]
    TD,
    #[serde(alias = "left-right", alias = "lr")]
    LR,
    #[serde(alias = "bottom-top", alias = "bt")]
    BT,
    #[serde(alias = "right-left", alias = "rl")]
    RL,
}

impl Direction {
    pub const fn is_horizontal(self) -> bool {
        matches!(self, Self::LR | Self::RL)
    }

    pub const fn is_reversed(self) -> bool {
        matches!(self, Self::BT | Self::RL)
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TD => "TD",
            Self::LR => "LR",
            Self::BT => "BT",
            Self::RL => "RL",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NodeShape {
    #[default]
    Rectangle,
    Rounded,
    Diamond,
    Cylinder,
    Stadium,
    Hexagon,
    Circle,
    Entity,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IconBadge {
    #[default]
    None,
    Db,
    Cache,
    Queue,
    Service,
    Client,
    Cloud,
    Gateway,
    Agent,
    Worker,
    Storage,
    Auth,
    Monitor,
}

impl IconBadge {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "none" => Some(Self::None),
            "db" | "database" | "postgres" | "mysql" | "sql" => Some(Self::Db),
            "cache" | "redis" | "memcached" => Some(Self::Cache),
            "queue" | "kafka" | "mq" | "broker" | "bus" => Some(Self::Queue),
            "service" | "svc" | "api" | "server" => Some(Self::Service),
            "client" | "user" | "browser" | "web" | "mobile" | "cli" => Some(Self::Client),
            "cloud" | "cdn" | "infra" => Some(Self::Cloud),
            "gateway" | "gw" | "lb" | "proxy" | "ingress" => Some(Self::Gateway),
            "agent" | "ai" | "llm" | "mcp" | "bot" => Some(Self::Agent),
            "worker" | "job" | "cron" | "batch" => Some(Self::Worker),
            "storage" | "s3" | "blob" | "bucket" | "disk" => Some(Self::Storage),
            "auth" | "security" | "iam" | "lock" => Some(Self::Auth),
            "monitor" | "metrics" | "obs" | "log" | "telemetry" => Some(Self::Monitor),
            _ => None,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Db => "DB",
            Self::Cache => "CACHE",
            Self::Queue => "QUEUE",
            Self::Service => "SVC",
            Self::Client => "CLIENT",
            Self::Cloud => "CLOUD",
            Self::Gateway => "GW",
            Self::Agent => "AGENT",
            Self::Worker => "WORKER",
            Self::Storage => "STORE",
            Self::Auth => "AUTH",
            Self::Monitor => "OBS",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EdgeStyle {
    #[default]
    Solid,
    Dashed,
    Thick,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ArrowKind {
    #[default]
    Arrow,
    Open,
    Bidirectional,
    Cross,
    Async,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StyleClass {
    pub fill: Option<String>,
    pub stroke: Option<String>,
    pub color: Option<String>,
    pub stroke_width: Option<f64>,
    pub stroke_dasharray: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntityAttribute {
    pub attr_type: String,
    pub name: String,
    pub key: Option<String>,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub shape: NodeShape,
    #[serde(default)]
    pub badge: IconBadge,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_hint: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class_name: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attributes: Vec<EntityAttribute>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

impl Node {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            subtitle: None,
            shape: NodeShape::Rectangle,
            badge: IconBadge::None,
            group: None,
            layer_hint: None,
            class_name: None,
            attributes: Vec::new(),
            span: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Direction>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default)]
    pub members: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edge {
    pub id: String,
    pub from: String,
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default)]
    pub style: EdgeStyle,
    #[serde(default)]
    pub arrow: ArrowKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_cardinality: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_cardinality: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphDiagram {
    pub kind: DiagramKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default)]
    pub direction: Direction,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    #[serde(default)]
    pub groups: Vec<Group>,
    #[serde(default)]
    pub classes: BTreeMap<String, StyleClass>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ParticipantKind {
    #[default]
    Participant,
    Actor,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Participant {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub kind: ParticipantKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SequenceMessage {
    pub from: String,
    pub to: String,
    pub label: String,
    #[serde(default)]
    pub style: EdgeStyle,
    #[serde(default)]
    pub arrow: ArrowKind,
    #[serde(default)]
    pub activate_target: bool,
    #[serde(default)]
    pub deactivate_source: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NotePlacement {
    LeftOf,
    RightOf,
    Over,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SequenceNote {
    pub placement: NotePlacement,
    pub participants: Vec<String>,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BlockKind {
    Alt,
    Opt,
    Loop,
    Par,
    Rect,
    Critical,
    Break,
}

impl BlockKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Alt => "alt",
            Self::Opt => "opt",
            Self::Loop => "loop",
            Self::Par => "par",
            Self::Rect => "rect",
            Self::Critical => "critical",
            Self::Break => "break",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockBranch {
    pub label: String,
    pub items: Vec<SequenceItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SequenceBlock {
    pub kind: BlockKind,
    pub label: String,
    pub branches: Vec<BlockBranch>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum SequenceItem {
    Message(SequenceMessage),
    Note(SequenceNote),
    Block(SequenceBlock),
    Activate {
        participant: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    Deactivate {
        participant: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SequenceDiagram {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub participants: Vec<Participant>,
    pub items: Vec<SequenceItem>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

impl SequenceDiagram {
    pub fn count_messages(&self) -> usize {
        fn count_in_items(items: &[SequenceItem]) -> usize {
            items
                .iter()
                .map(|item| match item {
                    SequenceItem::Message(_) => 1,
                    SequenceItem::Block(b) => {
                        b.branches.iter().map(|br| count_in_items(&br.items)).sum()
                    }
                    _ => 0,
                })
                .sum()
        }
        count_in_items(&self.items)
    }

    pub fn count_notes(&self) -> usize {
        fn count_in_items(items: &[SequenceItem]) -> usize {
            items
                .iter()
                .map(|item| match item {
                    SequenceItem::Note(_) => 1,
                    SequenceItem::Block(b) => {
                        b.branches.iter().map(|br| count_in_items(&br.items)).sum()
                    }
                    _ => 0,
                })
                .sum()
        }
        count_in_items(&self.items)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "representation", rename_all = "kebab-case")]
pub enum Diagram {
    Graph(GraphDiagram),
    Sequence(SequenceDiagram),
}

impl Diagram {
    pub fn kind(&self) -> DiagramKind {
        match self {
            Self::Graph(g) => g.kind,
            Self::Sequence(_) => DiagramKind::Sequence,
        }
    }

    pub fn title(&self) -> Option<&str> {
        match self {
            Self::Graph(g) => g.title.as_deref(),
            Self::Sequence(s) => s.title.as_deref(),
        }
    }

    pub fn node_count(&self) -> usize {
        match self {
            Self::Graph(g) => g.nodes.len(),
            Self::Sequence(s) => s.participants.len(),
        }
    }

    pub fn edge_count(&self) -> usize {
        match self {
            Self::Graph(g) => g.edges.len(),
            Self::Sequence(s) => s.count_messages(),
        }
    }
}

/// Normalize escaped newlines and HTML `<br>` line breaks in labels.
pub fn normalize_label(raw: &str) -> String {
    let trimmed = raw.trim();
    let unquoted = if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    };

    let s = unquoted
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("<BR/>", "\n")
        .replace("<BR />", "\n")
        .replace("<br>", "\n")
        .replace("<BR>", "\n")
        .replace("\\n", "\n");

    s.lines().map(str::trim).collect::<Vec<_>>().join("\n")
}
