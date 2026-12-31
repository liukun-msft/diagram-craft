---
name: diagram-craft
description: Deterministic pure-Rust diagram engine for AI agents. Use when creating, verifying, repairing, diffing, or rendering architecture diagrams, flowcharts, sequence diagrams, or ER diagrams to SVG, PNG, or Unicode ASCII without Node or Chromium.
---

# diagram-craft

Use `diagram-craft` whenever you need **publication-grade, byte-for-byte deterministic diagrams** with automated visual quality checks (zero overlap, zero clipped text, zero edges cutting through nodes).

## Recommended Agent Loop

1. **Draft** the diagram in Mermaid (`flowchart`, `sequenceDiagram`, `erDiagram`) or structured JSON Architecture DSL.
2. **Verify** before showing or saving (`verify_diagram` MCP tool or `diagram-craft verify <file> --json --strict`).
3. **Heal** if syntax issues, long labels, or extreme aspect ratios are flagged (`heal_diagram` MCP tool or `diagram-craft heal <file> -i`).
4. **Render** with strict visual gating (`render_diagram` MCP tool or `diagram-craft render <file> -o out.svg --strict`).
5. **Diff** architecture revisions semantically (`diff_diagrams` MCP tool or `diagram-craft diff old.mmd new.mmd --markdown`).

## MCP Tools (`diagram-craft mcp`)

| Tool | Purpose |
|---|---|
| `render_diagram` | Parse, lay out, optionally strict-verify, and export SVG / PNG / Unicode ASCII with compact metrics |
| `verify_diagram` | Run geometric visual lint (`node-overlap`, `text-overflow`, `edge-crosses-node`, `excessive-crossings`, `aspect-ratio`) and semantic checks |
| `heal_diagram` | Repair common LLM Mermaid errors, wrap long CJK/ASCII labels, and auto-optimize `TD`/`LR` orientation |
| `inspect_diagram` | Extract low-token structural & geometric summary (nodes, edges, layers, crossings, dimensions) |
| `diff_diagrams` | Compute semantic IR diff (added/removed/modified nodes, edges, groups, sequence steps) |

## CLI Quick Reference

```bash
# Render SVG (themes: editorial, github-dark, blueprint, mono)
diagram-craft render arch.mmd -o arch.svg --theme editorial --strict

# Render Retina 2x PNG (zero Chromium, built-in fallback font)
diagram-craft render arch.mmd -o arch.png --scale 2 --strict

# Terminal / PR Unicode ASCII preview
diagram-craft render arch.mmd --format ascii

# Visual & semantic lint (JSON for agents / CI)
diagram-craft verify arch.mmd --json --strict

# Auto-repair malformed Mermaid & wrap long labels
diagram-craft heal draft.mmd -o clean.mmd

# Semantic architecture diff for PRs
diagram-craft diff v1.mmd v2.mmd --markdown
```

## Supported Diagram Types & Tips

- **Flowchart / Architecture (`flowchart TD|LR|BT|RL`)**: supports nested `subgraph`, shapes `[]`, `()`, `{}`, `[()]`, `([])`, `{{}}`, `(())`, badges `@{ icon: "db", subtitle: "PostgreSQL" }`, and `classDef`/`class`.
- **Sequence (`sequenceDiagram`)**: supports `participant`/`actor`, `->>`/`-->>`/`->`/`-->`, `activate`/`deactivate` (`+`/`-`), `Note left/right/over`, self-calls, and nested `alt`/`else`/`opt`/`loop`/`par`/`rect`.
- **ER (`erDiagram`)**: supports entity attribute blocks (`type name PK|FK`) and crow's-foot cardinalities (`||--o{`, `}|--|{`, etc.).
- **JSON Architecture DSL**: `{ "kind": "architecture", "direction": "LR", "groups": [...], "nodes": [{ "id", "label", "subtitle", "badge", "layer", "group" }], "edges": [...] }`.
- Keep single-line labels under ~26 display columns (or let `heal` wrap them with `\n`) to guarantee balanced aspect ratios and clean typography.
