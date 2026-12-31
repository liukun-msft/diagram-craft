use anyhow::Result;
use diagram_core::{
    diff_diagrams, format_diff_markdown, format_diff_terminal, heal_diagram, layout_diagram,
    parse_diagram, verify_diagram, Diagram, HealOptions, LayoutConfig,
};
use diagram_render::{render_ascii, render_png, render_svg, PngOptions, SvgOptions, ThemeName};
use serde_json::{json, Value};
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

const PROTOCOL_VERSION: &str = "2024-11-05";

/// Run the zero-dependency synchronous JSON-RPC 2.0 MCP Server over stdio.
pub fn run_mcp_server() -> Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();

    for line_res in stdin.lock().lines() {
        let line = line_res?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err = json_rpc_error(Value::Null, -32700, format!("Parse error: {e}"));
                writeln!(out, "{err}")?;
                out.flush()?;
                continue;
            }
        };

        if let Some(resp) = handle_request(&req) {
            writeln!(out, "{resp}")?;
            out.flush()?;
        }
    }

    Ok(())
}

fn handle_request(req: &Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or(Value::Null);

    // Notifications (no `id`) do not receive responses per JSON-RPC 2.0.
    if id.is_none() || method.starts_with("notifications/") {
        return None;
    }
    let id = id.unwrap();

    match method {
        "initialize" => Some(json_rpc_result(
            id,
            json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {
                    "tools": {}
                },
                "serverInfo": {
                    "name": "diagram-craft",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }),
        )),
        "ping" => Some(json_rpc_result(id, json!({}))),
        "tools/list" => Some(json_rpc_result(id, json!({ "tools": tool_definitions() }))),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let tool_resp = dispatch_tool(name, &args);
            Some(json_rpc_result(id, tool_resp))
        }
        other => Some(json_rpc_error(
            id,
            -32601,
            format!("Method not found: {other}"),
        )),
    }
}

fn json_rpc_result(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    })
}

fn json_rpc_error(id: Value, code: i32, message: String) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message
        }
    })
}

fn tool_ok(payload: Value) -> Value {
    json!({
        "content": [{
            "type": "text",
            "text": serde_json::to_string_pretty(&payload).unwrap_or_else(|_| payload.to_string())
        }],
        "isError": false
    })
}

fn tool_err(message: impl Into<String>) -> Value {
    json!({
        "content": [{
            "type": "text",
            "text": message.into()
        }],
        "isError": true
    })
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "render_diagram",
            "description": "Parse, deterministically lay out, optionally visual-lint (--strict), and render a Mermaid or JSON DSL diagram to SVG, PNG, or Unicode ASCII.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "source": { "type": "string", "description": "Diagram source in Mermaid (flowchart/sequenceDiagram/erDiagram) or diagram-craft JSON DSL." },
                    "format": { "type": "string", "enum": ["svg", "png", "ascii"], "default": "svg" },
                    "theme": { "type": "string", "enum": ["editorial", "github-dark", "blueprint", "mono", "auto"], "default": "editorial" },
                    "output_path": { "type": "string", "description": "Optional file path to write the rendered artifact." },
                    "scale": { "type": "number", "default": 2.0, "description": "PNG pixel scale multiplier (0.5..=4.0)." },
                    "grid": { "type": "boolean", "default": false, "description": "Include subtle dot grid in SVG/PNG." },
                    "strict": { "type": "boolean", "default": false, "description": "Fail without rendering if geometric verify detects errors." }
                },
                "required": ["source"]
            }
        },
        {
            "name": "verify_diagram",
            "description": "Run deterministic geometric visual lint (node/group overlap, text overflow, edge-crosses-node, crossings, aspect ratio) and semantic checks with actionable fix suggestions.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "source": { "type": "string", "description": "Diagram source in Mermaid or JSON DSL." },
                    "strict": { "type": "boolean", "default": false, "description": "Treat warnings as verification failures." }
                },
                "required": ["source"]
            }
        },
        {
            "name": "heal_diagram",
            "description": "Auto-repair common AI-generated Mermaid syntax issues (fences, arrows, unquoted labels), wrap overly long CJK/ASCII labels, and optimize TD/LR orientation.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "source": { "type": "string", "description": "Draft or malformed diagram source." },
                    "wrap_cols": { "type": "integer", "default": 26, "description": "Max display columns per label line." },
                    "optimize_direction": { "type": "boolean", "default": true, "description": "Auto-toggle TD/LR when aspect ratio or crossings improve." }
                },
                "required": ["source"]
            }
        },
        {
            "name": "inspect_diagram",
            "description": "Extract a compact, low-token structural and geometric summary (kind, nodes, edges, groups, layers, crossings, canvas size, verify status).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "source": { "type": "string", "description": "Diagram source in Mermaid or JSON DSL." }
                },
                "required": ["source"]
            }
        },
        {
            "name": "diff_diagrams",
            "description": "Compute a semantic IR structural diff between two versions of a diagram (ignoring whitespace/formatting).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "old_source": { "type": "string", "description": "Baseline diagram source." },
                    "new_source": { "type": "string", "description": "Updated diagram source." },
                    "format": { "type": "string", "enum": ["markdown", "json", "text"], "default": "markdown" }
                },
                "required": ["old_source", "new_source"]
            }
        }
    ])
}

