//! Local offline high-accuracy ONNX PP-OCR engine (pure-Rust via `pure-onnx-ocr` / `tract-onnx`).
//!
//! - Zero external DLLs — compiles directly into the single `kiriocr.exe` binary.
//! - Caches official PaddlePaddle PP-OCRv6 Small ONNX models (50 languages incl. Japanese)
//!   under `%LOCALAPPDATA%\KiriOCR\models\ppocrv6_small\`.
//! - Downloads on demand via WinHTTP + BCrypt SHA-256 verification (reusing `src/updater.rs`).

use std::fs;
#[cfg(not(feature = "offline"))]
use std::fs::OpenOptions;
#[cfg(not(feature = "offline"))]
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use image::{DynamicImage, RgbaImage};
use pure_onnx_ocr::{OcrEngine as PureOcrEngine, OcrEngineBuilder, OcrResult as PureOcrResult};

use crate::formatter::{OcrDocument, OcrLineBox, OcrWordBox};
use crate::preprocess::{PreprocessConfig, preprocess_rgba};
#[cfg(not(feature = "offline"))]
use crate::updater::{self, DOWNLOAD_TIMEOUT_MS};

pub const MODEL_PACK_ID: &str = "ppocrv6_small";
#[cfg(not(feature = "offline"))]
const MAX_MODEL_FILE_BYTES: u64 = 128 * 1024 * 1024;
const MIN_CONFIDENCE: f32 = 0.20;

#[derive(Debug, Clone, Copy)]
pub struct ModelFileSpec {
    pub relative_path: &'static str,
    #[cfg(not(feature = "offline"))]
    pub display_name: &'static str,
    #[cfg(not(feature = "offline"))]
    pub url: &'static str,
    pub expected_bytes: u64,
    #[cfg(not(feature = "offline"))]
    pub sha256: &'static str,
}

/// Pinned official PaddlePaddle HuggingFace PP-OCRv6 Small ONNX artifacts + SHA-256 digests.
pub const MODEL_FILES: &[ModelFileSpec] = &[
    ModelFileSpec {
        relative_path: "det/inference.onnx",
        #[cfg(not(feature = "offline"))]
        display_name: "det/inference.onnx",
        #[cfg(not(feature = "offline"))]
        url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_small_det_onnx/resolve/main/inference.onnx",
        expected_bytes: 9_880_512,
        #[cfg(not(feature = "offline"))]
        sha256: "d73e0058b7a8086bbd57f3d10b8bcd4ff95363f67e06e2762b5e814fe9c9410e",
    },
    ModelFileSpec {
        relative_path: "det/inference.yml",
        #[cfg(not(feature = "offline"))]
        display_name: "det/inference.yml",
        #[cfg(not(feature = "offline"))]
        url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_small_det_onnx/resolve/main/inference.yml",
        expected_bytes: 885,
        #[cfg(not(feature = "offline"))]
        sha256: "193f435274bf9f0b5f71a929bbfbcf148282df7e633b34e7c373e8f44741b516",
    },
    ModelFileSpec {
        relative_path: "rec/inference.onnx",
        #[cfg(not(feature = "offline"))]
        display_name: "rec/inference.onnx",
        #[cfg(not(feature = "offline"))]
        url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_small_rec_onnx/resolve/main/inference.onnx",
        expected_bytes: 21_159_378,
        #[cfg(not(feature = "offline"))]
        sha256: "5435fd747c9e0efe15a96d0b378d5bd157e9492ed8fd80edf08f30d02fa24634",
    },
    ModelFileSpec {
        relative_path: "rec/inference.yml",
        #[cfg(not(feature = "offline"))]
        display_name: "rec/inference.yml (50-lang dict)",
        #[cfg(not(feature = "offline"))]
        url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_small_rec_onnx/resolve/main/inference.yml",
        expected_bytes: 150_579,
        #[cfg(not(feature = "offline"))]
        sha256: "ab078671bb49f06228eadccd34f1bb501e157f7a047095ffb943ba81512c77d1",
    },
];

#[cfg(any(not(feature = "offline"), test))]
pub fn total_model_pack_bytes() -> u64 {
    MODEL_FILES.iter().map(|f| f.expected_bytes).sum()
}

