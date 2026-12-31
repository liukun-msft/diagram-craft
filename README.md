# diagram-craft

**A tiny pure-Rust diagram engine for AI agents — deterministic layout, publication-grade SVG/PNG/ASCII export, and automatic overlap/clipping lint. Zero Node, zero Chromium. CLI + MCP Server + Skill.**

[![CI](https://github.com/liukun-msft/diagram-craft/actions/workflows/ci.yml/badge.svg)](https://github.com/liukun-msft/diagram-craft/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/liukun-msft/diagram-craft?display_name=tag)](https://github.com/liukun-msft/diagram-craft/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-1.82%2B-orange.svg)](Cargo.toml)

![diagram-craft terminal demo](docs/demo.gif)

---

## Why `diagram-craft`?

AI coding agents generate architecture diagrams, flowcharts, sequence diagrams, and ER models every day — yet existing rendering pipelines fail them in three painful ways:

1. **Bloated runtime**: Mermaid CLI pulls in Node.js + Puppeteer + headless Chromium (~350 MB, ~2.5 s cold start) and breaks in minimal containers or air-gapped CI.
2. **Blind generation**: Agents cannot *see* overlapping nodes, clipped labels, edges slicing across boxes, or 7:1 stretched canvases before committing broken diagrams.
3. **Noisy Git diffs**: Reformatting a single Mermaid line produces unreadable diffs with zero structural insight.

`diagram-craft` solves all three in a **single 5.2 MB pure-Rust binary** with an **embedded open-source Noto Sans font fallback**, **byte-for-byte deterministic layout**, a **geometric visual linter (`verify --strict`)**, an **auto-healer (`heal`)**, a **semantic IR diff (`diff`)**, and a **native stdio MCP server (`diagram-craft mcp`)**.

---

## Visual Gallery (100% Self-Rendered & `verify --strict` Certified)

Every image below was parsed, laid out, verified with **0 errors / 0 warnings / 0 crossings**, and rendered directly by `diagram-craft` itself (zero Chromium):

### 1. Layered AI Agent Architecture (`editorial` Retina 2x PNG + `github-dark` SVG)

![AI Agent Architecture - Editorial Light](docs/examples/ai-agent-architecture.png)

<details>
<summary>View GitHub Dark SVG theme & source JSON DSL</summary>

![AI Agent Architecture - GitHub Dark](docs/examples/ai-agent-architecture-dark.svg)

Source: [`docs/examples/ai-agent-architecture.json`](docs/examples/ai-agent-architecture.json)

</details>

### 2. OAuth2 & Payment Checkout Sequence (`editorial` SVG)

![OAuth2 & Payment Checkout Sequence](docs/examples/payment-sequence.svg)

### 3. E-Commerce Domain ER Model (`blueprint` SVG)

![E-Commerce Domain ER Model](docs/examples/ecommerce-er.svg)

### 4. Instant Terminal / PR Unicode ASCII Preview

```text
  OAuth2 & Payment Checkout Sequence

  ╭──────────╮            ╭──────────────╮          ╭─────────────╮    ╭─────────────────╮
  │ Customer │            │ Checkout API │          │ OAuth2 Auth │    │ Payment Gateway │
  ╰──────────╯            ╰──────────────╯          ╰─────────────╯    ╰─────────────────╯
        │    POST /v1/checkout    │                        │                    │
        │────────────────────────►│                        │                    │
        │                         │  Verify JWT & scopes   │                    │
        │                         │───────────────────────►│                    │
        │                         │  200 Active session    │                    │
        │                         │◄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄│                    │
        │                         │             Authorize & capture             │
        │                         │────────────────────────────────────────────►│
        │                         │               200 tx_settled                │
        │                         │◄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄│
        │                         │──┐ Append ledger event │                    │
        │                         │◄─┘                     │                    │
        │   201 Receipt issued    │                        │                    │
        │◄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄│                        │                    │
```

---

## Benchmarks & Footprint

Measured with `diagram-craft bench -n 25` on Windows x64 (`rustc 1.100.1`, `--release` with `lto = "thin"`, `strip = true`, `codegen-units = 1`):

| Metric | Node + `mmdc` + Chromium | `diagram-craft` (Pure Rust) |
|---|---|---|
| Runtime footprint | ~350 MB (Node + Puppeteer + Chromium) | **5.21 MB** single binary (incl. embedded font) |
| External dependencies | Node, Chromium, system fonts | **Zero** |
| Cold-start CLI → SVG | ~2,200–3,000 ms | **25 ms** (**0.20 ms** in-process) |
| Cold-start CLI → 2x PNG (`--strict`) | ~2,500–3,500 ms | **52 ms** (**14–24 ms** in-process) |
| Headless Linux/Docker PNG text | Breaks without OS fonts | **Built-in Noto Sans TTF fallback** |
| Byte-for-byte deterministic layout | No (browser font/engine drift) | **Yes** (`BTreeMap` / indexed `Vec`) |
| Overlap / clipping visual lint | None | **Built-in geometric `verify --strict`** |

Reproduce locally anytime:

```bash
diagram-craft bench -n 25
```

```text
diagram-craft v1.0.0 benchmark (25 iterations) | binary size: 5.21 MB

Diagram                Nodes Edges    Parse    Layout    Verify      SVG   PNG (2x)    ASCII
--------------------------------------------------------------------------------------------
architecture-json          6     6   0.05ms    0.06ms    0.01ms   0.08ms    15.86ms   0.04ms
flowchart-subgraphs        8     8   0.04ms    0.06ms    0.02ms   0.05ms    14.00ms   0.03ms
sequence-checkout          4     7   0.03ms    0.03ms    0.01ms   0.05ms    23.51ms   0.03ms
er-ecommerce               4     3   0.02ms    0.03ms    0.01ms   0.07ms    15.49ms   0.04ms
```

---

## 10-Second Quick Start

### Install

Download a prebuilt binary for **Linux x64**, **macOS arm64**, **macOS x64**, or **Windows x64** from [GitHub Releases](https://github.com/liukun-msft/diagram-craft/releases/latest), or build from source:

```bash
git clone https://github.com/liukun-msft/diagram-craft.git
cd diagram-craft
cargo install --path crates/cli
```

### Core CLI Commands

```bash
# 1. Verify layout geometry & semantic hygiene (JSON for CI / AI agents)
diagram-craft verify docs/examples/ai-agent-architecture.json --strict
diagram-craft verify docs/examples/ai-agent-architecture.json --json

# 2. Auto-repair malformed AI Mermaid, wrap long CJK/ASCII labels & optimize TD/LR
diagram-craft heal draft.mmd -o clean.mmd

# 3. Render with strict pre-flight visual gate (refuses broken output)
diagram-craft render clean.mmd -o arch.svg --theme editorial --grid --strict
diagram-craft render clean.mmd -o arch.png --theme github-dark --scale 2 --strict
diagram-craft render clean.mmd --format ascii

# 4. Semantic IR diff (ignores whitespace / formatting noise)
diagram-craft diff v1.mmd v2.mmd
diagram-craft diff v1.mmd v2.mmd --markdown

# 5. Deterministic canonical formatter & JSON inspector
diagram-craft fmt arch.mmd --in-place
diagram-craft inspect arch.mmd
```

### Curated Themes

| Theme | Flag | Aesthetic |
|---|---|---|
| **Editorial Light** *(default)* | `--theme editorial` | Clean technical publication white canvas, crisp slate strokes, pastel semantic badges |
| **GitHub Dark** | `--theme github-dark` | Native `#0D1117` dark canvas tuned for GitHub dark mode |
| **Blueprint** | `--theme blueprint` | Deep engineering blueprint `#0E1F3D` with cyan lines and dot grid |
| **Monochrome** | `--theme mono` | High-contrast academic paper / print-ready grayscale |

---

## AI Agent Integration (MCP Server + `SKILL.md`)

`diagram-craft` ships with a **zero-dependency synchronous stdio JSON-RPC 2.0 MCP Server** exposing 5 compact, token-efficient tools:

- `render_diagram` — Parse, lay out, optional strict verify, and export SVG / PNG / ASCII
- `verify_diagram` — Geometric visual lint (`node-overlap`, `group-overlap`, `text-overflow`, `edge-crosses-node`, `excessive-crossings`, `aspect-ratio`, `canvas-bounds`) + semantic checks with exact bounding boxes and fix suggestions
- `heal_diagram` — Repair common LLM Mermaid mistakes, wrap long labels, and optimize `TD`/`LR`
- `inspect_diagram` — Low-token structural & geometric summary
- `diff_diagrams` — Semantic IR diff between diagram versions

### Ready-to-Paste MCP Configuration

Generate config for any client via `diagram-craft mcp-config --client <claude|copilot|codex|cursor>`:

**Claude Code / GitHub Copilot CLI / Cursor (`mcp.json`)**:

```json
{
  "mcpServers": {
    "diagram-craft": {
      "command": "diagram-craft",
      "args": ["mcp"]
    }
  }
}
```

**OpenAI Codex (`~/.codex/config.toml`)**:

```toml
[mcp_servers.diagram-craft]
command = "diagram-craft"
args = ["mcp"]
```

**Agent Skill (`SKILL.md`)**:

Copy [`SKILL.md`](SKILL.md) into your agent's skills directory, or print the embedded copy from anywhere:

```bash
diagram-craft skill print > ~/.copilot/skills/diagram-craft/SKILL.md
```

---

## Architecture

```text
diagram-craft (Cargo Workspace)
├── crates/diagram-core     # Unified IR, Mermaid & JSON DSL parsers, CJK-aware metrics,
│                           # deterministic Sugiyama & Sequence layout, verify, heal/fmt, diff
├── crates/diagram-render   # Editorial/Dark/Blueprint/Mono SVG, pure-Rust resvg PNG
│                           # (embedded Noto Sans fallback + CJK auto-load), Unicode ASCII
└── crates/cli              # `diagram-craft` CLI, zero-dep stdio MCP server, skill, bench
```

### Key Engineering Guarantees

- **Zero headless font blanks**: Always embeds open-source Noto Sans Regular TTF (`ttf-noto-sans`), supports `--font <path>`, and automatically loads system fonts when CJK / non-Latin glyphs are detected.
- **CJK-aware text sizing**: Measures CJK ideographs, Kana, Hangul, fullwidth forms, and wide/narrow ASCII glyphs independently across multi-line labels so boxes never clip.
- **Strict determinism**: Uses `BTreeMap` / `BTreeSet` / indexed `Vec` exclusively — never `HashMap` iteration order — ensuring reproducible Git diffs and CI snapshots.
- **Hardened against hostile inputs**: Enforces bounded input bytes, node/edge counts, label length, and nesting depth, reporting 1-based line/column syntax errors and verified with `proptest` fuzzing.

---

## License

MIT — see [LICENSE](LICENSE).

