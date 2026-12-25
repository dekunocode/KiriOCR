//! Offline Windows OCR engine backed by `Windows.Media.Ocr` + `SoftwareBitmap`.
//! Zero external model downloads, runs completely locally on Windows 10/11.

use std::path::Path;

use image::imageops::FilterType;

use crate::formatter::{OcrDocument, OcrLineBox, OcrWordBox};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OcrLanguageInfo {
    pub tag: String,
    pub display_name: String,
}

/// Converts straight RGBA8 pixels to premultiplied BGRA8 suitable for `SoftwareBitmap` (`Bgra8` + `Premultiplied`).
pub fn rgba_to_bgra_premul(rgba: &[u8]) -> Vec<u8> {
    let mut bgra = Vec::with_capacity(rgba.len());
    for px in rgba.as_chunks::<4>().0 {
        let r = px[0] as u32;
        let g = px[1] as u32;
        let b = px[2] as u32;
        let a = px[3] as u32;
        let rp = ((r * a + 127) / 255) as u8;
        let gp = ((g * a + 127) / 255) as u8;
        let bp = ((b * a + 127) / 255) as u8;
        bgra.extend_from_slice(&[bp, gp, rp, a as u8]);
    }
    bgra
}

/// Normalizes image dimensions for optimal Windows OCR accuracy:
/// - Scales down images larger than `max_dim` (typically 2600px on Windows)
/// - Upscales small snips (e.g. a single line of text < 64px tall) by 2x so OCR reads crisp glyphs
pub fn prepare_bgra_for_ocr(
    bgra: &[u8],
    width: u32,
    height: u32,
    max_dim: u32,
) -> Result<(Vec<u8>, u32, u32, f32), String> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "Image dimensions overflow.".to_string())?;
    if width == 0 || height == 0 || bgra.len() < expected {
        return Err("Invalid or empty image buffer.".into());
    }

    let max_dim = max_dim.max(256);
    let scale = if width > max_dim || height > max_dim {
        let sx = max_dim as f32 / width as f32;
        let sy = max_dim as f32 / height as f32;
        sx.min(sy)
    } else if (width < 120 || height < 48) && width * 2 <= max_dim && height * 2 <= max_dim {
        2.0
    } else {
        1.0
    };

    if (scale - 1.0).abs() < f32::EPSILON {
        return Ok((bgra[..expected].to_vec(), width, height, 1.0));
    }

    let new_w = ((width as f32 * scale).round() as u32).clamp(1, max_dim);
    let new_h = ((height as f32 * scale).round() as u32).clamp(1, max_dim);

    // Convert BGRA -> RGBA for `image::RgbaImage` resizing, then back to BGRA.
    let mut rgba = vec![0u8; expected];
    for (src, dst) in bgra[..expected]
        .as_chunks::<4>()
        .0
        .iter()
        .zip(rgba.as_chunks_mut::<4>().0.iter_mut())
    {
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
        dst[3] = src[3];
    }
    let img = image::RgbaImage::from_raw(width, height, rgba)
        .ok_or_else(|| "Failed to build image buffer for scaling.".to_string())?;
    let resized = image::imageops::resize(&img, new_w, new_h, FilterType::Triangle);
    let resized_raw = resized.into_raw();
    let mut out_bgra = vec![0u8; resized_raw.len()];
    for (src, dst) in resized_raw
        .as_chunks::<4>()
        .0
        .iter()
        .zip(out_bgra.as_chunks_mut::<4>().0.iter_mut())
    {
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
        dst[3] = src[3];
    }
    Ok((out_bgra, new_w, new_h, scale))
}

#[cfg(target_os = "windows")]
struct ComMtaGuard(bool);

#[cfg(target_os = "windows")]
impl ComMtaGuard {
    fn enter() -> Self {
        use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self(hr.is_ok())
    }
}