/// Root model cache directory: `%LOCALAPPDATA%\KiriOCR\models`.
pub fn models_root_dir() -> PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA")
        && !local.is_empty()
    {
        return PathBuf::from(local).join("KiriOCR").join("models");
    }
    if let Some(appdata) = std::env::var_os("APPDATA")
        && !appdata.is_empty()
    {
        return PathBuf::from(appdata).join("KiriOCR").join("models");
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))
        && !home.is_empty()
    {
        return PathBuf::from(home).join(".kiriocr").join("models");
    }
    std::env::temp_dir().join("KiriOCR").join("models")
}

pub fn model_pack_dir() -> PathBuf {
    models_root_dir().join(MODEL_PACK_ID)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelInstallStatus {
    NotInstalled,
    Incomplete { present: usize, total: usize },
    Installed { total_bytes: u64 },
}

impl ModelInstallStatus {
    pub fn is_installed(&self) -> bool {
        matches!(self, Self::Installed { .. })
    }
}

pub fn check_model_status() -> ModelInstallStatus {
    check_model_status_in(&model_pack_dir())
}

pub fn check_model_status_in(pack_dir: &Path) -> ModelInstallStatus {
    let mut present = 0usize;
    let mut total_bytes = 0u64;
    for spec in MODEL_FILES {
        let path = pack_dir.join(spec.relative_path);
        if let Ok(meta) = fs::metadata(&path)
            && meta.is_file()
            && meta.len() == spec.expected_bytes
        {
            present += 1;
            total_bytes = total_bytes.saturating_add(meta.len());
        }
    }
    if present == 0 {
        ModelInstallStatus::NotInstalled
    } else if present == MODEL_FILES.len() {
        ModelInstallStatus::Installed { total_bytes }
    } else {
        ModelInstallStatus::Incomplete {
            present,
            total: MODEL_FILES.len(),
        }
    }
}

pub fn is_model_installed() -> bool {
    check_model_status().is_installed()
}

#[cfg(not(feature = "offline"))]
#[derive(Debug, Clone)]
pub enum ModelDownloadProgress {
    Downloading {
        file_index: usize,
        file_count: usize,
        file_name: String,
        overall_downloaded: u64,
        overall_total: u64,
    },
    Verifying {
        file_index: usize,
        file_count: usize,
        file_name: String,
    },
    Completed {
        total_bytes: u64,
    },
    Failed(String),
}

/// Downloads and SHA-256-verifies all PP-OCRv6 Small model files into `%LOCALAPPDATA%\KiriOCR\models\ppocrv6_small\`.
#[cfg(not(feature = "offline"))]
pub fn download_models(mut on_progress: impl FnMut(ModelDownloadProgress)) -> Result<u64, String> {
    download_models_to(&model_pack_dir(), &mut on_progress)
}

#[cfg(not(feature = "offline"))]
pub fn download_models_to(
    pack_dir: &Path,
    on_progress: &mut impl FnMut(ModelDownloadProgress),
) -> Result<u64, String> {
    fs::create_dir_all(pack_dir)
        .map_err(|e| format!("Failed to create model cache directory: {e}"))?;

    let total_files = MODEL_FILES.len();
    let overall_total = total_model_pack_bytes();
    let mut completed_bytes: u64 = 0;

    for (idx, spec) in MODEL_FILES.iter().enumerate() {
        let target = pack_dir.join(spec.relative_path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create model subdirectory: {e}"))?;
        }

        // Skip re-downloading if already present and matching SHA-256.
        if target.is_file()
            && let Ok(existing_hash) = updater::sha256_file(&target)
            && updater::constant_time_eq_ascii(&existing_hash, spec.sha256)
        {
            completed_bytes = completed_bytes.saturating_add(spec.expected_bytes);
            on_progress(ModelDownloadProgress::Downloading {
                file_index: idx + 1,
                file_count: total_files,
                file_name: spec.display_name.to_string(),
                overall_downloaded: completed_bytes,
                overall_total,
            });
            continue;
        }

        let part_path = updater::append_file_suffix(&target, ".part");
        let mut part_file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&part_path)
            .map_err(|e| format!("Failed to create temporary model file: {e}"))?;

        let base_bytes = completed_bytes;
        let dl_res = updater::http_download_to_writer(
            spec.url,
            DOWNLOAD_TIMEOUT_MS.saturating_mul(3),
            MAX_MODEL_FILE_BYTES,
            &mut part_file,
            |downloaded, _file_total| {
                on_progress(ModelDownloadProgress::Downloading {
                    file_index: idx + 1,
                    file_count: total_files,
                    file_name: spec.display_name.to_string(),
                    overall_downloaded: base_bytes.saturating_add(downloaded).min(overall_total),
                    overall_total,
                });
            },
        );
        if let Err(err) = dl_res {
            drop(part_file);
            let _ = fs::remove_file(&part_path);
            return Err(format!("Failed to download {}: {err}", spec.display_name));
        }

        if let Err(err) = part_file.flush().and_then(|_| part_file.sync_all()) {
            drop(part_file);
            let _ = fs::remove_file(&part_path);
            return Err(format!(
                "Failed to flush downloaded model {}: {err}",
                spec.display_name
            ));
        }
        drop(part_file);

        on_progress(ModelDownloadProgress::Verifying {
            file_index: idx + 1,
            file_count: total_files,
            file_name: spec.display_name.to_string(),
        });

        let actual_hash = match updater::sha256_file(&part_path) {
            Ok(h) => h,
            Err(err) => {
                let _ = fs::remove_file(&part_path);
                return Err(err);
            }
        };
        if !updater::constant_time_eq_ascii(&actual_hash, spec.sha256) {
            let _ = fs::remove_file(&part_path);
            return Err(format!(
                "SHA-256 mismatch for {} (expected {}..., actual {}...)",
                spec.display_name,
                &spec.sha256[..12],
                &actual_hash[..12]
            ));
        }

        if target.exists() {
            let _ = fs::remove_file(&target);
        }
        if let Err(err) = fs::rename(&part_path, &target) {
            let _ = fs::remove_file(&part_path);
            return Err(format!(
                "Failed to finalize model file {}: {err}",
                spec.display_name
            ));
        }

        completed_bytes = completed_bytes.saturating_add(spec.expected_bytes);
    }

    invalidate_cached_engine();
    let installed_bytes = match check_model_status_in(pack_dir) {
        ModelInstallStatus::Installed { total_bytes } => total_bytes,
        _ => overall_total,
    };
    on_progress(ModelDownloadProgress::Completed {
        total_bytes: installed_bytes,
    });
    Ok(installed_bytes)
}

