//! Pure UX logic helpers for KiriOCR's 5 workflow enhancements:
//! - Smart action chip detection (safe `http://`/`https://` URL extraction & table detection)
//! - Append-mode text concatenation
//! - Source image line bounding-box computation, aspect-fit layout, and hit-testing
//! - BGRA `gpui::RenderImage` creation and 2-line floating toast preview formatting

use std::sync::Arc;

use gpui::RenderImage;
use image::imageops::FilterType;
use image::{Frame, RgbaImage};

use crate::formatter::{OcrDocument, clean_japanese_spaces, detect_table_structure, join_tokens};

/// Single subtle smart action chip shown in the result bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SmartActionChip {
    OpenUrl(String),
    CopyTableTsv,
}

/// Normalized bounding box for one cleaned line of an `OcrDocument`.
#[derive(Debug, Clone, PartialEq)]
pub struct LineOverlayBox {
    /// Logical line index matching `FormatMode::Standard` output lines (0-based).
    pub line_index: usize,
    /// Cleaned line text copied when the user clicks this box.
    pub text: String,
    /// Normalized coordinates in `[0.0, 1.0]` relative to original image dimensions.
    pub norm_x: f32,
    pub norm_y: f32,
    pub norm_w: f32,
    pub norm_h: f32,
}

/// Extracts the first safe `http://` or `https://` URL from arbitrary OCR text.
/// Rejects non-HTTP schemes, control characters, and malformed hosts.
pub fn extract_first_http_url(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let mut search_from = 0usize;

    while search_from < lower.len() {
        let rem_lower = &lower[search_from..];
        let next_https = rem_lower.find("https://");
        let next_http = rem_lower.find("http://");
        let rel_start = match (next_https, next_http) {
            (Some(a), Some(b)) => a.min(b),
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => return None,
        };
        let abs_start = search_from + rel_start;

        // Ensure scheme is not glued to an identifier like `foohttps://` or `javascript:http://`.
        if abs_start > 0 {
            let prev = text[..abs_start].chars().next_back();
            if let Some(ch) = prev
                && (ch.is_ascii_alphanumeric() || ch == ':' || ch == '_')
            {
                search_from = abs_start + 4;
                continue;
            }
        }

        let candidate_slice = &text[abs_start..];
        let mut end = 0usize;
        for (idx, ch) in candidate_slice.char_indices() {
            if !is_url_char(ch) {
                break;
            }
            end = idx + ch.len_utf8();
        }

        let raw = &candidate_slice[..end];
        let cleaned = trim_trailing_url_punct(raw);

        // Normalize scheme to lowercase `http://` or `https://` while preserving path case.
        let normalized = if cleaned.len() >= 8 && cleaned[..8].eq_ignore_ascii_case("https://") {
            format!("https://{}", &cleaned[8..])
        } else if cleaned.len() >= 7 && cleaned[..7].eq_ignore_ascii_case("http://") {
            format!("http://{}", &cleaned[7..])
        } else {
            search_from = abs_start + 4;
            continue;
        };

        if is_valid_http_url(&normalized) {
            return Some(normalized);
        }
        search_from = abs_start + 4;
    }

    None
}

fn is_url_char(ch: char) -> bool {
    if ch.is_whitespace() || ch.is_control() || !ch.is_ascii() {
        return false;
    }
    !matches!(ch, '"' | '\'' | '<' | '>' | '`' | '\\' | '^' | '{' | '}' | '|')
}

fn trim_trailing_url_punct(mut s: &str) -> &str {
    while let Some(last) = s.chars().next_back() {
        let should_strip = match last {
            '.' | ',' | ';' | ':' | '!' | '?' => true,
            ')' => {
                let opens = s.chars().filter(|&c| c == '(').count();
                let closes = s.chars().filter(|&c| c == ')').count();
                closes > opens
            }
            ']' => {
                let opens = s.chars().filter(|&c| c == '[').count();
                let closes = s.chars().filter(|&c| c == ']').count();
                closes > opens
            }
            _ => false,
        };
        if should_strip {
            s = &s[..s.len() - last.len_utf8()];
        } else {
            break;
        }
    }
    s
}