#[cfg(target_os = "windows")]
impl Drop for ComMtaGuard {
    fn drop(&mut self) {
        use windows::Win32::System::Com::CoUninitialize;
        if self.0 {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

/// Lists all Windows OCR recognizer languages installed on the current system.
#[cfg(target_os = "windows")]
pub fn list_available_languages() -> Vec<OcrLanguageInfo> {
    use windows::Media::Ocr::OcrEngine;

    let _com = ComMtaGuard::enter();
    let Ok(langs) = OcrEngine::AvailableRecognizerLanguages() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for lang in langs {
        let Ok(tag) = lang.LanguageTag() else {
            continue;
        };
        let display = lang
            .DisplayName()
            .map(|s| s.to_string_lossy())
            .unwrap_or_else(|_| tag.to_string_lossy());
        out.push(OcrLanguageInfo {
            tag: tag.to_string_lossy(),
            display_name: display,
        });
    }
    // Prioritize Japanese and English at the top of the selector.
    out.sort_by(|a, b| {
        let rank = |tag: &str| -> u8 {
            let lower = tag.to_ascii_lowercase();
            if lower == "ja" || lower.starts_with("ja-") {
                0
            } else if lower == "en-us" || lower == "en" {
                1
            } else if lower.starts_with("en-") {
                2
            } else {
                3
            }
        };
        rank(&a.tag)
            .cmp(&rank(&b.tag))
            .then_with(|| a.tag.cmp(&b.tag))
    });
    out
}

#[cfg(not(target_os = "windows"))]
pub fn list_available_languages() -> Vec<OcrLanguageInfo> {
    Vec::new()
}

pub fn has_japanese_language(langs: &[OcrLanguageInfo]) -> bool {
    langs.iter().any(|l| {
        let t = l.tag.to_ascii_lowercase();
        t == "ja" || t.starts_with("ja-")
    })
}

/// Runs `Windows.Media.Ocr` on a premultiplied BGRA8 buffer.
/// `preferred_lang`: `"auto"` / `""` uses Japanese if installed or user profile default;
/// otherwise tries the exact requested BCP-47 tag (e.g. `"ja"`, `"en-US"`).
#[cfg(target_os = "windows")]
pub fn recognize_bgra(
    bgra: &[u8],
    width: u32,
    height: u32,
    preferred_lang: &str,
) -> Result<OcrDocument, String> {
    use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Security::Cryptography::CryptographicBuffer;

    let _com = ComMtaGuard::enter();

    let max_dim = OcrEngine::MaxImageDimension().unwrap_or(2600);
    let (prepared, w, h, scale) = prepare_bgra_for_ocr(bgra, width, height, max_dim)?;

    let engine = create_ocr_engine(preferred_lang).or_else(|e| {
        // Fallback to user profile languages if a previously saved tag was uninstalled.
        if !preferred_lang.is_empty() && !preferred_lang.eq_ignore_ascii_case("auto") {
            OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| e)
        } else {
            Err(e)
        }
    })?;

    let actual_lang = engine
        .RecognizerLanguage()
        .and_then(|l| l.LanguageTag())
        .map(|s| s.to_string_lossy())
        .unwrap_or_else(|_| preferred_lang.to_string());

    let ibuf = CryptographicBuffer::CreateFromByteArray(&prepared)
        .map_err(|e| format!("Failed to create WinRT pixel buffer: {e}"))?;
    let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
        &ibuf,
        BitmapPixelFormat::Bgra8,
        w as i32,
        h as i32,
        BitmapAlphaMode::Premultiplied,
    )
    .map_err(|e| format!("Failed to create SoftwareBitmap: {e}"))?;

    let op = engine
        .RecognizeAsync(&bitmap)
        .map_err(|e| format!("Failed to start Windows OCR: {e}"))?;
    let result = op
        .join()
        .map_err(|e| format!("Windows OCR recognition failed: {e}"))?;

    let inv_scale = if scale > 0.0 { 1.0 / scale } else { 1.0 };
    let mut lines = Vec::new();
    if let Ok(win_lines) = result.Lines() {
        for win_line in win_lines {
            let text = win_line
                .Text()
                .map(|s| s.to_string_lossy())
                .unwrap_or_default();
            let mut words = Vec::new();
            if let Ok(win_words) = win_line.Words() {
                for w_item in win_words {
                    let w_text = w_item
                        .Text()
                        .map(|s| s.to_string_lossy())
                        .unwrap_or_default();
                    let rect = w_item.BoundingRect().unwrap_or_default();
                    if !w_text.trim().is_empty() {
                        words.push(OcrWordBox {
                            text: w_text,
                            x: rect.X * inv_scale,
                            y: rect.Y * inv_scale,
                            width: rect.Width * inv_scale,
                            height: rect.Height * inv_scale,
                        });
                    }
                }
            }
            if !text.trim().is_empty() || !words.is_empty() {
                lines.push(OcrLineBox { text, words });
            }
        }
    }

    Ok(OcrDocument {
        language: actual_lang,
        lines,
    })
}

#[cfg(target_os = "windows")]
fn create_ocr_engine(preferred_lang: &str) -> Result<windows::Media::Ocr::OcrEngine, String> {
    use windows::Globalization::Language;
    use windows::Media::Ocr::OcrEngine;
    use windows::core::HSTRING;

    let trimmed = preferred_lang.trim();
    if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("auto") {
        let htag = HSTRING::from(trimmed);
        let lang = Language::CreateLanguage(&htag)
            .map_err(|e| format!("Invalid OCR language tag '{trimmed}': {e}"))?;
        return OcrEngine::TryCreateFromLanguage(&lang).map_err(|e| {
            format!("OCR language '{trimmed}' is not installed on this PC ({e}).")
        });
    }

    // Auto mode: prefer user profile languages, else first installed recognizer language.
    if let Ok(engine) = OcrEngine::TryCreateFromUserProfileLanguages() {
        return Ok(engine);
    }
    if let Ok(langs) = OcrEngine::AvailableRecognizerLanguages() {
        for lang in langs {
            if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&lang) {
                return Ok(engine);
            }
        }
    }
    Err("No Windows OCR language packs are installed. Install a language pack in Windows Settings > Time & language > Language & region.".into())
}

