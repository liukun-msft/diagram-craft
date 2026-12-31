/// CJK-aware text width/height measurement and smart wrapping utilities.
///
/// Avoids byte-length heuristics so mixed ASCII + CJK + multi-line labels
/// never clip or overflow in SVG, PNG, or Unicode ASCII outputs.

#[derive(Debug, Clone, PartialEq)]
pub struct TextMetrics {
    pub width: f64,
    pub height: f64,
    pub lines: Vec<String>,
    pub line_widths: Vec<f64>,
    pub max_display_cols: usize,
}

/// Returns true for CJK ideographs, Kana, Hangul, fullwidth forms, and wide symbols.
pub fn is_wide_char(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        0x1100..=0x115F
            | 0x2329..=0x232A
            | 0x2E80..=0x303E
            | 0x3040..=0x33FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0xA4CF
            | 0xA960..=0xA97C
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE10..=0xFE19
            | 0xFE30..=0xFE6F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F300..=0x1FAFF
            | 0x20000..=0x2FFFD
            | 0x30000..=0x3FFFD
    )
}

/// Returns true if the string contains any non-Latin / CJK / emoji characters that may need system font fallback.
pub fn contains_cjk_or_non_latin(text: &str) -> bool {
    text.chars().any(|ch| {
        let cp = ch as u32;
        is_wide_char(ch)
            || (cp > 0x024F && !matches!(cp, 0x2000..=0x206F | 0x2190..=0x21FF | 0x2500..=0x259F))
    })
}

/// Terminal column width of a single character (wide = 2, narrow = 1, control = 0).
pub fn char_display_cols(ch: char) -> usize {
    if ch.is_control() {
        0
    } else if is_wide_char(ch) {
        2
    } else {
        1
    }
}

/// Terminal display column width of a single line.
pub fn line_display_cols(line: &str) -> usize {
    line.chars().map(char_display_cols).sum()
}

/// Relative horizontal advance multiplier compared to an average Latin lowercase character.
pub fn char_width_factor(ch: char) -> f64 {
    if ch.is_control() {
        return 0.0;
    }
    if is_wide_char(ch) {
        return 1.92;
    }
    match ch {
        ' ' => 0.52,
        'i' | 'l' | '1' | 'I' | '.' | ',' | ':' | ';' | '|' | '!' | '\'' | '`' => 0.56,
        't' | 'f' | 'r' | 'j' | '(' | ')' | '[' | ']' | '{' | '}' | '/' | '\\' | '-' => 0.68,
        'W' | 'M' | 'w' | 'm' | '@' | '%' | '#' | '&' => 1.32,
        'A'..='Z' => 1.12,
        '0'..='9' => 0.98,
        'a'..='z' => 0.94,
        _ if ch.is_ascii() => 0.92,
        _ => 1.08,
    }
}

/// Measure multi-line text using a conservative sans-serif advance model.
///
/// The advance is intentionally slightly generous (~5% headroom) so rendered SVG/PNG
/// glyphs using Noto Sans / Inter / Segoe UI never collide with node borders.
pub fn measure_text(text: &str, font_size: f64, bold: bool) -> TextMetrics {
    let raw_lines: Vec<String> = if text.is_empty() {
        vec![String::new()]
    } else {
        text.split('\n').map(ToOwned::to_owned).collect()
    };

    let base_advance = font_size * 0.60 * if bold { 1.06 } else { 1.0 };
    let line_height = font_size * 1.38;

    let mut line_widths = Vec::with_capacity(raw_lines.len());
    let mut max_width: f64 = 0.0;
    let mut max_cols: usize = 0;

    for line in &raw_lines {
        let units: f64 = line.chars().map(char_width_factor).sum();
        let w = (units * base_advance).ceil();
        max_width = max_width.max(w);
        max_cols = max_cols.max(line_display_cols(line));
        line_widths.push(w);
    }

    let height = (raw_lines.len() as f64 * line_height).ceil();

    TextMetrics {
        width: max_width,
        height,
        lines: raw_lines,
        line_widths,
        max_display_cols: max_cols,
    }
}

