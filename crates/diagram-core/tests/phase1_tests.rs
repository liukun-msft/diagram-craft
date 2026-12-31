use diagram_core::{
    layout_diagram, parse_diagram, parse_diagram_with_limits, Diagram, DiagramKind, Direction,
    IconBadge, LayoutConfig, Limits, NodeShape, ParseError,
};
use proptest::prelude::*;

#[test]
fn parses_and_lays_out_flowchart_with_subgraphs_and_shapes() {
    let src = r#"
flowchart TD
    subgraph edge [Edge Layer]
        C([Client]) --> GW[API Gateway]
    end
    subgraph core [Core Services]
        GW -->|gRPC| AUTH(Auth Service)
        GW -.->|async| Q{{Event Queue}}
        AUTH --> DEC{Valid?}
        DEC -->|Yes| DB[(PostgreSQL)]
        DEC -->|No| C
    end
    classDef accent fill:#eff6ff,stroke:#2563eb,color:#1e3a8a
    class GW,DB accent
"#;
    let diagram = parse_diagram(src).expect("flowchart should parse");
    assert_eq!(diagram.kind(), DiagramKind::Flowchart);
    assert_eq!(diagram.node_count(), 6);
    assert_eq!(diagram.edge_count(), 6);

    if let Diagram::Graph(ref g) = diagram {
        assert_eq!(g.groups.len(), 2);
        assert_eq!(g.classes.len(), 1);
        let db = g.nodes.iter().find(|n| n.id == "DB").unwrap();
        assert_eq!(db.shape, NodeShape::Cylinder);
        assert_eq!(db.class_name.as_deref(), Some("accent"));
        let dec = g.nodes.iter().find(|n| n.id == "DEC").unwrap();
        assert_eq!(dec.shape, NodeShape::Diamond);
    } else {
        panic!("expected Graph diagram");
    }

    let layout = layout_diagram(&diagram, &LayoutConfig::default());
    assert!(layout.width > 200.0 && layout.height > 200.0);
    assert_eq!(layout.nodes.len(), 6);
    assert_eq!(layout.groups.len(), 2);

    // Ensure no two nodes overlap.
    for i in 0..layout.nodes.len() {
        for j in (i + 1)..layout.nodes.len() {
            assert!(
                !layout.nodes[i].rect.intersects(&layout.nodes[j].rect),
                "nodes {} and {} overlap: {:?} vs {:?}",
                layout.nodes[i].node.id,
                layout.nodes[j].node.id,
                layout.nodes[i].rect,
                layout.nodes[j].rect
            );
        }
    }

    // Ensure sibling subgraphs do not overlap.
    assert!(
        !layout.groups[0].rect.intersects(&layout.groups[1].rect),
        "groups overlap: {:?} vs {:?}",
        layout.groups[0].rect,
        layout.groups[1].rect
    );
}

#[test]
fn parses_and_lays_out_sequence_diagram() {
    let src = r#"
sequenceDiagram
    title Payment Checkout
    actor U as User
    participant API as Checkout API
    participant PG as Payment Gateway
    U->>+API: POST /checkout
    Note over API: Validate cart & idempotency
    alt Card Valid
        API->>+PG: Charge card
        PG-->>-API: 200 Approved
        API->>API: Record ledger entry
        API-->>U: 200 Receipt
    else Declined
        API-->>-U: 402 Payment Required
    end
"#;
    let diagram = parse_diagram(src).expect("sequence diagram should parse");
    assert_eq!(diagram.kind(), DiagramKind::Sequence);
    assert_eq!(diagram.title(), Some("Payment Checkout"));
    assert_eq!(diagram.node_count(), 3);
    assert_eq!(diagram.edge_count(), 6);

    let layout = layout_diagram(&diagram, &LayoutConfig::default());
    assert_eq!(layout.participants.len(), 3);
    assert_eq!(layout.messages.len(), 6);
    assert_eq!(layout.notes.len(), 1);
    assert_eq!(layout.blocks.len(), 1);
    assert_eq!(layout.blocks[0].dividers.len(), 1);
    assert!(layout.messages.iter().any(|m| m.is_self));
}

