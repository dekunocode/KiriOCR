//! Main KiriOCR GPUI view:
//! - Compact result editor with 3-mode instant switch (Standard / 1-Line / Table TSV) & auto-copy
//! - Searchable history sidebar (up to 50 recent OCR captures with 1-click re-copy)
//! - Three input paths: Screen region snip (`Ctrl+Shift+O`), Clipboard image (`Ctrl+V`), Image file (`Ctrl+O` / D&D)
//! - System tray residency, JA/EN UI, Dark/Light theme, and BoardDesk-grade SHA-256 self-updater

use std::path::PathBuf;
use std::time::Duration;

use gpui::{
    App, ClipboardItem, Context, CursorStyle, Entity, ExternalPaths, FocusHandle, Focusable,
    KeyBinding, MouseButton, SharedString, Window, actions, div, prelude::*, px,
};

use crate::capture::{self, ClipboardImagePayload};
use crate::formatter::{FormatMode, OcrDocument, clean_japanese_spaces, format_document};
use crate::history::{self, HistoryEntry, HistoryStore, format_relative_time};
use crate::ocr::{self, OcrLanguageInfo, OcrRunResult, UsedOcrEngine};
use crate::onnx_ocr::{self, ModelDownloadProgress, ModelInstallStatus};
use crate::settings::{self, OcrEngineMode, Settings, StoredWindowBounds};
use crate::ui::i18n::{self, Strings, mode_label};
use crate::ui::text_area::{TextArea, TextAreaEvent};
use crate::ui::text_input::{TextInput, TextInputEvent};
use crate::ui::theme::Theme;
use crate::updater::{
    self, CURRENT_VERSION, CheckOutcome, UpdateInfo, UpdateProgress, VerifiedUpdate,
};
use crate::win32::{
    HwndHandle, TrayEvent, TrayHotkeyGuard, extract_hwnd, pick_region_overlay,
    restore_and_focus_window, show_window,
};

actions!(
    snap_main,
    [
        TriggerSnip,
        TriggerPasteOcr,
        TriggerOpenImage,
        TriggerCopyAll,
        CloseOverlay,
    ]
);

pub fn register_key_bindings(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-shift-o", TriggerSnip, Some("SnapMain")),
        KeyBinding::new("ctrl-v", TriggerPasteOcr, Some("SnapMain")),
        KeyBinding::new("ctrl-o", TriggerOpenImage, Some("SnapMain")),
        KeyBinding::new("ctrl-shift-c", TriggerCopyAll, Some("SnapMain")),
        KeyBinding::new("escape", CloseOverlay, Some("SnapMain")),
    ]);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveOverlay {
    None,
    OcrLangMenu,
    Settings,
    Update,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StatusTone {
    Neutral,
    Success,
    Warning,
    Danger,
}

#[derive(Debug, Clone)]
enum UpdateModalState {
    Idle,
    Checking,
    UpToDate,
    Available(UpdateInfo),
    Downloading {
        version: String,
        downloaded: u64,
        total: Option<u64>,
    },
    Verifying {
        version: String,
    },
    Ready {
        version: String,
        verified: VerifiedUpdate,
    },
    Error(String),
}

struct HoverTooltip {
    text: SharedString,
    theme: Theme,
}

impl Render for HoverTooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(5.0))
            .bg(self.theme.tooltip_bg)
            .border_1()
            .border_color(self.theme.border_subtle)
            .text_size(px(11.5))
            .text_color(gpui::rgb(0xf8fafc))
            .child(self.text.clone())
    }
}

#[derive(Debug, Clone)]
enum ModelDownloadUiState {
    Idle,
    Downloading {
        file_index: usize,
        file_count: usize,
        file_name: String,
        downloaded: u64,
        total: u64,
    },
    Verifying {
        file_index: usize,
        file_count: usize,
        file_name: String,
    },
    Error(String),
}

struct OcrTaskOutput {
    source_label: String,
    result: Result<OcrRunResult, String>,
}

pub struct MainView {
    focus_handle: FocusHandle,
    main_hwnd: Option<HwndHandle>,
    settings: Settings,
    history: HistoryStore,
    available_langs: Vec<OcrLanguageInfo>,
    model_status: ModelInstallStatus,
    model_download_state: ModelDownloadUiState,
    active_doc: Option<OcrDocument>,
    active_history_id: Option<u64>,
    result_editor: Entity<TextArea>,
    search_input: Entity<TextInput>,
    overlay: ActiveOverlay,
    is_dialog_open: bool,
    is_ocr_running: bool,
    is_snipping: bool,
    jp_banner_dismissed: bool,
    status_text: SharedString,
    status_tone: StatusTone,
    toast_seq: u64,
    copied_flash: bool,
    update_available: Option<UpdateInfo>,
    update_state: UpdateModalState,
    tray_guard: Option<TrayHotkeyGuard>,
    force_quit: bool,
}

impl Focusable for MainView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl MainView {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        initial_settings: Settings,
        initial_image: Option<PathBuf>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let main_hwnd = extract_hwnd(window);
        let theme = initial_settings.theme.to_theme();
        let s = i18n::strings(initial_settings.ui_language);

        let history_store = history::load_history();
        let result_editor = cx.new(|cx| {
            TextArea::new("snap-ocr-editor", s.editor_placeholder, theme, cx)
        });
        let search_input = cx.new(|cx| {
            TextInput::new(
                "snap-history-search",
                s.history_search_placeholder,
                28.0,
                theme,
                cx,
            )
        });

        // Subscribe to editor edits & image-paste requests.
        cx.subscribe(&result_editor, |this, _, event: &TextAreaEvent, cx| match event {
            TextAreaEvent::Changed => {
                if let Some(id) = this.active_history_id {
                    let text = this.result_editor.read(cx).text().to_string();
                    this.history
                        .update_entry_text(id, this.settings.format_mode, &text);
                    let _ = history::save_history(&this.history);
                }
                cx.notify();
            }
            TextAreaEvent::Escape => {
                if this.overlay != ActiveOverlay::None && !this.is_overlay_locked() {
                    this.overlay = ActiveOverlay::None;
                    cx.notify();
                }
            }
            TextAreaEvent::PasteImageRequested => {
                this.start_clipboard_ocr(cx);
            }
        })
        .detach();

        cx.subscribe(&search_input, |this, _, event: &TextInputEvent, cx| match event {
            TextInputEvent::Changed => {
                cx.notify();
            }
            TextInputEvent::Escape => {
                if !this.search_input.read(cx).text().is_empty() {
                    this.search_input.update(cx, |input, cx| input.clear(cx));
                }
                cx.notify();
            }
            TextInputEvent::PasteImageRequested => {
                this.start_clipboard_ocr(cx);
            }
        })
        .detach();

