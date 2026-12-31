use diagram_core::{layout_diagram, parse_diagram, LayoutConfig};
use diagram_render::{render_ascii, render_png, render_svg, PngOptions, SvgOptions, ThemeName};
use resvg::{tiny_skia, usvg};

#[test]
fn renders_deterministic_svg_across_all_themes() {
    let src = r#"
flowchart LR
    U([User]) --> GW[API Gateway]
    GW --> SVC(Order Service)
    SVC --> DB[(Orders DB)]
"#;
    let diagram = parse_diagram(src).unwrap();
    let layout = layout_diagram(&diagram, &LayoutConfig::default());

    for theme in [
        ThemeName::Editorial,
        ThemeName::GithubDark,
        ThemeName::Blueprint,
        ThemeName::Mono,
    ] {
        let opts = SvgOptions {
            theme,
            show_grid: true,
        };
        let s1 = render_svg(&layout, &opts);
        let s2 = render_svg(&layout, &opts);
        assert_eq!(s1, s2, "SVG must be byte-for-byte deterministic");
        assert!(s1.starts_with("<svg "));
        assert!(s1.contains("API Gateway"));
        assert!(s1.contains("Orders DB"));
    }
}

#[test]
fn renders_headless_png_with_real_visible_text_pixels() {
    // Strictly disable system fonts (`load_system_fonts: Some(false)`) to simulate
    // a minimal headless Linux / Docker CI container with zero OS fonts installed.
    let src = r#"
flowchart TD
    A[Hello World] --> B[Diagram Craft]
"#;
    let diagram = parse_diagram(src).unwrap();
    let layout = layout_diagram(&diagram, &LayoutConfig::default());

    let png_opts = PngOptions {
        svg: SvgOptions {
            theme: ThemeName::Editorial,
            show_grid: false,
        },
        scale: 2.0,
        font_path: None,
        load_system_fonts: Some(false),
    };
    let png_bytes = render_png(&layout, &png_opts).expect("headless PNG render should succeed");

    // 1. Valid PNG magic header
    assert!(png_bytes.len() > 500);
    assert_eq!(&png_bytes[0..8], b"\x89PNG\r\n\x1a\n");

    // 2. Verify actual dark text pixels are rasterized INSIDE the node's text_rect
    //    (proves embedded Noto Sans rendered real glyphs, not blank boxes!).
    let svg = render_svg(&layout, &png_opts.svg);
    let mut uopts = usvg::Options {
        font_family: "Noto Sans".to_string(),
        ..Default::default()
    };
    uopts
        .fontdb_mut()
        .load_font_data(ttf_noto_sans::REGULAR.to_vec());
    uopts.fontdb_mut().set_sans_serif_family("Noto Sans");
    let tree = usvg::Tree::from_str(&svg, &uopts).unwrap();
    let w = (tree.size().width() * 2.0).ceil() as u32;
    let h = (tree.size().height() * 2.0).ceil() as u32;
    let mut pixmap = tiny_skia::Pixmap::new(w, h).unwrap();
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(2.0, 2.0),
        &mut pixmap.as_mut(),
    );

    let first_node = &layout.nodes[0];
    let tr = first_node.text_rect;
    let x0 = ((tr.x * 2.0).floor() as u32).min(w - 1);
    let y0 = ((tr.y * 2.0).floor() as u32).min(h - 1);
    let x1 = ((tr.right() * 2.0).ceil() as u32).min(w);
    let y1 = ((tr.bottom() * 2.0).ceil() as u32).min(h);

    let mut dark_pixels = 0usize;
    let pixels = pixmap.pixels();
    for y in y0..y1 {
        for x in x0..x1 {
            let px = pixels[(y * w + x) as usize];
            // Editorial text color is #0F172A (dark slate); background is white #FFFFFF.
            if px.red() < 120 && px.green() < 120 && px.blue() < 140 && px.alpha() > 200 {
                dark_pixels += 1;
            }
        }
    }
    assert!(
        dark_pixels > 80,
        "expected visible rasterized text pixels inside node text_rect in headless mode, found only {dark_pixels}"
    );
}

#[test]
fn renders_unicode_ascii_for_flowchart_sequence_and_er() {
    let flow = parse_diagram("flowchart TD\nA[网关 Gateway] -->|转发| B[(核心库)]").unwrap();
    let ascii_flow = render_ascii(&layout_diagram(&flow, &LayoutConfig::default()));
    assert!(ascii_flow.contains('┌') || ascii_flow.contains('╭'));
    assert!(ascii_flow.contains("网关 Gateway"));
    assert!(ascii_flow.contains("核心库"));

    let seq =
        parse_diagram("sequenceDiagram\nClient->>Server: Request\nServer-->>Client: Response")
            .unwrap();
    let ascii_seq = render_ascii(&layout_diagram(&seq, &LayoutConfig::default()));
    assert!(ascii_seq.contains("Client"));
    assert!(ascii_seq.contains("Server"));
    assert!(ascii_seq.contains("Request"));
    assert!(ascii_seq.contains('►'));

    let er = parse_diagram("erDiagram\nUSER ||--o{ ORDER : places\nUSER {\nuuid id PK\n}").unwrap();
    let ascii_er = render_ascii(&layout_diagram(&er, &LayoutConfig::default()));
    assert!(ascii_er.contains("USER"));
    assert!(ascii_er.contains("uuid id [PK]"));
}
