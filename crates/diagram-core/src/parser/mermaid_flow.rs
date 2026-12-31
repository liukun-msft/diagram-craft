use crate::ir::{
    normalize_label, ArrowKind, Diagram, DiagramKind, Direction, Edge, EdgeStyle, GraphDiagram,
    Group, IconBadge, Limits, Node, NodeShape, ParseError, Span, StyleClass,
};
use std::collections::BTreeMap;

struct FlowBuilder {
    limits: Limits,
    kind: DiagramKind,
    title: Option<String>,
    direction: Direction,
    nodes: Vec<Node>,
    node_index: BTreeMap<String, usize>,
    edges: Vec<Edge>,
    groups: Vec<Group>,
    group_index: BTreeMap<String, usize>,
    group_stack: Vec<String>,
    classes: BTreeMap<String, StyleClass>,
    warnings: Vec<String>,
}

impl FlowBuilder {
    fn new(direction: Direction, limits: Limits) -> Self {
        Self {
            limits,
            kind: DiagramKind::Flowchart,
            title: None,
            direction,
            nodes: Vec::new(),
            node_index: BTreeMap::new(),
            edges: Vec::new(),
            groups: Vec::new(),
            group_index: BTreeMap::new(),
            group_stack: Vec::new(),
            classes: BTreeMap::new(),
            warnings: Vec::new(),
        }
    }

    fn current_group(&self) -> Option<String> {
        self.group_stack.last().cloned()
    }

    fn ensure_node(&mut self, parsed: ParsedNodeRef, span: Span) -> Result<String, ParseError> {
        if let Some(label) = &parsed.label {
            if label.chars().count() > self.limits.max_label_chars {
                return Err(ParseError::LimitExceeded {
                    kind: "label_chars",
                    actual: label.chars().count(),
                    limit: self.limits.max_label_chars,
                });
            }
        }

        let current_group = self.current_group();
        if let Some(&idx) = self.node_index.get(&parsed.id) {
            let node = &mut self.nodes[idx];
            if let Some(label) = parsed.label {
                node.label = label;
            }
            if let Some(shape) = parsed.shape {
                node.shape = shape;
            }
            if let Some(badge) = parsed.badge {
                node.badge = badge;
                if badge != IconBadge::None {
                    self.kind = DiagramKind::Architecture;
                }
            }
            if let Some(sub) = parsed.subtitle {
                node.subtitle = Some(sub);
            }
            if let Some(cls) = parsed.class_name {
                node.class_name = Some(cls);
            }
            if node.group.is_none() {
                if let Some(g) = current_group.clone() {
                    node.group = Some(g.clone());
                    self.add_member_to_group(&g, &parsed.id);
                }
            }
            return Ok(parsed.id);
        }

        if self.nodes.len() >= self.limits.max_nodes {
            return Err(ParseError::LimitExceeded {
                kind: "nodes",
                actual: self.nodes.len() + 1,
                limit: self.limits.max_nodes,
            });
        }

        let mut node = Node::new(
            parsed.id.clone(),
            parsed.label.unwrap_or_else(|| parsed.id.clone()),
        );
        if let Some(shape) = parsed.shape {
            node.shape = shape;
        }
        if let Some(badge) = parsed.badge {
            node.badge = badge;
            if badge != IconBadge::None {
                self.kind = DiagramKind::Architecture;
            }
        }
        node.subtitle = parsed.subtitle;
        node.class_name = parsed.class_name;
        node.group = current_group.clone();
        node.span = Some(span);

        let idx = self.nodes.len();
        self.node_index.insert(parsed.id.clone(), idx);
        self.nodes.push(node);

        if let Some(g) = current_group {
            self.add_member_to_group(&g, &parsed.id);
        }
        Ok(parsed.id)
    }