        // Start system tray + Ctrl+Shift+O global hotkey thread.
        let (tray_guard, tray_rx) = TrayHotkeyGuard::start(s.is_ja);
        cx.spawn(async move |this, cx| {
            while let Ok(ev) = tray_rx.recv().await {
                let alive = this
                    .update(cx, |view, cx| match ev {
                        TrayEvent::StartSnip => view.start_snip_ocr(cx),
                        TrayEvent::OcrClipboard => {
                            restore_and_focus_window(view.main_hwnd);
                            view.start_clipboard_ocr(cx);
                        }
                        TrayEvent::ShowWindow => {
                            restore_and_focus_window(view.main_hwnd);
                            cx.notify();
                        }
                        TrayEvent::QuitApp => {
                            view.quit_app(cx);
                        }
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            }
        })
        .detach();

        // Enumerate installed Windows OCR languages off the UI thread.
        let (lang_tx, lang_rx) = async_channel::bounded::<Vec<OcrLanguageInfo>>(1);
        let _ = std::thread::Builder::new()
            .name("kiriocr-langs".into())
            .spawn(move || {
                let _ = lang_tx.send_blocking(ocr::list_available_languages());
            });
        cx.spawn(async move |this, cx| {
            if let Ok(langs) = lang_rx.recv().await {
                let _ = this.update(cx, |view, cx| {
                    view.available_langs = langs;
                    cx.notify();
                });
            }
        })
        .detach();

        let auto_check_now = updater::should_auto_check(
            initial_settings.auto_check_updates,
            initial_settings.last_update_check_epoch,
            updater::current_epoch_secs(),
        );

        let initial_model_status = onnx_ocr::check_model_status();

        let mut view = Self {
            focus_handle,
            main_hwnd,
            settings: initial_settings,
            history: history_store,
            available_langs: Vec::new(),
            model_status: initial_model_status,
            model_download_state: ModelDownloadUiState::Idle,
            active_doc: None,
            active_history_id: None,
            result_editor,
            search_input,
            overlay: ActiveOverlay::None,
            is_dialog_open: false,
            is_ocr_running: false,
            is_snipping: false,
            jp_banner_dismissed: false,
            status_text: s.status_ready.into(),
            status_tone: StatusTone::Neutral,
            toast_seq: 0,
            copied_flash: false,
            update_available: None,
            update_state: UpdateModalState::Idle,
            tray_guard: Some(tray_guard),
            force_quit: false,
        };

        // Load most recent history item if present and no CLI image was passed.
        if let Some(img_path) = initial_image {
            view.start_file_ocr(img_path, cx);
        } else if let Some(first) = view.history.entries.first().cloned() {
            view.active_history_id = Some(first.id);
            view.active_doc = Some(first.document);
            view.result_editor
                .update(cx, |ed, cx| ed.set_text_silent(first.text, cx));
        }

        if auto_check_now {
            view.trigger_update_check(false, cx);
        }

        view
    }

    fn strings(&self) -> Strings {
        i18n::strings(self.settings.ui_language)
    }

    fn is_update_busy(&self) -> bool {
        matches!(
            self.update_state,
            UpdateModalState::Downloading { .. } | UpdateModalState::Verifying { .. }
        )
    }

    fn is_model_download_busy(&self) -> bool {
        matches!(
            self.model_download_state,
            ModelDownloadUiState::Downloading { .. } | ModelDownloadUiState::Verifying { .. }
        )
    }

    fn is_overlay_locked(&self) -> bool {
        self.is_update_busy() || self.is_model_download_busy()
    }

    fn is_modal_blocking(&self) -> bool {
        self.is_dialog_open || self.is_snipping || self.overlay != ActiveOverlay::None
    }

    fn persist_settings(&self) {
        let _ = settings::save_settings(&self.settings);
    }

    fn set_toast(&mut self, text: impl Into<SharedString>, tone: StatusTone, cx: &mut Context<Self>) {
        self.toast_seq = self.toast_seq.wrapping_add(1);
        let seq = self.toast_seq;
        self.status_text = text.into();
        self.status_tone = tone;
        cx.notify();

        // Automatically settle transient success/warning toasts after 3.5s.
        if matches!(tone, StatusTone::Success | StatusTone::Warning) {
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(3_500))
                    .await;
                let _ = this.update(cx, |view, cx| {
                    if view.toast_seq == seq {
                        view.copied_flash = false;
                        view.status_text = view.strings().status_ready.into();
                        view.status_tone = StatusTone::Neutral;
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    fn copy_to_clipboard(&mut self, text: &str, custom_msg: Option<String>, cx: &mut Context<Self>) {
        if text.is_empty() {
            return;
        }
        let win_res = capture::write_clipboard_text(text);
        cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
        if let Err(err) = win_res {
            self.set_toast(err, StatusTone::Warning, cx);
            return;
        }
        self.copied_flash = true;
        let msg = custom_msg.unwrap_or_else(|| self.strings().status_copied.to_string());
        self.set_toast(msg, StatusTone::Success, cx);
    }

    pub fn handle_window_close_request(
        &mut self,
        bounds: StoredWindowBounds,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.is_overlay_locked() || self.is_dialog_open || self.is_snipping {
            return false;
        }
        self.settings.window_bounds = Some(bounds);
        self.persist_settings();

        if !self.force_quit && self.settings.close_to_tray {
            self.overlay = ActiveOverlay::None;
            show_window(self.main_hwnd, false);
            cx.notify();
            false
        } else {
            self.shutdown_resources();
            true
        }
    }

    fn shutdown_resources(&mut self) {
        self.persist_settings();
        let _ = history::save_history(&self.history);
        // Drop TrayHotkeyGuard synchronously so `NIM_DELETE` removes the tray icon cleanly.
        self.tray_guard.take();
    }

    fn quit_app(&mut self, cx: &mut Context<Self>) {
        if self.is_overlay_locked() {
            return;
        }
        self.force_quit = true;
        self.shutdown_resources();
        cx.quit();
    }

    // ========================================================================
    // Input Path 1: Screen Region Snip Overlay (`Ctrl+Shift+O`)
    // ========================================================================
    fn start_snip_ocr(&mut self, cx: &mut Context<Self>) {
        if self.is_dialog_open || self.is_snipping || self.is_ocr_running || self.is_overlay_locked() {
            return;
        }
        self.overlay = ActiveOverlay::None;
        self.is_snipping = true;
        cx.notify();

        let hwnd = self.main_hwnd;
        let hint = self.strings().snip_hint.to_string();
        let engine_mode = self.settings.ocr_engine;
        let lang = self.settings.ocr_language.clone();
        let region_prefix = self.strings().source_region_prefix.to_string();

        // Hide main window briefly so it never obscures the area the user wants to OCR.
        show_window(hwnd, false);

        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(140))
                .await;

            let rect_opt = pick_region_overlay(hint).recv().await.ok().flatten();
            let Some(rect) = rect_opt else {
                let _ = this.update(cx, |view, cx| {
                    view.is_snipping = false;
                    restore_and_focus_window(view.main_hwnd);
                    let msg = view.strings().status_snip_cancelled;
                    view.set_toast(msg, StatusTone::Warning, cx);
                });
                return;
            };

            // Give DWM a moment to remove the layered snip overlay before BitBlt.
            cx.background_executor()
                .timer(Duration::from_millis(40))
                .await;

            let _ = this.update(cx, |view, cx| {
                view.is_snipping = false;
                view.is_ocr_running = true;
                view.status_text = view.strings().status_processing.into();
                view.status_tone = StatusTone::Neutral;
                cx.notify();
            });

            let (tx, rx) = async_channel::bounded::<OcrTaskOutput>(1);
            let _ = std::thread::Builder::new()
                .name("kiriocr-snip-ocr".into())
                .spawn(move || {
                    let source_label = format!("{region_prefix} ({}×{})", rect.width, rect.height);
                    let result = capture::capture_screen_region(
                        rect.x,
                        rect.y,
                        rect.width,
                        rect.height,
                    )
                    .and_then(|img| {
                        ocr::recognize_bgra(&img.bgra, img.width, img.height, engine_mode, &lang)
                    });
                    let _ = tx.send_blocking(OcrTaskOutput {
                        source_label,
                        result,
                    });
                });

            if let Ok(output) = rx.recv().await {
                let _ = this.update(cx, |view, cx| {
                    view.is_ocr_running = false;
                    restore_and_focus_window(view.main_hwnd);
                    view.apply_ocr_output(output, cx);
                });
            } else {
                let _ = this.update(cx, |view, cx| {
                    view.is_ocr_running = false;
                    restore_and_focus_window(view.main_hwnd);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    // ========================================================================
    // Input Path 2: Clipboard Image OCR (`Ctrl+V`)
    // ========================================================================
    fn start_clipboard_ocr(&mut self, cx: &mut Context<Self>) {
        if self.is_dialog_open || self.is_snipping || self.is_ocr_running || self.is_overlay_locked() {
            return;
        }
        self.overlay = ActiveOverlay::None;
        self.is_ocr_running = true;
        self.status_text = self.strings().status_processing.into();
        self.status_tone = StatusTone::Neutral;
        cx.notify();

        let engine_mode = self.settings.ocr_engine;
        let lang = self.settings.ocr_language.clone();
        let source_clip = self.strings().source_clipboard.to_string();

        let (tx, rx) = async_channel::bounded::<OcrTaskOutput>(1);
        let _ = std::thread::Builder::new()
            .name("kiriocr-clip-ocr".into())
            .spawn(move || {
                let res = capture::read_clipboard_image().and_then(|payload| match payload {
                    ClipboardImagePayload::Bitmap(img) => {
                        ocr::recognize_bgra(&img.bgra, img.width, img.height, engine_mode, &lang)
                            .map(|run| {
                                (format!("{source_clip} ({}×{})", img.width, img.height), run)
                            })
                    }
                    ClipboardImagePayload::FilePath(path) => {
                        let name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| source_clip.clone());
                        ocr::recognize_image_file(&path, engine_mode, &lang)
                            .map(|run| (name, run))
                    }
                });
                let output = match res {
                    Ok((source_label, run)) => OcrTaskOutput {
                        source_label,
                        result: Ok(run),
                    },
                    Err(err) => OcrTaskOutput {
                        source_label: source_clip,
                        result: Err(err),
                    },
                };
                let _ = tx.send_blocking(output);
            });

        cx.spawn(async move |this, cx| {
            if let Ok(output) = rx.recv().await {
                let _ = this.update(cx, |view, cx| {
                    view.is_ocr_running = false;
                    view.apply_ocr_output(output, cx);
                });
            } else {
                let _ = this.update(cx, |view, cx| {
                    view.is_ocr_running = false;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    // ========================================================================
    // Input Path 3: Image File OCR (`rfd::AsyncFileDialog` / Drag & Drop)
    // ========================================================================
    fn open_image_dialog(&mut self, cx: &mut Context<Self>) {
        if self.is_modal_blocking() || self.is_ocr_running {
            return;
        }
        self.is_dialog_open = true;
        cx.notify();

        let s = self.strings();
        let mut dialog = rfd::AsyncFileDialog::new()
            .set_title(s.dialog_open_title)
            .add_filter(
                s.dialog_filter_images,
                &["png", "jpg", "jpeg", "bmp", "webp", "tif", "tiff", "gif"],
            );
        if let Some(hwnd) = self.main_hwnd.as_ref() {
            dialog = dialog.set_parent(hwnd);
        }

        cx.spawn(async move |this, cx| {
            let picked = dialog.pick_file().await.map(|h| h.path().to_path_buf());
            let _ = this.update(cx, |view, cx| {
                // Always reset `is_dialog_open` on every exit path (cancel, empty, or picked).
                view.is_dialog_open = false;
                if let Some(path) = picked {
                    view.start_file_ocr(path, cx);
                } else {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn start_file_ocr(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.is_ocr_running || self.is_overlay_locked() {
            return;
        }
        self.overlay = ActiveOverlay::None;
        self.is_ocr_running = true;
        self.status_text = self.strings().status_processing.into();
        self.status_tone = StatusTone::Neutral;
        cx.notify();

        let engine_mode = self.settings.ocr_engine;
        let lang = self.settings.ocr_language.clone();
        let source_label = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string());

        let (tx, rx) = async_channel::bounded::<OcrTaskOutput>(1);
        let _ = std::thread::Builder::new()
            .name("kiriocr-file-ocr".into())
            .spawn(move || {
                let result = ocr::recognize_image_file(&path, engine_mode, &lang);
                let _ = tx.send_blocking(OcrTaskOutput {
                    source_label,
                    result,
                });
            });

        cx.spawn(async move |this, cx| {
            if let Ok(output) = rx.recv().await {
                let _ = this.update(cx, |view, cx| {
                    view.is_ocr_running = false;
                    view.apply_ocr_output(output, cx);
                });
            } else {
                let _ = this.update(cx, |view, cx| {
                    view.is_ocr_running = false;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn apply_ocr_output(&mut self, output: OcrTaskOutput, cx: &mut Context<Self>) {
        let s = self.strings();
        match output.result {
            Ok(run) => {
                let doc = run.document;
                if doc.is_empty() {
                    self.set_toast(s.status_no_text, StatusTone::Warning, cx);
                    return;
                }
                let mode = self.settings.format_mode;
                let formatted = format_document(&doc, mode);
                let engine_tag = match run.engine_used {
                    UsedOcrEngine::OnnxPpOcr => "PP-OCRv6".to_string(),
                    UsedOcrEngine::WindowsOcr => {
                        if run.fallback_notice.is_some() {
                            format!("WinOCR {} · fallback", doc.language)
                        } else {
                            format!("WinOCR {}", doc.language)
                        }
                    }
                };
                let elapsed_s = run.elapsed_ms as f64 / 1000.0;

                let entry = self.history.push_entry(
                    output.source_label,
                    &engine_tag,
                    mode,
                    doc.clone(),
                    &formatted,
                );
                let _ = history::save_history(&self.history);

                self.active_history_id = Some(entry.id);
                self.active_doc = Some(doc);
                self.result_editor
                    .update(cx, |ed, cx| ed.set_text_silent(formatted.clone(), cx));

                if self.settings.auto_copy {
                    let msg = format!(
                        "{} ({engine_tag} · {elapsed_s:.2}s)",
                        s.status_ocr_done_copied
                    );
                    self.copy_to_clipboard(&formatted, Some(msg), cx);
                } else {
                    let msg = format!("{} ({engine_tag} · {elapsed_s:.2}s)", s.status_ocr_done);
                    self.set_toast(msg, StatusTone::Success, cx);
                }
            }
            Err(err) => {
                self.set_toast(err, StatusTone::Danger, cx);
            }
        }
    }

    // ========================================================================
    // Formatting Modes, History, Theme, Language, Settings
    // ========================================================================
    fn set_format_mode(&mut self, mode: FormatMode, cx: &mut Context<Self>) {
        if self.settings.format_mode == mode && self.active_doc.is_none() {
            return;
        }
        self.settings.format_mode = mode;
        self.persist_settings();

        let new_text = if let Some(doc) = &self.active_doc {
            Some(format_document(doc, mode))
        } else {
            let current = self.result_editor.read(cx).text().to_string();
            if current.trim().is_empty() {
                None
            } else {
                let fallback = match mode {
                    FormatMode::Standard | FormatMode::TableTsv => current
                        .lines()
                        .map(clean_japanese_spaces)
                        .collect::<Vec<_>>()
                        .join("\n"),
                    FormatMode::SingleLine => clean_japanese_spaces(&current.replace('\n', " ")),
                };
                Some(fallback)
            }
        };

        if let Some(text) = new_text {
            self.result_editor
                .update(cx, |ed, cx| ed.set_text_silent(text.clone(), cx));
            if let Some(id) = self.active_history_id {
                self.history.update_entry_text(id, mode, &text);
                let _ = history::save_history(&self.history);
            }
            if self.settings.auto_copy && !text.is_empty() {
                let s = self.strings();
                let label = mode_label(mode, &s);
                let msg = format!("{label} · {}", s.status_copied);
                self.copy_to_clipboard(&text, Some(msg), cx);
            } else {
                cx.notify();
            }
        } else {
            cx.notify();
        }
    }

    fn select_history_entry(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(entry) = self.history.get(id).cloned() else {
            return;
        };
        self.active_history_id = Some(entry.id);
        self.active_doc = Some(entry.document.clone());
        self.settings.format_mode = entry.mode;
        self.result_editor
            .update(cx, |ed, cx| ed.set_text_silent(entry.text.clone(), cx));
        cx.notify();
    }

    fn copy_history_entry(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(entry) = self.history.get(id).cloned() {
            self.copy_to_clipboard(&entry.text, None, cx);
        }
    }

    fn delete_history_entry(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.history.remove(id) {
            if self.active_history_id == Some(id) {
                self.active_history_id = None;
            }
            let _ = history::save_history(&self.history);
            cx.notify();
        }
    }

    fn clear_history(&mut self, cx: &mut Context<Self>) {
        self.history.clear();
        self.active_history_id = None;
        let _ = history::save_history(&self.history);
        cx.notify();
    }

    fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        self.settings.theme = self.settings.theme.toggle();
        let theme = self.settings.theme.to_theme();
        self.result_editor
            .update(cx, |ed, cx| ed.set_theme(theme, cx));
        self.search_input
            .update(cx, |inp, cx| inp.set_theme(theme, cx));
        self.persist_settings();
        cx.notify();
    }

    fn toggle_ui_language(&mut self, cx: &mut Context<Self>) {
        self.settings.ui_language = self.settings.ui_language.toggle();
        let s = self.strings();
        if let Some(guard) = &self.tray_guard {
            guard.set_language(s.is_ja);
        }
        self.result_editor
            .update(cx, |ed, cx| ed.set_placeholder(s.editor_placeholder, cx));
        self.search_input.update(cx, |inp, cx| {
            inp.set_placeholder(s.history_search_placeholder, cx)
        });
        if self.copied_flash {
            self.status_text = s.status_copied.into();
        } else if self.status_tone == StatusTone::Neutral && !self.is_ocr_running {
            self.status_text = s.status_ready.into();
        }
        self.persist_settings();
        cx.notify();
    }

    fn select_ocr_language(&mut self, tag: String, cx: &mut Context<Self>) {
        self.settings.ocr_language = tag;
        self.persist_settings();
        cx.notify();
    }

    fn select_ocr_engine(&mut self, mode: OcrEngineMode, cx: &mut Context<Self>) {
        self.settings.ocr_engine = mode;
        self.persist_settings();
        cx.notify();
    }

    fn start_model_download(&mut self, cx: &mut Context<Self>) {
        if self.is_model_download_busy() || self.is_ocr_running {
            return;
        }
        let total = onnx_ocr::total_model_pack_bytes();
        self.model_download_state = ModelDownloadUiState::Downloading {
            file_index: 1,
            file_count: onnx_ocr::MODEL_FILES.len(),
            file_name: onnx_ocr::MODEL_FILES[0].display_name.to_string(),
            downloaded: 0,
            total,
        };
        cx.notify();

        let (tx, rx) = async_channel::unbounded::<ModelDownloadProgress>();
        let _ = std::thread::Builder::new()
            .name("kiriocr-model-dl".into())
            .spawn(move || {
                let res = onnx_ocr::download_models(|prog| {
                    let _ = tx.send_blocking(prog);
                });
                if let Err(err) = res {
                    let _ = tx.send_blocking(ModelDownloadProgress::Failed(err));
                }
            });

        cx.spawn(async move |this, cx| {
            while let Ok(prog) = rx.recv().await {
                let keep = this
                    .update(cx, |view, cx| {
                        match prog {
                            ModelDownloadProgress::Downloading {
                                file_index,
                                file_count,
                                file_name,
                                overall_downloaded,
                                overall_total,
                            } => {
                                view.model_download_state = ModelDownloadUiState::Downloading {
                                    file_index,
                                    file_count,
                                    file_name,
                                    downloaded: overall_downloaded,
                                    total: overall_total,
                                };
                            }
                            ModelDownloadProgress::Verifying {
                                file_index,
                                file_count,
                                file_name,
                            } => {
                                view.model_download_state = ModelDownloadUiState::Verifying {
                                    file_index,
                                    file_count,
                                    file_name,
                                };
                            }
                            ModelDownloadProgress::Completed { total_bytes } => {
                                view.model_download_state = ModelDownloadUiState::Idle;
                                view.model_status = ModelInstallStatus::Installed { total_bytes };
                                let msg = view.strings().model_downloaded_toast;
                                view.set_toast(msg, StatusTone::Success, cx);
                            }
                            ModelDownloadProgress::Failed(err) => {
                                view.model_status = onnx_ocr::check_model_status();
                                view.model_download_state = ModelDownloadUiState::Error(err);
                            }
                        }
                        cx.notify();
                    })
                    .is_ok();
                if !keep {
                    break;
                }
            }
        })
        .detach();
    }

    fn delete_cached_models(&mut self, cx: &mut Context<Self>) {
        if self.is_model_download_busy() || self.is_ocr_running {
            return;
        }
        match onnx_ocr::delete_models() {
            Ok(()) => {
                self.model_status = onnx_ocr::check_model_status();
                self.model_download_state = ModelDownloadUiState::Idle;
                let msg = self.strings().model_deleted_toast;
                self.set_toast(msg, StatusTone::Warning, cx);
            }
            Err(err) => {
                self.model_download_state = ModelDownloadUiState::Error(err);
                cx.notify();
            }
        }
    }

    // ========================================================================
    // Self-Updater Flow (BoardDesk WinHTTP + BCrypt SHA-256)
    // ========================================================================
    fn open_update_modal(&mut self, trigger_check: bool, cx: &mut Context<Self>) {
        self.overlay = ActiveOverlay::Update;
        if trigger_check && !self.is_update_busy() {
            self.trigger_update_check(true, cx);
        } else if let Some(info) = self.update_available.clone()
            && !self.is_update_busy()
            && !matches!(self.update_state, UpdateModalState::Ready { .. })
        {
            self.update_state = UpdateModalState::Available(info);
        }
        cx.notify();
    }

    fn trigger_update_check(&mut self, manual: bool, cx: &mut Context<Self>) {
        if self.is_update_busy() {
            return;
        }
        if manual || self.overlay == ActiveOverlay::Update {
            self.update_state = UpdateModalState::Checking;
            cx.notify();
        }
        let (tx, rx) = async_channel::bounded::<Result<CheckOutcome, String>>(1);
        let _ = std::thread::Builder::new()
            .name("kiriocr-update-check".into())
            .spawn(move || {
                let _ = tx.send_blocking(updater::check_latest_release());
            });

        cx.spawn(async move |this, cx| {
            if let Ok(outcome) = rx.recv().await {
                let _ = this.update(cx, |view, cx| {
                    view.settings.last_update_check_epoch = updater::current_epoch_secs();
                    view.persist_settings();
                    match outcome {
                        Ok(CheckOutcome::UpdateAvailable(info)) => {
                            view.update_available = Some(info.clone());
                            if manual || view.overlay == ActiveOverlay::Update {
                                view.update_state = UpdateModalState::Available(info);
                            }
                        }
                        Ok(CheckOutcome::UpToDate) => {
                            view.update_available = None;
                            if manual || view.overlay == ActiveOverlay::Update {
                                view.update_state = UpdateModalState::UpToDate;
                            }
                        }
                        Err(err) => {
                            if manual || view.overlay == ActiveOverlay::Update {
                                view.update_state = UpdateModalState::Error(err);
                            }
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn start_self_update(&mut self, info: UpdateInfo, cx: &mut Context<Self>) {
        if self.is_update_busy() {
            return;
        }
        let version = info.version.clone();
        self.update_state = UpdateModalState::Downloading {
            version: version.clone(),
            downloaded: 0,
            total: info.asset_size,
        };
        cx.notify();

        let (tx, rx) = async_channel::unbounded::<UpdateProgress>();
        let _ = std::thread::Builder::new()
            .name("kiriocr-self-update".into())
            .spawn(move || {
                let res = updater::download_and_verify_update(&info, |prog| {
                    let _ = tx.send_blocking(prog);
                });
                match res {
                    Ok(verified) => {
                        let _ = tx.send_blocking(UpdateProgress::Ready(verified));
                    }
                    Err(err) => {
                        let _ = tx.send_blocking(UpdateProgress::Failed(err));
                    }
                }
            });

        cx.spawn(async move |this, cx| {
            while let Ok(prog) = rx.recv().await {
                let keep = this
                    .update(cx, |view, cx| {
                        match prog {
                            UpdateProgress::Downloading { downloaded, total } => {
                                view.update_state = UpdateModalState::Downloading {
                                    version: version.clone(),
                                    downloaded,
                                    total,
                                };
                            }
                            UpdateProgress::Verifying => {
                                view.update_state = UpdateModalState::Verifying {
                                    version: version.clone(),
                                };
                            }
                            UpdateProgress::Ready(verified) => {
                                view.update_state = UpdateModalState::Ready {
                                    version: version.clone(),
                                    verified,
                                };
                            }
                            UpdateProgress::Failed(err) => {
                                view.update_state = UpdateModalState::Error(err);
                            }
                        }
                        cx.notify();
                    })
                    .is_ok();
                if !keep {
                    break;
                }
            }
        })
        .detach();
    }

    fn apply_verified_update_and_restart(&mut self, verified: VerifiedUpdate, cx: &mut Context<Self>) {
        match updater::swap_executable(&verified.exe_path, &verified.part_path, &verified.old_path)
        {
            Ok(()) => {
                self.shutdown_resources();
                if let Err(err) = updater::launch_updated_executable(&verified.exe_path) {
                    self.update_state = UpdateModalState::Error(err);
                    cx.notify();
                    return;
                }
                self.force_quit = true;
                cx.quit();
            }
            Err(err) => {
                self.update_state = UpdateModalState::Error(err);
                cx.notify();
            }
        }
    }

    // ========================================================================
    // Rendering Helpers
    // ========================================================================
    fn is_ppocr_effectively_active(&self) -> bool {
        match self.settings.ocr_engine {
            OcrEngineMode::OnnxPpOcr => true,
            OcrEngineMode::Auto => self.model_status.is_installed(),
            OcrEngineMode::WindowsOcr => false,
        }
    }

    fn current_ocr_engine_badge(&self, s: &Strings) -> String {
        match self.settings.ocr_engine {
            OcrEngineMode::OnnxPpOcr => {
                if self.model_status.is_installed() {
                    "PP-OCR".to_string()
                } else {
                    "PP-OCR (!)".to_string()
                }
            }
            OcrEngineMode::Auto => {
                if self.model_status.is_installed() {
                    "PP-OCR".to_string()
                } else if self.settings.ocr_language.eq_ignore_ascii_case("auto")
                    || self.settings.ocr_language.is_empty()
                {
                    format!("WinOCR: {}", s.ocr_lang_auto)
                } else {
                    format!("WinOCR: {}", self.settings.ocr_language)
                }
            }
            OcrEngineMode::WindowsOcr => {
                if self.settings.ocr_language.eq_ignore_ascii_case("auto")
                    || self.settings.ocr_language.is_empty()
                {
                    format!("WinOCR: {}", s.ocr_lang_auto)
                } else {
                    format!("WinOCR: {}", self.settings.ocr_language)
                }
            }
        }
    }

    fn render_toolbar(&self, t: Theme, s: &Strings, cx: &mut Context<Self>) -> impl IntoElement {
        let has_update = self.update_available.is_some();
        let show_tooltips = self.overlay == ActiveOverlay::None;
        let update_tooltip: SharedString = match &self.update_available {
            Some(info) => format!("{} (v{})", s.update_available_prefix, info.version).into(),
            None => format!("{} (v{CURRENT_VERSION})", s.tooltip_update).into(),
        };
        let settings_tooltip: SharedString = s.tooltip_settings.into();
        let engine_tooltip: SharedString = s.tooltip_ocr_engine.into();
        let ocr_engine_label = self.current_ocr_engine_badge(s);
        let ppocr_active = self.is_ppocr_effectively_active() && self.model_status.is_installed();
        let theme_label = if t.is_dark { "Dark" } else { "Light" };
        let ui_lang_code = self.settings.ui_language.code();

        div()
            .w_full()
            .h(px(46.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .bg(t.bar_bg)
            .border_b_1()
            .border_color(t.border)
            .child(
                // Left: Brand + 3 primary input actions
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .flex_shrink_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .mr(px(4.0))
                            .child(
                                div()
                                    .size(px(20.0))
                                    .rounded(px(5.0))
                                    .bg(t.accent_soft)
                                    .border_1()
                                    .border_color(t.accent)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(11.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(t.accent)
                                    .child("K"),
                            )
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child("KiriOCR"),
                            ),
                    )
                    .child(
                        div()
                            .id("btn-snip-ocr")
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(6.0))
                            .bg(t.accent)
                            .hover(|st| st.bg(t.accent_hover))
                            .cursor(CursorStyle::PointingHand)
                            .flex()
                            .items_center()
                            .text_size(px(12.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(t.accent_text)
                            .on_click(cx.listener(|this, _, _, cx| this.start_snip_ocr(cx)))
                            .child(s.btn_snip),
                    )
                    .child(
                        div()
                            .id("btn-paste-ocr")
                            .h(px(28.0))
                            .px(px(9.0))
                            .rounded(px(6.0))
                            .bg(t.card_bg)
                            .border_1()
                            .border_color(t.border)
                            .hover(|st| st.bg(t.card_hover).border_color(t.border_subtle))
                            .cursor(CursorStyle::PointingHand)
                            .flex()
                            .items_center()
                            .text_size(px(12.0))
                            .text_color(t.text_primary)
                            .on_click(cx.listener(|this, _, _, cx| this.start_clipboard_ocr(cx)))
                            .child(s.btn_paste),
                    )
                    .child(
                        div()
                            .id("btn-open-image")
                            .h(px(28.0))
                            .px(px(9.0))
                            .rounded(px(6.0))
                            .bg(t.card_bg)
                            .border_1()
                            .border_color(t.border)
                            .hover(|st| st.bg(t.card_hover).border_color(t.border_subtle))
                            .cursor(CursorStyle::PointingHand)
                            .flex()
                            .items_center()
                            .text_size(px(12.0))
                            .text_color(t.text_primary)
                            .on_click(cx.listener(|this, _, _, cx| this.open_image_dialog(cx)))
                            .child(s.btn_open),
                    ),
            )
            .child(
                // Right: OCR Language + Theme + UI Lang + Settings + Update
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .flex_shrink_0()
                    .child(
                        div()
                            .id("btn-ocr-lang")
                            .h(px(28.0))
                            .px(px(8.0))
                            .rounded(px(6.0))
                            .bg(if ppocr_active { t.accent_soft } else { t.card_bg })
                            .border_1()
                            .border_color(if self.overlay == ActiveOverlay::OcrLangMenu || ppocr_active {
                                t.accent
                            } else {
                                t.border
                            })
                            .hover(|st| st.bg(t.card_hover).border_color(t.accent))
                            .cursor(CursorStyle::PointingHand)
                            .flex()
                            .items_center()
                            .text_size(px(11.5))
                            .font_weight(if ppocr_active {
                                gpui::FontWeight::SEMIBOLD
                            } else {
                                gpui::FontWeight::NORMAL
                            })
                            .text_color(if ppocr_active {
                                t.accent
                            } else {
                                t.text_secondary
                            })
                            .when(show_tooltips, |el| {
                                el.tooltip(move |_, cx| {
                                    let text = engine_tooltip.clone();
                                    cx.new(|_| HoverTooltip { text, theme: t }).into()
                                })
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.model_status = onnx_ocr::check_model_status();
                                this.overlay = if this.overlay == ActiveOverlay::OcrLangMenu {
                                    ActiveOverlay::None
                                } else {
                                    ActiveOverlay::OcrLangMenu
                                };
                                cx.notify();
                            }))
                            .child(ocr_engine_label),
                    )
                    .child(
                        div()
                            .id("btn-toggle-theme")
                            .h(px(28.0))
                            .px(px(8.0))
                            .rounded(px(6.0))
                            .bg(t.card_bg)
                            .border_1()
                            .border_color(t.border)
                            .hover(|st| st.bg(t.card_hover).border_color(t.border_subtle))
                            .cursor(CursorStyle::PointingHand)
                            .flex()
                            .items_center()
                            .text_size(px(11.5))
                            .text_color(t.text_secondary)
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_theme(cx)))
                            .child(theme_label),
                    )
                    .child(
                        div()
                            .id("btn-toggle-lang")
                            .h(px(28.0))
                            .px(px(7.0))
                            .rounded(px(6.0))
                            .bg(t.card_bg)
                            .border_1()
                            .border_color(t.border)
                            .hover(|st| st.bg(t.card_hover).border_color(t.border_subtle))
                            .cursor(CursorStyle::PointingHand)
                            .flex()
                            .items_center()
                            .text_size(px(11.5))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(t.text_secondary)
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_ui_language(cx)))
                            .child(ui_lang_code),
                    )
                    .child(
                        div()
                            .id("btn-open-settings")
                            .size(px(28.0))
                            .rounded(px(6.0))
                            .bg(t.card_bg)
                            .border_1()
                            .border_color(if self.overlay == ActiveOverlay::Settings {
                                t.accent
                            } else {
                                t.border
                            })
                            .hover(|st| st.bg(t.card_hover).border_color(t.border_subtle))
                            .cursor(CursorStyle::PointingHand)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(13.0))
                            .text_color(t.text_secondary)
                            .when(show_tooltips, |el| {
                                el.tooltip(move |_, cx| {
                                    let text = settings_tooltip.clone();
                                    cx.new(|_| HoverTooltip { text, theme: t }).into()
                                })
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.overlay = if this.overlay == ActiveOverlay::Settings {
                                    ActiveOverlay::None
                                } else {
                                    ActiveOverlay::Settings
                                };
                                cx.notify();
                            }))
                            .child("⚙"),
                    )
                    .child(
                        div()
                            .id("btn-open-updater")
                            .relative()
                            .size(px(28.0))
                            .rounded(px(6.0))
                            .bg(if has_update { t.accent_soft } else { t.card_bg })
                            .border_1()
                            .border_color(if has_update || self.overlay == ActiveOverlay::Update {
                                t.accent
                            } else {
                                t.border
                            })
                            .hover(|st| st.bg(t.card_hover).border_color(t.accent))
                            .cursor(CursorStyle::PointingHand)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(13.5))
                            .text_color(if has_update { t.accent } else { t.text_secondary })
                            .when(show_tooltips, |el| {
                                el.tooltip(move |_, cx| {
                                    let text = update_tooltip.clone();
                                    cx.new(|_| HoverTooltip { text, theme: t }).into()
                                })
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                let trigger = this.update_available.is_none();
                                this.open_update_modal(trigger, cx);
                            }))
                            .child("↻")
                            .when(has_update, |el| {
                                el.child(
                                    div()
                                        .absolute()
                                        .top(px(3.0))
                                        .right(px(3.0))
                                        .size(px(5.0))
                                        .rounded(px(999.0))
                                        .bg(t.accent),
                                )
                            }),
                    ),
            )
    }

    fn render_editor_pane(
        &self,
        t: Theme,
        s: &Strings,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let current_text = self.result_editor.read(cx).text().to_string();
        let char_count = current_text.chars().count();
        let line_count = if current_text.is_empty() {
            0
        } else {
            current_text.lines().count()
        };
        let stats_label = if s.is_ja {
            format!("{char_count}字 · {line_count}行")
        } else {
            format!("{char_count} ch · {line_count} ln")
        };

        let show_missing_ja = !self.jp_banner_dismissed
            && !self.model_status.is_installed()
            && !self.available_langs.is_empty()
            && !ocr::has_japanese_language(&self.available_langs);

        let modes = [
            ("mode-standard", FormatMode::Standard, s.mode_standard),
            ("mode-single", FormatMode::SingleLine, s.mode_single_line),
            ("mode-table", FormatMode::TableTsv, s.mode_table_tsv),
        ];

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                // Mode selector + stats + Copy button
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(3.0))
                            .p(px(2.0))
                            .rounded(px(7.0))
                            .bg(t.bar_bg)
                            .border_1()
                            .border_color(t.border)
                            .children(modes.into_iter().map(|(id, mode, label)| {
                                let active = self.settings.format_mode == mode;
                                div()
                                    .id(id)
                                    .h(px(24.0))
                                    .px(px(9.0))
                                    .rounded(px(5.0))
                                    .bg(if active { t.accent } else { gpui::rgba(0x00000000).into() })
                                    .hover(|st| {
                                        if active {
                                            st.bg(t.accent_hover)
                                        } else {
                                            st.bg(t.card_hover)
                                        }
                                    })
                                    .cursor(CursorStyle::PointingHand)
                                    .flex()
                                    .items_center()
                                    .text_size(px(11.5))
                                    .font_weight(if active {
                                        gpui::FontWeight::SEMIBOLD
                                    } else {
                                        gpui::FontWeight::NORMAL
                                    })
                                    .text_color(if active {
                                        t.accent_text
                                    } else {
                                        t.text_secondary
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_format_mode(mode, cx);
                                    }))
                                    .child(label)
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .flex_shrink_0()
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_muted)
                                    .flex_shrink_0()
                                    .child(stats_label),
                            )
                            .child(
                                div()
                                    .id("btn-copy-result")
                                    .h(px(28.0))
                                    .px(px(11.0))
                                    .rounded(px(6.0))
                                    .bg(if self.copied_flash {
                                        t.success_bg
                                    } else {
                                        t.accent_soft
                                    })
                                    .border_1()
                                    .border_color(if self.copied_flash {
                                        t.success
                                    } else {
                                        t.accent
                                    })
                                    .hover(|st| st.bg(t.card_hover))
                                    .cursor(CursorStyle::PointingHand)
                                    .flex()
                                    .items_center()
                                    .flex_shrink_0()
                                    .text_size(px(12.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(if self.copied_flash {
                                        t.success
                                    } else {
                                        t.accent
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let txt = this.result_editor.read(cx).text().to_string();
                                        this.copy_to_clipboard(&txt, None, cx);
                                    }))
                                    .child(if self.copied_flash {
                                        s.btn_copied
                                    } else {
                                        s.btn_copy
                                    }),
                            ),
                    ),
            )
            .when(show_missing_ja, |el| {
                el.child(
                    div()
                        .w_full()
                        .px(px(10.0))
                        .py(px(7.0))
                        .rounded(px(6.0))
                        .bg(t.warning_bg)
                        .border_1()
                        .border_color(t.warning)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(11.5))
                                .text_color(t.warning)
                                .child(s.ocr_lang_missing_ja),
                        )
                        .child(
                            div()
                                .id("btn-dismiss-jp-banner")
                                .px(px(6.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .cursor(CursorStyle::PointingHand)
                                .text_size(px(12.0))
                                .text_color(t.warning)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.jp_banner_dismissed = true;
                                    cx.notify();
                                }))
                                .child("✕"),
                        ),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.result_editor.clone()),
            )
    }

    fn render_history_sidebar(
        &self,
        t: Theme,
        s: &Strings,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let query = self.search_input.read(cx).text().to_string();
        let filtered: Vec<HistoryEntry> = self
            .history
            .filter(&query)
            .into_iter()
            .cloned()
            .collect();
        let total_count = self.history.entries.len();
        let now = updater::current_epoch_secs();
        let header_title = format!("{} ({total_count})", s.history_title);

        div()
            .w(px(244.0))
            .flex_shrink_0()
            .h_full()
            .bg(t.sidebar_bg)
            .border_l_1()
            .border_color(t.border)
            .p(px(10.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(t.text_secondary)
                            .child(header_title),
                    )
                    .when(total_count > 0, |el| {
                        el.child(
                            div()
                                .id("btn-clear-history")
                                .px(px(6.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .hover(|st| st.bg(t.danger_bg).text_color(t.danger))
                                .cursor(CursorStyle::PointingHand)
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .on_click(cx.listener(|this, _, _, cx| this.clear_history(cx)))
                                .child(s.btn_clear),
                        )
                    }),
            )
            .child(self.search_input.clone())
            .child(
                div()
                    .id("history-scroll-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .when(filtered.is_empty(), |el| {
                        let empty_msg = if total_count == 0 {
                            s.history_empty
                        } else {
                            s.history_no_match
                        };
                        el.child(
                            div()
                                .py(px(24.0))
                                .px(px(8.0))
                                .text_size(px(11.5))
                                .text_color(t.text_muted)
                                .child(empty_msg),
                        )
                    })
                    .children(filtered.into_iter().map(|entry| {
                        let is_selected = self.active_history_id == Some(entry.id);
                        let id = entry.id;
                        let rel = format_relative_time(entry.timestamp_epoch, now, s.is_ja);
                        let src_short = truncate_chars(&entry.source_label, 18);
                        let preview = truncate_chars(&entry.text.replace(['\r', '\n', '\t'], " "), 64);

                        div()
                            .id(("hist-card", id))
                            .w_full()
                            .p(px(8.0))
                            .rounded(px(7.0))
                            .bg(if is_selected {
                                t.card_selected
                            } else {
                                t.card_bg
                            })
                            .border_1()
                            .border_color(if is_selected { t.accent } else { t.border })
                            .hover(|st| st.bg(t.card_hover).border_color(t.border_subtle))
                            .cursor(CursorStyle::PointingHand)
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.select_history_entry(id, cx);
                            }))
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_size(px(11.0))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(t.text_secondary)
                                            .child(src_short),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .text_size(px(10.5))
                                            .text_color(t.text_muted)
                                            .child(rel),
                                    ),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .text_size(px(11.5))
                                    .line_height(px(16.0))
                                    .text_color(t.text_primary)
                                    .child(preview),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .mt(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(10.0))
                                            .text_color(t.text_muted)
                                            .child(format!(
                                                "{} · {}",
                                                entry.ocr_language,
                                                mode_label(entry.mode, s)
                                            )),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(4.0))
                                            .flex_shrink_0()
                                            .child(
                                                div()
                                                    .id(("hist-copy", id))
                                                    .px(px(6.0))
                                                    .py(px(2.0))
                                                    .rounded(px(4.0))
                                                    .bg(t.accent_soft)
                                                    .hover(|st| st.bg(t.accent).text_color(t.accent_text))
                                                    .text_size(px(10.5))
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(t.accent)
                                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                        cx.stop_propagation();
                                                    })
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.copy_history_entry(id, cx);
                                                    }))
                                                    .child(s.btn_copy),
                                            )
                                            .child(
                                                div()
                                                    .id(("hist-del", id))
                                                    .px(px(5.0))
                                                    .py(px(2.0))
                                                    .rounded(px(4.0))
                                                    .hover(|st| st.bg(t.danger_bg).text_color(t.danger))
                                                    .text_size(px(10.5))
                                                    .text_color(t.text_muted)
                                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                        cx.stop_propagation();
                                                    })
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.delete_history_entry(id, cx);
                                                    }))
                                                    .child("✕"),
                                            ),
                                    ),
                            )
                    })),
            )
    }

    fn render_status_bar(&self, t: Theme, s: &Strings) -> impl IntoElement {
        let dot_color = match self.status_tone {
            StatusTone::Neutral => t.text_muted,
            StatusTone::Success => t.success,
            StatusTone::Warning => t.warning,
            StatusTone::Danger => t.danger,
        };
        let text_color = match self.status_tone {
            StatusTone::Neutral => t.text_secondary,
            StatusTone::Success => t.success,
            StatusTone::Warning => t.warning,
            StatusTone::Danger => t.danger,
        };

        div()
            .w_full()
            .h(px(28.0))
            .px(px(12.0))
            .bg(t.bar_bg)
            .border_t_1()
            .border_color(t.border)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .size(px(7.0))
                            .rounded(px(999.0))
                            .bg(dot_color)
                            .flex_shrink_0(),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_size(px(11.5))
                            .text_color(text_color)
                            .child(self.status_text.clone()),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .text_size(px(11.0))
                    .text_color(t.text_muted)
                    .child(s.status_hotkey_hint)
                    .child(format!("v{CURRENT_VERSION}")),
            )
    }

    // ========================================================================
    // Overlays — ALL strictly `.absolute().inset_0().occlude()` (gpui-windows-dev)
    // ========================================================================
    fn render_overlay(&self, t: Theme, s: &Strings, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        match self.overlay {
            ActiveOverlay::None => None,
            ActiveOverlay::OcrLangMenu => Some(self.render_ocr_lang_modal(t, s, cx).into_any_element()),
            ActiveOverlay::Settings => Some(self.render_settings_modal(t, s, cx).into_any_element()),
            ActiveOverlay::Update => Some(self.render_update_modal(t, s, cx).into_any_element()),
        }
    }

    fn render_ocr_lang_modal(
        &self,
        t: Theme,
        s: &Strings,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let busy = self.is_model_download_busy();
        let current_engine = self.settings.ocr_engine;
        let current_lang = self.settings.ocr_language.clone();
        let is_auto_lang = current_lang.eq_ignore_ascii_case("auto") || current_lang.is_empty();
        let langs = self.available_langs.clone();
        let cache_dir_str = onnx_ocr::model_pack_dir().display().to_string();

        let engine_choices = [
            (
                "ocr-eng-auto",
                OcrEngineMode::Auto,
                s.ocr_engine_auto,
                s.ocr_engine_auto_desc,
            ),
            (
                "ocr-eng-onnx",
                OcrEngineMode::OnnxPpOcr,
                s.ocr_engine_onnx,
                s.ocr_engine_onnx_desc,
            ),
            (
                "ocr-eng-win",
                OcrEngineMode::WindowsOcr,
                s.ocr_engine_windows,
                s.ocr_engine_windows_desc,
            ),
        ];

        let model_section: gpui::AnyElement = match &self.model_download_state {
            ModelDownloadUiState::Downloading {
                file_index,
                file_count,
                file_name,
                downloaded,
                total,
            } => {
                let pct = if *total > 0 {
                    ((*downloaded as f32 / *total as f32).clamp(0.0, 1.0) * 100.0) as u32
                } else {
                    0
                };
                let bar_w = (pct as f32 / 100.0).clamp(0.03, 1.0);
                div()
                    .p(px(10.0))
                    .rounded(px(7.0))
                    .bg(t.card_bg)
                    .border_1()
                    .border_color(t.accent)
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(t.text_primary)
                            .child(format!(
                                "{} [{file_index}/{file_count}] {file_name} ({pct}% · {:.1}/{:.1} MB)",
                                s.model_downloading,
                                *downloaded as f64 / 1_048_576.0,
                                *total as f64 / 1_048_576.0
                            )),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(7.0))
                            .rounded(px(999.0))
                            .bg(t.bar_bg)
                            .overflow_hidden()
                            .child(div().h_full().w(gpui::relative(bar_w)).bg(t.accent)),
                    )
                    .into_any_element()
            }
            ModelDownloadUiState::Verifying {
                file_index,
                file_count,
                file_name,
            } => div()
                .p(px(10.0))
                .rounded(px(7.0))
                .bg(t.card_bg)
                .border_1()
                .border_color(t.accent)
                .text_size(px(11.5))
                .text_color(t.accent)
                .child(format!(
                    "{} [{file_index}/{file_count}] {file_name}...",
                    s.model_verifying
                ))
                .into_any_element(),
            ModelDownloadUiState::Error(err) => div()
                .p(px(10.0))
                .rounded(px(7.0))
                .bg(t.danger_bg)
                .border_1()
                .border_color(t.danger)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.danger)
                        .child(err.clone()),
                )
                .child(
                    div()
                        .id("btn-model-retry")
                        .self_start()
                        .px(px(10.0))
                        .py(px(5.0))
                        .rounded(px(6.0))
                        .bg(t.accent)
                        .hover(|st| st.bg(t.accent_hover))
                        .cursor(CursorStyle::PointingHand)
                        .text_size(px(11.5))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(t.accent_text)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.start_model_download(cx);
                        }))
                        .child(s.model_btn_retry),
                )
                .into_any_element(),
            ModelDownloadUiState::Idle => match &self.model_status {
                ModelInstallStatus::Installed { total_bytes } => div()
                    .p(px(10.0))
                    .rounded(px(7.0))
                    .bg(t.card_bg)
                    .border_1()
                    .border_color(t.success)
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(11.5))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(t.success)
                                    .child(format!(
                                        "✓ {} ({:.1} MB)",
                                        s.model_status_installed,
                                        *total_bytes as f64 / 1_048_576.0
                                    )),
                            )
                            .child(
                                div()
                                    .id("btn-model-delete")
                                    .flex_shrink_0()
                                    .px(px(8.0))
                                    .py(px(4.0))
                                    .rounded(px(5.0))
                                    .bg(t.danger_bg)
                                    .border_1()
                                    .border_color(t.danger)
                                    .hover(|st| st.bg(t.danger).text_color(gpui::rgb(0xffffff)))
                                    .cursor(CursorStyle::PointingHand)
                                    .text_size(px(10.5))
                                    .text_color(t.danger)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.delete_cached_models(cx);
                                    }))
                                    .child(s.model_btn_delete),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .child(format!("{}: {}", s.model_cache_label, truncate_chars(&cache_dir_str, 58))),
                    )
                    .into_any_element(),
                ModelInstallStatus::NotInstalled | ModelInstallStatus::Incomplete { .. } => {
                    let status_line = match &self.model_status {
                        ModelInstallStatus::Incomplete { present, total } => {
                            format!("{} ({present}/{total})", s.model_status_incomplete)
                        }
                        _ => s.model_status_not_installed.to_string(),
                    };
                    div()
                        .p(px(10.0))
                        .rounded(px(7.0))
                        .bg(t.card_bg)
                        .border_1()
                        .border_color(t.border)
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(t.text_secondary)
                                .child(status_line),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .child(format!(
                                    "{}: {}",
                                    s.model_cache_label,
                                    truncate_chars(&cache_dir_str, 58)
                                )),
                        )
                        .child(
                            div()
                                .id("btn-model-download")
                                .self_start()
                                .px(px(11.0))
                                .py(px(6.0))
                                .rounded(px(6.0))
                                .bg(t.accent)
                                .hover(|st| st.bg(t.accent_hover))
                                .cursor(CursorStyle::PointingHand)
                                .text_size(px(11.5))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(t.accent_text)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.start_model_download(cx);
                                }))
                                .child(s.model_btn_download),
                        )
                        .into_any_element()
                }
            },
        };

        div()
            .id("overlay-ocr-lang")
            .absolute()
            .inset_0()
            .occlude()
            .bg(t.overlay_bg)
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                if !busy {
                    this.overlay = ActiveOverlay::None;
                    cx.notify();
                }
            }))
            .child(
                div()
                    .w(px(470.0))
                    .max_h(px(396.0))
                    .p(px(15.0))
                    .rounded(px(10.0))
                    .bg(t.panel_bg)
                    .border_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child(s.ocr_engine_modal_title),
                            )
                            .when(!busy, |el| {
                                el.child(
                                    div()
                                        .id("btn-close-lang-modal")
                                        .px(px(6.0))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .hover(|st| st.bg(t.card_hover))
                                        .cursor(CursorStyle::PointingHand)
                                        .text_color(t.text_muted)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.overlay = ActiveOverlay::None;
                                            cx.notify();
                                        }))
                                        .child("✕"),
                                )
                            }),
                    )
                    .child(
                        div()
                            .id("ocr-engine-modal-scroll")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap(px(10.0))
                            .child(
                                // Section 1: Engine Mode
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(5.0))
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(t.text_muted)
                                            .child(s.ocr_engine_section),
                                    )
                                    .children(engine_choices.into_iter().map(
                                        |(id, mode, title, desc)| {
                                            let selected = current_engine == mode;
                                            div()
                                                .id(id)
                                                .px(px(10.0))
                                                .py(px(7.0))
                                                .rounded(px(6.0))
                                                .bg(if selected {
                                                    t.card_selected
                                                } else {
                                                    t.card_bg
                                                })
                                                .border_1()
                                                .border_color(if selected {
                                                    t.accent
                                                } else {
                                                    t.border
                                                })
                                                .hover(|st| st.bg(t.card_hover))
                                                .cursor(CursorStyle::PointingHand)
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .gap(px(8.0))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.select_ocr_engine(mode, cx);
                                                }))
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .flex()
                                                        .flex_col()
                                                        .gap(px(2.0))
                                                        .child(
                                                            div()
                                                                .text_size(px(12.0))
                                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                                .text_color(t.text_primary)
                                                                .child(title),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_size(px(10.5))
                                                                .text_color(t.text_muted)
                                                                .child(desc),
                                                        ),
                                                )
                                                .when(selected, |el| {
                                                    el.child(
                                                        div()
                                                            .flex_shrink_0()
                                                            .text_color(t.accent)
                                                            .child("✓"),
                                                    )
                                                })
                                        },
                                    )),
                            )
                            .child(
                                // Section 2: PP-OCRv6 Local Model Cache
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(5.0))
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(t.text_muted)
                                            .child(s.model_section_title),
                                    )
                                    .child(model_section),
                            )
                            .child(
                                // Section 3: Windows OCR Fallback Language
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(5.0))
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(t.text_muted)
                                            .child(s.ocr_lang_title),
                                    )
                                    .child(
                                        div()
                                            .id("ocr-lang-opt-auto")
                                            .px(px(10.0))
                                            .py(px(6.0))
                                            .rounded(px(6.0))
                                            .bg(if is_auto_lang {
                                                t.card_selected
                                            } else {
                                                t.card_bg
                                            })
                                            .border_1()
                                            .border_color(if is_auto_lang {
                                                t.accent
                                            } else {
                                                t.border
                                            })
                                            .hover(|st| st.bg(t.card_hover))
                                            .cursor(CursorStyle::PointingHand)
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.select_ocr_language("auto".into(), cx);
                                            }))
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .text_color(t.text_primary)
                                                    .child(format!(
                                                        "{} (Windows Default)",
                                                        s.ocr_lang_auto
                                                    )),
                                            )
                                            .when(is_auto_lang, |el| {
                                                el.child(div().text_color(t.accent).child("✓"))
                                            }),
                                    )
                                    .when(langs.is_empty(), |el| {
                                        el.child(
                                            div()
                                                .p(px(8.0))
                                                .text_size(px(11.5))
                                                .text_color(t.warning)
                                                .child(s.ocr_lang_none),
                                        )
                                    })
                                    .children(langs.into_iter().enumerate().map(|(idx, info)| {
                                        let selected =
                                            current_lang.eq_ignore_ascii_case(&info.tag);
                                        let tag = info.tag.clone();
                                        div()
                                            .id(("ocr-lang-opt", idx))
                                            .px(px(10.0))
                                            .py(px(6.0))
                                            .rounded(px(6.0))
                                            .bg(if selected {
                                                t.card_selected
                                            } else {
                                                t.card_bg
                                            })
                                            .border_1()
                                            .border_color(if selected {
                                                t.accent
                                            } else {
                                                t.border
                                            })
                                            .hover(|st| st.bg(t.card_hover))
                                            .cursor(CursorStyle::PointingHand)
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.select_ocr_language(tag.clone(), cx);
                                            }))
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(8.0))
                                                    .child(
                                                        div()
                                                            .text_size(px(12.0))
                                                            .text_color(t.text_primary)
                                                            .child(info.display_name),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(10.5))
                                                            .text_color(t.text_muted)
                                                            .child(info.tag),
                                                    ),
                                            )
                                            .when(selected, |el| {
                                                el.child(div().text_color(t.accent).child("✓"))
                                            })
                                    })),
                            ),
                    ),
            )
    }

    fn render_settings_modal(
        &self,
        t: Theme,
        s: &Strings,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let auto_copy = self.settings.auto_copy;
        let close_to_tray = self.settings.close_to_tray;
        let auto_update = self.settings.auto_check_updates;

        type ToggleAction = Box<dyn Fn(&mut MainView, &mut Context<MainView>)>;
        let toggle_row = |id: &'static str,
                          title: &'static str,
                          desc: &'static str,
                          checked: bool,
                          on_toggle: ToggleAction| {
            div()
                .id(id)
                .w_full()
                .p(px(10.0))
                .rounded(px(7.0))
                .bg(t.card_bg)
                .border_1()
                .border_color(t.border)
                .hover(|st| st.bg(t.card_hover))
                .cursor(CursorStyle::PointingHand)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    on_toggle(this, cx);
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(t.text_primary)
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child(desc),
                        ),
                )
                .child(
                    div()
                        .w(px(38.0))
                        .h(px(22.0))
                        .rounded(px(999.0))
                        .bg(if checked { t.accent } else { t.border_subtle })
                        .px(px(3.0))
                        .flex()
                        .items_center()
                        .justify_end()
                        .when(!checked, |el| el.justify_start())
                        .flex_shrink_0()
                        .child(
                            div()
                                .size(px(16.0))
                                .rounded(px(999.0))
                                .bg(gpui::rgb(0xffffff)),
                        ),
                )
        };

        div()
            .id("overlay-settings")
            .absolute()
            .inset_0()
            .occlude()
            .bg(t.overlay_bg)
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                this.overlay = ActiveOverlay::None;
                cx.notify();
            }))
            .child(
                div()
                    .w(px(420.0))
                    .p(px(16.0))
                    .rounded(px(10.0))
                    .bg(t.panel_bg)
                    .border_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child(s.settings_title),
                            )
                            .child(
                                div()
                                    .id("btn-close-settings")
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .hover(|st| st.bg(t.card_hover))
                                    .cursor(CursorStyle::PointingHand)
                                    .text_color(t.text_muted)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.overlay = ActiveOverlay::None;
                                        cx.notify();
                                    }))
                                    .child("✕"),
                            ),
                    )
                    .child(toggle_row(
                        "toggle-auto-copy",
                        s.setting_auto_copy,
                        s.setting_auto_copy_desc,
                        auto_copy,
                        Box::new(|this, cx| {
                            this.settings.auto_copy = !this.settings.auto_copy;
                            this.persist_settings();
                            cx.notify();
                        }),
                    ))
                    .child(toggle_row(
                        "toggle-close-to-tray",
                        s.setting_close_to_tray,
                        s.setting_close_to_tray_desc,
                        close_to_tray,
                        Box::new(|this, cx| {
                            this.settings.close_to_tray = !this.settings.close_to_tray;
                            this.persist_settings();
                            cx.notify();
                        }),
                    ))
                    .child(toggle_row(
                        "toggle-auto-update",
                        s.setting_auto_update,
                        s.setting_auto_update_desc,
                        auto_update,
                        Box::new(|this, cx| {
                            this.settings.auto_check_updates = !this.settings.auto_check_updates;
                            this.persist_settings();
                            cx.notify();
                        }),
                    ))
                    .child(
                        div()
                            .mt(px(4.0))
                            .pt(px(10.0))
                            .border_t_1()
                            .border_color(t.border)
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .id("btn-settings-quit")
                                    .px(px(10.0))
                                    .py(px(6.0))
                                    .rounded(px(6.0))
                                    .bg(t.danger_bg)
                                    .border_1()
                                    .border_color(t.danger)
                                    .hover(|st| st.bg(t.danger).text_color(gpui::rgb(0xffffff)))
                                    .cursor(CursorStyle::PointingHand)
                                    .text_size(px(12.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(t.danger)
                                    .on_click(cx.listener(|this, _, _, cx| this.quit_app(cx)))
                                    .child(s.btn_quit),
                            )
                            .child(
                                div()
                                    .id("btn-settings-done")
                                    .px(px(12.0))
                                    .py(px(6.0))
                                    .rounded(px(6.0))
                                    .bg(t.card_bg)
                                    .border_1()
                                    .border_color(t.border)
                                    .hover(|st| st.bg(t.card_hover))
                                    .cursor(CursorStyle::PointingHand)
                                    .text_size(px(12.0))
                                    .text_color(t.text_primary)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.overlay = ActiveOverlay::None;
                                        cx.notify();
                                    }))
                                    .child(s.btn_close),
                            ),
                    ),
            )
    }

    fn render_update_modal(
        &self,
        t: Theme,
        s: &Strings,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let busy = self.is_update_busy();

        let body: gpui::AnyElement = match &self.update_state {
            UpdateModalState::Idle | UpdateModalState::Checking => div()
                .py(px(16.0))
                .text_size(px(12.5))
                .text_color(t.text_secondary)
                .child(s.update_checking)
                .into_any_element(),
            UpdateModalState::UpToDate => div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(t.success)
                        .child(format!("✓ {} (v{CURRENT_VERSION})", s.update_up_to_date)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .id("btn-upd-recheck")
                                .px(px(10.0))
                                .py(px(6.0))
                                .rounded(px(6.0))
                                .bg(t.card_bg)
                                .border_1()
                                .border_color(t.border)
                                .hover(|st| st.bg(t.card_hover))
                                .cursor(CursorStyle::PointingHand)
                                .text_size(px(12.0))
                                .text_color(t.text_primary)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.trigger_update_check(true, cx);
                                }))
                                .child(s.update_recheck),
                        )
                        .child(
                            div()
                                .id("btn-upd-open-page-up")
                                .px(px(10.0))
                                .py(px(6.0))
                                .rounded(px(6.0))
                                .bg(t.card_bg)
                                .border_1()
                                .border_color(t.border)
                                .hover(|st| st.bg(t.card_hover))
                                .cursor(CursorStyle::PointingHand)
                                .text_size(px(12.0))
                                .text_color(t.text_secondary)
                                .on_click(cx.listener(|_, _, _, _| {
                                    let _ = updater::open_fallback_url();
                                }))
                                .child(s.update_open_page),
                        ),
                )
                .into_any_element(),
            UpdateModalState::Available(info) => {
                let info_clone = info.clone();
                let notes = if info.release_notes.trim().is_empty() {
                    format!("v{CURRENT_VERSION} → v{}", info.version)
                } else {
                    truncate_chars(info.release_notes.trim(), 360)
                };
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(t.accent)
                            .child(format!(
                                "{}: v{} (current v{CURRENT_VERSION})",
                                s.update_available_prefix, info.version
                            )),
                    )
                    .child(
                        div()
                            .p(px(10.0))
                            .rounded(px(6.0))
                            .bg(t.card_bg)
                            .border_1()
                            .border_color(t.border)
                            .text_size(px(11.5))
                            .text_color(t.text_secondary)
                            .child(notes),
                    )
                    .when(!info.can_self_update(), |el| {
                        el.child(
                            div()
                                .text_size(px(11.5))
                                .text_color(t.warning)
                                .child(s.update_no_self_asset),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .when(info.can_self_update(), |el| {
                                el.child(
                                    div()
                                        .id("btn-upd-start")
                                        .px(px(12.0))
                                        .py(px(7.0))
                                        .rounded(px(6.0))
                                        .bg(t.accent)
                                        .hover(|st| st.bg(t.accent_hover))
                                        .cursor(CursorStyle::PointingHand)
                                        .text_size(px(12.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(t.accent_text)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.start_self_update(info_clone.clone(), cx);
                                        }))
                                        .child(s.update_download_now),
                                )
                            })
                            .child(
                                div()
                                    .id("btn-upd-fallback")
                                    .px(px(10.0))
                                    .py(px(7.0))
                                    .rounded(px(6.0))
                                    .bg(t.card_bg)
                                    .border_1()
                                    .border_color(t.border)
                                    .hover(|st| st.bg(t.card_hover))
                                    .cursor(CursorStyle::PointingHand)
                                    .text_size(px(12.0))
                                    .text_color(t.text_primary)
                                    .on_click(cx.listener(|_, _, _, _| {
                                        let _ = updater::open_fallback_url();
                                    }))
                                    .child(s.update_open_page),
                            ),
                    )
                    .into_any_element()
            }
            UpdateModalState::Downloading {
                version,
                downloaded,
                total,
            } => {
                let pct = total
                    .filter(|&tot| tot > 0)
                    .map(|tot| ((*downloaded as f32 / tot as f32).clamp(0.0, 1.0) * 100.0) as u32);
                let progress_label = match (pct, total) {
                    (Some(p), Some(tot)) => format!(
                        "{} v{version} ({p}% · {:.1} / {:.1} MB)",
                        s.update_downloading,
                        *downloaded as f64 / 1_048_576.0,
                        *tot as f64 / 1_048_576.0
                    ),
                    _ => format!(
                        "{} v{version} ({:.1} MB)",
                        s.update_downloading,
                        *downloaded as f64 / 1_048_576.0
                    ),
                };
                let bar_w = pct.unwrap_or(20) as f32 / 100.0;
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(t.text_primary)
                            .child(progress_label),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(8.0))
                            .rounded(px(999.0))
                            .bg(t.card_bg)
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui::relative(bar_w))
                                    .bg(t.accent),
                            ),
                    )
                    .into_any_element()
            }
            UpdateModalState::Verifying { version } => div()
                .py(px(12.0))
                .text_size(px(12.5))
                .text_color(t.accent)
                .child(format!("{} (v{version})", s.update_verifying))
                .into_any_element(),
            UpdateModalState::Ready { version, verified } => {
                let verified_clone = verified.clone();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(t.success)
                            .child(format!("✓ {} (v{version})", s.update_ready)),
                    )
                    .child(
                        div()
                            .id("btn-upd-restart")
                            .px(px(12.0))
                            .py(px(7.0))
                            .rounded(px(6.0))
                            .bg(t.accent)
                            .hover(|st| st.bg(t.accent_hover))
                            .cursor(CursorStyle::PointingHand)
                            .text_size(px(12.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(t.accent_text)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.apply_verified_update_and_restart(verified_clone.clone(), cx);
                            }))
                            .child(s.update_restart_now),
                    )
                    .into_any_element()
            }
            UpdateModalState::Error(err) => div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .p(px(10.0))
                        .rounded(px(6.0))
                        .bg(t.danger_bg)
                        .border_1()
                        .border_color(t.danger)
                        .text_size(px(11.5))
                        .text_color(t.danger)
                        .child(err.clone()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .id("btn-upd-retry")
                                .px(px(10.0))
                                .py(px(6.0))
                                .rounded(px(6.0))
                                .bg(t.card_bg)
                                .border_1()
                                .border_color(t.border)
                                .hover(|st| st.bg(t.card_hover))
                                .cursor(CursorStyle::PointingHand)
                                .text_size(px(12.0))
                                .text_color(t.text_primary)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.trigger_update_check(true, cx);
                                }))
                                .child(s.update_recheck),
                        )
                        .child(
                            div()
                                .id("btn-upd-err-page")
                                .px(px(10.0))
                                .py(px(6.0))
                                .rounded(px(6.0))
                                .bg(t.card_bg)
                                .border_1()
                                .border_color(t.border)
                                .hover(|st| st.bg(t.card_hover))
                                .cursor(CursorStyle::PointingHand)
                                .text_size(px(12.0))
                                .text_color(t.text_secondary)
                                .on_click(cx.listener(|_, _, _, _| {
                                    let _ = updater::open_fallback_url();
                                }))
                                .child(s.update_open_page),
                        ),
                )
                .into_any_element(),
        };

        div()
            .id("overlay-update")
            .absolute()
            .inset_0()
            .occlude()
            .bg(t.overlay_bg)
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                if !busy {
                    this.overlay = ActiveOverlay::None;
                    cx.notify();
                }
            }))
            .child(
                div()
                    .w(px(430.0))
                    .p(px(16.0))
                    .rounded(px(10.0))
                    .bg(t.panel_bg)
                    .border_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child(format!("{} · KiriOCR v{CURRENT_VERSION}", s.update_title)),
                            )
                            .when(!busy, |el| {
                                el.child(
                                    div()
                                        .id("btn-close-update-modal")
                                        .px(px(6.0))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .hover(|st| st.bg(t.card_hover))
                                        .cursor(CursorStyle::PointingHand)
                                        .text_color(t.text_muted)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.overlay = ActiveOverlay::None;
                                            cx.notify();
                                        }))
                                        .child("✕"),
                                )
                            }),
                    )
                    .child(body),
            )
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