/// Deletes cached ONNX model files and clears the in-memory engine cache.
pub fn delete_models() -> Result<(), String> {
    invalidate_cached_engine();
    let dir = model_pack_dir();
    if dir.exists() {
        fs::remove_dir_all(&dir)
            .map_err(|e| format!("Failed to remove model cache '{}': {e}", dir.display()))?;
    }
    Ok(())
}

struct CachedEngine {
    pack_dir: PathBuf,
    engine: PureOcrEngine,
}

fn engine_cache() -> &'static Mutex<Option<CachedEngine>> {
    static CACHE: OnceLock<Mutex<Option<CachedEngine>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

pub fn invalidate_cached_engine() {
    if let Ok(mut guard) = engine_cache().lock() {
        *guard = None;
    }
}

fn build_engine_from_dir(pack_dir: &Path) -> Result<PureOcrEngine, String> {
    if !check_model_status_in(pack_dir).is_installed() {
        #[cfg(not(feature = "offline"))]
        return Err(
            "PP-OCR models are not downloaded yet. Open the OCR engine menu to download them."
                .into(),
        );
        #[cfg(feature = "offline")]
        return Err(
            "PP-OCR models are not installed locally in the model cache directory.".into(),
        );
    }
    let det_dir = pack_dir.join("det");
    let rec_dir = pack_dir.join("rec");
    OcrEngineBuilder::new()
        .det_model_dir(&det_dir)
        .rec_model_dir(&rec_dir)
        .det_limit_side_len(960)
        .det_box_threshold(0.40)
        .det_unclip_ratio(1.5)
        .rec_batch_size(8)
        .build()
        .map_err(|e| format!("Failed to initialize ONNX PP-OCR engine: {e}"))
}