    fn add_member_to_group(&mut self, group_id: &str, node_id: &str) {
        if let Some(&gidx) = self.group_index.get(group_id) {
            let members = &mut self.groups[gidx].members;
            if !members.iter().any(|m| m == node_id) {
                members.push(node_id.to_string());
            }
        }
    }

    fn push_edge(
        &mut self,
        from: String,
        to: String,
        label: Option<String>,
        style: EdgeStyle,
        arrow: ArrowKind,
        span: Span,
    ) -> Result<(), ParseError> {
        if self.edges.len() >= self.limits.max_edges {
            return Err(ParseError::LimitExceeded {
                kind: "edges",
                actual: self.edges.len() + 1,
                limit: self.limits.max_edges,
            });
        }
        if let Some(ref lbl) = label {
            if lbl.chars().count() > self.limits.max_label_chars {
                return Err(ParseError::LimitExceeded {
                    kind: "label_chars",
                    actual: lbl.chars().count(),
                    limit: self.limits.max_label_chars,
                });
            }
        }
        let id = format!("e{}", self.edges.len() + 1);
        self.edges.push(Edge {
            id,
            from,
            to,
            label,
            style,
            arrow,
            from_cardinality: None,
            to_cardinality: None,
            span: Some(span),
        });
        Ok(())
    }
}

#[derive(Debug, Clone)]
struct ParsedNodeRef {
    id: String,
    label: Option<String>,
    subtitle: Option<String>,
    shape: Option<NodeShape>,
    badge: Option<IconBadge>,
    class_name: Option<String>,
}

#[derive(Debug, Clone)]
struct EdgeOp {
    style: EdgeStyle,
    arrow: ArrowKind,
    label: Option<String>,
    end_byte: usize,
}

pub fn parse_mermaid_flowchart(
    input: &str,
    start_line: usize,
    limits: Limits,
) -> Result<Diagram, ParseError> {
    let mut header_seen = false;
    let mut builder = FlowBuilder::new(Direction::TD, limits);

    for (idx, raw_line) in input.lines().enumerate() {
        let line_no = start_line + idx;
        let line = strip_inline_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }

        if !header_seen {
            let mut parts = line.split_whitespace();
            let kw = parts.next().unwrap_or("");
            if kw != "flowchart" && kw != "graph" {
                return Err(ParseError::syntax(
                    line_no,
                    1,
                    format!("expected 'flowchart' or 'graph', found '{kw}'"),
                ));
            }
            let dir_tok = parts.next().unwrap_or("TD");
            builder.direction = parse_direction(dir_tok, line_no)?;
            header_seen = true;
            continue;
        }

        // Split semicolon-separated statements on a single line (respecting quotes/brackets).
        for stmt in split_statements(line) {
            let stmt = stmt.trim();
            if stmt.is_empty() {
                continue;
            }
            parse_flow_statement(stmt, line_no, &mut builder)?;
        }
    }

    if !builder.group_stack.is_empty() {
        return Err(ParseError::syntax(
            start_line + input.lines().count(),
            1,
            format!(
                "unclosed subgraph '{}': missing 'end'",
                builder.group_stack.last().unwrap()
            ),
        ));
    }

    Ok(Diagram::Graph(GraphDiagram {
        kind: builder.kind,
        title: builder.title,
        direction: builder.direction,
        nodes: builder.nodes,
        edges: builder.edges,
        groups: builder.groups,
        classes: builder.classes,
        warnings: builder.warnings,
    }))
}

fn parse_direction(tok: &str, line_no: usize) -> Result<Direction, ParseError> {
    match tok.to_ascii_uppercase().as_str() {
        "TD" | "TB" => Ok(Direction::TD),
        "LR" => Ok(Direction::LR),
        "BT" => Ok(Direction::BT),
        "RL" => Ok(Direction::RL),
        other => Err(ParseError::syntax(
            line_no,
            1,
            format!("invalid flowchart direction '{other}'; expected TD, TB, LR, BT, or RL"),
        )),
    }
}