impl Render for MainView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.settings.theme.to_theme();
        let s = self.strings();

        div()
            .id("kiriocr-root")
            .key_context("SnapMain")
            .track_focus(&self.focus_handle(cx))
            .relative()
            .size_full()
            .bg(t.bg)
            .text_color(t.text_primary)
            .flex()
            .flex_col()
            .on_action(cx.listener(|this, _: &TriggerSnip, _, cx| this.start_snip_ocr(cx)))
            .on_action(cx.listener(|this, _: &TriggerPasteOcr, _, cx| {
                this.start_clipboard_ocr(cx);
            }))
            .on_action(cx.listener(|this, _: &TriggerOpenImage, _, cx| {
                this.open_image_dialog(cx);
            }))
            .on_action(cx.listener(|this, _: &TriggerCopyAll, _, cx| {
                let txt = this.result_editor.read(cx).text().to_string();
                this.copy_to_clipboard(&txt, None, cx);
            }))
            .on_action(cx.listener(|this, _: &CloseOverlay, _, cx| {
                if this.overlay != ActiveOverlay::None && !this.is_overlay_locked() {
                    this.overlay = ActiveOverlay::None;
                    cx.notify();
                }
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                if this.is_dialog_open || this.is_ocr_running || this.is_overlay_locked() {
                    return;
                }
                if let Some(path) = paths
                    .paths()
                    .iter()
                    .find(|p| capture::is_supported_image_path(p))
                    .cloned()
                {
                    this.start_file_ocr(path, cx);
                } else {
                    let msg = this.strings().drop_hint;
                    this.set_toast(msg, StatusTone::Warning, cx);
                }
            }))
            .child(self.render_toolbar(t, &s, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_row()
                    .child(self.render_editor_pane(t, &s, cx))
                    .child(self.render_history_sidebar(t, &s, cx)),
            )
            .child(self.render_status_bar(t, &s))
            .children(self.render_overlay(t, &s, cx))
    }
}