/// Runs local ONNX PP-OCR on an RGBA image using the default tuned preprocessing config.
pub fn recognize_rgba(img: &RgbaImage) -> Result<OcrDocument, String> {
    recognize_rgba_with_config(img, &model_pack_dir(), PreprocessConfig::pp_ocr())
}

/// Runs local ONNX PP-OCR with an explicit model directory and preprocessing config (used for A/B benchmarks & tests).
pub fn recognize_rgba_with_config(
    img: &RgbaImage,
    pack_dir: &Path,
    cfg: PreprocessConfig,
) -> Result<OcrDocument, String> {
    let pre = preprocess_rgba(img, cfg)?;
    let dyn_img = DynamicImage::ImageRgba8(pre.rgba.clone());

    let mut guard = engine_cache()
        .lock()
        .map_err(|_| "ONNX OCR engine lock was poisoned.".to_string())?;
    let needs_reload = guard
        .as_ref()
        .is_none_or(|cached| cached.pack_dir != pack_dir);
    if needs_reload {
        let engine = build_engine_from_dir(pack_dir)?;
        *guard = Some(CachedEngine {
            pack_dir: pack_dir.to_path_buf(),
            engine,
        });
    }

    let engine = &guard.as_ref().expect("engine initialized").engine;
    let results = engine
        .run_from_image(&dyn_img)
        .map_err(|e| format!("ONNX PP-OCR inference failed: {e}"))?;

    let mut doc = results_to_document(&results, |x, y, w, h| {
        pre.map_rect_to_original(x, y, w, h)
    });
    doc.image_width = img.width();
    doc.image_height = img.height();
    Ok(doc)
}

fn polygon_aabb(res: &PureOcrResult) -> Option<(f32, f32, f32, f32)> {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut any = false;
    for coord in res.bounding_box.exterior().coords() {
        any = true;
        min_x = min_x.min(coord.x);
        min_y = min_y.min(coord.y);
        max_x = max_x.max(coord.x);
        max_y = max_y.max(coord.y);
    }
    if !any || !min_x.is_finite() || !max_x.is_finite() {
        return None;
    }
    Some((
        min_x as f32,
        min_y as f32,
        (max_x - min_x).max(1.0) as f32,
        (max_y - min_y).max(1.0) as f32,
    ))
}

