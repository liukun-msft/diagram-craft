use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

fn bin_path() -> &'static str {
    env!("CARGO_BIN_EXE_diagram-craft")
}

#[test]
fn mcp_stdio_e2e_covers_all_five_tools() {
    let mut child = Command::new(bin_path())
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to spawn diagram-craft mcp");

    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);

    let send_and_recv = |stdin: &mut std::process::ChildStdin,
                         reader: &mut BufReader<std::process::ChildStdout>,
                         msg: Value|
     -> Value {
        writeln!(stdin, "{msg}").unwrap();
        stdin.flush().unwrap();
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        serde_json::from_str(&line).expect("server response must be valid JSON-RPC")
    };

    // 1. initialize
    let init = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "e2e-test", "version": "1.0" }
            }
        }),
    );
    assert_eq!(init["result"]["serverInfo"]["name"], "diagram-craft");

    // 2. notifications/initialized (no response expected)
    writeln!(
        stdin,
        "{}",
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })
    )
    .unwrap();
    stdin.flush().unwrap();

    // 3. ping
    let ping = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }),
    );
    assert!(ping.get("result").is_some());

    // 4. tools/list
    let list = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list" }),
    );
    let tools = list["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    for expected in [
        "render_diagram",
        "verify_diagram",
        "heal_diagram",
        "inspect_diagram",
        "diff_diagrams",
    ] {
        assert!(names.contains(&expected), "missing MCP tool '{expected}'");
    }

    // 5. inspect_diagram
    let sample =
        "flowchart LR\nA[Gateway] --> B(Auth)\nA --> C(Orders)\nB --> D[(Postgres)]\nC --> D";
    let inspect = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": { "name": "inspect_diagram", "arguments": { "source": sample } }
        }),
    );
    assert_eq!(inspect["result"]["isError"], false);
    let inspect_txt = inspect["result"]["content"][0]["text"].as_str().unwrap();
    let inspect_val: Value = serde_json::from_str(inspect_txt).unwrap();
    assert_eq!(inspect_val["node_count"], 4);
    assert_eq!(inspect_val["verify_passed"], true);

    // 6. verify_diagram
    let verify = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": { "name": "verify_diagram", "arguments": { "source": sample, "strict": true } }
        }),
    );
    assert_eq!(verify["result"]["isError"], false);
    let verify_val: Value =
        serde_json::from_str(verify["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(verify_val["ok"], true);

    // 7. heal_diagram
    let broken = "```mermaid\nflowchart\nA[API (v2)] -> B[DB]\n```";
    let heal = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "tools/call",
            "params": { "name": "heal_diagram", "arguments": { "source": broken } }
        }),
    );
    assert_eq!(heal["result"]["isError"], false);
    let heal_val: Value =
        serde_json::from_str(heal["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(heal_val["verify_passed"], true);

    // 8. render_diagram (SVG inline + PNG to temp file + ASCII)
    let tmp_png = std::env::temp_dir().join("diagram_craft_mcp_e2e.png");
    let _ = std::fs::remove_file(&tmp_png);
    let render_png = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "tools/call",
            "params": {
                "name": "render_diagram",
                "arguments": {
                    "source": sample,
                    "format": "png",
                    "theme": "github-dark",
                    "strict": true,
                    "output_path": tmp_png.to_string_lossy()
                }
            }
        }),
    );
    assert_eq!(render_png["result"]["isError"], false);
    let png_bytes = std::fs::read(&tmp_png).expect("MCP should have written PNG file");
    assert_eq!(&png_bytes[0..8], b"\x89PNG\r\n\x1a\n");
    let _ = std::fs::remove_file(&tmp_png);

    // 9. diff_diagrams
    let updated = "flowchart LR\nA[Edge Gateway] --> B(Auth)\nA --> C(Orders)\nB --> R[(Redis)]\nB --> D[(Postgres)]\nC --> D";
    let diff = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({
            "jsonrpc": "2.0",
            "id": 8,
            "method": "tools/call",
            "params": {
                "name": "diff_diagrams",
                "arguments": { "old_source": sample, "new_source": updated, "format": "markdown" }
            }
        }),
    );
    assert_eq!(diff["result"]["isError"], false);
    let diff_val: Value =
        serde_json::from_str(diff["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(diff_val["has_changes"], true);
    assert!(diff_val["markdown"]
        .as_str()
        .unwrap()
        .contains("Added node"));

    drop(stdin);
    let status = child.wait().expect("child should exit cleanly on EOF");
    assert!(status.success());
}