fn dispatch_tool(name: &str, args: &Value) -> Value {
    match name {
        "render_diagram" => call_render_diagram(args),
        "verify_diagram" => call_verify_diagram(args),
        "heal_diagram" => call_heal_diagram(args),
        "inspect_diagram" => call_inspect_diagram(args),
        "diff_diagrams" => call_diff_diagrams(args),
        other => tool_err(format!("unknown tool '{other}'")),
    }
}

fn call_render_diagram(args: &Value) -> Value {
    let Some(source) = args.get("source").and_then(Value::as_str) else {
        return tool_err("missing required string argument 'source'");
    };
    let format = args.get("format").and_then(Value::as_str).unwrap_or("svg");
    let theme_str = args
        .get("theme")
        .and_then(Value::as_str)
        .unwrap_or("editorial");
    let Some(theme) = ThemeName::parse(theme_str) else {
        return tool_err(format!("unknown theme '{theme_str}'"));
    };
    let scale = args.get("scale").and_then(Value::as_f64).unwrap_or(2.0) as f32;
    let grid = args.get("grid").and_then(Value::as_bool).unwrap_or(false);
    let strict = args.get("strict").and_then(Value::as_bool).unwrap_or(false);
    let output_path = args.get("output_path").and_then(Value::as_str);

    let diagram = match parse_diagram(source) {
        Ok(d) => d,
        Err(e) => return tool_err(format!("parse error: {e}")),
    };
    let layout = layout_diagram(&diagram, &LayoutConfig::default());
    let report = verify_diagram(&diagram, &layout);

    if strict && !report.passed {
        return json!({
            "content": [{
                "type": "text",
                "text": serde_json::to_string_pretty(&json!({
                    "error": "render aborted by strict visual verification",
                    "verify": report
                })).unwrap_or_default()
            }],
            "isError": true
        });
    }

    let svg_opts = SvgOptions {
        theme,
        show_grid: grid,
    };

    match format {
        "svg" => {
            let svg = render_svg(&layout, &svg_opts);
            let bytes = svg.len();
            if let Some(p) = output_path {
                if let Err(e) = write_file(p, svg.as_bytes()) {
                    return tool_err(e);
                }
                tool_ok(json!({
                    "format": "svg",
                    "output_path": p,
                    "bytes": bytes,
                    "width": layout.width,
                    "height": layout.height,
                    "verify_passed": report.passed,
                    "errors": report.errors,
                    "warnings": report.warnings
                }))
            } else {
                tool_ok(json!({
                    "format": "svg",
                    "bytes": bytes,
                    "width": layout.width,
                    "height": layout.height,
                    "verify_passed": report.passed,
                    "errors": report.errors,
                    "warnings": report.warnings,
                    "content": svg
                }))
            }
        }
        "ascii" => {
            let ascii = render_ascii(&layout);
            if let Some(p) = output_path {
                if let Err(e) = write_file(p, ascii.as_bytes()) {
                    return tool_err(e);
                }
            }
            tool_ok(json!({
                "format": "ascii",
                "output_path": output_path,
                "verify_passed": report.passed,
                "errors": report.errors,
                "warnings": report.warnings,
                "content": ascii
            }))
        }
        "png" => {
            let png_opts = PngOptions {
                svg: svg_opts,
                scale,
                font_path: None,
                load_system_fonts: None,
            };
            let png_bytes = match render_png(&layout, &png_opts) {
                Ok(b) => b,
                Err(e) => return tool_err(format!("PNG render failed: {e}")),
            };
            if let Some(p) = output_path {
                if let Err(e) = write_file(p, &png_bytes) {
                    return tool_err(e);
                }
                tool_ok(json!({
                    "format": "png",
                    "output_path": p,
                    "bytes": png_bytes.len(),
                    "scale": scale,
                    "width": (layout.width * scale as f64).ceil() as u32,
                    "height": (layout.height * scale as f64).ceil() as u32,
                    "verify_passed": report.passed,
                    "errors": report.errors,
                    "warnings": report.warnings
                }))
            } else {
                tool_ok(json!({
                    "format": "png",
                    "bytes": png_bytes.len(),
                    "scale": scale,
                    "width": (layout.width * scale as f64).ceil() as u32,
                    "height": (layout.height * scale as f64).ceil() as u32,
                    "verify_passed": report.passed,
                    "errors": report.errors,
                    "warnings": report.warnings,
                    "hint": "Provide 'output_path' to save the PNG file to disk."
                }))
            }
        }
        other => tool_err(format!(
            "unsupported format '{other}'; expected 'svg', 'png', or 'ascii'"
        )),
    }
}

