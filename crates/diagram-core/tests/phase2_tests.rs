use diagram_core::layout::{Point, Rect};
use diagram_core::{
    diff_diagrams, format_diagram, format_diff_markdown, format_diff_terminal, heal_diagram,
    layout_diagram, parse_diagram, verify_diagram, verify_layout_geometry, HealOptions,
    LayoutConfig, Severity, VerifyConfig,
};

#[test]
fn verify_passes_cleanly_on_well_formed_diagrams() {
    let src = r#"
flowchart LR
    C([Client]) --> GW[API Gateway]
    GW --> AUTH(Auth Service)
    GW --> ORD(Order Service)
    AUTH --> DB[(Orders DB)]
    ORD --> DB
"#;
    let diagram = parse_diagram(src).unwrap();
    let layout = layout_diagram(&diagram, &LayoutConfig::default());
    let report = verify_diagram(&diagram, &layout);
    assert!(
        report.passed,
        "expected 0 errors, got {:?}",
        report.diagnostics
    );
    assert!(
        report.strict_passed,
        "expected 0 warnings, got {:?}",
        report.diagnostics
    );

    // Also verify heal optimizes an overly stretched LR linear chain into TD.
    let stretched = "flowchart LR\nC([Client]) --> GW[API Gateway]\nGW --> SVC(Order Service)\nSVC --> DB[(Orders DB)]";
    let healed = heal_diagram(stretched, HealOptions::default()).unwrap();
    assert!(
        healed.optimized_direction.is_some(),
        "expected heal to optimize stretched 4-node LR chain direction"
    );
}

#[test]
fn verify_catches_injected_node_overlap_text_overflow_and_edge_crossing_node() {
    let src = "flowchart TD\nA[Start] --> B[Middle]\nB --> C[End]";
    let diagram = parse_diagram(src).unwrap();
    let mut layout = layout_diagram(&diagram, &LayoutConfig::default());

    // 1. Deliberately force node B to overlap node A
    layout.nodes[1].rect = layout.nodes[0].rect;

    // 2. Deliberately force node C's text_rect to overflow its container
    layout.nodes[2].text_rect = Rect::new(
        layout.nodes[2].rect.x,
        layout.nodes[2].rect.y,
        layout.nodes[2].rect.width + 60.0,
        layout.nodes[2].rect.height + 20.0,
    );

    // 3. Deliberately route edge e1 right through node C's rect
    let c_center = Point::new(
        layout.nodes[2].rect.center_x(),
        layout.nodes[2].rect.center_y(),
    );
    layout.edges[0].points = vec![
        Point::new(layout.nodes[2].rect.x - 20.0, c_center.y),
        Point::new(layout.nodes[2].rect.right() + 20.0, c_center.y),
    ];

    let mut diags = Vec::new();
    verify_layout_geometry(&layout, VerifyConfig::default(), &mut diags);

    let codes: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();
    assert!(
        codes.contains(&"node-overlap"),
        "missing node-overlap in {codes:?}"
    );
    assert!(
        codes.contains(&"text-overflow"),
        "missing text-overflow in {codes:?}"
    );
    assert!(
        codes.contains(&"edge-crosses-node"),
        "missing edge-crosses-node in {codes:?}"
    );
    assert!(diags.iter().all(|d| !d.suggestion.is_empty()));
}

#[test]
fn verify_detects_semantic_hygiene_and_extreme_aspect_ratio() {
    let src = r#"
flowchart LR
    A[This is an intentionally extraordinarily long single line node label that should warn] --> B[Step 2]
    A --> B
    B --> C[Step 3]
    C --> D[Step 4]
    D --> E[Step 5]
    E --> F[Step 6]
    ORPHAN[Disconnected Node]
"#;
    let diagram = parse_diagram(src).unwrap();
    let layout = layout_diagram(&diagram, &LayoutConfig::default());
    let report = verify_diagram(&diagram, &layout);

    let codes: Vec<&str> = report.diagnostics.iter().map(|d| d.code.as_str()).collect();
    assert!(
        codes.contains(&"duplicate-edge"),
        "missing duplicate-edge: {codes:?}"
    );
    assert!(
        codes.contains(&"orphan-node"),
        "missing orphan-node: {codes:?}"
    );
    assert!(
        codes.contains(&"long-label"),
        "missing long-label: {codes:?}"
    );
    assert!(
        codes.contains(&"aspect-ratio"),
        "missing aspect-ratio: {codes:?}"
    );
    assert!(report.warnings >= 4);
    assert_eq!(
        report
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .count(),
        0
    );
}