fn parse_flow_statement(
    stmt: &str,
    line_no: usize,
    builder: &mut FlowBuilder,
) -> Result<(), ParseError> {
    let span = Span::new(line_no, 1);

    if let Some(rest) = stmt.strip_prefix("title ") {
        builder.title = Some(normalize_label(rest));
        return Ok(());
    }

    if stmt == "end" {
        if builder.group_stack.pop().is_none() {
            return Err(ParseError::syntax(
                line_no,
                1,
                "unexpected 'end' without a matching 'subgraph'",
            ));
        }
        return Ok(());
    }

    if let Some(rest) = stmt.strip_prefix("subgraph") {
        if rest.is_empty() || rest.starts_with(char::is_whitespace) {
            if builder.group_stack.len() >= builder.limits.max_nesting_depth {
                return Err(ParseError::LimitExceeded {
                    kind: "nesting_depth",
                    actual: builder.group_stack.len() + 1,
                    limit: builder.limits.max_nesting_depth,
                });
            }
            let (id, title) = parse_subgraph_header(rest.trim(), builder.groups.len() + 1);
            let parent = builder.current_group();
            if !builder.group_index.contains_key(&id) {
                let gidx = builder.groups.len();
                builder.group_index.insert(id.clone(), gidx);
                builder.groups.push(Group {
                    id: id.clone(),
                    title,
                    parent,
                    direction: None,
                    color: None,
                    members: Vec::new(),
                    span: Some(span),
                });
            }
            builder.group_stack.push(id);
            return Ok(());
        }
    }

    if let Some(rest) = stmt.strip_prefix("direction ") {
        let dir = parse_direction(rest.trim(), line_no)?;
        if let Some(gid) = builder.current_group() {
            if let Some(&gidx) = builder.group_index.get(&gid) {
                builder.groups[gidx].direction = Some(dir);
            }
        } else {
            builder.direction = dir;
        }
        return Ok(());
    }

    if let Some(rest) = stmt.strip_prefix("classDef ") {
        parse_class_def(rest.trim(), line_no, builder)?;
        return Ok(());
    }

    if let Some(rest) = stmt.strip_prefix("class ") {
        parse_class_assignment(rest.trim(), line_no, builder)?;
        return Ok(());
    }

    if stmt.starts_with("style ") || stmt.starts_with("linkStyle ") || stmt.starts_with("click ") {
        // Accept non-structural styling directives gracefully without failing parse.
        return Ok(());
    }

    // Parse node chain / edge statement: `A & B -->|label| C --> D`
    let mut pos = 0usize;
    let mut prev_group = parse_node_group(stmt, &mut pos, line_no, builder)?;
    if prev_group.is_empty() {
        return Err(ParseError::syntax(
            line_no,
            1,
            format!("unable to parse statement '{stmt}'"),
        ));
    }

    loop {
        skip_ws(stmt, &mut pos);
        if pos >= stmt.len() {
            break;
        }
        let Some(op) = try_parse_edge_op(stmt, pos, line_no)? else {
            return Err(ParseError::syntax(
                line_no,
                pos + 1,
                format!(
                    "expected edge connector (e.g. '-->', '-.->', '==>') near '{}'",
                    &stmt[pos..]
                ),
            ));
        };
        pos = op.end_byte;
        skip_ws(stmt, &mut pos);
        let next_group = parse_node_group(stmt, &mut pos, line_no, builder)?;
        if next_group.is_empty() {
            return Err(ParseError::syntax(
                line_no,
                pos + 1,
                "expected target node after edge connector",
            ));
        }

        for from_id in &prev_group {
            for to_id in &next_group {
                builder.push_edge(
                    from_id.clone(),
                    to_id.clone(),
                    op.label.clone(),
                    op.style,
                    op.arrow,
                    span,
                )?;
            }
        }
        prev_group = next_group;
    }

    Ok(())
}