#[cfg(not(target_os = "windows"))]
pub fn recognize_bgra(
    _bgra: &[u8],
    _width: u32,
    _height: u32,
    _preferred_lang: &str,
) -> Result<OcrDocument, String> {
    Err("Windows.Media.Ocr is only supported on Windows.".into())
}

/// Decodes a local image file (PNG/JPEG/BMP/WebP/TIFF/GIF) and runs Windows OCR.
pub fn recognize_image_file(path: &Path, preferred_lang: &str) -> Result<OcrDocument, String> {
    let img = image::open(path)
        .map_err(|e| format!("Failed to open image '{}': {e}", path.display()))?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let bgra = rgba_to_bgra_premul(rgba.as_raw());
    recognize_bgra(&bgra, w, h, preferred_lang)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgba_to_bgra_premul_swaps_channels_and_premultiplies_alpha() {
        // Opaque red (255, 0, 0, 255) -> BGRA (0, 0, 255, 255)
        // Semi-transparent white (255, 255, 255, 128) -> ~128
        let rgba = [255u8, 10, 20, 255, 255, 255, 255, 0];
        let bgra = rgba_to_bgra_premul(&rgba);
        assert_eq!(bgra, vec![20, 10, 255, 255, 0, 0, 0, 0]);
    }

    #[test]
    fn prepare_bgra_scales_tiny_and_oversized_images() {
        // Tiny 80x24 snippet -> upscaled 2x to 160x48
        let tiny = vec![255u8; 80 * 24 * 4];
        let (buf, w, h, scale) = prepare_bgra_for_ocr(&tiny, 80, 24, 2600).unwrap();
        assert_eq!((w, h), (160, 48));
        assert_eq!(scale, 2.0);
        assert_eq!(buf.len(), (w * h * 4) as usize);

        // Normal 300x200 -> unchanged
        let normal = vec![255u8; 300 * 200 * 4];
        let (_, nw, nh, nscale) = prepare_bgra_for_ocr(&normal, 300, 200, 2600).unwrap();
        assert_eq!((nw, nh), (300, 200));
        assert_eq!(nscale, 1.0);

        // Oversized 600x400 with max_dim 300 -> downscaled to 300x200
        let big = vec![255u8; 600 * 400 * 4];
        let (_, bw, bh, bscale) = prepare_bgra_for_ocr(&big, 600, 400, 300).unwrap();
        assert_eq!((bw, bh), (300, 200));
        assert!((bscale - 0.5).abs() < 0.01);
    }

    #[test]
    fn detects_japanese_language_presence() {
        let langs = vec![
            OcrLanguageInfo {
                tag: "en-US".into(),
                display_name: "English".into(),
            },
            OcrLanguageInfo {
                tag: "ja".into(),
                display_name: "Japanese".into(),
            },
        ];
        assert!(has_japanese_language(&langs));
        assert!(!has_japanese_language(&langs[..1]));
    }
}
