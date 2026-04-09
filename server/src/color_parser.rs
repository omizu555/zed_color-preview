use std::collections::HashMap;

use lsp_types::Color;

/// Parse all color codes in the given text and return (line, start_char, end_char, Color).
pub fn parse_colors(text: &str, language_id: &str) -> Vec<(u32, u32, u32, Color)> {
    let mut results = Vec::new();

    for (line_idx, line) in text.lines().enumerate() {
        let line_num = line_idx as u32;
        parse_hex_colors(line, line_num, &mut results);
        parse_rgb_colors(line, line_num, &mut results);
        parse_hsl_colors(line, line_num, &mut results);

        let use_named = matches!(
            language_id,
            "css" | "scss" | "less" | "sass" | "stylus" | "html" | "vue" | "svelte"
        );
        if use_named {
            parse_named_colors(line, line_num, &mut results);
        }
    }

    results
}

/// Parse hex color codes: #RGB, #RGBA, #RRGGBB, #RRGGBBAA
fn parse_hex_colors(line: &str, line_num: u32, results: &mut Vec<(u32, u32, u32, Color)>) {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        if bytes[i] == b'#' {
            let start = i;
            i += 1;
            let hex_start = i;
            while i < len && bytes[i].is_ascii_hexdigit() {
                i += 1;
            }
            let hex_len = i - hex_start;
            let hex = &line[hex_start..i];

            // Ensure the character before '#' is not alphanumeric (word boundary)
            if start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_') {
                continue;
            }

            if let Some(color) = hex_to_color(hex, hex_len) {
                results.push((line_num, start as u32, i as u32, color));
            }
        } else {
            i += 1;
        }
    }
}

fn hex_to_color(hex: &str, len: usize) -> Option<Color> {
    match len {
        3 => {
            // #RGB
            let r = u8::from_str_radix(&hex[0..1], 16).ok()?;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()?;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()?;
            Some(Color {
                red: (r * 17) as f32 / 255.0,
                green: (g * 17) as f32 / 255.0,
                blue: (b * 17) as f32 / 255.0,
                alpha: 1.0,
            })
        }
        4 => {
            // #RGBA
            let r = u8::from_str_radix(&hex[0..1], 16).ok()?;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()?;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()?;
            let a = u8::from_str_radix(&hex[3..4], 16).ok()?;
            Some(Color {
                red: (r * 17) as f32 / 255.0,
                green: (g * 17) as f32 / 255.0,
                blue: (b * 17) as f32 / 255.0,
                alpha: (a * 17) as f32 / 255.0,
            })
        }
        6 => {
            // #RRGGBB
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some(Color {
                red: r as f32 / 255.0,
                green: g as f32 / 255.0,
                blue: b as f32 / 255.0,
                alpha: 1.0,
            })
        }
        8 => {
            // #RRGGBBAA
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some(Color {
                red: r as f32 / 255.0,
                green: g as f32 / 255.0,
                blue: b as f32 / 255.0,
                alpha: a as f32 / 255.0,
            })
        }
        _ => None,
    }
}

/// Parse rgb()/rgba() functions
fn parse_rgb_colors(line: &str, line_num: u32, results: &mut Vec<(u32, u32, u32, Color)>) {
    for prefix in &["rgba(", "rgb("] {
        let mut search_from = 0;
        while let Some(pos) = line[search_from..].find(prefix) {
            let abs_start = search_from + pos;

            // Ensure word boundary before match
            if abs_start > 0 {
                let prev = line.as_bytes()[abs_start - 1];
                if prev.is_ascii_alphanumeric() || prev == b'_' {
                    search_from = abs_start + prefix.len();
                    continue;
                }
            }

            let after_paren = abs_start + prefix.len();
            if let Some(close_paren) = line[after_paren..].find(')') {
                let inner = &line[after_paren..after_paren + close_paren];
                let end = after_paren + close_paren + 1;

                if let Some(color) = parse_rgb_values(inner, prefix.starts_with("rgba")) {
                    results.push((line_num, abs_start as u32, end as u32, color));
                }
            }
            search_from = abs_start + prefix.len();
        }
    }
}