#[test]
fn parses_and_lays_out_er_diagram() {
    let src = r#"
erDiagram
    CUSTOMER ||--o{ ORDER : places
    ORDER ||--|{ LINE_ITEM : contains
    PRODUCT ||--o{ LINE_ITEM : "referenced by"
    CUSTOMER {
        uuid id PK
        string email UK
        string name
    }
    ORDER {
        uuid id PK
        uuid customer_id FK
        decimal total
    }
"#;
    let diagram = parse_diagram(src).expect("ER diagram should parse");
    assert_eq!(diagram.kind(), DiagramKind::Er);
    assert_eq!(diagram.node_count(), 4);
    assert_eq!(diagram.edge_count(), 3);

    let layout = layout_diagram(&diagram, &LayoutConfig::default());
    assert_eq!(layout.nodes.len(), 4);
    for i in 0..layout.nodes.len() {
        for j in (i + 1)..layout.nodes.len() {
            assert!(!layout.nodes[i].rect.intersects(&layout.nodes[j].rect));
        }
    }
}

#[test]
fn parses_json_architecture_dsl_with_badges_and_layers() {
    let src = r#"{
        "kind": "architecture",
        "title": "AI Agent Runtime",
        "direction": "LR",
        "groups": [
            { "id": "agents", "title": "Agent Plane" },
            { "id": "data", "title": "Data Plane" }
        ],
        "nodes": [
            { "id": "cli", "label": "Developer CLI", "badge": "client", "layer": 0 },
            { "id": "orch", "label": "Orchestrator", "subtitle": "MCP Router", "badge": "agent", "group": "agents", "layer": 1 },
            { "id": "cache", "label": "Session Cache", "badge": "cache", "group": "data", "layer": 2 },
            { "id": "db", "label": "Vector Store", "shape": "cylinder", "badge": "db", "group": "data", "layer": 2 }
        ],
        "edges": [
            { "from": "cli", "to": "orch", "label": "stdio JSON-RPC" },
            { "from": "orch", "to": "cache", "label": "state" },
            { "from": "orch", "to": "db", "label": "embeddings", "style": "dashed" }
        ]
    }"#;

    let diagram = parse_diagram(src).expect("JSON architecture DSL should parse");
    assert_eq!(diagram.kind(), DiagramKind::Architecture);
    if let Diagram::Graph(ref g) = diagram {
        assert_eq!(g.direction, Direction::LR);
        let orch = g.nodes.iter().find(|n| n.id == "orch").unwrap();
        assert_eq!(orch.badge, IconBadge::Agent);
        assert_eq!(orch.subtitle.as_deref(), Some("MCP Router"));
    }

    let layout = layout_diagram(&diagram, &LayoutConfig::default());
    assert_eq!(layout.layer_count, 3);
    assert_eq!(layout.groups.len(), 2);
}

#[test]
fn layout_is_strictly_deterministic() {
    let src = r#"
flowchart LR
    A[请求网关 Gateway] --> B(认证服务 Auth)
    A --> C(限流器 Rate Limit)
    B --> D[(用户数据库)]
    C --> E[业务核心服务]
    B --> E
    E --> D
"#;
    let d1 = parse_diagram(src).unwrap();
    let l1 = layout_diagram(&d1, &LayoutConfig::default());
    let j1 = serde_json::to_string(&l1).unwrap();

    for _ in 0..10 {
        let d2 = parse_diagram(src).unwrap();
        let l2 = layout_diagram(&d2, &LayoutConfig::default());
        let j2 = serde_json::to_string(&l2).unwrap();
        assert_eq!(j1, j2, "layout must be byte-for-byte deterministic");
    }
}

#[test]
fn enforces_limits_and_reports_line_column_on_errors() {
    let tiny = Limits {
        max_nodes: 2,
        ..Limits::default()
    };
    let err = parse_diagram_with_limits("flowchart TD\nA --> B\nB --> C", tiny).unwrap_err();
    assert!(matches!(
        err,
        ParseError::LimitExceeded { kind: "nodes", .. }
    ));

    let syn = parse_diagram("flowchart TD\nA[unclosed").unwrap_err();
    match syn {
        ParseError::Syntax { line, column, .. } => {
            assert_eq!(line, 2);
            assert!(column >= 1);
        }
        other => panic!("expected syntax error with line/column, got {other:?}"),
    }
}

proptest! {
    #[test]
    fn parser_never_panics_on_arbitrary_utf8(input in ".*") {
        let _ = parse_diagram(&input);
    }

    #[test]
    fn parser_never_panics_on_mermaid_like_fuzz(
        header in prop_oneof!["flowchart TD\n", "flowchart LR\n", "sequenceDiagram\n", "erDiagram\n"],
        body in ".{0,256}"
    ) {
        let full = format!("{header}{body}");
        if let Ok(d) = parse_diagram(&full) {
            let _ = layout_diagram(&d, &LayoutConfig::default());
        }
    }
}