/// Wrap text cleanly so no line exceeds `max_cols` display columns (CJK = 2 cols).
pub fn wrap_text(text: &str, max_cols: usize) -> String {
    let max_cols = max_cols.max(8);
    let mut out_lines: Vec<String> = Vec::new();

    for paragraph in text.split('\n') {
        if line_display_cols(paragraph) <= max_cols {
            out_lines.push(paragraph.to_string());
            continue;
        }

        let mut current = String::new();
        let mut current_cols = 0usize;

        for token in split_wrappable_tokens(paragraph) {
            let tok_cols = line_display_cols(&token);
            let is_space = token.chars().all(char::is_whitespace);

            if current_cols == 0 {
                if is_space {
                    continue;
                }
                if tok_cols <= max_cols {
                    current.push_str(&token);
                    current_cols = tok_cols;
                } else {
                    // Break oversized unbroken word by character columns.
                    for ch in token.chars() {
                        let cw = char_display_cols(ch);
                        if current_cols + cw > max_cols && !current.is_empty() {
                            out_lines.push(current.trim_end().to_string());
                            current.clear();
                            current_cols = 0;
                        }
                        current.push(ch);
                        current_cols += cw;
                    }
                }
            } else if current_cols + tok_cols <= max_cols {
                current.push_str(&token);
                current_cols += tok_cols;
            } else {
                out_lines.push(current.trim_end().to_string());
                current.clear();
                current_cols = 0;
                if !is_space {
                    if tok_cols <= max_cols {
                        current.push_str(&token);
                        current_cols = tok_cols;
                    } else {
                        for ch in token.chars() {
                            let cw = char_display_cols(ch);
                            if current_cols + cw > max_cols && !current.is_empty() {
                                out_lines.push(current.trim_end().to_string());
                                current.clear();
                                current_cols = 0;
                            }
                            current.push(ch);
                            current_cols += cw;
                        }
                    }
                }
            }
        }

        if !current.trim().is_empty() {
            out_lines.push(current.trim_end().to_string());
        }
    }

    out_lines.join("\n")
}

fn split_wrappable_tokens(s: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut buf = String::new();
    let mut mode: u8 = 0; // 0 = none, 1 = space, 2 = word

    for ch in s.chars() {
        if is_wide_char(ch) {
            if !buf.is_empty() {
                tokens.push(std::mem::take(&mut buf));
                mode = 0;
            }
            tokens.push(ch.to_string());
        } else if ch.is_whitespace() {
            if mode == 2 && !buf.is_empty() {
                tokens.push(std::mem::take(&mut buf));
            }
            buf.push(ch);
            mode = 1;
        } else {
            if mode == 1 && !buf.is_empty() {
                tokens.push(std::mem::take(&mut buf));
            }
            buf.push(ch);
            mode = 2;
        }
    }
    if !buf.is_empty() {
        tokens.push(buf);
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cjk_is_wider_than_ascii() {
        let ascii = measure_text("ABCD", 14.0, false);
        let cjk = measure_text("架构引擎", 14.0, false);
        assert!(
            cjk.width > ascii.width * 1.4,
            "expected CJK width ({}) > 1.4x ASCII width ({})",
            cjk.width,
            ascii.width
        );
        assert_eq!(cjk.max_display_cols, 8);
        assert_eq!(ascii.max_display_cols, 4);
    }

    #[test]
    fn multiline_height_scales_with_lines() {
        let one = measure_text("Hello", 14.0, false);
        let three = measure_text("Line 1\nLine 2\nLine 3", 14.0, false);
        assert_eq!(three.lines.len(), 3);
        assert!(three.height >= one.height * 2.5);
    }

    #[test]
    fn wrap_text_handles_mixed_cjk_and_english() {
        let wrapped = wrap_text("Deterministic 确定性图表布局引擎 for AI Agents", 18);
        for line in wrapped.lines() {
            assert!(
                line_display_cols(line) <= 18,
                "line '{}' exceeded 18 cols ({})",
                line,
                line_display_cols(line)
            );
        }
    }
}