fn parse_rgb_values(inner: &str, has_alpha: bool) -> Option<Color> {
    // Support both comma-separated and space-separated (CSS4) with optional / for alpha
    let parts: Vec<&str> = if inner.contains(',') {
        inner.split(',').map(|s| s.trim()).collect()
    } else if inner.contains('/') {
        let (color_part, alpha_part) = inner.split_once('/')?;
        let mut parts: Vec<&str> = color_part.split_whitespace().collect();
        parts.push(alpha_part.trim());
        parts
    } else {
        inner.split_whitespace().collect()
    };

    let expected = if has_alpha { 4 } else { 3 };
    if parts.len() != expected && !(parts.len() == 4 && !has_alpha) {
        // Allow rgb() with 4 parts (CSS4 allows rgb with alpha)
        if parts.len() != 4 {
            return None;
        }
    }

    let r = parse_color_component(parts[0], 255.0_f32)?;
    let g = parse_color_component(parts[1], 255.0_f32)?;
    let b = parse_color_component(parts[2], 255.0_f32)?;
    let a: f32 = if parts.len() == 4 {
        parse_alpha_component(parts[3])?
    } else {
        1.0
    };

    Some(Color {
        red: r,
        green: g,
        blue: b,
        alpha: a,
    })
}

fn parse_hsl_colors(line: &str, line_num: u32, results: &mut Vec<(u32, u32, u32, Color)>) {
    for prefix in &["hsla(", "hsl("] {
        let mut search_from = 0;
        while let Some(pos) = line[search_from..].find(prefix) {
            let abs_start = search_from + pos;

            if abs_start > 0 {
                let prev = line.as_bytes()[abs_start - 1];
                if prev.is_ascii_alphanumeric() || prev == b'_' {
                    search_from = abs_start + prefix.len();
                    continue;
                }
            }

            let after_paren = abs_start + prefix.len();
            if let Some(close_paren) = line[after_paren..].find(')') {
                let inner = &line[after_paren..after_paren + close_paren];
                let end = after_paren + close_paren + 1;

                if let Some(color) = parse_hsl_values(inner, prefix.starts_with("hsla")) {
                    results.push((line_num, abs_start as u32, end as u32, color));
                }
            }
            search_from = abs_start + prefix.len();
        }
    }
}

fn parse_hsl_values(inner: &str, has_alpha: bool) -> Option<Color> {
    let parts: Vec<&str> = if inner.contains(',') {
        inner.split(',').map(|s| s.trim()).collect()
    } else if inner.contains('/') {
        let (color_part, alpha_part) = inner.split_once('/')?;
        let mut parts: Vec<&str> = color_part.split_whitespace().collect();
        parts.push(alpha_part.trim());
        parts
    } else {
        inner.split_whitespace().collect()
    };

    let expected = if has_alpha { 4 } else { 3 };
    if parts.len() != expected && !(parts.len() == 4 && !has_alpha) {
        if parts.len() != 4 {
            return None;
        }
    }

    let h_str = parts[0].trim_end_matches("deg");
    let h: f32 = h_str.parse().ok()?;

    let s_str = parts[1].trim_end_matches('%');
    let s: f32 = s_str.parse().ok()?;
    let l_str = parts[2].trim_end_matches('%');
    let l: f32 = l_str.parse().ok()?;

    let a: f32 = if parts.len() == 4 {
        parse_alpha_component(parts[3])?
    } else {
        1.0
    };

    let (r, g, b) = hsl_to_rgb(h / 360.0, s / 100.0, l / 100.0);

    Some(Color {
        red: r,
        green: g,
        blue: b,
        alpha: a,
    })
}

fn parse_color_component(s: &str, max: f32) -> Option<f32> {
    let s = s.trim();
    if let Some(pct) = s.strip_suffix('%') {
        let val: f32 = pct.parse().ok()?;
        Some((val / 100.0).clamp(0.0, 1.0))
    } else {
        let val: f32 = s.parse().ok()?;
        Some((val / max).clamp(0.0, 1.0))
    }
}