fn is_valid_http_url(url: &str) -> bool {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    let Some(rest) = rest else {
        return false;
    };
    if rest.is_empty() || url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.starts_with('.') || authority.ends_with('.') {
        return false;
    }
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = if let Some(h) = host_port.strip_prefix('[') {
        h.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    if host.is_empty() || host.contains("..") {
        return false;
    }
    host.eq_ignore_ascii_case("localhost") || host.contains('.')
}

/// Detects at most one subtle smart action chip for the current OCR result.
/// Priority: safe `http://`/`https://` URL first, then multi-row × multi-column table structure.
pub fn detect_smart_chip(text: &str, doc: Option<&OcrDocument>) -> Option<SmartActionChip> {
    if let Some(url) = extract_first_http_url(text) {
        return Some(SmartActionChip::OpenUrl(url));
    }
    if let Some(d) = doc
        && detect_table_structure(d)
    {
        return Some(SmartActionChip::CopyTableTsv);
    }
    None
}

/// Appends new OCR output onto the previous OCR result with a clean newline separator.
pub fn append_ocr_text(existing: &str, addition: &str) -> String {
    if existing.trim().is_empty() {
        return addition.to_string();
    }
    if addition.trim().is_empty() {
        return existing.to_string();
    }
    let base = existing.trim_end_matches(['\r', '\n']);
    let next = addition.trim_start_matches(['\r', '\n']);
    format!("{base}\n{next}")
}

/// Computes normalized line overlay boxes for `doc` so each cleaned Standard line
/// can be highlighted on the source image and clicked to copy individually.
pub fn compute_line_overlay_boxes(doc: &OcrDocument) -> Vec<LineOverlayBox> {
    let mut max_right = 0.0f32;
    let mut max_bottom = 0.0f32;
    for line in &doc.lines {
        for w in &line.words {
            if w.width > 0.0 && w.height > 0.0 {
                max_right = max_right.max(w.right());
                max_bottom = max_bottom.max(w.bottom());
            }
        }
    }

    let img_w = if doc.image_width > 0 {
        doc.image_width as f32
    } else {
        max_right
    };
    let img_h = if doc.image_height > 0 {
        doc.image_height as f32
    } else {
        max_bottom
    };

    if img_w <= 0.0 || img_h <= 0.0 {
        return Vec::new();
    }

    let mut boxes = Vec::with_capacity(doc.lines.len());
    let mut logical_line_idx = 0usize;

    for line in &doc.lines {
        let formatted = if !line.words.is_empty() {
            join_tokens(line.words.iter().map(|w| w.text.as_str()))
        } else {
            clean_japanese_spaces(&line.text)
        };
        if formatted.is_empty() {
            continue;
        }

        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut line_max_x = f32::NEG_INFINITY;
        let mut line_max_y = f32::NEG_INFINITY;

        for w in &line.words {
            if w.width > 0.0 && w.height > 0.0 && w.x.is_finite() && w.y.is_finite() {
                min_x = min_x.min(w.x);
                min_y = min_y.min(w.y);
                line_max_x = line_max_x.max(w.right());
                line_max_y = line_max_y.max(w.bottom());
            }
        }

        if min_x.is_finite() && line_max_x > min_x && line_max_y > min_y {
            let x0 = (min_x / img_w).clamp(0.0, 1.0);
            let y0 = (min_y / img_h).clamp(0.0, 1.0);
            let x1 = (line_max_x / img_w).clamp(0.0, 1.0);
            let y1 = (line_max_y / img_h).clamp(0.0, 1.0);
            let nw = (x1 - x0).max(0.005);
            let nh = (y1 - y0).max(0.005);
            boxes.push(LineOverlayBox {
                line_index: logical_line_idx,
                text: formatted,
                norm_x: x0,
                norm_y: y0,
                norm_w: nw.min(1.0 - x0),
                norm_h: nh.min(1.0 - y0),
            });
        }

        logical_line_idx += 1;
    }

    boxes
}

/// Computes the aspect-ratio-preserving fitted rectangle `(x, y, w, h)` of an image
/// centered inside a container of size `(container_w, container_h)`.
pub fn fit_image_rect(
    container_w: f32,
    container_h: f32,
    img_w: u32,
    img_h: u32,
) -> (f32, f32, f32, f32) {
    if container_w <= 0.0 || container_h <= 0.0 || img_w == 0 || img_h == 0 {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let iw = img_w as f32;
    let ih = img_h as f32;
    let scale = (container_w / iw).min(container_h / ih);
    let fit_w = (iw * scale).max(1.0);
    let fit_h = (ih * scale).max(1.0);
    let fit_x = (container_w - fit_w) * 0.5;
    let fit_y = (container_h - fit_h) * 0.5;
    (fit_x, fit_y, fit_w, fit_h)
}

/// Hit-tests a normalized image point `(norm_x, norm_y)` in `[0.0, 1.0]` against `boxes`,
/// returning the `line_index` of the best matching box (with a small ergonomic padding).
pub fn hit_test_line_box(boxes: &[LineOverlayBox], norm_x: f32, norm_y: f32) -> Option<usize> {
    if !(0.0..=1.0).contains(&norm_x) || !(0.0..=1.0).contains(&norm_y) {
        return None;
    }
    const PAD: f32 = 0.008;
    let mut best: Option<(usize, f32, f32)> = None;

    for b in boxes {
        let x0 = (b.norm_x - PAD).max(0.0);
        let y0 = (b.norm_y - PAD).max(0.0);
        let x1 = (b.norm_x + b.norm_w + PAD).min(1.0);
        let y1 = (b.norm_y + b.norm_h + PAD).min(1.0);
        if norm_x >= x0 && norm_x <= x1 && norm_y >= y0 && norm_y <= y1 {
            let area = b.norm_w * b.norm_h;
            let cx = b.norm_x + b.norm_w * 0.5;
            let cy = b.norm_y + b.norm_h * 0.5;
            let dist2 = (norm_x - cx).powi(2) + (norm_y - cy).powi(2);
            let better = match best {
                None => true,
                Some((_, best_area, best_dist2)) => {
                    area < best_area - 1e-6 || ((area - best_area).abs() <= 1e-6 && dist2 < best_dist2)
                }
            };
            if better {
                best = Some((b.line_index, area, dist2));
            }
        }
    }

    best.map(|(idx, _, _)| idx)
}

/// Converts an RGBA `RgbaImage` into a GPUI `RenderImage` (explicitly swapping R/B to BGRA
/// as required by GPUI on Windows, and downscaling large images to `max_side`).
pub fn rgba_to_render_image(img: &RgbaImage, max_side: u32) -> Arc<RenderImage> {
    let (w, h) = img.dimensions();
    let resized = if max_side > 0 && (w > max_side || h > max_side) {
        let scale = (max_side as f32 / w as f32).min(max_side as f32 / h as f32);
        let nw = ((w as f32 * scale).round() as u32).max(1);
        let nh = ((h as f32 * scale).round() as u32).max(1);
        image::imageops::resize(img, nw, nh, FilterType::Triangle)
    } else {
        img.clone()
    };

    let (rw, rh) = resized.dimensions();
    let mut bgra_bytes = resized.into_raw();
    for px in bgra_bytes.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    let bgra_img = RgbaImage::from_raw(rw, rh, bgra_bytes).expect("matching BGRA dimensions");
    Arc::new(RenderImage::new(vec![Frame::new(bgra_img)]))
}

/// Formats up to `max_lines` compact preview lines for the 3-second floating toast.
pub fn first_n_lines_preview(
    text: &str,
    max_lines: usize,
    max_chars_per_line: usize,
) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(max_lines)
        .map(|line| {
            let clean = line.replace('\t', "  ");
            let mut out = String::new();
            for (i, ch) in clean.chars().enumerate() {
                if i >= max_chars_per_line {
                    out.push('…');
                    break;
                }
                out.push(ch);
            }
            out
        })
        .collect()
}

/// Returns a concise host/path label for displaying a URL inside a compact smart chip.
pub fn compact_url_label(url: &str, max_chars: usize) -> String {
    let stripped = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let mut out = String::new();
    for (i, ch) in stripped.chars().enumerate() {
        if i >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::{OcrLineBox, OcrWordBox};

    fn wb(text: &str, x: f32, y: f32, width: f32, height: f32) -> OcrWordBox {
        OcrWordBox {
            text: text.to_string(),
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn extracts_safe_http_and_https_urls_and_rejects_unsafe_schemes() {
        assert_eq!(
            extract_first_http_url("詳細はこちら https://example.com/docs?id=42&lang=ja。確認してください"),
            Some("https://example.com/docs?id=42&lang=ja".into())
        );
        assert_eq!(
            extract_first_http_url("See (http://localhost:8080/api/v1)."),
            Some("http://localhost:8080/api/v1".into())
        );
        assert_eq!(
            extract_first_http_url("Wiki: https://en.wikipedia.org/wiki/Rust_(programming_language)"),
            Some("https://en.wikipedia.org/wiki/Rust_(programming_language)".into())
        );
        assert_eq!(
            extract_first_http_url("Uppercase HTTPS://GitHub.com/dekunocode/KiriOCR"),
            Some("https://GitHub.com/dekunocode/KiriOCR".into())
        );
        // Unsafe / non-http schemes must never match
        assert_eq!(extract_first_http_url("javascript:alert(1)"), None);
        assert_eq!(extract_first_http_url("file:///C:/Windows/System32/cmd.exe"), None);
        assert_eq!(extract_first_http_url("ftp://files.example.com/a.zip"), None);
        assert_eq!(extract_first_http_url("http://notahost"), None);
        assert_eq!(extract_first_http_url("plain text without links"), None);
    }

    #[test]
    fn detects_smart_chip_url_priority_and_table_vs_prose() {
        // Multi-row x multi-column table -> CopyTableTsv
        let table_doc = OcrDocument {
            language: "PP-OCRv6".into(),
            image_width: 500,
            image_height: 200,
            lines: vec![
                OcrLineBox {
                    text: "品名 数量 金額".into(),
                    words: vec![
                        wb("品名", 20.0, 20.0, 50.0, 20.0),
                        wb("数量", 200.0, 20.0, 40.0, 20.0),
                        wb("金額", 360.0, 20.0, 40.0, 20.0),
                    ],
                },
                OcrLineBox {
                    text: "りんご 3 300円".into(),
                    words: vec![
                        wb("りんご", 20.0, 60.0, 60.0, 20.0),
                        wb("3", 210.0, 60.0, 20.0, 20.0),
                        wb("300円", 355.0, 60.0, 50.0, 20.0),
                    ],
                },
            ],
        };
        assert_eq!(
            detect_smart_chip("品名 数量 金額\nりんご 3 300円", Some(&table_doc)),
            Some(SmartActionChip::CopyTableTsv)
        );
        // If text also has URL, URL chip takes priority (strictly 1 chip)
        assert_eq!(
            detect_smart_chip("https://example.com/table\n品名 数量", Some(&table_doc)),
            Some(SmartActionChip::OpenUrl("https://example.com/table".into()))
        );

        // Normal multi-line prose paragraph -> NO table chip
        let prose_doc = OcrDocument {
            language: "PP-OCRv6".into(),
            image_width: 500,
            image_height: 200,
            lines: vec![
                OcrLineBox {
                    text: "Hello world from KiriOCR".into(),
                    words: vec![
                        wb("Hello", 20.0, 20.0, 45.0, 20.0),
                        wb("world", 72.0, 20.0, 45.0, 20.0),
                        wb("from", 124.0, 20.0, 38.0, 20.0),
                        wb("KiriOCR", 168.0, 20.0, 62.0, 20.0),
                    ],
                },
                OcrLineBox {
                    text: "Fast offline OCR tool".into(),
                    words: vec![
                        wb("Fast", 20.0, 50.0, 38.0, 20.0),
                        wb("offline", 64.0, 50.0, 52.0, 20.0),
                        wb("OCR", 122.0, 50.0, 34.0, 20.0),
                        wb("tool", 162.0, 50.0, 32.0, 20.0),
                    ],
                },
            ],
        };
        assert_eq!(
            detect_smart_chip("Hello world from KiriOCR\nFast offline OCR tool", Some(&prose_doc)),
            None
        );
    }

    #[test]
    fn appends_ocr_text_cleanly_with_newline() {
        assert_eq!(append_ocr_text("", "1行目"), "1行目");
        assert_eq!(append_ocr_text("   ", "1行目"), "1行目");
        assert_eq!(append_ocr_text("1行目", ""), "1行目");
        assert_eq!(append_ocr_text("1行目", "2行目"), "1行目\n2行目");
        assert_eq!(append_ocr_text("1行目\n", "\n2行目"), "1行目\n2行目");
        let combined = append_ocr_text("1行目\n2行目", "3行目");
        assert_eq!(combined, "1行目\n2行目\n3行目");
    }

    #[test]
    fn computes_normalized_line_boxes_and_hit_tests_accurately() {
        let doc = OcrDocument {
            language: "PP-OCRv6".into(),
            image_width: 400,
            image_height: 200,
            lines: vec![
                OcrLineBox {
                    text: "東京 都".into(),
                    words: vec![
                        wb("東京", 40.0, 20.0, 60.0, 30.0),
                        wb("都", 104.0, 20.0, 36.0, 30.0),
                    ],
                },
                OcrLineBox {
                    text: "   ".into(),
                    words: vec![],
                },
                OcrLineBox {
                    text: "渋谷区".into(),
                    words: vec![wb("渋谷区", 40.0, 100.0, 120.0, 40.0)],
                },
            ],
        };

        let boxes = compute_line_overlay_boxes(&doc);
        assert_eq!(boxes.len(), 2);
        // First line: x=[40..140]/400=[0.10..0.35], y=[20..50]/200=[0.10..0.25]
        assert_eq!(boxes[0].line_index, 0);
        assert_eq!(boxes[0].text, "東京都");
        assert!((boxes[0].norm_x - 0.10).abs() < 1e-4);
        assert!((boxes[0].norm_y - 0.10).abs() < 1e-4);
        assert!((boxes[0].norm_w - 0.25).abs() < 1e-4);
        assert!((boxes[0].norm_h - 0.15).abs() < 1e-4);

        // Second non-empty line gets logical line_index = 1 (matching clean_lines)
        assert_eq!(boxes[1].line_index, 1);
        assert_eq!(boxes[1].text, "渋谷区");
        assert!((boxes[1].norm_y - 0.50).abs() < 1e-4);

        // Hit-test inside box 0, inside box 1, and in empty area
        assert_eq!(hit_test_line_box(&boxes, 0.20, 0.15), Some(0));
        assert_eq!(hit_test_line_box(&boxes, 0.25, 0.60), Some(1));
        assert_eq!(hit_test_line_box(&boxes, 0.90, 0.90), None);
        assert_eq!(hit_test_line_box(&boxes, -0.1, 0.15), None);
    }

    #[test]
    fn fit_image_rect_preserves_aspect_ratio_and_centers() {
        // 400x200 image in 200x200 container -> 200x100 centered at y=50
        let (x, y, w, h) = fit_image_rect(200.0, 200.0, 400, 200);
        assert!((x - 0.0).abs() < 1e-4);
        assert!((y - 50.0).abs() < 1e-4);
        assert!((w - 200.0).abs() < 1e-4);
        assert!((h - 100.0).abs() < 1e-4);

        // 100x400 image in 200x200 container -> 50x200 centered at x=75
        let (x2, y2, w2, h2) = fit_image_rect(200.0, 200.0, 100, 400);
        assert!((x2 - 75.0).abs() < 1e-4);
        assert!((y2 - 0.0).abs() < 1e-4);
        assert!((w2 - 50.0).abs() < 1e-4);
        assert!((h2 - 200.0).abs() < 1e-4);
    }

    #[test]
    fn first_n_lines_preview_trims_and_truncates() {
        let preview = first_n_lines_preview("\n  1行目のテキスト  \n\n2行目のテキスト\n3行目", 2, 6);
        assert_eq!(preview, vec!["1行目のテキ…", "2行目のテキ…"]);
    }

    #[test]
    fn rgba_to_render_image_swaps_to_bgra_and_respects_max_side() {
        // Red pixel RGBA(220, 40, 10, 255) -> BGRA(10, 40, 220, 255)
        let img = RgbaImage::from_pixel(400, 200, image::Rgba([220, 40, 10, 255]));
        let render = rgba_to_render_image(&img, 100);
        let sz = render.size(0);
        assert_eq!(i32::from(sz.width), 100);
        assert_eq!(i32::from(sz.height), 50);
        let bytes = render.as_bytes(0).unwrap();
        assert_eq!(&bytes[0..4], &[10, 40, 220, 255]);
    }
}
