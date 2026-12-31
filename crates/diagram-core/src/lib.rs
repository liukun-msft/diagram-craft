pub mod ir;
pub mod layout;
pub mod metrics;
pub mod parser;

pub use ir::{
    ArrowKind, BlockBranch, BlockKind, Diagram, DiagramKind, Direction, Edge, EdgeStyle,
    EntityAttribute, GraphDiagram, Group, IconBadge, Limits, Node, NodeShape, NotePlacement,
    ParseError, Participant, ParticipantKind, SequenceBlock, SequenceDiagram, SequenceItem,
    SequenceMessage, SequenceNote, Span, StyleClass,
};
pub use layout::{layout_diagram, LayoutConfig, LayoutResult};
pub use parser::{parse_diagram, parse_diagram_with_limits};