#[test]
fn heal_repairs_malformed_ai_mermaid_and_wraps_long_labels() {
    let broken_ai_output = r#"```mermaid
flowchart
    A[Auth Gateway (OAuth2 / OIDC) with an excessively long description for a single node box] -> B[User Service]
    B ..-> C[(Primary Database)]
```"#;

    // Raw broken input fails strict parsing (fence + bare flowchart + `->` + unquoted parens).
    assert!(parse_diagram(broken_ai_output).is_err());

    let healed =
        heal_diagram(broken_ai_output, HealOptions::default()).expect("heal should succeed");
    assert!(!healed.changes.is_empty());

    // Healed output parses cleanly and passes strict verify!
    let reparsed = parse_diagram(&healed.source).expect("healed output must parse");
    let layout = layout_diagram(&reparsed, &LayoutConfig::default());
    let report = verify_diagram(&reparsed, &layout);
    assert!(
        report.passed,
        "healed diagram should have 0 errors: {:?}",
        report.diagnostics
    );
    assert!(
        !report.diagnostics.iter().any(|d| d.code == "long-label"),
        "long labels should be wrapped by heal"
    );

    // Canonical formatter is idempotent.
    let fmt1 = format_diagram(&reparsed);
    let fmt2 = format_diagram(&parse_diagram(&fmt1).unwrap());
    assert_eq!(fmt1, fmt2);
}

#[test]
fn semantic_diff_ignores_whitespace_and_detects_structural_changes() {
    let v1 = r#"
flowchart TD
    A[API Gateway] -->|HTTP| B(Auth Service)
    B --> C[(Postgres)]
"#;
    let v1_reformatted =
        "flowchart TD\nA[API Gateway]-->|HTTP|B(Auth Service)\nB-->C[(Postgres)]\n";

    let d1 = parse_diagram(v1).unwrap();
    let d1_ref = parse_diagram(v1_reformatted).unwrap();
    let same = diff_diagrams(&d1, &d1_ref);
    assert!(
        !same.has_changes,
        "pure formatting changes must not produce semantic diff"
    );

    let v2 = r#"
flowchart LR
    A[Edge Gateway] -->|gRPC| B(Auth Service)
    B --> R[(Redis Cache)]
    B --> C[(Postgres)]
"#;
    let d2 = parse_diagram(v2).unwrap();
    let diff = diff_diagrams(&d1, &d2);
    assert!(diff.has_changes);
    assert!(diff.direction_change.is_some());
    assert_eq!(diff.added_nodes.len(), 1);
    assert_eq!(diff.modified_nodes.len(), 1);
    assert_eq!(diff.modified_nodes[0].id, "A");
    assert_eq!(diff.modified_edges.len(), 1);
    assert_eq!(diff.added_edges.len(), 1);

    let term = format_diff_terminal(&diff, false);
    assert!(term.contains("Edge Gateway"));
    assert!(term.contains("gRPC"));

    let md = format_diff_markdown(&diff);
    assert!(md.contains("| Nodes / Participants | 1 | 0 | 1 |"));
}

#[test]
fn semantic_diff_works_on_sequence_diagrams() {
    let s1 = parse_diagram("sequenceDiagram\nClient->>API: Login\nAPI-->>Client: 200 OK").unwrap();
    let s2 = parse_diagram(
        "sequenceDiagram\nClient->>API: Login\nAPI->>DB: Lookup user\nDB-->>API: Row\nAPI-->>Client: 200 OK",
    )
    .unwrap();

    let diff = diff_diagrams(&s1, &s2);
    assert!(diff.has_changes);
    assert_eq!(diff.added_nodes.len(), 1);
    assert!(diff
        .sequence_step_changes
        .iter()
        .any(|s| s.tag == "added" && s.step.contains("Lookup user")));
}
