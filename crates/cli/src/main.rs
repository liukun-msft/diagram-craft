use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use diagram_core::{layout_diagram, parse_diagram, LayoutConfig};
use diagram_render::{render_ascii, render_png, render_svg, PngOptions, SvgOptions, ThemeName};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

#[derive(Parser, Debug)]
#[command(
    name = "diagram-craft",
    version,
    about = "A tiny pure-Rust diagram engine for AI agents — deterministic layout, SVG/PNG/ASCII export, and visual lint."
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Parse, deterministically lay out, and render a diagram to SVG, PNG, or Unicode ASCII
    Render {
        /// Input file path (Mermaid .mmd or JSON DSL .json), or '-' for stdin
        input: String,

        /// Output file path (format inferred from extension if --format omitted; defaults to stdout for svg/ascii)
        #[arg(short, long)]
        output: Option<PathBuf>,

        /// Output format: svg, png, or ascii
        #[arg(short, long, value_enum)]
        format: Option<OutputFormat>,

        /// Visual theme: editorial, github-dark, blueprint, mono, or auto
        #[arg(short, long, default_value = "editorial")]
        theme: String,

        /// PNG pixel scale factor (0.5..=4.0, default 2.0 for Retina)
        #[arg(long, default_value_t = 2.0)]
        scale: f32,

        /// Optional TTF/OTF font file path for PNG rasterization
        #[arg(long)]
        font: Option<PathBuf>,

        /// Render subtle dot grid background in SVG/PNG
        #[arg(long)]
        grid: bool,
    },

    /// Inspect diagram structure and layout metrics as compact JSON
    Inspect {
        /// Input file path, or '-' for stdin
        input: String,
    },
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
enum OutputFormat {
    Svg,
    Png,
    Ascii,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Render {
            input,
            output,
            format,
            theme,
            scale,
            font,
            grid,
        } => {
            let src = read_input(&input)?;
            let diagram = parse_diagram(&src)?;
            let layout = layout_diagram(&diagram, &LayoutConfig::default());

            let theme_name = ThemeName::parse(&theme).with_context(|| {
                format!(
                    "unknown theme '{theme}'; expected editorial, github-dark, blueprint, mono, or auto"
                )
            })?;

            let fmt = resolve_format(format, output.as_deref());
            let svg_opts = SvgOptions {
                theme: theme_name,
                show_grid: grid,
            };

            match fmt {
                OutputFormat::Svg => {
                    let svg = render_svg(&layout, &svg_opts);
                    write_text_output(output.as_deref(), &svg)?;
                }
                OutputFormat::Ascii => {
                    let ascii = render_ascii(&layout);
                    write_text_output(output.as_deref(), &format!("{ascii}\n"))?;
                }
                OutputFormat::Png => {
                    let png_opts = PngOptions {
                        svg: svg_opts,
                        scale,
                        font_path: font,
                        load_system_fonts: None,
                    };
                    let bytes = render_png(&layout, &png_opts)?;
                    match output {
                        Some(path) => {
                            if let Some(parent) = path.parent() {
                                if !parent.as_os_str().is_empty() {
                                    fs::create_dir_all(parent)?;
                                }
                            }
                            fs::write(&path, &bytes).with_context(|| {
                                format!("failed to write PNG to '{}'", path.display())
                            })?;
                        }
                        None => {
                            let mut stdout = io::stdout().lock();
                            stdout.write_all(&bytes)?;
                        }
                    }
                }
            }
        }
        Commands::Inspect { input } => {
            let src = read_input(&input)?;
            let diagram = parse_diagram(&src)?;
            let layout = layout_diagram(&diagram, &LayoutConfig::default());
            let summary = serde_json::json!({
                "kind": layout.kind.as_str(),
                "title": layout.title,
                "direction": layout.direction.as_str(),
                "nodes": diagram.node_count(),
                "edges": diagram.edge_count(),
                "groups": layout.groups.len(),
                "layers": layout.layer_count,
                "crossings": layout.crossing_count,
                "width": layout.width,
                "height": layout.height,
            });
            println!("{}", serde_json::to_string_pretty(&summary)?);
        }
    }
    Ok(())
}

fn read_input(path: &str) -> Result<String> {
    if path == "-" {
        let mut buf = String::new();
        io::stdin().read_to_string(&mut buf)?;
        return Ok(buf);
    }
    let p = Path::new(path);
    if !p.exists() {
        bail!("input file not found: '{path}'");
    }
    fs::read_to_string(p).with_context(|| format!("failed to read '{path}'"))
}

fn resolve_format(explicit: Option<OutputFormat>, output: Option<&Path>) -> OutputFormat {
    if let Some(f) = explicit {
        return f;
    }
    if let Some(path) = output {
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            match ext.to_ascii_lowercase().as_str() {
                "png" => return OutputFormat::Png,
                "txt" | "ascii" => return OutputFormat::Ascii,
                _ => return OutputFormat::Svg,
            }
        }
    }
    OutputFormat::Svg
}

fn write_text_output(output: Option<&Path>, text: &str) -> Result<()> {
    match output {
        Some(path) => {
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent)?;
                }
            }
            fs::write(path, text)
                .with_context(|| format!("failed to write '{}'", path.display()))?;
        }
        None => {
            let mut stdout = io::stdout().lock();
            stdout.write_all(text.as_bytes())?;
        }
    }
    Ok(())
}