/// Converts raw `pure-onnx-ocr` polygon detections into KiriOCR's reading-order `OcrDocument`.
/// Visual rows are clustered by Y-overlap so Standard, SingleLine, and TableTsv all work seamlessly.
pub fn results_to_document(
    results: &[PureOcrResult],
    map_rect: impl Fn(f32, f32, f32, f32) -> (f32, f32, f32, f32),
) -> OcrDocument {
    let mut boxes: Vec<OcrWordBox> = Vec::new();
    for r in results {
        let text = r.text.trim();
        if text.is_empty() || r.confidence < MIN_CONFIDENCE {
            continue;
        }
        let Some((x, y, w, h)) = polygon_aabb(r) else {
            continue;
        };
        let (ox, oy, ow, oh) = map_rect(x, y, w, h);
        boxes.push(OcrWordBox {
            text: text.to_string(),
            x: ox,
            y: oy,
            width: ow,
            height: oh,
        });
    }

    if boxes.is_empty() {
        return OcrDocument {
            language: "PP-OCRv6".into(),
            lines: Vec::new(),
            image_width: 0,
            image_height: 0,
        };
    }

    let mut heights: Vec<f32> = boxes
        .iter()
        .map(|b| b.height)
        .filter(|h| h.is_finite() && *h > 1.0)
        .collect();
    heights.sort_by(|a, b| a.total_cmp(b));
    let median_h = if heights.is_empty() {
        16.0
    } else {
        heights[heights.len() / 2].max(8.0)
    };
    let row_tol = (median_h * 0.55).max(6.0);

    boxes.sort_by(|a, b| {
        a.center_y()
            .total_cmp(&b.center_y())
            .then_with(|| a.x.total_cmp(&b.x))
    });

    let mut rows: Vec<Vec<OcrWordBox>> = Vec::new();
    let mut row_avg_cy: Vec<f32> = Vec::new();

    for bx in boxes {
        let cy = bx.center_y();
        let best = rows
            .iter()
            .enumerate()
            .filter_map(|(idx, row)| {
                let diff = (cy - row_avg_cy[idx]).abs();
                let y_ov = row
                    .iter()
                    .map(|w| {
                        let min_h = w.height.min(bx.height).max(1.0);
                        let ov = (w.bottom().min(bx.bottom()) - w.y.max(bx.y)).max(0.0);
                        ov / min_h
                    })
                    .fold(0.0f32, f32::max);
                if diff <= row_tol || y_ov >= 0.45 {
                    Some((idx, diff))
                } else {
                    None
                }
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));

        if let Some((idx, _)) = best {
            let n = rows[idx].len() as f32;
            row_avg_cy[idx] = (row_avg_cy[idx] * n + cy) / (n + 1.0);
            rows[idx].push(bx);
        } else {
            rows.push(vec![bx]);
            row_avg_cy.push(cy);
        }
    }

    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by(|&a, &b| row_avg_cy[a].total_cmp(&row_avg_cy[b]));

    let mut lines = Vec::with_capacity(order.len());
    for row_idx in order {
        let mut row = std::mem::take(&mut rows[row_idx]);
        row.sort_by(|a, b| a.x.total_cmp(&b.x));
        let line_text = row
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        lines.push(OcrLineBox {
            text: line_text,
            words: row,
        });
    }

    OcrDocument {
        language: "PP-OCRv6".into(),
        lines,
        image_width: 0,
        image_height: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pure_onnx_ocr::{Point, Polygon};
    use std::sync::atomic::{AtomicU64, Ordering};

    fn unique_dir(label: &str) -> PathBuf {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "kiriocr_onnx_{label}_{}_{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make_res(text: &str, conf: f32, x0: f64, y0: f64, x1: f64, y1: f64) -> PureOcrResult {
        PureOcrResult {
            text: text.to_string(),
            confidence: conf,
            bounding_box: Polygon::new(
                vec![
                    Point::new(x0, y0),
                    Point::new(x1, y0),
                    Point::new(x1, y1),
                    Point::new(x0, y1),
                    Point::new(x0, y0),
                ]
                .into(),
                vec![],
            ),
        }
    }

    #[test]
    fn model_status_detects_missing_incomplete_and_installed_states() {
        let dir = unique_dir("status");
        assert_eq!(
            check_model_status_in(&dir),
            ModelInstallStatus::NotInstalled
        );

        // A truncated file must not be counted as installed.
        let first = dir.join(MODEL_FILES[0].relative_path);
        fs::create_dir_all(first.parent().unwrap()).unwrap();
        fs::write(&first, b"partial").unwrap();
        assert_eq!(check_model_status_in(&dir), ModelInstallStatus::NotInstalled);

        // One full-size file -> Incomplete
        fs::File::create(&first)
            .unwrap()
            .set_len(MODEL_FILES[0].expected_bytes)
            .unwrap();
        assert_eq!(
            check_model_status_in(&dir),
            ModelInstallStatus::Incomplete {
                present: 1,
                total: MODEL_FILES.len()
            }
        );

        for spec in MODEL_FILES {
            let p = dir.join(spec.relative_path);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::File::create(&p)
                .unwrap()
                .set_len(spec.expected_bytes)
                .unwrap();
        }
        assert_eq!(
            check_model_status_in(&dir),
            ModelInstallStatus::Installed {
                total_bytes: total_model_pack_bytes()
            }
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn results_to_document_orders_rows_and_filters_low_confidence() {
        let raw = vec![
            make_res("金額", 0.96, 300.0, 20.0, 360.0, 40.0),
            make_res("品名", 0.98, 20.0, 21.0, 80.0, 41.0),
            make_res("noise", 0.05, 10.0, 10.0, 20.0, 20.0),
            make_res("300円", 0.95, 300.0, 62.0, 365.0, 82.0),
            make_res("りんご", 0.97, 20.0, 60.0, 95.0, 80.0),
        ];

        let doc = results_to_document(&raw, |x, y, w, h| (x, y, w, h));
        assert_eq!(doc.language, "PP-OCRv6");
        assert_eq!(doc.lines.len(), 2);
        assert_eq!(doc.lines[0].words[0].text, "品名");
        assert_eq!(doc.lines[0].words[1].text, "金額");
        assert_eq!(doc.lines[1].words[0].text, "りんご");
        assert_eq!(doc.lines[1].words[1].text, "300円");

        let tsv = crate::formatter::format_table_tsv(&doc);
        assert_eq!(tsv, "品名\t金額\nりんご\t300円");
    }

    #[cfg(not(feature = "offline"))]
    fn levenshtein_chars(a: &str, b: &str) -> usize {
        let av: Vec<char> = a.chars().collect();
        let bv: Vec<char> = b.chars().collect();
        let mut prev: Vec<usize> = (0..=bv.len()).collect();
        let mut curr = vec![0usize; bv.len() + 1];
        for (i, &ca) in av.iter().enumerate() {
            curr[0] = i + 1;
            for (j, &cb) in bv.iter().enumerate() {
                let cost = usize::from(ca != cb);
                curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
            }
            std::mem::swap(&mut prev, &mut curr);
        }
        prev[bv.len()]
    }

    #[cfg(not(feature = "offline"))]
    fn char_accuracy(expected: &str, actual: &str) -> f64 {
        let max_len = expected.chars().count().max(actual.chars().count());
        if max_len == 0 {
            return 100.0;
        }
        let dist = levenshtein_chars(expected, actual);
        ((max_len.saturating_sub(dist)) as f64 / max_len as f64) * 100.0
    }

    #[cfg(not(feature = "offline"))]
    #[test]
    #[ignore = "Downloads PP-OCRv6 Small models and benchmarks real preprocessing variants"]
    fn bench_real_ppocr_and_windows_preprocessing() {
        use crate::formatter::{FormatMode, format_document};
        use crate::ocr::recognize_windows_rgba_with_config;
        use std::time::Instant;

        let bench_dir = PathBuf::from(
            std::env::var("KIRIOCR_BENCH_DIR").expect("set KIRIOCR_BENCH_DIR to bench folder"),
        );

        let dl_start = Instant::now();
        let pack_dir = model_pack_dir();
        let bytes = download_models_to(&pack_dir, &mut |prog| match prog {
            ModelDownloadProgress::Verifying {
                file_index,
                file_count,
                file_name,
            } => eprintln!("[DL] Verifying [{file_index}/{file_count}] {file_name}"),
            ModelDownloadProgress::Completed { total_bytes } => {
                eprintln!("[DL] Completed: {:.2} MB", total_bytes as f64 / 1_048_576.0)
            }
            _ => {}
        })
        .expect("PP-OCRv6 model download & SHA-256 verification failed");
        eprintln!(
            "Model cache ready at {} ({:.2} MB, {:.2}s)",
            pack_dir.display(),
            bytes as f64 / 1_048_576.0,
            dl_start.elapsed().as_secs_f64()
        );

        let cases: &[(&str, &str, FormatMode, &str)] = &[
            (
                "jp_small",
                "jp_small.png",
                FormatMode::Standard,
                "第3四半期の売上集計レポート（2026年12月度）\n東京都渋谷区道玄坂1-2-3請求書番号: INV-2026-089\n小文字の漢字・ひらがな・カタカナ認識テスト完了。",
            ),
            (
                "dark_ui",
                "dark_ui.png",
                FormatMode::Standard,
                "システム設定・オフライン解析\nモデルキャッシュ:導入済み(31.2 MB)\nエラー発生率: 0.02% /応答時間: 42ms\n詳細ログを確認してください",
            ),
            (
                "table_jp",
                "table_jp.png",
                FormatMode::TableTsv,
                "品名\t単価\t数量\t金額\n国産りんご\t150円\t4\t600円\n有機緑茶\t420円\t2\t840円\n合計\t\t\t1440円",
            ),
        ];

        let configs: &[(&str, PreprocessConfig)] = &[
            ("PP-Raw", PreprocessConfig::raw(2400)),
            (
                "PP-Pad24",
                PreprocessConfig {
                    padding_px: 24,
                    ..PreprocessConfig::raw(2400)
                },
            ),
            (
                "PP-Upscale+Pad",
                PreprocessConfig {
                    max_dim: 2400,
                    upscale_trigger_w: 640,
                    upscale_trigger_h: 220,
                    upscale_factor: 2.0,
                    tiny_upscale_factor: 2.5,
                    padding_px: 24,
                    invert_dark_mode: false,
                    contrast_stretch: false,
                },
            ),
            (
                "PP-Up+Pad+Invert",
                PreprocessConfig {
                    max_dim: 2400,
                    upscale_trigger_w: 640,
                    upscale_trigger_h: 220,
                    upscale_factor: 2.0,
                    tiny_upscale_factor: 2.5,
                    padding_px: 24,
                    invert_dark_mode: true,
                    contrast_stretch: false,
                },
            ),
            (
                "PP-Up+Pad+Contrast",
                PreprocessConfig {
                    max_dim: 2400,
                    upscale_trigger_w: 640,
                    upscale_trigger_h: 220,
                    upscale_factor: 2.0,
                    tiny_upscale_factor: 2.5,
                    padding_px: 24,
                    invert_dark_mode: false,
                    contrast_stretch: true,
                },
            ),
            ("PP-Tuned(Up+Pad+Inv+Con)", PreprocessConfig::pp_ocr()),
        ];

        // Load images once
        let loaded: Vec<_> = cases
            .iter()
            .map(|&(name, file, mode, expected)| {
                let img = image::open(bench_dir.join(file))
                    .expect("open bench image")
                    .to_rgba8();
                (name, img, mode, expected)
            })
            .collect();

        // Warmup ONNX engine load + plan compile once so cold load is measured separately
        let load_start = Instant::now();
        let _ = recognize_rgba_with_config(&loaded[0].1, &pack_dir, PreprocessConfig::raw(2400))
            .expect("warmup");
        eprintln!(
            "ONNX cold load + first inference: {:.2}s",
            load_start.elapsed().as_secs_f64()
        );

        println!("\n=== PREPROCESSING BENCHMARK RESULTS ===");
        for &(cfg_name, cfg) in configs {
            let mut sum_acc = 0.0f64;
            let mut sum_sec = 0.0f64;
            println!("\n--- {cfg_name} ---");
            for (name, img, mode, expected) in &loaded {
                let t0 = Instant::now();
                let doc = recognize_rgba_with_config(img, &pack_dir, cfg).expect("ppocr");
                let dt = t0.elapsed().as_secs_f64();
                let out = format_document(&doc, *mode);
                let acc = char_accuracy(expected, &out);
                sum_acc += acc;
                sum_sec += dt;
                println!("  [{name}] acc={acc:5.1}% time={dt:.3}s | out={out:?}");
            }
            println!(
                "  >> AVG acc={:5.1}% avg_time={:.3}s",
                sum_acc / loaded.len() as f64,
                sum_sec / loaded.len() as f64
            );
        }

        // Also compare Windows OCR Raw vs Tuned Enhanced
        for &(win_name, cfg) in &[
            ("WinOCR-Raw", PreprocessConfig::raw(2600)),
            ("WinOCR-Enhanced", PreprocessConfig::windows_ocr(2600)),
        ] {
            let mut sum_acc = 0.0f64;
            let mut sum_sec = 0.0f64;
            println!("\n--- {win_name} ---");
            for (name, img, mode, expected) in &loaded {
                let t0 = Instant::now();
                let doc = recognize_windows_rgba_with_config(img, "ja", cfg)
                    .or_else(|_| recognize_windows_rgba_with_config(img, "auto", cfg))
                    .expect("winocr");
                let dt = t0.elapsed().as_secs_f64();
                let out = format_document(&doc, *mode);
                let acc = char_accuracy(expected, &out);
                sum_acc += acc;
                sum_sec += dt;
                println!("  [{name}] acc={acc:5.1}% time={dt:.3}s | out={out:?}");
            }
            println!(
                "  >> AVG acc={:5.1}% avg_time={:.3}s",
                sum_acc / loaded.len() as f64,
                sum_sec / loaded.len() as f64
            );
        }
    }
}