fn parse_subgraph_header(rest: &str, ordinal: usize) -> (String, String) {
    if rest.is_empty() {
        let id = format!("subgraph_{ordinal}");
        return (id.clone(), id);
    }
    if rest.starts_with('"') && rest.ends_with('"') && rest.len() >= 2 {
        let title = normalize_label(rest);
        let id = sanitize_id(&title, ordinal);
        return (id, title);
    }
    if let Some(bracket_idx) = rest.find('[') {
        let id_part = rest[..bracket_idx].trim();
        let rest_after = &rest[bracket_idx + 1..];
        let title_raw = rest_after.strip_suffix(']').unwrap_or(rest_after);
        let title = normalize_label(title_raw);
        let id = if id_part.is_empty() {
            sanitize_id(&title, ordinal)
        } else {
            id_part.to_string()
        };
        return (id, title);
    }
    // `subgraph id Title Words` or `subgraph id`
    if let Some((first, second)) = rest.split_once(char::is_whitespace) {
        let second = second.trim();
        if !second.is_empty() {
            return (first.to_string(), normalize_label(second));
        }
    }
    (rest.to_string(), normalize_label(rest))
}

fn sanitize_id(text: &str, ordinal: usize) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch.to_ascii_lowercase());
        } else if ch.is_whitespace() && !out.ends_with('_') {
            out.push('_');
        }
    }
    let out = out.trim_matches('_').to_string();
    if out.is_empty() {
        format!("group_{ordinal}")
    } else {
        out
    }
}

fn parse_class_def(
    rest: &str,
    line_no: usize,
    builder: &mut FlowBuilder,
) -> Result<(), ParseError> {
    let Some((name, props)) = rest.split_once(char::is_whitespace) else {
        return Err(ParseError::syntax(
            line_no,
            1,
            "classDef requires a class name and style properties (e.g. 'classDef primary fill:#eef,stroke:#336')",
        ));
    };
    let mut cls = StyleClass::default();
    for pair in props.split(',') {
        let pair = pair.trim();
        if pair.is_empty() {
            continue;
        }
        if let Some((k, v)) = pair.split_once(':') {
            let k = k.trim();
            let v = v.trim();
            match k {
                "fill" => cls.fill = Some(v.to_string()),
                "stroke" => cls.stroke = Some(v.to_string()),
                "color" => cls.color = Some(v.to_string()),
                "stroke-width" => {
                    if let Ok(w) = v.trim_end_matches("px").parse::<f64>() {
                        cls.stroke_width = Some(w);
                    }
                }
                "stroke-dasharray" => cls.stroke_dasharray = Some(v.to_string()),
                _ => {}
            }
        }
    }
    builder.classes.insert(name.trim().to_string(), cls);
    Ok(())
}

fn parse_class_assignment(
    rest: &str,
    line_no: usize,
    builder: &mut FlowBuilder,
) -> Result<(), ParseError> {
    let Some((nodes_str, class_name)) = rest.rsplit_once(char::is_whitespace) else {
        return Err(ParseError::syntax(
            line_no,
            1,
            "class statement requires node IDs and a class name (e.g. 'class A,B primary')",
        ));
    };
    let class_name = class_name.trim().to_string();
    for raw_id in nodes_str.split(',') {
        let id = raw_id.trim();
        if id.is_empty() {
            continue;
        }
        if let Some(&idx) = builder.node_index.get(id) {
            builder.nodes[idx].class_name = Some(class_name.clone());
        } else {
            builder.warnings.push(format!(
                "line {line_no}: class '{class_name}' references undefined node '{id}'"
            ));
        }
    }
    Ok(())
}

