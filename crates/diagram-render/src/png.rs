use crate::svg::{render_svg, SvgOptions};
use diagram_core::layout::LayoutResult;
use diagram_core::metrics::contains_cjk_or_non_latin;
use resvg::{tiny_skia, usvg};
use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PngError {
    #[error("invalid scale factor {0}; must be between 0.5 and 4.0")]
    InvalidScale(f32),
    #[error("failed to read custom font file '{path}': {source}")]
    FontRead {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to parse SVG for PNG rasterization: {0}")]
    SvgParse(String),
    #[error("failed to allocate PNG pixel buffer ({width}x{height})")]
    PixmapAlloc { width: u32, height: u32 },
    #[error("failed to encode PNG: {0}")]
    Encode(String),
}

#[derive(Debug, Clone)]
pub struct PngOptions {
    pub svg: SvgOptions,
    /// Pixel scale multiplier (1.0 = standard, 2.0 = Retina 2x).
    pub scale: f32,
    /// Optional user-supplied TTF/OTF font file loaded with top priority.
    pub font_path: Option<PathBuf>,
    /// Control system font scanning:
    /// - `None` (default): always loads embedded Noto Sans fallback, and automatically
    ///   loads system fonts when CJK / non-Latin characters are present.
    /// - `Some(true)`: always scan system fonts in addition to embedded fallback.
    /// - `Some(false)`: strictly use embedded Noto Sans (+ optional `font_path`) for fast headless/CI rendering.
    pub load_system_fonts: Option<bool>,
}

impl Default for PngOptions {
    fn default() -> Self {
        Self {
            svg: SvgOptions::default(),
            scale: 2.0,
            font_path: None,
            load_system_fonts: None,
        }
    }
}

/// Render a laid-out diagram directly to PNG bytes using pure-Rust `resvg` + `tiny-skia`.
pub fn render_png(layout: &LayoutResult, options: &PngOptions) -> Result<Vec<u8>, PngError> {
    let svg = render_svg(layout, &options.svg);
    render_svg_to_png(&svg, options)
}

/// Rasterize an SVG document to PNG bytes with guaranteed embedded font fallback.
pub fn render_svg_to_png(svg: &str, options: &PngOptions) -> Result<Vec<u8>, PngError> {
    if !(0.5..=4.0).contains(&options.scale) || !options.scale.is_finite() {
        return Err(PngError::InvalidScale(options.scale));
    }

    let mut usvg_opts = usvg::Options {
        font_family: "Noto Sans".to_string(),
        ..Default::default()
    };
    let mut custom_family: Option<String> = None;

    {
        let db = usvg_opts.fontdb_mut();

        // 1. Always load the embedded open-source Noto Sans Regular TTF fallback so
        //    headless Linux / minimal Docker / CI environments ALWAYS render crisp text.
        db.load_font_data(ttf_noto_sans::REGULAR.to_vec());
        db.set_sans_serif_family("Noto Sans");
        db.set_serif_family("Noto Sans");
        db.set_monospace_family("Noto Sans");

        // 2. Load optional user-specified font file with highest priority.
        if let Some(ref font_path) = options.font_path {
            let bytes = std::fs::read(font_path).map_err(|source| PngError::FontRead {
                path: font_path.display().to_string(),
                source,
            })?;
            let before = db.len();
            db.load_font_data(bytes);
            if db.len() > before {
                if let Some(face) = db.faces().last() {
                    if let Some((family, _)) = face.families.first() {
                        let fam = family.clone();
                        db.set_sans_serif_family(&fam);
                        custom_family = Some(fam);
                    }
                }
            }
        }

        // 3. Load system fonts when explicitly requested or when CJK / non-Latin glyphs appear.
        let need_system = match options.load_system_fonts {
            Some(v) => v,
            None => contains_cjk_or_non_latin(svg),
        };
        if need_system {
            db.load_system_fonts();
        }
    }

    if let Some(fam) = custom_family {
        usvg_opts.font_family = fam;
    }

    let tree =
        usvg::Tree::from_str(svg, &usvg_opts).map_err(|e| PngError::SvgParse(e.to_string()))?;

    let size = tree.size();
    let width = ((size.width() * options.scale).ceil() as u32).max(1);
    let height = ((size.height() * options.scale).ceil() as u32).max(1);

    let mut pixmap =
        tiny_skia::Pixmap::new(width, height).ok_or(PngError::PixmapAlloc { width, height })?;

    let transform = tiny_skia::Transform::from_scale(options.scale, options.scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());

    pixmap
        .encode_png()
        .map_err(|e| PngError::Encode(e.to_string()))
}
