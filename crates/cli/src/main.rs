mod bench;
mod mcp;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use diagram_core::{
    diff_diagrams, format_diagram, format_diff_markdown, format_diff_terminal, heal_diagram,
    layout_diagram, parse_diagram, verify_diagram, HealOptions, LayoutConfig, Severity,
    VerifyReport,
};
use diagram_render::{render_ascii, render_png, render_svg, PngOptions, SvgOptions, ThemeName};
use std::fs;
use std::io::{self, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const EMBEDDED_SKILL_MD: &str = include_str!("../../../SKILL.md");

#[derive(Parser, Debug)]
#[command(
    name = "diagram-craft",
    version,
    about = "A tiny pure-Rust diagram engine for AI agents — deterministic layout, SVG/PNG/ASCII export, and automatic overlap/clipping lint."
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

        /// Run geometric & semantic verify before rendering; refuse output if visual errors exist
        #[arg(long)]
        strict: bool,
    },

    /// Run geometric visual lint (overlap, text overflow, edge-node crossing, aspect ratio) & semantic checks
    #[command(visible_alias = "lint")]
    Verify {
        /// Input file path, or '-' for stdin
        input: String,

        /// Output structured JSON diagnostics for AI agents & CI
        #[arg(long)]
        json: bool,

        /// Exit with non-zero status on warnings as well as errors
        #[arg(long)]
        strict: bool,
    },

    /// Auto-repair common AI-generated Mermaid syntax issues, wrap long labels, and optimize layout direction
    Heal {
        /// Input file path, or '-' for stdin
        input: String,

        /// Write repaired source to a file (defaults to stdout)
        #[arg(short, long)]
        output: Option<PathBuf>,

        /// Overwrite input file in place
        #[arg(short = 'i', long)]
        in_place: bool,

        /// Maximum display columns per label line before wrapping (CJK = 2 cols)
        #[arg(long, default_value_t = 26)]
        wrap_cols: usize,

        /// Disable automatic TD <-> LR direction optimization
        #[arg(long)]
        no_optimize_direction: bool,

        /// Emit JSON containing healed source and applied changes
        #[arg(long)]
        json: bool,
    },

    /// Format a diagram into deterministic canonical source
    Fmt {
        /// Input file path, or '-' for stdin
        input: String,

        /// Write formatted source to a file (defaults to stdout)
        #[arg(short, long)]
        output: Option<PathBuf>,

        /// Overwrite input file in place
        #[arg(short = 'i', long)]
        in_place: bool,

        /// Check if input is already canonically formatted (exit 1 if changes needed)
        #[arg(long)]
        check: bool,
    },

    /// Compute semantic structural diff between two versions of a diagram
    Diff {
        /// Baseline (old) diagram file
        old: String,

        /// Updated (new) diagram file
        new: String,

        /// Output machine-readable JSON diff
        #[arg(long)]
        json: bool,

        /// Output PR-ready Markdown diff report
        #[arg(long)]
        markdown: bool,

        /// Disable ANSI colors in terminal output
        #[arg(long)]
        no_color: bool,
    },

    /// Inspect diagram structure and layout metrics as compact JSON
    Inspect {
        /// Input file path, or '-' for stdin
        input: String,
    },

    /// Start zero-dependency pure stdio JSON-RPC 2.0 MCP Server for AI agents
    Mcp,

    /// Print ready-to-paste MCP client configuration JSON (Claude Code, Copilot CLI, Codex, Cursor)
    McpConfig {
        /// Target client preset: generic, claude, copilot, codex, cursor
        #[arg(long, default_value = "generic")]
        client: String,
    },

    /// Manage the built-in AI Agent SKILL.md
    Skill {
        #[command(subcommand)]
        action: SkillAction,
    },

    /// Run built-in reproducible benchmarks across all 4 diagram types & measure binary size
    Bench {
        /// Number of iterations per diagram type
        #[arg(short = 'n', long, default_value_t = 15)]
        iterations: usize,

        /// Emit benchmark results as JSON
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand, Debug)]
enum SkillAction {
    /// Print the embedded SKILL.md to stdout
    Print,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
enum OutputFormat {
    Svg,
    Png,
    Ascii,
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::from(1)
        }
    }
}

