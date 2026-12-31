pub mod json_dsl;
pub mod mermaid_er;
pub mod mermaid_flow;
pub mod mermaid_seq;

use crate::ir::{Diagram, Limits, ParseError};

/// Parse a Mermaid diagram or diagram-craft JSON DSL with default safety limits.
pub fn parse_diagram(input: &str) -> Result<Diagram, ParseError> {
    parse_diagram_with_limits(input, Limits::default())
}

/// Parse a Mermaid diagram or diagram-craft JSON DSL with custom safety limits.
pub fn parse_diagram_with_limits(input: &str, limits: Limits) -> Result<Diagram, ParseError> {
    if input.len() > limits.max_input_bytes {
        return Err(ParseError::LimitExceeded {
            kind: "input_bytes",
            actual: input.len(),
            limit: limits.max_input_bytes,
        });
    }

    let cleaned = input.strip_prefix('\u{feff}').unwrap_or(input);
    if cleaned.trim().is_empty() {
        return Err(ParseError::EmptyInput);
    }

    let (frontmatter_title, body_start_line, body) = extract_frontmatter(cleaned);
    let trimmed = body.trim_start();
    if trimmed.is_empty() {
        return Err(ParseError::EmptyInput);
    }

    if trimmed.starts_with('{') {
        let mut diagram = json_dsl::parse_json_dsl(trimmed, limits)?;
        if diagram.title().is_none() {
            if let Some(t) = frontmatter_title {
                set_title(&mut diagram, t);
            }
        }
        return Ok(diagram);
    }

    // Find the first non-empty, non-comment line to detect Mermaid diagram type.
    for (idx, raw_line) in body.lines().enumerate() {
        let line_no = body_start_line + idx;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("%%") {
            continue;
        }
        let first_word = line.split_whitespace().next().unwrap_or("");
        let mut diagram = match first_word {
            "flowchart" | "graph" => {
                mermaid_flow::parse_mermaid_flowchart(body, body_start_line, limits)?
            }
            "sequenceDiagram" => {
                mermaid_seq::parse_mermaid_sequence(body, body_start_line, limits)?
            }
            "erDiagram" => mermaid_er::parse_mermaid_er(body, body_start_line, limits)?,
            other => {
                return Err(ParseError::syntax(
                    line_no,
                    1,
                    format!(
                        "unsupported diagram header '{other}'; expected 'flowchart', 'graph', 'sequenceDiagram', 'erDiagram', or JSON DSL starting with '{{'"
                    ),
                ));
            }
        };
        if diagram.title().is_none() {
            if let Some(t) = frontmatter_title {
                set_title(&mut diagram, t);
            }
        }
        return Ok(diagram);
    }

    Err(ParseError::EmptyInput)
}

fn set_title(diagram: &mut Diagram, title: String) {
    match diagram {
        Diagram::Graph(g) => g.title = Some(title),
        Diagram::Sequence(s) => s.title = Some(title),
    }
}

/// Optional YAML frontmatter (`---\ntitle: My Diagram\n---`).
fn extract_frontmatter(input: &str) -> (Option<String>, usize, &str) {
    let mut lines = input.split_inclusive('\n');
    let Some(first) = lines.next() else {
        return (None, 1, input);
    };
    if first.trim() != "---" {
        return (None, 1, input);
    }

    let mut offset = first.len();
    let mut line_no = 2usize;
    let mut title = None;

    for line in lines {
        offset += line.len();
        line_no += 1;
        let t = line.trim();
        if t == "---" {
            return (title, line_no, &input[offset..]);
        }
        if let Some(rest) = t.strip_prefix("title:") {
            let val = rest.trim().trim_matches('"').trim_matches('\'').trim();
            if !val.is_empty() {
                title = Some(val.to_string());
            }
        }
    }

    (None, 1, input)
}