fn parse_alpha_component(s: &str) -> Option<f32> {
    let s = s.trim();
    if let Some(pct) = s.strip_suffix('%') {
        let val: f32 = pct.parse().ok()?;
        Some((val / 100.0).clamp(0.0, 1.0))
    } else {
        let val: f32 = s.parse().ok()?;
        Some(val.clamp(0.0, 1.0))
    }
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (f32, f32, f32) {
    if s == 0.0 {
        return (l, l, l);
    }

    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;

    let r = hue_to_rgb(p, q, h + 1.0 / 3.0);
    let g = hue_to_rgb(p, q, h);
    let b = hue_to_rgb(p, q, h - 1.0 / 3.0);

    (r, g, b)
}

fn hue_to_rgb(p: f32, q: f32, mut t: f32) -> f32 {
    if t < 0.0 {
        t += 1.0;
    }
    if t > 1.0 {
        t -= 1.0;
    }

    if t < 1.0 / 6.0 {
        p + (q - p) * 6.0 * t
    } else if t < 1.0 / 2.0 {
        q
    } else if t < 2.0 / 3.0 {
        p + (q - p) * (2.0 / 3.0 - t) * 6.0
    } else {
        p
    }
}

/// Parse CSS named colors (only used for CSS-like languages)
fn parse_named_colors(line: &str, line_num: u32, results: &mut Vec<(u32, u32, u32, Color)>) {
    let named = named_colors_map();
    let lower = line.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let len = bytes.len();

    for (name, color) in named.iter() {
        let name_bytes = name.as_bytes();
        let name_len = name_bytes.len();

        let mut search_from = 0;
        while search_from + name_len <= len {
            if let Some(pos) = lower[search_from..].find(name) {
                let abs_start = search_from + pos;
                let abs_end = abs_start + name_len;

                // Word boundary check
                let before_ok = abs_start == 0
                    || !(bytes[abs_start - 1].is_ascii_alphanumeric()
                        || bytes[abs_start - 1] == b'_'
                        || bytes[abs_start - 1] == b'-');
                let after_ok = abs_end >= len
                    || !(bytes[abs_end].is_ascii_alphanumeric()
                        || bytes[abs_end] == b'_'
                        || bytes[abs_end] == b'-');

                if before_ok && after_ok {
                    results.push((line_num, abs_start as u32, abs_end as u32, *color));
                }

                search_from = abs_end;
            } else {
                break;
            }
        }
    }
}

fn named_colors_map() -> &'static HashMap<&'static str, Color> {
    use std::sync::OnceLock;
    static MAP: OnceLock<HashMap<&'static str, Color>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut m = HashMap::new();
        for &(name, r, g, b) in super::named_colors::NAMED_COLORS.iter() {
            m.insert(
                name,
                Color {
                    red: r as f32 / 255.0,
                    green: g as f32 / 255.0,
                    blue: b as f32 / 255.0,
                    alpha: 1.0,
                },
            );
        }
        m
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hex_6() {
        let results = parse_colors("#FF0000", "css");
        assert_eq!(results.len(), 1);
        let (_, start, end, color) = &results[0];
        assert_eq!(*start, 0);
        assert_eq!(*end, 7);
        assert!((color.red - 1.0).abs() < 0.01);
        assert!(color.green.abs() < 0.01);
        assert!(color.blue.abs() < 0.01);
    }

    #[test]
    fn test_hex_3() {
        let results = parse_colors("#F00", "css");
        assert_eq!(results.len(), 1);
        let (_, _, _, color) = &results[0];
        assert!((color.red - 1.0).abs() < 0.01);
    }

    #[test]
    fn test_hex_8() {
        let results = parse_colors("#FF000080", "css");
        assert_eq!(results.len(), 1);
        let (_, _, _, color) = &results[0];
        assert!((color.alpha - 0.502).abs() < 0.01);
    }

    #[test]
    fn test_rgb() {
        let results = parse_colors("rgb(255, 128, 0)", "css");
        assert_eq!(results.len(), 1);
        let (_, _, _, color) = &results[0];
        assert!((color.red - 1.0).abs() < 0.01);
        assert!((color.green - 0.502).abs() < 0.01);
    }

    #[test]
    fn test_rgba() {
        let results = parse_colors("rgba(255, 0, 0, 0.5)", "css");
        assert_eq!(results.len(), 1);
        let (_, _, _, color) = &results[0];
        assert!((color.red - 1.0).abs() < 0.01);
        assert!((color.alpha - 0.5).abs() < 0.01);
    }

    #[test]
    fn test_hsl() {
        let results = parse_colors("hsl(0, 100%, 50%)", "css");
        assert_eq!(results.len(), 1);
        let (_, _, _, color) = &results[0];
        assert!((color.red - 1.0).abs() < 0.01);
        assert!(color.green.abs() < 0.01);
    }

    #[test]
    fn test_named_colors_css() {
        let results = parse_colors("color: red;", "css");
        assert_eq!(results.len(), 1);
        let (_, _, _, color) = &results[0];
        assert!((color.red - 1.0).abs() < 0.01);
    }

    #[test]
    fn test_named_colors_not_in_rust() {
        // Named colors should NOT be detected in non-CSS languages
        let results = parse_colors("let red = 0;", "rust");
        assert_eq!(results.len(), 0);
    }

    #[test]
    fn test_multiple_on_one_line() {
        let results = parse_colors("#FF0000 rgb(0, 255, 0) #0000FF", "css");
        assert_eq!(results.len(), 3);
    }

    #[test]
    fn test_no_false_positive_in_word() {
        // Should not match hex inside identifiers
        let results = parse_colors("0xDEADBEEF", "rust");
        assert_eq!(results.len(), 0);
    }
}