fn run() -> Result<ExitCode> {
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
            strict,
        } => {
            let src = read_input(&input)?;
            let diagram = parse_diagram(&src)?;
            let layout = layout_diagram(&diagram, &LayoutConfig::default());

            if strict {
                let report = verify_diagram(&diagram, &layout);
                if !report.passed {
                    eprintln!(
                        "render --strict aborted: {} visual error(s), {} warning(s)",
                        report.errors, report.warnings
                    );
                    eprintln!("{}", format_verify_human(&report));
                    return Ok(ExitCode::from(2));
                }
            }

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
            Ok(ExitCode::SUCCESS)
        }

        Commands::Verify {
            input,
            json,
            strict,
        } => {
            let src = read_input(&input)?;
            let diagram = parse_diagram(&src)?;
            let layout = layout_diagram(&diagram, &LayoutConfig::default());
            let report = verify_diagram(&diagram, &layout);

            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                print!("{}", format_verify_human(&report));
            }

            let ok = if strict {
                report.strict_passed
            } else {
                report.passed
            };
            Ok(if ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            })
        }

        Commands::Heal {
            input,
            output,
            in_place,
            wrap_cols,
            no_optimize_direction,
            json,
        } => {
            let src = read_input(&input)?;
            let result = heal_diagram(
                &src,
                HealOptions {
                    wrap_cols,
                    optimize_direction: !no_optimize_direction,
                },
            )?;

            if json {
                println!("{}", serde_json::to_string_pretty(&result)?);
            } else if in_place {
                if input == "-" {
                    bail!("--in-place cannot be used with stdin ('-')");
                }
                fs::write(&input, &result.source)?;
                eprintln!("healed '{}' ({} change(s))", input, result.changes.len());
            } else {
                write_text_output(output.as_deref(), &result.source)?;
            }
            Ok(ExitCode::SUCCESS)
        }

        Commands::Fmt {
            input,
            output,
            in_place,
            check,
        } => {
            let src = read_input(&input)?;
            let diagram = parse_diagram(&src)?;
            let formatted = format_diagram(&diagram);

            if check {
                if src.replace("\r\n", "\n") == formatted.replace("\r\n", "\n") {
                    return Ok(ExitCode::SUCCESS);
                }
                eprintln!("'{input}' is not canonically formatted");
                return Ok(ExitCode::from(1));
            }

            if in_place {
                if input == "-" {
                    bail!("--in-place cannot be used with stdin ('-')");
                }
                fs::write(&input, &formatted)?;
            } else {
                write_text_output(output.as_deref(), &formatted)?;
            }
            Ok(ExitCode::SUCCESS)
        }

        Commands::Diff {
            old,
            new,
            json,
            markdown,
            no_color,
        } => {
            let old_src = read_input(&old)?;
            let new_src = read_input(&new)?;
            let d1 = parse_diagram(&old_src).with_context(|| format!("failed to parse '{old}'"))?;
            let d2 = parse_diagram(&new_src).with_context(|| format!("failed to parse '{new}'"))?;
            let diff = diff_diagrams(&d1, &d2);

            if json {
                println!("{}", serde_json::to_string_pretty(&diff)?);
            } else if markdown {
                print!("{}", format_diff_markdown(&diff));
            } else {
                let use_color = !no_color && io::stdout().is_terminal();
                print!("{}", format_diff_terminal(&diff, use_color));
            }
            Ok(ExitCode::SUCCESS)
        }

        Commands::Inspect { input } => {
            let src = read_input(&input)?;
            let diagram = parse_diagram(&src)?;
            let layout = layout_diagram(&diagram, &LayoutConfig::default());
            let report = verify_diagram(&diagram, &layout);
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
                "aspect_ratio": report.metrics.aspect_ratio,
                "verify_passed": report.passed,
                "errors": report.errors,
                "warnings": report.warnings,
            });
            println!("{}", serde_json::to_string_pretty(&summary)?);
            Ok(ExitCode::SUCCESS)
        }

        Commands::Mcp => {
            mcp::run_mcp_server()?;
            Ok(ExitCode::SUCCESS)
        }

        Commands::McpConfig { client } => {
            let cfg = match client.to_ascii_lowercase().as_str() {
                "codex" => {
                    "[mcp_servers.diagram-craft]\ncommand = \"diagram-craft\"\nargs = [\"mcp\"]\n"
                        .to_string()
                }
                _ => serde_json::to_string_pretty(&serde_json::json!({
                    "mcpServers": {
                        "diagram-craft": {
                            "command": "diagram-craft",
                            "args": ["mcp"]
                        }
                    }
                }))?,
            };
            println!("{cfg}");
            Ok(ExitCode::SUCCESS)
        }

        Commands::Skill { action } => match action {
            SkillAction::Print => {
                print!("{EMBEDDED_SKILL_MD}");
                Ok(ExitCode::SUCCESS)
            }
        },

        Commands::Bench { iterations, json } => {
            bench::run_bench(iterations, json)?;
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn format_verify_human(report: &VerifyReport) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    let status = if report.strict_passed {
        "PASS"
    } else if report.passed {
        "PASS (with warnings)"
    } else {
        "FAIL"
    };
    let _ = writeln!(
        out,
        "[{status}] {} error(s), {} warning(s), {} info | {}x{}px (aspect {:.2}:1, {} crossings)",
        report.errors,
        report.warnings,
        report.infos,
        report.metrics.width as i64,
        report.metrics.height as i64,
        report.metrics.aspect_ratio,
        report.metrics.crossing_count
    );
    for d in &report.diagnostics {
        let tag = match d.severity {
            Severity::Error => "ERROR",
            Severity::Warning => "WARN ",
            Severity::Info => "INFO ",
        };
        let elems = if d.elements.is_empty() {
            String::new()
        } else {
            format!(" [{}]", d.elements.join(", "))
        };
        let _ = writeln!(out, "  {tag} {}{elems}: {}", d.code, d.message);
        let _ = writeln!(out, "        fix: {}", d.suggestion);
    }
    out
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
