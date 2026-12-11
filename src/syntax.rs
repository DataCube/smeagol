use egui::text::LayoutJob;
use egui::{Color32, FontId, TextFormat};

/// Highlight JSON text into an `egui::text::LayoutJob`.
pub fn highlight_json(text: &str, dark_mode: bool, font_size: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let font = FontId::monospace(font_size);

    let (c_key, c_str, c_num, c_bool, c_punct) = if dark_mode {
        (
            Color32::from_rgb(130, 195, 255), // key
            Color32::from_rgb(168, 224, 144), // string
            Color32::from_rgb(245, 185, 115), // number
            Color32::from_rgb(212, 150, 255), // bool/null
            Color32::from_rgb(180, 185, 195), // punctuation
        )
    } else {
        (
            Color32::from_rgb(15, 85, 175),
            Color32::from_rgb(28, 125, 45),
            Color32::from_rgb(180, 95, 10),
            Color32::from_rgb(135, 40, 175),
            Color32::from_rgb(80, 85, 95),
        )
    };

    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        let ch = bytes[i];
        if ch == b'"' {
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    // Advance past '\' AND one full UTF-8 character safely (never land mid-codepoint)
                    i += 1;
                    if i < len {
                        let step = text[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
                        i += step;
                    }
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                let step = text[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
                i += step;
            }
            let end = i.min(len);
            let token = &text[start..end];
            // Look ahead past whitespace for ':' to distinguish object key vs string value
            let mut j = i;
            while j < len && matches!(bytes[j], b' ' | b'\t' | b'\r' | b'\n') {
                j += 1;
            }
            let color = if j < len && bytes[j] == b':' {
                c_key
            } else {
                c_str
            };
            job.append(token, 0.0, TextFormat::simple(font.clone(), color));
        } else if ch == b'-' || ch.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < len
                && (bytes[i].is_ascii_digit()
                    || matches!(bytes[i], b'.' | b'e' | b'E' | b'+' | b'-'))
            {
                i += 1;
            }
            job.append(
                &text[start..i],
                0.0,
                TextFormat::simple(font.clone(), c_num),
            );
        } else if text[i..].starts_with("true") {
            job.append("true", 0.0, TextFormat::simple(font.clone(), c_bool));
            i += 4;
        } else if text[i..].starts_with("false") {
            job.append("false", 0.0, TextFormat::simple(font.clone(), c_bool));
            i += 5;
        } else if text[i..].starts_with("null") {
            job.append("null", 0.0, TextFormat::simple(font.clone(), c_bool));
            i += 4;
        } else {
            let start = i;
            // Advance one UTF-8 character safely
            let step = text[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
            i += step;
            job.append(
                &text[start..i],
                0.0,
                TextFormat::simple(font.clone(), c_punct),
            );
        }
    }

    job
}

/// Format JSON nicely if valid; returns `None` if invalid.
pub fn try_pretty_json(input: &str) -> Option<String> {
    let val: serde_json::Value = serde_json::from_str(input.trim()).ok()?;
    serde_json::to_string_pretty(&val).ok()
}

/// Format byte sizes cleanly (`B`, `KB`, `MB`).
pub fn format_bytes(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlight_json_never_panics_on_multibyte_escapes() {
        // Malformed backslash followed by multi-byte UTF-8 char used to panic with byte index error
        let tricky = "{\"k\": \"\\é\\🚀\", \"trailing\": \"\\";
        let job = highlight_json(tricky, true, 12.0);
        assert!(!job.text.is_empty());
    }

    #[test]
    fn try_pretty_json_preserves_key_order() {
        let raw = r#"{"status":true,"message":"ok","paid":true}"#;
        let pretty = try_pretty_json(raw).expect("valid JSON");
        let status_pos = pretty.find("\"status\"").expect("status key");
        let message_pos = pretty.find("\"message\"").expect("message key");
        let paid_pos = pretty.find("\"paid\"").expect("paid key");
        assert!(status_pos < message_pos && message_pos < paid_pos);
    }
}