fn parse_node_group(
    stmt: &str,
    pos: &mut usize,
    line_no: usize,
    builder: &mut FlowBuilder,
) -> Result<Vec<String>, ParseError> {
    let mut ids = Vec::new();
    loop {
        skip_ws(stmt, pos);
        if *pos >= stmt.len() {
            break;
        }
        let parsed = parse_single_node(stmt, pos, line_no)?;
        let id = builder.ensure_node(parsed, Span::new(line_no, *pos + 1))?;
        ids.push(id);

        let save = *pos;
        skip_ws(stmt, pos);
        if stmt[*pos..].starts_with('&') {
            *pos += 1;
            continue;
        }
        *pos = save;
        break;
    }
    Ok(ids)
}

fn parse_single_node(
    stmt: &str,
    pos: &mut usize,
    line_no: usize,
) -> Result<ParsedNodeRef, ParseError> {
    skip_ws(stmt, pos);
    let start = *pos;
    let id = read_identifier(stmt, pos);
    if id.is_empty() {
        return Err(ParseError::syntax(
            line_no,
            start + 1,
            format!("expected node identifier near '{}'", &stmt[start..]),
        ));
    }

    let mut label = None;
    let mut shape = None;
    let mut badge = None;
    let mut subtitle = None;
    let mut class_name = None;

    // Optional shape + label delimiter immediately after ID.
    let rest = &stmt[*pos..];
    if let Some((sh, open, close)) = match_shape_open(rest) {
        *pos += open.len();
        let (inner, after) = read_until_close(stmt, *pos, close, line_no)?;
        *pos = after;
        shape = Some(sh);
        label = Some(normalize_label(&inner));
    }

    // Optional Mermaid v11 metadata block `@{ icon: "db", subtitle: "PostgreSQL" }`
    let rest_meta = &stmt[*pos..];
    if rest_meta.starts_with("@{") {
        *pos += 2;
        let (meta_inner, after) = read_until_close(stmt, *pos, "}", line_no)?;
        *pos = after;
        for part in split_top_level_commas(&meta_inner) {
            if let Some((k, v)) = part.split_once(':') {
                let k = k.trim();
                let v = normalize_label(v);
                match k {
                    "icon" | "badge" => {
                        if let Some(b) = IconBadge::parse(&v) {
                            badge = Some(b);
                        }
                    }
                    "subtitle" | "sub" => {
                        if !v.is_empty() {
                            subtitle = Some(v);
                        }
                    }
                    "label" => {
                        if !v.is_empty() {
                            label = Some(v);
                        }
                    }
                    "shape" => {
                        shape = match v.to_ascii_lowercase().as_str() {
                            "rect" | "rectangle" => Some(NodeShape::Rectangle),
                            "rounded" | "round" => Some(NodeShape::Rounded),
                            "diamond" | "diam" => Some(NodeShape::Diamond),
                            "cyl" | "cylinder" | "db" => Some(NodeShape::Cylinder),
                            "stadium" => Some(NodeShape::Stadium),
                            "hex" | "hexagon" => Some(NodeShape::Hexagon),
                            "circle" => Some(NodeShape::Circle),
                            _ => shape,
                        };
                    }
                    _ => {}
                }
            }
        }
    }

    // Optional inline class syntax `:::className`
    if stmt[*pos..].starts_with(":::") {
        *pos += 3;
        let cls = read_identifier(stmt, pos);
        if !cls.is_empty() {
            class_name = Some(cls);
        }
    }

    Ok(ParsedNodeRef {
        id,
        label,
        subtitle,
        shape,
        badge,
        class_name,
    })
}

fn match_shape_open(s: &str) -> Option<(NodeShape, &'static str, &'static str)> {
    // Check 2-char openers before 1-char openers!
    if s.starts_with("[(") {
        Some((NodeShape::Cylinder, "[(", ")]"))
    } else if s.starts_with("([") {
        Some((NodeShape::Stadium, "([", "])"))
    } else if s.starts_with("{{") {
        Some((NodeShape::Hexagon, "{{", "}}"))
    } else if s.starts_with("((") {
        Some((NodeShape::Circle, "((", "))"))
    } else if s.starts_with("[[") {
        Some((NodeShape::Rectangle, "[[", "]]"))
    } else if s.starts_with('[') {
        Some((NodeShape::Rectangle, "[", "]"))
    } else if s.starts_with('(') {
        Some((NodeShape::Rounded, "(", ")"))
    } else if s.starts_with('{') {
        Some((NodeShape::Diamond, "{", "}"))
    } else {
        None
    }
}

