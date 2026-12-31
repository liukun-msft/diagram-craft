pub mod diff;
pub mod heal;
pub mod ir;
pub mod layout;
pub mod metrics;
pub mod parser;
pub mod verify;

pub use diff::{
    diff_diagrams, format_diff_markdown, format_diff_terminal, DiagramDiff, EdgeSummary,
    FieldChange, ModifiedItem, StepDiff,
};
pub use heal::{format_diagram, heal_diagram, HealChange, HealOptions, HealResult};
pub use ir::{
    ArrowKind, BlockBranch, BlockKind, Diagram, DiagramKind, Direction, Edge, EdgeStyle,
    EntityAttribute, GraphDiagram, Group, IconBadge, Limits, Node, NodeShape, NotePlacement,
    ParseError, Participant, ParticipantKind, SequenceBlock, SequenceDiagram, SequenceItem,
    SequenceMessage, SequenceNote, Span, StyleClass,
};
pub use layout::{layout_diagram, LayoutConfig, LayoutResult};
pub use parser::{parse_diagram, parse_diagram_with_limits};
pub use verify::{
    verify_diagram, verify_diagram_with_config, verify_layout_geometry, Diagnostic, Severity,
    VerifyConfig, VerifyMetrics, VerifyReport,
};
