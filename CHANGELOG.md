# Changelog

All notable changes to `diagram-craft` are documented in this file.

## [1.0.0] - 2026-12-31

### Added
- **3-crate pure-Rust workspace** (`diagram-core`, `diagram-render`, `diagram-craft-cli`) with zero Node, zero Chromium, zero Graphviz, and zero async runtime overhead.
- **4 developer diagram types** via both Mermaid subset and structured JSON Architecture DSL:
  - Flowchart & Layered Architecture (`flowchart TD/LR/BT/RL`, nested `subgraph`, 7 shapes, semantic icon badges, `classDef`/`class`)
  - Sequence Diagram (`participant`/`actor`, sync/async/dashed/cross arrows, activations, `Note`, self-calls, nested `alt`/`else`/`opt`/`loop`/`par`/`rect`)
  - Entity-Relationship Diagram (`erDiagram`, entity attribute cards with `PK`/`FK`/`UK` badges, crow's-foot cardinalities)
  - Declarative JSON Architecture DSL with explicit layer hints, subtitles, and badges
- **Deterministic layout engine** (`BTreeMap` / indexed `Vec` throughout) producing byte-for-byte identical SVG and coordinates across platforms and runs, with CJK-aware text width metrics.
- **Publication-grade multi-backend renderer**:
  - Clean SVG with 4 curated themes (`editorial`, `github-dark`, `blueprint`, `mono`) and optional dot grid
  - Pure-Rust Retina PNG (`resvg` + `tiny-skia`) with embedded open-source Noto Sans TTF fallback for headless Linux / CI containers, custom `--font`, and automatic system font loading for CJK
  - Unicode Box-Drawing ASCII renderer for terminals and PRs
- **Geometric visual lint & semantic verifier** (`verify` / `lint` and `render --strict`) catching `node-overlap`, `group-overlap`, `text-overflow`, `edge-crosses-node`, `excessive-crossings`, `aspect-ratio`, `canvas-bounds`, `orphan-node`, `duplicate-edge`, `undefined-reference`, and `long-label` with actionable fix suggestions.
- **Auto-healer & canonical formatter** (`heal`, `fmt`) repairing common LLM Mermaid issues, wrapping long CJK/ASCII labels, and auto-optimizing `TD`/`LR` flow direction.
- **Semantic IR structural diff** (`diff`) with ANSI terminal, JSON, and PR-ready Markdown outputs.
- **Zero-dependency stdio JSON-RPC 2.0 MCP Server** (`diagram-craft mcp`) exposing `render_diagram`, `verify_diagram`, `heal_diagram`, `inspect_diagram`, and `diff_diagrams`, verified by real subprocess E2E tests.
- **Agent ecosystem integration**: `SKILL.md`, `diagram-craft skill print`, `diagram-craft mcp-config`, and reproducible `diagram-craft bench`.