fn read_until_close(
    stmt: &str,
    start: usize,
    close: &str,
    line_no: usize,
) -> Result<(String, usize), ParseError> {
    let mut in_quotes = false;
    let mut quote_char = '"';
    let mut escaped = false;
    let bytes = stmt.as_bytes();
    let mut i = start;

    while i < bytes.len() {
        let ch = stmt[i..].chars().next().unwrap();
        let ch_len = ch.len_utf8();

        if escaped {
            escaped = false;
            i += ch_len;
            continue;
        }
        if ch == '\\' && in_quotes {
            escaped = true;
            i += ch_len;
            continue;
        }
        if in_quotes {
            if ch == quote_char {
                in_quotes = false;
            }
            i += ch_len;
            continue;
        }
        if ch == '"' || ch == '\'' {
            in_quotes = true;
            quote_char = ch;
            i += ch_len;
            continue;
        }
        if stmt[i..].starts_with(close) {
            return Ok((stmt[start..i].to_string(), i + close.len()));
        }
        i += ch_len;
    }

    Err(ParseError::syntax(
        line_no,
        start + 1,
        format!("unclosed delimiter; expected '{close}'"),
    ))
}

fn try_parse_edge_op(stmt: &str, pos: usize, line_no: usize) -> Result<Option<EdgeOp>, ParseError> {
    let rest = &stmt[pos..];

    // 1. Direct arrows (longest first)
    let direct: &[(&str, EdgeStyle, ArrowKind)] = &[
        ("<-.->", EdgeStyle::Dashed, ArrowKind::Bidirectional),
        ("<-->", EdgeStyle::Solid, ArrowKind::Bidirectional),
        ("<==>", EdgeStyle::Thick, ArrowKind::Bidirectional),
        ("-.->", EdgeStyle::Dashed, ArrowKind::Arrow),
        ("-->", EdgeStyle::Solid, ArrowKind::Arrow),
        ("==>", EdgeStyle::Thick, ArrowKind::Arrow),
        ("-.-", EdgeStyle::Dashed, ArrowKind::Open),
        ("---", EdgeStyle::Solid, ArrowKind::Open),
        ("===", EdgeStyle::Thick, ArrowKind::Open),
    ];

    for &(pat, style, arrow) in direct {
        if rest.starts_with(pat) {
            let mut end = pos + pat.len();
            // Support extra dashes/equals like `--->` or `===>`
            while end < stmt.len()
                && ((pat == "---" && stmt[end..].starts_with('-'))
                    || (pat == "===" && stmt[end..].starts_with('=')))
            {
                end += 1;
            }
            skip_ws(stmt, &mut end);
            // Optional `|label|` syntax after connector.
            let label = if stmt[end..].starts_with('|') {
                end += 1;
                let (lbl, after) = read_until_close(stmt, end, "|", line_no)?;
                end = after;
                let norm = normalize_label(&lbl);
                if norm.is_empty() {
                    None
                } else {
                    Some(norm)
                }
            } else {
                None
            };
            return Ok(Some(EdgeOp {
                style,
                arrow,
                label,
                end_byte: end,
            }));
        }
    }

    // 2. Inline-text arrows: `-- label -->`, `-. label .->`, `== label ==>`
    let inline_patterns: &[(&str, &str, EdgeStyle, ArrowKind)] = &[
        ("-.", ".->", EdgeStyle::Dashed, ArrowKind::Arrow),
        ("-.", ".-", EdgeStyle::Dashed, ArrowKind::Open),
        ("--", "-->", EdgeStyle::Solid, ArrowKind::Arrow),
        ("--", "---", EdgeStyle::Solid, ArrowKind::Open),
        ("==", "==>", EdgeStyle::Thick, ArrowKind::Arrow),
        ("==", "===", EdgeStyle::Thick, ArrowKind::Open),
    ];

    for &(open, close, style, arrow) in inline_patterns {
        if let Some(after_open) = rest.strip_prefix(open) {
            if after_open.starts_with(char::is_whitespace) {
                if let Some(close_idx) = after_open.find(close) {
                    let lbl = normalize_label(&after_open[..close_idx]);
                    let end = pos + open.len() + close_idx + close.len();
                    return Ok(Some(EdgeOp {
                        style,
                        arrow,
                        label: if lbl.is_empty() { None } else { Some(lbl) },
                        end_byte: end,
                    }));
                }
            }
        }
    }

    Ok(None)
}

