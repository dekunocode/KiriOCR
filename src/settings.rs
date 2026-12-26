//! Application settings persisted under `%APPDATA%\KiriOCR\settings.json`.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::formatter::FormatMode;
use crate::ui::theme::ThemeMode;

pub const DEFAULT_WINDOW_WIDTH: f32 = 920.0;
pub const DEFAULT_WINDOW_HEIGHT: f32 = 580.0;
pub const MIN_WINDOW_WIDTH: f32 = 720.0;
pub const MIN_WINDOW_HEIGHT: f32 = 460.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UiLanguage {
    #[default]
    #[serde(rename = "ja")]
    Ja,
    #[serde(rename = "en")]
    En,
}

impl UiLanguage {
    pub fn toggle(self) -> Self {
        match self {
            Self::Ja => Self::En,
            Self::En => Self::Ja,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Ja => "JA",
            Self::En => "EN",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StoredWindowBounds {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub maximized: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum OcrEngineMode {
    /// Prefer local ONNX PP-OCR when installed; otherwise fall back to enhanced Windows OCR.
    #[default]
    #[serde(rename = "auto")]
    Auto,
    /// Force local ONNX PP-OCR (returns helpful error if models are not downloaded).
    #[serde(rename = "onnx_ppocr")]
    OnnxPpOcr,
    /// Always use Windows built-in OCR with enhanced preprocessing.
    #[serde(rename = "windows_ocr")]
    WindowsOcr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CaptureHotkey {
    /// `Ctrl+Alt+K` (default — avoids AMD Adrenalin's `Ctrl+Shift+O` conflict).
    #[default]
    #[serde(rename = "ctrl_alt_k")]
    CtrlAltK,
    /// `Ctrl+Alt+O`
    #[serde(rename = "ctrl_alt_o")]
    CtrlAltO,
    /// `Alt+Shift+O`
    #[serde(rename = "alt_shift_o")]
    AltShiftO,
    /// Disable global hotkey registration.
    #[serde(rename = "off")]
    Off,
}

impl CaptureHotkey {
    pub const ALL: [Self; 4] = [Self::CtrlAltK, Self::CtrlAltO, Self::AltShiftO, Self::Off];

    pub fn display_label(self) -> &'static str {
        match self {
            Self::CtrlAltK => "Ctrl+Alt+K",
            Self::CtrlAltO => "Ctrl+Alt+O",
            Self::AltShiftO => "Alt+Shift+O",
            Self::Off => "Off",
        }
    }

    pub fn is_enabled(self) -> bool {
        !matches!(self, Self::Off)
    }

    pub fn to_u8(self) -> u8 {
        match self {
            Self::CtrlAltK => 0,
            Self::CtrlAltO => 1,
            Self::AltShiftO => 2,
            Self::Off => 3,
        }
    }

    pub fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::CtrlAltK,
            1 => Self::CtrlAltO,
            2 => Self::AltShiftO,
            3 => Self::Off,
            _ => Self::CtrlAltK,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub ui_language: UiLanguage,
    pub theme: ThemeMode,
    pub format_mode: FormatMode,
    pub ocr_engine: OcrEngineMode,
    /// OCR language tag (`"auto"`, `"ja"`, `"en-US"`, etc.).
    pub ocr_language: String,
    /// Global hotkey preset for screen region capture.
    #[serde(default)]
    pub capture_hotkey: CaptureHotkey,
    pub auto_copy: bool,
    /// Quick Mode: silently copy after screen snip and show a 3-second floating mini card
    /// without raising the main window.
    pub quick_mode: bool,
    /// Append Mode: append new OCR output onto the previous result with a newline.
    pub append_mode: bool,
    /// Show side-by-side source image preview with interactive line bounding boxes.
    pub show_source_preview: bool,
    pub close_to_tray: bool,
    pub auto_check_updates: bool,
    pub last_update_check_epoch: u64,
    pub window_bounds: Option<StoredWindowBounds>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ui_language: UiLanguage::Ja,
            theme: ThemeMode::Dark,
            format_mode: FormatMode::Standard,
            ocr_engine: OcrEngineMode::Auto,
            ocr_language: "auto".into(),
            capture_hotkey: CaptureHotkey::CtrlAltK,
            auto_copy: true,
            quick_mode: false,
            append_mode: false,
            show_source_preview: true,
            close_to_tray: true,
            auto_check_updates: true,
            last_update_check_epoch: 0,
            window_bounds: None,
        }
    }
}

pub fn app_data_dir() -> PathBuf {
    if let Some(appdata) = std::env::var_os("APPDATA")
        && !appdata.is_empty()
    {
        return PathBuf::from(appdata).join("KiriOCR");
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))
        && !home.is_empty()
    {
        return PathBuf::from(home).join(".kiriocr");
    }
    std::env::temp_dir().join("KiriOCR")
}

pub fn settings_path() -> PathBuf {
    app_data_dir().join("settings.json")
}

pub fn load_settings() -> Settings {
    load_settings_from(&settings_path())
}

pub fn load_settings_from(path: &Path) -> Settings {
    let Ok(raw) = fs::read_to_string(path) else {
        return Settings::default();
    };
    serde_json::from_str::<Settings>(&raw).unwrap_or_default()
}

pub fn save_settings(settings: &Settings) -> Result<(), String> {
    save_settings_to(&settings_path(), settings)
}

pub fn save_settings_to(path: &Path, settings: &Settings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create settings directory: {e}"))?;
    }
    let json = serde_json::to_string_pretty(settings)
        .map_err(|e| format!("Failed to serialize settings: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| format!("Failed to write temp settings: {e}"))?;
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Failed to replace settings file: {err}"));
    }
    Ok(())
}

/// Validates saved window bounds against currently connected displays so the window
/// never opens off-screen after monitor reconfiguration.
pub fn resolve_window_bounds(
    saved: Option<StoredWindowBounds>,
    displays: &[(f32, f32, f32, f32)],
) -> Option<StoredWindowBounds> {
    let sb = saved?;
    if !sb.x.is_finite()
        || !sb.y.is_finite()
        || !sb.width.is_finite()
        || !sb.height.is_finite()
    {
        return None;
    }
    let w = sb.width.max(MIN_WINDOW_WIDTH);
    let h = sb.height.max(MIN_WINDOW_HEIGHT);
    if displays.is_empty() {
        return Some(StoredWindowBounds {
            width: w,
            height: h,
            ..sb
        });
    }

    let visible = displays.iter().any(|&(dx, dy, dw, dh)| {
        let ox0 = sb.x.max(dx);
        let oy0 = sb.y.max(dy);
        let ox1 = (sb.x + w).min(dx + dw);
        let oy1 = (sb.y + h).min(dy + dh);
        (ox1 - ox0) >= 120.0 && (oy1 - oy0) >= 80.0
    });

    visible.then_some(StoredWindowBounds {
        width: w,
        height: h,
        ..sb
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn unique_dir(label: &str) -> PathBuf {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "kiriocr_settings_{label}_{}_{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn roundtrips_settings_and_falls_back_on_corrupt_json() {
        let dir = unique_dir("roundtrip");
        let path = dir.join("settings.json");

        // Missing file -> defaults
        let def = load_settings_from(&path);
        assert_eq!(def, Settings::default());

        // Save custom settings -> load matches
        let custom = Settings {
            ui_language: UiLanguage::En,
            theme: ThemeMode::Light,
            format_mode: FormatMode::TableTsv,
            ocr_engine: OcrEngineMode::OnnxPpOcr,
            ocr_language: "en-US".into(),
            capture_hotkey: CaptureHotkey::AltShiftO,
            auto_copy: false,
            quick_mode: true,
            append_mode: true,
            show_source_preview: false,
            close_to_tray: false,
            auto_check_updates: false,
            last_update_check_epoch: 1_700_000_123,
            window_bounds: Some(StoredWindowBounds {
                x: 120.0,
                y: 80.0,
                width: 900.0,
                height: 600.0,
                maximized: false,
            }),
        };
        save_settings_to(&path, &custom).unwrap();
        assert_eq!(load_settings_from(&path), custom);

        // Legacy v0.1.0 JSON without quick_mode / append_mode / show_source_preview -> backward compatible
        fs::write(
            &path,
            r#"{"ui_language":"en","theme":"light","format_mode":"standard","auto_copy":true}"#,
        )
        .unwrap();
        let legacy = load_settings_from(&path);
        assert_eq!(legacy.ui_language, UiLanguage::En);
        assert_eq!(legacy.theme, ThemeMode::Light);
        assert_eq!(legacy.capture_hotkey, CaptureHotkey::CtrlAltK);
        assert!(!legacy.quick_mode);
        assert!(!legacy.append_mode);
        assert!(legacy.show_source_preview);

        // Corrupt JSON -> safe default fallback
        fs::write(&path, "{ invalid json").unwrap();
        assert_eq!(load_settings_from(&path), Settings::default());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn capture_hotkey_presets_roundtrip_and_default_to_ctrl_alt_k() {
        assert_eq!(Settings::default().capture_hotkey, CaptureHotkey::CtrlAltK);
        assert_eq!(CaptureHotkey::default(), CaptureHotkey::CtrlAltK);

        let expected_wire = [
            (CaptureHotkey::CtrlAltK, "\"ctrl_alt_k\"", "Ctrl+Alt+K", true),
            (CaptureHotkey::CtrlAltO, "\"ctrl_alt_o\"", "Ctrl+Alt+O", true),
            (CaptureHotkey::AltShiftO, "\"alt_shift_o\"", "Alt+Shift+O", true),
            (CaptureHotkey::Off, "\"off\"", "Off", false),
        ];

        for (preset, json_val, label, enabled) in expected_wire {
            assert_eq!(preset.display_label(), label);
            assert_eq!(preset.is_enabled(), enabled);
            assert_eq!(CaptureHotkey::from_u8(preset.to_u8()), preset);
            assert_eq!(serde_json::to_string(&preset).unwrap(), json_val);
            assert_eq!(serde_json::from_str::<CaptureHotkey>(json_val).unwrap(), preset);
        }
        assert_eq!(CaptureHotkey::from_u8(99), CaptureHotkey::CtrlAltK);
    }

    #[test]
    fn resolve_window_bounds_rejects_offscreen_and_enforces_min_size() {
        let displays = [(0.0, 0.0, 1920.0, 1080.0)];

        let small = StoredWindowBounds {
            x: 100.0,
            y: 100.0,
            width: 200.0,
            height: 150.0,
            maximized: false,
        };
        let resolved = resolve_window_bounds(Some(small), &displays).unwrap();
        assert_eq!(resolved.width, MIN_WINDOW_WIDTH);
        assert_eq!(resolved.height, MIN_WINDOW_HEIGHT);

        let offscreen = StoredWindowBounds {
            x: 3000.0,
            y: 100.0,
            width: 840.0,
            height: 560.0,
            maximized: false,
        };
        assert!(resolve_window_bounds(Some(offscreen), &displays).is_none());
    }
}