fn call_verify_diagram(args: &Value) -> Value {
    let Some(source) = args.get("source").and_then(Value::as_str) else {
        return tool_err("missing required string argument 'source'");
    };
    let strict = args.get("strict").and_then(Value::as_bool).unwrap_or(false);

    let diagram = match parse_diagram(source) {
        Ok(d) => d,
        Err(e) => return tool_err(format!("parse error: {e}")),
    };
    let layout = layout_diagram(&diagram, &LayoutConfig::default());
    let report = verify_diagram(&diagram, &layout);
    let ok = if strict {
        report.strict_passed
    } else {
        report.passed
    };
    tool_ok(json!({
        "ok": ok,
        "report": report
    }))
}

fn call_heal_diagram(args: &Value) -> Value {
    let Some(source) = args.get("source").and_then(Value::as_str) else {
        return tool_err("missing required string argument 'source'");
    };
    let wrap_cols = args.get("wrap_cols").and_then(Value::as_u64).unwrap_or(26) as usize;
    let optimize_direction = args
        .get("optimize_direction")
        .and_then(Value::as_bool)
        .unwrap_or(true);

    let healed = match heal_diagram(
        source,
        HealOptions {
            wrap_cols,
            optimize_direction,
        },
    ) {
        Ok(h) => h,
        Err(e) => return tool_err(format!("heal failed: {e}")),
    };

    let post_verify = parse_diagram(&healed.source).ok().map(|d| {
        let l = layout_diagram(&d, &LayoutConfig::default());
        verify_diagram(&d, &l)
    });

    tool_ok(json!({
        "source": healed.source,
        "changes": healed.changes,
        "optimized_direction": healed.optimized_direction,
        "verify_passed": post_verify.as_ref().map(|r| r.passed),
        "warnings": post_verify.as_ref().map(|r| r.warnings)
    }))
}

fn call_inspect_diagram(args: &Value) -> Value {
    let Some(source) = args.get("source").and_then(Value::as_str) else {
        return tool_err("missing required string argument 'source'");
    };
    let diagram = match parse_diagram(source) {
        Ok(d) => d,
        Err(e) => return tool_err(format!("parse error: {e}")),
    };
    let layout = layout_diagram(&diagram, &LayoutConfig::default());
    let report = verify_diagram(&diagram, &layout);

    let node_ids: Vec<String> = match &diagram {
        Diagram::Graph(g) => g.nodes.iter().map(|n| n.id.clone()).collect(),
        Diagram::Sequence(s) => s.participants.iter().map(|p| p.id.clone()).collect(),
    };
    let group_ids: Vec<String> = layout.groups.iter().map(|g| g.group.id.clone()).collect();

    tool_ok(json!({
        "kind": layout.kind.as_str(),
        "title": layout.title,
        "direction": layout.direction.as_str(),
        "node_count": diagram.node_count(),
        "edge_count": diagram.edge_count(),
        "group_count": layout.groups.len(),
        "layer_count": layout.layer_count,
        "crossing_count": layout.crossing_count,
        "width": layout.width,
        "height": layout.height,
        "aspect_ratio": report.metrics.aspect_ratio,
        "node_ids": node_ids,
        "group_ids": group_ids,
        "verify_passed": report.passed,
        "errors": report.errors,
        "warnings": report.warnings
    }))
}

fn call_diff_diagrams(args: &Value) -> Value {
    let Some(old_source) = args.get("old_source").and_then(Value::as_str) else {
        return tool_err("missing required string argument 'old_source'");
    };
    let Some(new_source) = args.get("new_source").and_then(Value::as_str) else {
        return tool_err("missing required string argument 'new_source'");
    };
    let format = args
        .get("format")
        .and_then(Value::as_str)
        .unwrap_or("markdown");

    let d1 = match parse_diagram(old_source) {
        Ok(d) => d,
        Err(e) => return tool_err(format!("old_source parse error: {e}")),
    };
    let d2 = match parse_diagram(new_source) {
        Ok(d) => d,
        Err(e) => return tool_err(format!("new_source parse error: {e}")),
    };
    let diff = diff_diagrams(&d1, &d2);

    match format {
        "json" => tool_ok(serde_json::to_value(&diff).unwrap_or_default()),
        "text" => tool_ok(json!({
            "has_changes": diff.has_changes,
            "diff": format_diff_terminal(&diff, false)
        })),
        _ => tool_ok(json!({
            "has_changes": diff.has_changes,
            "markdown": format_diff_markdown(&diff)
        })),
    }
}

fn write_file(path_str: &str, bytes: &[u8]) -> Result<(), String> {
    let path = PathBuf::from(path_str);
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create directory '{}': {e}", parent.display()))?;
        }
    }
    fs::write(&path, bytes).map_err(|e| format!("failed to write '{}': {e}", path.display()))
}