fn read_identifier(s: &str, pos: &mut usize) -> String {
    let start = *pos;
    let mut i = start;
    while i < s.len() {
        let ch = s[i..].chars().next().unwrap();
        if ch.is_alphanumeric() || ch == '_' || ch == '-' || ch == '.' {
            // Stop before `-.->` or `-->` or `---` when hyphen starts an edge!
            if ch == '-' && looks_like_edge_start(&s[i..]) {
                break;
            }
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    *pos = i;
    s[start..i].to_string()
}

fn looks_like_edge_start(rest: &str) -> bool {
    rest.starts_with("-->")
        || rest.starts_with("---")
        || rest.starts_with("-.->")
        || rest.starts_with("-.-")
        || rest.starts_with("-- ")
        || rest.starts_with("-. ")
}

fn skip_ws(s: &str, pos: &mut usize) {
    while *pos < s.len() {
        let ch = s[*pos..].chars().next().unwrap();
        if ch.is_whitespace() {
            *pos += ch.len_utf8();
        } else {
            break;
        }
    }
}

fn strip_inline_comment(line: &str) -> &str {
    let mut in_quotes = false;
    let mut quote_ch = '"';
    let mut i = 0;
    while i < line.len() {
        let ch = line[i..].chars().next().unwrap();
        if in_quotes {
            if ch == quote_ch {
                in_quotes = false;
            }
        } else if ch == '"' || ch == '\'' {
            in_quotes = true;
            quote_ch = ch;
        } else if line[i..].starts_with("%%") {
            return &line[..i];
        }
        i += ch.len_utf8();
    }
    line
}

fn split_statements(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut in_quotes = false;
    let mut quote_ch = '"';
    let mut depth = 0i32;
    let mut i = 0;

    while i < line.len() {
        let ch = line[i..].chars().next().unwrap();
        if in_quotes {
            if ch == quote_ch {
                in_quotes = false;
            }
        } else {
            match ch {
                '"' | '\'' => {
                    in_quotes = true;
                    quote_ch = ch;
                }
                '[' | '(' | '{' => depth += 1,
                ']' | ')' | '}' => depth = (depth - 1).max(0),
                ';' if depth == 0 => {
                    out.push(&line[start..i]);
                    start = i + 1;
                }
                _ => {}
            }
        }
        i += ch.len_utf8();
    }
    out.push(&line[start..]);
    out
}

fn split_top_level_commas(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut in_quotes = false;
    let mut quote_ch = '"';
    let mut i = 0;

    while i < s.len() {
        let ch = s[i..].chars().next().unwrap();
        if in_quotes {
            if ch == quote_ch {
                in_quotes = false;
            }
        } else if ch == '"' || ch == '\'' {
            in_quotes = true;
            quote_ch = ch;
        } else if ch == ',' {
            out.push(&s[start..i]);
            start = i + 1;
        }
        i += ch.len_utf8();
    }
    out.push(&s[start..]);
    out
}
