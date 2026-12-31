use anyhow::Result;
use diagram_core::{layout_diagram, parse_diagram, verify_diagram, LayoutConfig};
use diagram_render::{render_ascii, render_png, render_svg, PngOptions, SvgOptions, ThemeName};
use serde::Serialize;
use std::time::Instant;

#[derive(Debug, Serialize)]
pub struct BenchRow {
    pub name: &'static str,
    pub nodes: usize,
    pub edges: usize,
    pub parse_ms: f64,
    pub layout_ms: f64,
    pub verify_ms: f64,
    pub svg_ms: f64,
    pub png_2x_ms: f64,
    pub ascii_ms: f64,
}

#[derive(Debug, Serialize)]
pub struct BenchReport {
    pub iterations: usize,
    pub binary_size_bytes: Option<u64>,
    pub rows: Vec<BenchRow>,
}

const BENCH_CASES: &[(&str, &str)] = &[
    (
        "architecture-json",
        r#"{
            "kind": "architecture",
            "title": "AI Agent Microservices",
            "direction": "LR",
            "groups": [
                { "id": "edge", "title": "Edge" },
                { "id": "agents", "title": "Agent Plane" },
                { "id": "data", "title": "Storage" }
            ],
            "nodes": [
                { "id": "cli", "label": "Copilot CLI", "badge": "client", "group": "edge", "layer": 0 },
                { "id": "gw", "label": "API Gateway", "badge": "gateway", "group": "edge", "layer": 1 },
                { "id": "orch", "label": "Orchestrator", "subtitle": "MCP Router", "badge": "agent", "group": "agents", "layer": 2 },
                { "id": "lint", "label": "Visual Verifier", "badge": "service", "group": "agents", "layer": 2 },
                { "id": "cache", "label": "Redis Cache", "badge": "cache", "group": "data", "layer": 3 },
                { "id": "db", "label": "PostgreSQL", "shape": "cylinder", "badge": "db", "group": "data", "layer": 3 }
            ],
            "edges": [
                { "from": "cli", "to": "gw", "label": "HTTPS" },
                { "from": "gw", "to": "orch", "label": "JSON-RPC" },
                { "from": "gw", "to": "lint", "label": "gRPC" },
                { "from": "orch", "to": "cache", "label": "state" },
                { "from": "orch", "to": "db", "label": "persist" },
                { "from": "lint", "to": "db", "label": "metrics", "style": "dashed" }
            ]
        }"#,
    ),
    (
        "flowchart-subgraphs",
        r#"flowchart TD
            subgraph intake [Request Intake]
                U([User]) --> GW[Edge Gateway]
                GW --> AUTH(OAuth2 Auth)
            end
            subgraph workers [Execution]
                AUTH --> DEC{Authorized?}
                DEC -->|Yes| Q{{Task Queue}}
                Q --> W1[Worker A]
                Q --> W2[Worker B]
                W1 --> DB[(Primary DB)]
                W2 --> DB
            end"#,
    ),
    (
        "sequence-checkout",
        r#"sequenceDiagram
            title Payment Checkout Flow
            actor U as Customer
            participant API as Checkout API
            participant RISK as Fraud Engine
            participant PG as Payment Gateway
            U->>+API: POST /v1/orders
            API->>+RISK: Score transaction
            RISK-->>-API: score=0.04 (allow)
            alt Approved
                API->>+PG: Authorize & Capture
                PG-->>-API: 200 Captured
                API-->>U: 201 Order Confirmed
            else Declined
                API-->>-U: 402 Payment Declined
            end"#,
    ),
    (
        "er-ecommerce",
        r#"erDiagram
            CUSTOMER ||--o{ ORDER : places
            ORDER ||--|{ LINE_ITEM : contains
            PRODUCT ||--o{ LINE_ITEM : "ordered in"
            CUSTOMER {
                uuid id PK
                string email UK
                string full_name
            }
            ORDER {
                uuid id PK
                uuid customer_id FK
                decimal total_usd
                string status
            }
            LINE_ITEM {
                uuid id PK
                uuid order_id FK
                uuid product_id FK
                int quantity
            }
            PRODUCT {
                uuid id PK
                string sku UK
                decimal price_usd
            }"#,
    ),
];

pub fn run_bench(iterations: usize, as_json: bool) -> Result<()> {
    let iters = iterations.max(1);
    let layout_cfg = LayoutConfig::default();
    let svg_opts = SvgOptions {
        theme: ThemeName::Editorial,
        show_grid: false,
    };
    let png_opts = PngOptions {
        svg: svg_opts.clone(),
        scale: 2.0,
        font_path: None,
        load_system_fonts: Some(false),
    };

    let mut rows = Vec::with_capacity(BENCH_CASES.len());

    for &(name, src) in BENCH_CASES {
        let mut parse_ns = 0u128;
        let mut layout_ns = 0u128;
        let mut verify_ns = 0u128;
        let mut svg_ns = 0u128;
        let mut png_ns = 0u128;
        let mut ascii_ns = 0u128;

        let mut nodes = 0usize;
        let mut edges = 0usize;

        for _ in 0..iters {
            let t0 = Instant::now();
            let d = parse_diagram(src)?;
            parse_ns += t0.elapsed().as_nanos();

            nodes = d.node_count();
            edges = d.edge_count();

            let t1 = Instant::now();
            let l = layout_diagram(&d, &layout_cfg);
            layout_ns += t1.elapsed().as_nanos();

            let t2 = Instant::now();
            let _v = verify_diagram(&d, &l);
            verify_ns += t2.elapsed().as_nanos();

            let t3 = Instant::now();
            let _s = render_svg(&l, &svg_opts);
            svg_ns += t3.elapsed().as_nanos();

            let t4 = Instant::now();
            let _p = render_png(&l, &png_opts)?;
            png_ns += t4.elapsed().as_nanos();

            let t5 = Instant::now();
            let _a = render_ascii(&l);
            ascii_ns += t5.elapsed().as_nanos();
        }

        let div = (iters as f64) * 1_000_000.0;
        let r2 = |ns: u128| ((ns as f64 / div) * 100.0).round() / 100.0;
        rows.push(BenchRow {
            name,
            nodes,
            edges,
            parse_ms: r2(parse_ns),
            layout_ms: r2(layout_ns),
            verify_ms: r2(verify_ns),
            svg_ms: r2(svg_ns),
            png_2x_ms: r2(png_ns),
            ascii_ms: r2(ascii_ns),
        });
    }

    let binary_size_bytes = std::env::current_exe()
        .ok()
        .and_then(|p| std::fs::metadata(p).ok())
        .map(|m| m.len());

    let report = BenchReport {
        iterations: iters,
        binary_size_bytes,
        rows,
    };

    if as_json {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }

    if let Some(sz) = report.binary_size_bytes {
        println!(
            "diagram-craft v{} benchmark ({iters} iterations) | binary size: {:.2} MB\n",
            env!("CARGO_PKG_VERSION"),
            sz as f64 / (1024.0 * 1024.0)
        );
    } else {
        println!(
            "diagram-craft v{} benchmark ({iters} iterations)\n",
            env!("CARGO_PKG_VERSION")
        );
    }

    println!(
        "{:<22} {:>5} {:>5} {:>8} {:>9} {:>9} {:>8} {:>10} {:>8}",
        "Diagram", "Nodes", "Edges", "Parse", "Layout", "Verify", "SVG", "PNG (2x)", "ASCII"
    );
    println!("{}", "-".repeat(92));
    for r in &report.rows {
        println!(
            "{:<22} {:>5} {:>5} {:>6.2}ms {:>7.2}ms {:>7.2}ms {:>6.2}ms {:>8.2}ms {:>6.2}ms",
            r.name,
            r.nodes,
            r.edges,
            r.parse_ms,
            r.layout_ms,
            r.verify_ms,
            r.svg_ms,
            r.png_2x_ms,
            r.ascii_ms
        );
    }

    Ok(())
}
