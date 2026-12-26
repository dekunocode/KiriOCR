//! Unified offline OCR facade:
//! - Primary high-accuracy engine: Local ONNX PP-OCRv6 Small (`src/onnx_ocr.rs`)
//! - Zero-download fallback: Enhanced-preprocessing `Windows.Media.Ocr`

use std::path::Path;
use std::time::Instant;

use image::RgbaImage;

use crate::formatter::{OcrDocument, OcrLineBox, OcrWordBox};
use crate::onnx_ocr;
use crate::preprocess::{
    PreprocessConfig, bgra_to_rgba_image, preprocess_rgba, rgba_to_bgra_premul,
};
use crate::settings::OcrEngineMode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OcrLanguageInfo {
    pub tag: String,
    pub display_name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsedOcrEngine {
    OnnxPpOcr,
    WindowsOcr,
}

#[derive(Debug, Clone)]
pub struct OcrRunResult {
    pub document: OcrDocument,
    pub engine_used: UsedOcrEngine,
    pub elapsed_ms: u64,
    /// Set when `Auto` mode fell back from ONNX to Windows OCR due to a runtime error.
    pub fallback_notice: Option<String>,
    /// Original RGBA source image used for preview overlays and history thumbnails.
    pub source_image: RgbaImage,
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

/// Runs `Windows.Media.Ocr` on an RGBA image with explicit preprocessing config.
#[cfg(target_os = "windows")]
pub fn recognize_windows_rgba_with_config(
    img: &RgbaImage,
    preferred_lang: &str,
    cfg: PreprocessConfig,
) -> Result<OcrDocument, String> {
    use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Security::Cryptography::CryptographicBuffer;

    let _com = ComMtaGuard::enter();

    let max_dim = OcrEngine::MaxImageDimension().unwrap_or(2600);
    let mut clamped_cfg = cfg;
    clamped_cfg.max_dim = clamped_cfg.max_dim.min(max_dim).max(256);
    let pre = preprocess_rgba(img, clamped_cfg)?;

    let engine = create_ocr_engine(preferred_lang).or_else(|e| {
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

    let prepared_bgra = rgba_to_bgra_premul(pre.rgba.as_raw());
    let (w, h) = pre.rgba.dimensions();

    let ibuf = CryptographicBuffer::CreateFromByteArray(&prepared_bgra)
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
                        let (ox, oy, ow, oh) =
                            pre.map_rect_to_original(rect.X, rect.Y, rect.Width, rect.Height);
                        words.push(OcrWordBox {
                            text: w_text,
                            x: ox,
                            y: oy,
                            width: ow,
                            height: oh,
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
        image_width: img.width(),
        image_height: img.height(),
    })
}

#[cfg(not(target_os = "windows"))]
pub fn recognize_windows_rgba_with_config(
    _img: &RgbaImage,
    _preferred_lang: &str,
    _cfg: PreprocessConfig,
) -> Result<OcrDocument, String> {
    Err("Windows.Media.Ocr is only supported on Windows.".into())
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

/// Runs OCR on an RGBA image using the configured engine mode (ONNX PP-OCR or enhanced Windows OCR).
pub fn recognize_rgba_with_engine(
    img: &RgbaImage,
    engine_mode: OcrEngineMode,
    preferred_lang: &str,
) -> Result<OcrRunResult, String> {
    let start = Instant::now();
    let (img_w, img_h) = img.dimensions();
    let attach_dims = |mut doc: OcrDocument| -> OcrDocument {
        if doc.image_width == 0 {
            doc.image_width = img_w;
        }
        if doc.image_height == 0 {
            doc.image_height = img_h;
        }
        doc
    };
    match engine_mode {
        OcrEngineMode::WindowsOcr => {
            let doc = attach_dims(recognize_windows_rgba_with_config(
                img,
                preferred_lang,
                PreprocessConfig::windows_ocr(2600),
            )?);
            Ok(OcrRunResult {
                document: doc,
                engine_used: UsedOcrEngine::WindowsOcr,
                elapsed_ms: start.elapsed().as_millis() as u64,
                fallback_notice: None,
                source_image: img.clone(),
            })
        }
        OcrEngineMode::OnnxPpOcr => {
            let doc = attach_dims(onnx_ocr::recognize_rgba(img)?);
            Ok(OcrRunResult {
                document: doc,
                engine_used: UsedOcrEngine::OnnxPpOcr,
                elapsed_ms: start.elapsed().as_millis() as u64,
                fallback_notice: None,
                source_image: img.clone(),
            })
        }
        OcrEngineMode::Auto => {
            if onnx_ocr::is_model_installed() {
                match onnx_ocr::recognize_rgba(img) {
                    Ok(doc) => {
                        return Ok(OcrRunResult {
                            document: attach_dims(doc),
                            engine_used: UsedOcrEngine::OnnxPpOcr,
                            elapsed_ms: start.elapsed().as_millis() as u64,
                            fallback_notice: None,
                            source_image: img.clone(),
                        });
                    }
                    Err(onnx_err) => {
                        let win_start = Instant::now();
                        let doc = attach_dims(
                            recognize_windows_rgba_with_config(
                                img,
                                preferred_lang,
                                PreprocessConfig::windows_ocr(2600),
                            )
                            .map_err(|win_err| {
                                format!("ONNX OCR failed ({onnx_err}); Windows OCR fallback also failed ({win_err})")
                            })?,
                        );
                        return Ok(OcrRunResult {
                            document: doc,
                            engine_used: UsedOcrEngine::WindowsOcr,
                            elapsed_ms: win_start.elapsed().as_millis() as u64,
                            fallback_notice: Some(onnx_err),
                            source_image: img.clone(),
                        });
                    }
                }
            }
            let doc = attach_dims(recognize_windows_rgba_with_config(
                img,
                preferred_lang,
                PreprocessConfig::windows_ocr(2600),
            )?);
            Ok(OcrRunResult {
                document: doc,
                engine_used: UsedOcrEngine::WindowsOcr,
                elapsed_ms: start.elapsed().as_millis() as u64,
                fallback_notice: None,
                source_image: img.clone(),
            })
        }
    }
}

/// Runs OCR on a top-down BGRA8 capture buffer.
pub fn recognize_bgra(
    bgra: &[u8],
    width: u32,
    height: u32,
    engine_mode: OcrEngineMode,
    preferred_lang: &str,
) -> Result<OcrRunResult, String> {
    let rgba = bgra_to_rgba_image(bgra, width, height)?;
    recognize_rgba_with_engine(&rgba, engine_mode, preferred_lang)
}

/// Decodes a local image file (PNG/JPEG/BMP/WebP/TIFF/GIF) and runs the selected OCR engine.
pub fn recognize_image_file(
    path: &Path,
    engine_mode: OcrEngineMode,
    preferred_lang: &str,
) -> Result<OcrRunResult, String> {
    let img = image::open(path)
        .map_err(|e| format!("Failed to open image '{}': {e}", path.display()))?;
    let rgba = img.to_rgba8();
    recognize_rgba_with_engine(&rgba, engine_mode, preferred_lang)
}

#[cfg(test)]
mod tests {
    use super::*;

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
