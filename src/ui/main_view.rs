//! Main KiriOCR GPUI view:
//! - Compact result editor with 3-mode instant switch (Standard / 1-Line / Table TSV) & auto-copy
//! - Searchable history sidebar (up to 50 recent OCR captures with 1-click re-copy)
//! - Three input paths: Screen region snip (configurable global hotkey, default `Ctrl+Alt+K`), Clipboard image (`Ctrl+V`), Image file (`Ctrl+O` / D&D)
//! - System tray residency, JA/EN UI, Dark/Light theme, and BoardDesk-grade SHA-256 self-updater

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, Entity, ExternalPaths, FocusHandle,
    Focusable, KeyBinding, MouseButton, ObjectFit, RenderImage, SharedString, Window, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, actions, div, img, point, prelude::*, px, size,
};

use crate::capture::{self, ClipboardImagePayload};
use crate::formatter::{
    FormatMode, OcrDocument, clean_japanese_spaces, filter_code_serial_text, format_document,
    format_documents, format_markdown_from_text,
};
use crate::history::{self, HistoryEntry, HistoryStore, format_relative_time};
use crate::ocr::{self, OcrLanguageInfo, OcrRunResult, UsedOcrEngine};
#[cfg(not(feature = "offline"))]
use crate::onnx_ocr::{self, ModelDownloadProgress, ModelInstallStatus};
#[cfg(feature = "offline")]
use crate::onnx_ocr::{self, ModelInstallStatus};
use crate::sample_image;
use crate::sendto;
use crate::settings::{self, CaptureHotkey, OcrEngineMode, Settings, StoredWindowBounds};
use crate::ui::command_palette::{
    CommandPaletteState, PaletteItem, PaletteLabels, PaletteSelectNext, PaletteSelectPrev,
    filter_items, keycap, render_command_palette,
};
use crate::ui::floating_toast::{
    FloatingToastAction, FloatingToastPayload, FloatingToastView, TOAST_LOGICAL_HEIGHT,
    TOAST_LOGICAL_WIDTH,
};
use crate::ui::i18n::{self, Strings, mode_label};
use crate::ui::source_preview::{SourcePreviewEvent, SourcePreviewView};
use crate::ui::text_area::{TextArea, TextAreaEvent};
use crate::ui::text_input::{TextInput, TextInputEvent};
use crate::ui::theme::Theme;
#[cfg(not(feature = "offline"))]
use crate::updater::{
    self, CURRENT_VERSION, CheckOutcome, UpdateInfo, UpdateProgress, VerifiedUpdate,
};
#[cfg(feature = "offline")]
use crate::updater::{self, CURRENT_VERSION};
use crate::ux_logic::{
    SmartActionChip, append_ocr_text, compact_url_label, compute_line_overlay_boxes,
    detect_smart_chip, rgba_to_render_image,
};
use crate::win32::{
    HwndHandle, TrayEvent, TrayHotkeyGuard, extract_hwnd, is_window_visible, pick_region_overlay,
    position_popup_topmost_noactivate, primary_work_area, restore_and_focus_window, show_window,
};

actions!(
    snap_main,
    [
        TriggerSnipCtrlAltK,
        TriggerSnipCtrlAltO,
        TriggerSnipAltShiftO,
        TriggerPasteOcr,
        TriggerOpenImage,
        TriggerCopyAll,
        ToggleCommandPalette,
        CloseOverlay,
    ]
);

pub fn register_key_bindings(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-alt-k", TriggerSnipCtrlAltK, Some("SnapMain")),
        KeyBinding::new("ctrl-alt-o", TriggerSnipCtrlAltO, Some("SnapMain")),
        KeyBinding::new("alt-shift-o", TriggerSnipAltShiftO, Some("SnapMain")),
        KeyBinding::new("ctrl-v", TriggerPasteOcr, Some("SnapMain")),
        KeyBinding::new("ctrl-o", TriggerOpenImage, Some("SnapMain")),
        KeyBinding::new("ctrl-shift-c", TriggerCopyAll, Some("SnapMain")),
        KeyBinding::new("ctrl-k", ToggleCommandPalette, Some("SnapMain")),
        KeyBinding::new("escape", CloseOverlay, Some("SnapMain")),
    ]);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PaletteAction {
    SnipOcr,
    PasteOcr,
    OpenImage,
    TrySample,
    SetMode(FormatMode),
    CopyMarkdown,
    CopyTsv,
    CopyAll,
    ToggleAppendMode,
    ToggleQuickMode,
    ToggleSourcePreview,
    ToggleTheme,
    ToggleLanguage,
    ToggleSendTo,
    OpenOcrEngine,
    OpenSettings,
    #[cfg(not(feature = "offline"))]
    CheckUpdates,
    ClearHistory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveOverlay {
    None,
    OcrLangMenu,
    Settings,
    #[cfg(not(feature = "offline"))]
    Update,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StatusTone {
    Neutral,
    Success,
    Warning,
    Danger,
}

#[cfg(not(feature = "offline"))]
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

#[cfg(not(feature = "offline"))]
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

const PREVIEW_MAX_SIDE: u32 = 1200;
const THUMB_DISPLAY_MAX_SIDE: u32 = 160;

fn position_toast_window(window: &mut Window, cx: &mut App) {
    let scale = window.scale_factor().max(1.0);
    let (work_x, work_y, work_w, work_h) = primary_work_area();
    let phys_w = (TOAST_LOGICAL_WIDTH * scale).round() as i32;
    let phys_h = (TOAST_LOGICAL_HEIGHT * scale).round() as i32;
    let margin = (16.0 * scale).round() as i32;
    let x = work_x + (work_w - phys_w - margin).max(0);
    let y = work_y + (work_h - phys_h - margin).max(0);
    position_popup_topmost_noactivate(extract_hwnd(window), x, y, phys_w, phys_h);
    window.bounds_changed(cx);
    window.refresh();
}

pub struct MainView {
    focus_handle: FocusHandle,
    main_hwnd: Option<HwndHandle>,
    settings: Settings,
    history: HistoryStore,
    available_langs: Vec<OcrLanguageInfo>,
    model_status: ModelInstallStatus,
    #[cfg(not(feature = "offline"))]
    model_download_state: ModelDownloadUiState,
    active_doc: Option<OcrDocument>,
    /// Ordered OCR documents contributing to the current editor buffer (length > 1 after append).
    active_doc_segments: Vec<OcrDocument>,
    /// Starting logical line index in `result_editor` corresponding to `active_doc`'s line 0.
    preview_line_offset: usize,
    active_history_id: Option<u64>,
    source_preview: Entity<SourcePreviewView>,
    thumb_cache: HashMap<String, Arc<RenderImage>>,
    result_editor: Entity<TextArea>,
    search_input: Entity<TextInput>,
    palette: CommandPaletteState,
    sendto_registered: bool,
    floating_toast_window: Option<WindowHandle<FloatingToastView>>,
    last_engine_tag: String,
    last_was_appended: bool,
    overlay: ActiveOverlay,
    is_dialog_open: bool,
    is_ocr_running: bool,
    is_snipping: bool,
    jp_banner_dismissed: bool,
    status_text: SharedString,
    status_tone: StatusTone,
    toast_seq: u64,
    copied_flash: bool,
    #[cfg(not(feature = "offline"))]
    update_available: Option<UpdateInfo>,
    #[cfg(not(feature = "offline"))]
    update_state: UpdateModalState,
    tray_guard: Option<TrayHotkeyGuard>,
    hotkey_conflict: Option<CaptureHotkey>,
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
        let source_preview = cx.new(|_| SourcePreviewView::new(theme));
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
        let palette = CommandPaletteState::new(s.palette_placeholder, theme, cx);
        let sendto_registered = sendto::is_registered();

        // Subscribe to Command Palette search input events (incremental filter, Enter execute, Esc close).
        cx.subscribe_in(
            &palette.input,
            window,
            |this, _, event: &TextInputEvent, window, cx| match event {
                TextInputEvent::Changed => {
                    this.palette.selected_index = 0;
                    this.palette.scroll_handle.scroll_to_item(0);
                    cx.notify();
                }
                TextInputEvent::Submit => {
                    let items = this.build_palette_items(cx);
                    let filtered = filter_items(&items, this.palette.query(cx));
                    if let Some(&item_idx) =
                        filtered.get(this.palette.selected_index.min(filtered.len().saturating_sub(1)))
                        && items[item_idx].enabled
                    {
                        let action = items[item_idx].action;
                        this.execute_palette_action(action, window, cx);
                    }
                }
                TextInputEvent::Escape => {
                    this.close_palette(window, cx);
                }
                TextInputEvent::PasteImageRequested => {}
            },
        )
        .detach();

        // Subscribe to source-preview hover & single-line click-to-copy events.
        cx.subscribe(
            &source_preview,
            |this, _, event: &SourcePreviewEvent, cx| match event {
                SourcePreviewEvent::HoveredLine(line_opt) => {
                    let editor_line = line_opt.map(|l| l.saturating_add(this.preview_line_offset));
                    this.result_editor.update(cx, |ed, cx| {
                        ed.set_external_highlight_line(editor_line, cx);
                    });
                }
                SourcePreviewEvent::ClickedLine { line_index, text } => {
                    let s = this.strings();
                    let preview = truncate_chars(text, 34);
                    let msg = format!(
                        "{} #{}: {}",
                        s.status_line_copied_prefix,
                        line_index + 1,
                        preview
                    );
                    this.copy_to_clipboard(text, Some(msg), cx);
                }
            },
        )
        .detach();

        // Subscribe to editor edits, line hover/selection sync, & image-paste requests.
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
                this.start_clipboard_ocr(false, cx);
            }
            TextAreaEvent::ActiveLineChanged(line_opt) => {
                let preview_line = match this.settings.format_mode {
                    FormatMode::Standard | FormatMode::CodeSerial => {
                        line_opt.and_then(|l| l.checked_sub(this.preview_line_offset))
                    }
                    FormatMode::SingleLine | FormatMode::TableTsv | FormatMode::Markdown => None,
                };
                this.source_preview.update(cx, |prev, cx| {
                    prev.set_external_highlight_line(preview_line, cx);
                });
            }
        })
        .detach();

        cx.subscribe(&search_input, |this, _, event: &TextInputEvent, cx| match event {
            TextInputEvent::Changed => {
                cx.notify();
            }
            TextInputEvent::Submit => {}
            TextInputEvent::Escape => {
                if !this.search_input.read(cx).text().is_empty() {
                    this.search_input.update(cx, |input, cx| input.clear(cx));
                }
                cx.notify();
            }
            TextInputEvent::PasteImageRequested => {
                this.start_clipboard_ocr(false, cx);
            }
        })
        .detach();

        let initial_hotkey = initial_settings.capture_hotkey;
        // Start system tray + configurable global hotkey thread.
        let (tray_guard, tray_rx) = TrayHotkeyGuard::start(s.is_ja, initial_hotkey);
        cx.spawn(async move |this, cx| {
            while let Ok(ev) = tray_rx.recv().await {
                let alive = this
                    .update(cx, |view, cx| match ev {
                        TrayEvent::StartSnip => view.start_snip_ocr(false, cx),
                        TrayEvent::OcrClipboard => {
                            let silent =
                                view.settings.quick_mode && !is_window_visible(view.main_hwnd);
                            if !silent {
                                restore_and_focus_window(view.main_hwnd);
                            }
                            view.start_clipboard_ocr(silent, cx);
                        }
                        TrayEvent::ShowWindow => {
                            restore_and_focus_window(view.main_hwnd);
                            cx.notify();
                        }
                        TrayEvent::QuitApp => {
                            view.quit_app(cx);
                        }
                        TrayEvent::HotkeyRegisterResult {
                            hotkey,
                            ok,
                            is_initial,
                        } => {
                            if ok {
                                view.hotkey_conflict = None;
                                if !is_initial {
                                    let msg = view.strings().hotkey_applied_toast(hotkey);
                                    view.set_toast(msg, StatusTone::Success, cx);
                                }
                            } else {
                                view.hotkey_conflict = Some(hotkey);
                                let msg = view.strings().hotkey_conflict_toast(hotkey);
                                view.set_toast(msg, StatusTone::Warning, cx);
                            }
                            cx.notify();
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

        #[cfg(not(feature = "offline"))]
        let auto_check_now = updater::should_auto_check(
            initial_settings.auto_check_updates,
            initial_settings.last_update_check_epoch,
            updater::current_epoch_secs(),
        );

        let initial_model_status = onnx_ocr::check_model_status();

        // Preload existing history thumbnails off the UI thread so rendering never blocks on disk I/O.
        let thumb_files_to_load: Vec<String> = history_store
            .entries
            .iter()
            .filter_map(|e| e.thumb_file.clone())
            .collect();
        if !thumb_files_to_load.is_empty() {
            let (thumb_tx, thumb_rx) =
                async_channel::bounded::<Vec<(String, Arc<RenderImage>, (u32, u32))>>(1);
            let _ = std::thread::Builder::new()
                .name("kiriocr-thumbs".into())
                .spawn(move || {
                    let mut loaded = Vec::new();
                    for tf in thumb_files_to_load {
                        if let Some(path) = history::thumb_path(&tf)
                            && let Ok(img) = image::open(&path)
                        {
                            let rgba = img.to_rgba8();
                            let dims = rgba.dimensions();
                            let render = rgba_to_render_image(&rgba, THUMB_DISPLAY_MAX_SIDE);
                            loaded.push((tf, render, dims));
                        }
                    }
                    let _ = thumb_tx.send_blocking(loaded);
                });
            cx.spawn(async move |this, cx| {
                if let Ok(loaded) = thumb_rx.recv().await {
                    let _ = this.update(cx, |view, cx| {
                        for (tf, render, _) in loaded {
                            view.thumb_cache.insert(tf, render);
                        }
                        // If the currently active history entry has a thumbnail and no preview yet, load it.
                        if !view.source_preview.read(cx).has_image()
                            && let Some(active_id) = view.active_history_id
                            && let Some(entry) = view.history.get(active_id).cloned()
                        {
                            view.load_preview_from_history_entry(&entry, cx);
                        }
                        cx.notify();
                    });
                }
            })
            .detach();
        }

        let mut view = Self {
            focus_handle,
            main_hwnd,
            settings: initial_settings,
            history: history_store,
            available_langs: Vec::new(),
            model_status: initial_model_status,
            #[cfg(not(feature = "offline"))]
            model_download_state: ModelDownloadUiState::Idle,
            active_doc: None,
            active_doc_segments: Vec::new(),
            preview_line_offset: 0,
            active_history_id: None,
            source_preview,
            thumb_cache: HashMap::new(),
            result_editor,
            search_input,
            palette,
            sendto_registered,
            floating_toast_window: None,
            last_engine_tag: String::new(),
            last_was_appended: false,
            overlay: ActiveOverlay::None,
            is_dialog_open: false,
            is_ocr_running: false,
            is_snipping: false,
            jp_banner_dismissed: false,
            status_text: s.status_ready_text(initial_hotkey).into(),
            status_tone: StatusTone::Neutral,
            toast_seq: 0,
            copied_flash: false,
            #[cfg(not(feature = "offline"))]
            update_available: None,
            #[cfg(not(feature = "offline"))]
            update_state: UpdateModalState::Idle,
            tray_guard: Some(tray_guard),
            hotkey_conflict: None,
            force_quit: false,
        };

        // Load most recent history item if present and no CLI image was passed.
        if let Some(img_path) = initial_image {
            view.start_file_ocr(img_path, cx);
        } else if let Some(first) = view.history.entries.first().cloned() {
            view.active_history_id = Some(first.id);
            view.active_doc = Some(first.document.clone());
            view.active_doc_segments = vec![first.document.clone()];
            view.result_editor
                .update(cx, |ed, cx| ed.set_text_silent(first.text.clone(), cx));
            view.load_preview_from_history_entry(&first, cx);
        }

        #[cfg(not(feature = "offline"))]
        if auto_check_now {
            view.trigger_update_check(false, cx);
        }

        // Focus root immediately so Ctrl+K / Ctrl+O / Ctrl+V work right after launch.
        window.focus(&view.focus_handle, cx);

        view
    }

    fn strings(&self) -> Strings {
        i18n::strings(self.settings.ui_language)
    }

    #[cfg(not(feature = "offline"))]
    fn is_update_busy(&self) -> bool {
        matches!(
            self.update_state,
            UpdateModalState::Downloading { .. } | UpdateModalState::Verifying { .. }
        )
    }

    #[cfg(not(feature = "offline"))]
    fn is_model_download_busy(&self) -> bool {
        matches!(
            self.model_download_state,
            ModelDownloadUiState::Downloading { .. } | ModelDownloadUiState::Verifying { .. }
        )
    }

    fn is_overlay_locked(&self) -> bool {
        #[cfg(not(feature = "offline"))]
        {
            self.is_update_busy() || self.is_model_download_busy()
        }
        #[cfg(feature = "offline")]
        {
            false
        }
    }

    fn is_modal_blocking(&self) -> bool {
        self.is_dialog_open
            || self.is_snipping
            || self.palette.open
            || self.overlay != ActiveOverlay::None
    }

    fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_overlay_locked() || self.is_dialog_open || self.is_snipping {
            return;
        }
        self.overlay = ActiveOverlay::None;
        self.sendto_registered = sendto::is_registered();
        self.palette.open(window, cx);
        cx.notify();
    }

    fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.open {
            self.palette.close(&self.focus_handle, window, cx);
            cx.notify();
        }
    }

    fn toggle_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.open {
            self.close_palette(window, cx);
        } else {
            self.open_palette(window, cx);
        }
    }

    fn build_palette_items(&self, cx: &App) -> Vec<PaletteItem<PaletteAction>> {
        let s = self.strings();
        let has_content = !self.result_editor.read(cx).text().trim().is_empty()
            || self.active_doc.is_some();
        let has_preview = self.source_preview.read(cx).has_image();
        let has_unpinned = self.history.entries.iter().any(|e| !e.pinned);
        let snip_shortcut = match self.settings.capture_hotkey {
            CaptureHotkey::CtrlAltK => Some("Ctrl+Alt+K"),
            CaptureHotkey::CtrlAltO => Some("Ctrl+Alt+O"),
            CaptureHotkey::AltShiftO => Some("Alt+Shift+O"),
            CaptureHotkey::Off => None,
        };
        let on_off = |enabled: bool| -> &'static str {
            if enabled { "ON" } else { "OFF" }
        };
        let sendto_title = if self.sendto_registered {
            s.pal_sendto_unregister
        } else {
            s.pal_sendto_register
        };

        vec![
            PaletteItem {
                action: PaletteAction::SnipOcr,
                title: s.pal_snip.into(),
                subtitle: Some(s.pal_snip_sub.into()),
                shortcut: snip_shortcut,
                keywords: "snip capture region screenshot ocr 切り抜き 範囲 スクリーンショット".into(),
                enabled: !self.is_ocr_running,
            },
            PaletteItem {
                action: PaletteAction::TrySample,
                title: s.pal_sample.into(),
                subtitle: Some(s.pal_sample_sub.into()),
                shortcut: None,
                keywords: "sample demo try onboarding test サンプル 試す テスト 体験".into(),
                enabled: !self.is_ocr_running,
            },
            PaletteItem {
                action: PaletteAction::PasteOcr,
                title: s.pal_paste.into(),
                subtitle: Some(s.pal_paste_sub.into()),
                shortcut: Some("Ctrl+V"),
                keywords: "paste clipboard image ocr 貼付 貼り付け クリップボード".into(),
                enabled: !self.is_ocr_running,
            },
            PaletteItem {
                action: PaletteAction::OpenImage,
                title: s.pal_open.into(),
                subtitle: Some(s.pal_open_sub.into()),
                shortcut: Some("Ctrl+O"),
                keywords: "open file image png jpg webp 画像 開く ファイル".into(),
                enabled: !self.is_ocr_running,
            },
            PaletteItem {
                action: PaletteAction::SetMode(FormatMode::Standard),
                title: format!("{}: {}", s.pal_mode_prefix, s.mode_standard),
                subtitle: Some(s.pal_mode_standard_sub.into()),
                shortcut: None,
                keywords: "format mode standard text 整形 モード 標準".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::SetMode(FormatMode::SingleLine),
                title: format!("{}: {}", s.pal_mode_prefix, s.mode_single_line),
                subtitle: Some(s.pal_mode_single_sub.into()),
                shortcut: None,
                keywords: "format mode single line join 1line 整形 モード 1行 連結".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::SetMode(FormatMode::TableTsv),
                title: format!("{}: {}", s.pal_mode_prefix, s.mode_table_tsv),
                subtitle: Some(s.pal_mode_tsv_sub.into()),
                shortcut: None,
                keywords: "format mode table tsv excel spreadsheet 整形 モード 表 エクセル".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::SetMode(FormatMode::Markdown),
                title: format!("{}: {}", s.pal_mode_prefix, s.mode_markdown),
                subtitle: Some(s.pal_mode_markdown_sub.into()),
                shortcut: None,
                keywords: "format mode markdown md gfm table 整形 モード マークダウン 表".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::SetMode(FormatMode::CodeSerial),
                title: format!("{}: {}", s.pal_mode_prefix, s.mode_code_serial),
                subtitle: Some(s.pal_mode_code_sub.into()),
                shortcut: None,
                keywords: "format mode code serial number pcb silk filter hex コード 数値 型番 シリアル 基板 誤認".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::CopyMarkdown,
                title: s.pal_copy_md.into(),
                subtitle: Some(s.pal_copy_md_sub.into()),
                shortcut: None,
                keywords: "copy markdown md gfm table export コピー マークダウン 表 差し込み".into(),
                enabled: has_content,
            },
            PaletteItem {
                action: PaletteAction::CopyTsv,
                title: s.pal_copy_tsv.into(),
                subtitle: Some(s.pal_copy_tsv_sub.into()),
                shortcut: None,
                keywords: "copy tsv excel table spreadsheet export コピー エクセル 表".into(),
                enabled: has_content,
            },
            PaletteItem {
                action: PaletteAction::CopyAll,
                title: s.pal_copy_all.into(),
                subtitle: None,
                shortcut: Some("Ctrl+Shift+C"),
                keywords: "copy all result clipboard text コピー 結果 全文".into(),
                enabled: has_content,
            },
            PaletteItem {
                action: PaletteAction::ToggleAppendMode,
                title: format!("{} ({})", s.pal_toggle_append, on_off(self.settings.append_mode)),
                subtitle: Some(s.tooltip_append_mode.into()),
                shortcut: None,
                keywords: "append continuous multi snip 連続 追記 トグル".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::ToggleQuickMode,
                title: format!("{} ({})", s.pal_toggle_quick, on_off(self.settings.quick_mode)),
                subtitle: Some(s.tooltip_quick_mode.into()),
                shortcut: None,
                keywords: "quick mode toast silent クイック トースト".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::ToggleSourcePreview,
                title: format!(
                    "{} ({})",
                    s.pal_toggle_preview,
                    on_off(self.settings.show_source_preview)
                ),
                subtitle: Some(s.tooltip_preview_toggle.into()),
                shortcut: None,
                keywords: "preview source image box highlight 元画像 プレビュー ハイライト".into(),
                enabled: has_preview,
            },
            PaletteItem {
                action: PaletteAction::ToggleTheme,
                title: s.pal_toggle_theme.into(),
                subtitle: Some(if self.settings.theme.to_theme().is_dark {
                    "Dark → Light".into()
                } else {
                    "Light → Dark".into()
                }),
                shortcut: None,
                keywords: "theme dark light appearance テーマ ダーク ライト 外観".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::ToggleLanguage,
                title: s.pal_toggle_lang.into(),
                subtitle: Some(format!("Current: {}", self.settings.ui_language.code())),
                shortcut: None,
                keywords: "language ja en japanese english 言語 日本語 英語".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::ToggleSendTo,
                title: sendto_title.into(),
                subtitle: Some(s.pal_sendto_sub.into()),
                shortcut: None,
                keywords: "sendto explorer shell context menu shortcut 送る 登録 解除 右クリック".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::OpenOcrEngine,
                title: s.pal_ocr_engine.into(),
                subtitle: Some(self.current_ocr_engine_badge(&s)),
                shortcut: None,
                keywords: "ocr engine onnx ppocr model windows エンジン モデル".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::OpenSettings,
                title: s.pal_settings.into(),
                subtitle: None,
                shortcut: None,
                keywords: "settings preferences hotkey tray 設定 ホットキー トレイ".into(),
                enabled: true,
            },
            #[cfg(not(feature = "offline"))]
            PaletteItem {
                action: PaletteAction::CheckUpdates,
                title: s.pal_check_updates.into(),
                subtitle: Some(format!("v{CURRENT_VERSION}")),
                shortcut: None,
                keywords: "update version release check 更新 アップデート 確認".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::ClearHistory,
                title: s.pal_clear_history.into(),
                subtitle: None,
                shortcut: None,
                keywords: "clear delete history 履歴 削除 全消去".into(),
                enabled: has_unpinned,
            },
        ]
    }

    fn execute_palette_action(
        &mut self,
        action: PaletteAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_palette(window, cx);
        match action {
            PaletteAction::SnipOcr => self.start_snip_ocr(false, cx),
            PaletteAction::PasteOcr => self.start_clipboard_ocr(false, cx),
            PaletteAction::OpenImage => self.open_image_dialog(cx),
            PaletteAction::TrySample => self.start_sample_ocr(cx),
            PaletteAction::SetMode(mode) => self.set_format_mode(mode, cx),
            PaletteAction::CopyMarkdown => self.copy_formatted_as(FormatMode::Markdown, cx),
            PaletteAction::CopyTsv => self.copy_formatted_as(FormatMode::TableTsv, cx),
            PaletteAction::CopyAll => {
                let txt = self.result_editor.read(cx).text().to_string();
                self.copy_to_clipboard(&txt, None, cx);
            }
            PaletteAction::ToggleAppendMode => self.toggle_append_mode(cx),
            PaletteAction::ToggleQuickMode => self.toggle_quick_mode(cx),
            PaletteAction::ToggleSourcePreview => self.toggle_source_preview(cx),
            PaletteAction::ToggleTheme => self.toggle_theme(cx),
            PaletteAction::ToggleLanguage => self.toggle_ui_language(cx),
            PaletteAction::ToggleSendTo => self.toggle_sendto(cx),
            PaletteAction::OpenOcrEngine => {
                self.model_status = onnx_ocr::check_model_status();
                self.overlay = ActiveOverlay::OcrLangMenu;
                cx.notify();
            }
            PaletteAction::OpenSettings => {
                self.sendto_registered = sendto::is_registered();
                self.overlay = ActiveOverlay::Settings;
                cx.notify();
            }
            #[cfg(not(feature = "offline"))]
            PaletteAction::CheckUpdates => {
                let trigger = self.update_available.is_none();
                self.open_update_modal(trigger, cx);
            }
            PaletteAction::ClearHistory => self.clear_history(cx),
        }
    }

    fn toggle_sendto(&mut self, cx: &mut Context<Self>) {
        let s = self.strings();
        if sendto::is_registered() {
            match sendto::unregister() {
                Ok(_) => {
                    self.sendto_registered = false;
                    self.set_toast(s.sendto_toast_unregistered, StatusTone::Success, cx);
                }
                Err(err) => {
                    self.sendto_registered = sendto::is_registered();
                    self.set_toast(
                        format!("{}: {err}", s.sendto_toast_failed),
                        StatusTone::Danger,
                        cx,
                    );
                }
            }
        } else {
            match sendto::register() {
                Ok(_) => {
                    self.sendto_registered = true;
                    self.set_toast(s.sendto_toast_registered, StatusTone::Success, cx);
                }
                Err(err) => {
                    self.sendto_registered = sendto::is_registered();
                    self.set_toast(
                        format!("{}: {err}", s.sendto_toast_failed),
                        StatusTone::Danger,
                        cx,
                    );
                }
            }
        }
    }

    fn start_sample_ocr(&mut self, cx: &mut Context<Self>) {
        if self.is_ocr_running || self.is_overlay_locked() || self.is_dialog_open || self.is_snipping
        {
            return;
        }
        self.overlay = ActiveOverlay::None;
        self.palette.open = false;
        self.is_ocr_running = true;
        self.status_text = self.strings().status_processing.into();
        self.status_tone = StatusTone::Neutral;
        cx.notify();

        let engine_mode = self.settings.ocr_engine;
        let lang = self.settings.ocr_language.clone();
        let failed_prefix = self.strings().onboarding_sample_failed.to_string();

        let (tx, rx) = async_channel::bounded::<OcrTaskOutput>(1);
        let _ = std::thread::Builder::new()
            .name("kiriocr-sample-ocr".into())
            .spawn(move || {
                let result = sample_image::ensure_sample_demo_png()
                    .map_err(|e| format!("{failed_prefix}: {e}"))
                    .and_then(|path| ocr::recognize_image_file(&path, engine_mode, &lang));
                let _ = tx.send_blocking(OcrTaskOutput {
                    source_label: sample_image::SAMPLE_FILE_NAME.to_string(),
                    result,
                });
            });

        cx.spawn(async move |this, cx| {
            if let Ok(output) = rx.recv().await {
                let _ = this.update(cx, |view, cx| {
                    view.is_ocr_running = false;
                    view.apply_ocr_output(output, false, false, true, cx);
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

    fn copy_formatted_as(&mut self, mode: FormatMode, cx: &mut Context<Self>) {
        let formatted = if !self.active_doc_segments.is_empty() {
            format_documents(&self.active_doc_segments, mode)
        } else if let Some(doc) = &self.active_doc {
            format_document(doc, mode)
        } else {
            let current = self.result_editor.read(cx).text().to_string();
            if current.trim().is_empty() {
                return;
            }
            match mode {
                FormatMode::Markdown => format_markdown_from_text(&current),
                FormatMode::CodeSerial => filter_code_serial_text(&current),
                FormatMode::SingleLine => clean_japanese_spaces(&current.replace('\n', " ")),
                FormatMode::Standard | FormatMode::TableTsv => current,
            }
        };

        if formatted.trim().is_empty() {
            return;
        }
        let s = self.strings();
        let msg = match mode {
            FormatMode::Markdown => s.status_copied_markdown.to_string(),
            FormatMode::TableTsv => s.status_copied_tsv.to_string(),
            _ => format!("{} · {}", mode_label(mode, &s), s.status_copied),
        };
        self.copy_to_clipboard(&formatted, Some(msg), cx);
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
                        view.status_text = view
                            .strings()
                            .status_ready_text(view.settings.capture_hotkey)
                            .into();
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
            self.palette.open = false;
            show_window(self.main_hwnd, false);
            cx.notify();
            false
        } else {
            self.close_floating_toast(cx);
            self.shutdown_resources();
            true
        }
    }

    fn close_floating_toast(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.floating_toast_window.take() {
            let _ = handle.update(cx, |_, window, _| {
                window.remove_window();
            });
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
        self.close_floating_toast(cx);
        self.shutdown_resources();
        cx.quit();
    }

    fn build_toast_payload(&self, text: String) -> FloatingToastPayload {
        FloatingToastPayload {
            theme_mode: self.settings.theme,
            ui_language: self.settings.ui_language,
            active_mode: self.settings.format_mode,
            engine_tag: self.last_engine_tag.clone(),
            text,
            is_appended: self.last_was_appended,
        }
    }

    fn show_floating_toast(&mut self, text: String, cx: &mut Context<Self>) {
        let payload = self.build_toast_payload(text);

        if let Some(handle) = self.floating_toast_window {
            let updated = handle.update(cx, |toast, window, cx| {
                toast.update_payload(payload.clone(), window, cx);
                position_toast_window(window, cx);
            });
            if updated.is_ok() {
                return;
            }
            self.floating_toast_window = None;
        }

        let (action_tx, action_rx) = async_channel::unbounded::<FloatingToastAction>();
        // Non-(0,0) initial origin near bottom-right avoids GPUI's fallback to a large default window.
        let (work_x, work_y, work_w, work_h) = primary_work_area();
        let init_x = (work_x + work_w - TOAST_LOGICAL_WIDTH as i32 - 24).max(120) as f32;
        let init_y = (work_y + work_h - TOAST_LOGICAL_HEIGHT as i32 - 24).max(120) as f32;
        let initial_bounds = Bounds::new(
            point(px(init_x), px(init_y)),
            size(px(TOAST_LOGICAL_WIDTH), px(TOAST_LOGICAL_HEIGHT)),
        );

        let open_task = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(initial_bounds)),
                window_min_size: None,
                titlebar: None,
                focus: false,
                show: true,
                kind: WindowKind::PopUp,
                is_movable: false,
                is_resizable: false,
                is_minimizable: false,
                ..Default::default()
            },
            move |window, cx| {
                position_toast_window(window, cx);
                cx.new(|cx| FloatingToastView::new(payload, action_tx, window, cx))
            },
        );

        cx.spawn(async move |this, cx| {
            let Ok(handle) = open_task.await else {
                return;
            };
            let registered = this
                .update(cx, |view, cx| {
                    if let Some(prev) = view.floating_toast_window.replace(handle) {
                        let _ = prev.update(cx, |_, window, _| window.remove_window());
                    }
                    // Re-apply exact DPI-scaled bottom-right topmost placement after platform window init.
                    let _ = handle.update(cx, |_, window, cx| {
                        position_toast_window(window, cx);
                    });
                })
                .is_ok();
            if !registered {
                cx.update(|cx| {
                    let _ = handle.update(cx, |_, window, _| window.remove_window());
                });
                return;
            }

            while let Ok(action) = action_rx.recv().await {
                let keep = this
                    .update(cx, |view, cx| match action {
                        FloatingToastAction::SwitchMode(mode) => {
                            view.set_format_mode_internal(mode, true, cx);
                            if let Some(toast_handle) = view.floating_toast_window {
                                let new_text = view.result_editor.read(cx).text().to_string();
                                let next_payload = view.build_toast_payload(new_text);
                                let _ = toast_handle.update(cx, |toast, window, cx| {
                                    toast.update_payload(next_payload, window, cx);
                                    position_toast_window(window, cx);
                                });
                            }
                        }
                        FloatingToastAction::OpenMain => {
                            view.floating_toast_window = None;
                            restore_and_focus_window(view.main_hwnd);
                            cx.notify();
                        }
                        FloatingToastAction::Closed => {
                            if view.floating_toast_window == Some(handle) {
                                view.floating_toast_window = None;
                            }
                        }
                    })
                    .is_ok();
                if !keep
                    || matches!(
                        action,
                        FloatingToastAction::OpenMain | FloatingToastAction::Closed
                    )
                {
                    break;
                }
            }
        })
        .detach();
    }

    fn load_preview_from_history_entry(&mut self, entry: &HistoryEntry, cx: &mut Context<Self>) {
        let boxes = compute_line_overlay_boxes(&entry.document);
        let Some(tf) = entry.thumb_file.as_deref() else {
            self.source_preview
                .update(cx, |prev, cx| prev.set_content(None, (0, 0), Vec::new(), cx));
            return;
        };

        if let Some(path) = history::thumb_path(tf)
            && let Ok(img) = image::open(&path)
        {
            let rgba = img.to_rgba8();
            let (tw, th) = rgba.dimensions();
            let dims = if entry.document.image_width > 0 && entry.document.image_height > 0 {
                (entry.document.image_width, entry.document.image_height)
            } else {
                (tw, th)
            };
            let render = rgba_to_render_image(&rgba, PREVIEW_MAX_SIDE);
            self.source_preview
                .update(cx, |prev, cx| prev.set_content(Some(render), dims, boxes, cx));
        } else {
            self.source_preview
                .update(cx, |prev, cx| prev.set_content(None, (0, 0), Vec::new(), cx));
        }
    }

    fn drop_cached_thumbs(&mut self, thumb_files: &[String], cx: &mut Context<Self>) {
        for tf in thumb_files {
            if let Some(img) = self.thumb_cache.remove(tf) {
                cx.drop_image(img, None);
            }
        }
    }

    // ========================================================================
    // Input Path 1: Screen Region Snip Overlay (configurable global hotkey)
    // ========================================================================
    fn start_snip_ocr(&mut self, shift_clicked: bool, cx: &mut Context<Self>) {
        if self.is_dialog_open || self.is_snipping || self.is_ocr_running || self.is_overlay_locked() {
            return;
        }
        self.overlay = ActiveOverlay::None;
        self.palette.open = false;
        self.is_snipping = true;
        cx.notify();

        let hwnd = self.main_hwnd;
        let was_visible = is_window_visible(hwnd);
        let s = self.strings();
        let hint = s.snip_hint.to_string();
        let append_hint = s.snip_append_hint.to_string();
        let initial_append = self.settings.append_mode || shift_clicked;
        let engine_mode = self.settings.ocr_engine;
        let lang = self.settings.ocr_language.clone();
        let region_prefix = s.source_region_prefix.to_string();

        // Hide main window briefly so it never obscures the area the user wants to OCR.
        show_window(hwnd, false);

        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(140))
                .await;

            let sel_opt = pick_region_overlay(hint, append_hint, initial_append)
                .recv()
                .await
                .ok()
                .flatten();
            let Some(selection) = sel_opt else {
                let _ = this.update(cx, |view, cx| {
                    view.is_snipping = false;
                    if was_visible {
                        restore_and_focus_window(view.main_hwnd);
                    }
                    let msg = view.strings().status_snip_cancelled;
                    view.set_toast(msg, StatusTone::Warning, cx);
                });
                return;
            };

            let rect = selection.rect;
            let effective_append = initial_append || selection.shift_held;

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
                    let silent_quick = view.settings.quick_mode;
                    if !silent_quick {
                        restore_and_focus_window(view.main_hwnd);
                    }
                    view.apply_ocr_output(output, effective_append, silent_quick, was_visible, cx);
                });
            } else {
                let _ = this.update(cx, |view, cx| {
                    view.is_ocr_running = false;
                    if was_visible && !view.settings.quick_mode {
                        restore_and_focus_window(view.main_hwnd);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    // ========================================================================
    // Input Path 2: Clipboard Image OCR (`Ctrl+V`)
    // ========================================================================
    fn start_clipboard_ocr(&mut self, silent_quick: bool, cx: &mut Context<Self>) {
        if self.is_dialog_open || self.is_snipping || self.is_ocr_running || self.is_overlay_locked() {
            return;
        }
        self.overlay = ActiveOverlay::None;
        self.palette.open = false;
        self.is_ocr_running = true;
        self.status_text = self.strings().status_processing.into();
        self.status_tone = StatusTone::Neutral;
        cx.notify();

        let engine_mode = self.settings.ocr_engine;
        let lang = self.settings.ocr_language.clone();
        let source_clip = self.strings().source_clipboard.to_string();
        let effective_append = self.settings.append_mode;
        let was_visible = is_window_visible(self.main_hwnd);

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
                    view.apply_ocr_output(output, effective_append, silent_quick, was_visible, cx);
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
        self.palette.open = false;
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
        let effective_append = self.settings.append_mode;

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
                    view.apply_ocr_output(output, effective_append, false, true, cx);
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

    fn apply_ocr_output(
        &mut self,
        output: OcrTaskOutput,
        append_mode: bool,
        silent_quick: bool,
        was_visible: bool,
        cx: &mut Context<Self>,
    ) {
        let s = self.strings();
        match output.result {
            Ok(run) => {
                let doc = run.document;
                if doc.is_empty() {
                    if silent_quick && was_visible {
                        restore_and_focus_window(self.main_hwnd);
                    }
                    self.set_toast(s.status_no_text, StatusTone::Warning, cx);
                    return;
                }
                let mode = self.settings.format_mode;
                let formatted = format_document(&doc, mode);
                let existing_text = self.result_editor.read(cx).text().to_string();
                let did_append = append_mode && !existing_text.trim().is_empty();
                let is_sample = output.source_label == sample_image::SAMPLE_FILE_NAME;
                let final_text = if did_append {
                    if mode == FormatMode::Markdown {
                        let base = existing_text.trim_end_matches(['\r', '\n']);
                        let next = formatted.trim_start_matches(['\r', '\n']);
                        format!("{base}\n\n{next}")
                    } else {
                        append_ocr_text(&existing_text, &formatted)
                    }
                } else {
                    formatted.clone()
                };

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

                // Save lightweight PNG thumbnail & warm both sidebar thumb cache and live source preview.
                let preview_dims = run.source_image.dimensions();
                let preview_render = rgba_to_render_image(&run.source_image, PREVIEW_MAX_SIDE);
                let next_id = self.history.peek_next_id();
                let thumb_file = history::save_thumbnail(next_id, &run.source_image).ok();
                if let Some(tf) = &thumb_file {
                    let thumb_render = rgba_to_render_image(&run.source_image, THUMB_DISPLAY_MAX_SIDE);
                    self.thumb_cache.insert(tf.clone(), thumb_render);
                }

                let overlay_boxes = compute_line_overlay_boxes(&doc);
                self.source_preview.update(cx, |prev, cx| {
                    prev.set_content(Some(preview_render), preview_dims, overlay_boxes, cx);
                });

                let (entry, evicted_thumbs) = self.history.push_entry_with_thumb(
                    output.source_label,
                    &engine_tag,
                    mode,
                    doc.clone(),
                    &final_text,
                    thumb_file,
                );
                if !evicted_thumbs.is_empty() {
                    history::delete_thumbnails(&evicted_thumbs);
                    self.drop_cached_thumbs(&evicted_thumbs, cx);
                }
                let _ = history::save_history(&self.history);

                if did_append {
                    let base_lines = existing_text
                        .trim_end_matches(['\r', '\n'])
                        .lines()
                        .count();
                    self.preview_line_offset = if mode == FormatMode::Markdown {
                        base_lines.saturating_add(1)
                    } else {
                        base_lines
                    };
                    self.active_doc_segments.push(doc.clone());
                } else {
                    self.preview_line_offset = 0;
                    self.active_doc_segments = vec![doc.clone()];
                }
                self.active_history_id = Some(entry.id);
                self.active_doc = Some(doc);
                self.last_engine_tag = engine_tag.clone();
                self.last_was_appended = did_append;
                self.result_editor.update(cx, |ed, cx| {
                    ed.set_external_highlight_line(None, cx);
                    ed.set_text_silent(final_text.clone(), cx);
                });

                let show_quick_toast = silent_quick || self.settings.quick_mode;
                if show_quick_toast {
                    let msg = if did_append {
                        format!("{} ({engine_tag} · {elapsed_s:.2}s)", s.status_appended_copied)
                    } else {
                        format!(
                            "{} ({engine_tag} · {elapsed_s:.2}s)",
                            s.status_ocr_done_copied
                        )
                    };
                    self.copy_to_clipboard(&final_text, Some(msg), cx);
                    self.show_floating_toast(final_text, cx);
                } else if is_sample {
                    let msg = format!("{} ({engine_tag} · {elapsed_s:.2}s)", s.onboarding_sample_loaded);
                    if self.settings.auto_copy {
                        self.copy_to_clipboard(&final_text, Some(msg), cx);
                    } else {
                        self.set_toast(msg, StatusTone::Success, cx);
                    }
                } else if self.settings.auto_copy || did_append {
                    let msg = if did_append {
                        format!("{} ({engine_tag} · {elapsed_s:.2}s)", s.status_appended_copied)
                    } else {
                        format!(
                            "{} ({engine_tag} · {elapsed_s:.2}s)",
                            s.status_ocr_done_copied
                        )
                    };
                    self.copy_to_clipboard(&final_text, Some(msg), cx);
                } else {
                    let msg = format!("{} ({engine_tag} · {elapsed_s:.2}s)", s.status_ocr_done);
                    self.set_toast(msg, StatusTone::Success, cx);
                }
            }
            Err(err) => {
                if silent_quick && was_visible {
                    restore_and_focus_window(self.main_hwnd);
                }
                self.set_toast(err, StatusTone::Danger, cx);
            }
        }
    }

    // ========================================================================
    // Formatting Modes, History, Theme, Language, Settings
    // ========================================================================
    fn set_format_mode(&mut self, mode: FormatMode, cx: &mut Context<Self>) {
        self.set_format_mode_internal(mode, false, cx);
    }

    fn set_format_mode_internal(
        &mut self,
        mode: FormatMode,
        force_copy: bool,
        cx: &mut Context<Self>,
    ) {
        if self.settings.format_mode == mode && self.active_doc.is_none() {
            return;
        }
        self.settings.format_mode = mode;
        self.persist_settings();

        let new_text = if !self.active_doc_segments.is_empty() {
            let last_idx = self.active_doc_segments.len().saturating_sub(1);
            let prefix = if last_idx > 0 {
                format_documents(&self.active_doc_segments[..last_idx], mode)
            } else {
                String::new()
            };
            self.preview_line_offset = if prefix.trim().is_empty() {
                0
            } else {
                let prefix_lines = prefix.trim_end_matches(['\r', '\n']).lines().count();
                if mode == FormatMode::Markdown {
                    prefix_lines.saturating_add(1)
                } else {
                    prefix_lines
                }
            };
            Some(format_documents(&self.active_doc_segments, mode))
        } else if let Some(doc) = &self.active_doc {
            self.preview_line_offset = 0;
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
                    FormatMode::Markdown => format_markdown_from_text(&current),
                    FormatMode::CodeSerial => filter_code_serial_text(&current),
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
            if (self.settings.auto_copy || force_copy) && !text.is_empty() {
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
        self.active_doc_segments = vec![entry.document.clone()];
        let total_lines = entry.text.trim_end_matches(['\r', '\n']).lines().count();
        let doc_lines = crate::formatter::clean_lines(&entry.document).len();
        self.preview_line_offset =
            if matches!(entry.mode, FormatMode::Standard | FormatMode::CodeSerial)
                && total_lines > doc_lines
            {
                total_lines - doc_lines
            } else {
                0
            };
        self.settings.format_mode = entry.mode;
        self.result_editor.update(cx, |ed, cx| {
            ed.set_external_highlight_line(None, cx);
            ed.set_text_silent(entry.text.clone(), cx);
        });
        self.load_preview_from_history_entry(&entry, cx);
        cx.notify();
    }

    fn toggle_pin_history_entry(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some((_, evicted_thumbs)) = self.history.toggle_pin(id) {
            if !evicted_thumbs.is_empty() {
                history::delete_thumbnails(&evicted_thumbs);
                self.drop_cached_thumbs(&evicted_thumbs, cx);
            }
            let _ = history::save_history(&self.history);
            cx.notify();
        }
    }

    fn copy_history_entry(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(entry) = self.history.get(id).cloned() {
            self.copy_to_clipboard(&entry.text, None, cx);
        }
    }

    fn delete_history_entry(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(removed) = self.history.remove_entry(id) {
            if let Some(tf) = removed.thumb_file {
                history::delete_thumbnails(std::slice::from_ref(&tf));
                self.drop_cached_thumbs(std::slice::from_ref(&tf), cx);
            }
            if self.active_history_id == Some(id) {
                self.active_history_id = None;
            }
            let _ = history::save_history(&self.history);
            cx.notify();
        }
    }

    fn clear_history(&mut self, cx: &mut Context<Self>) {
        let (cleared_any, removed_thumbs) = self.history.clear_unpinned();
        if cleared_any {
            history::delete_thumbnails(&removed_thumbs);
            self.drop_cached_thumbs(&removed_thumbs, cx);
            if let Some(active_id) = self.active_history_id
                && self.history.get(active_id).is_none()
            {
                self.active_history_id = None;
            }
            let _ = history::save_history(&self.history);
            if !self.history.entries.is_empty() {
                let msg = self.strings().status_cleared_unpinned;
                self.set_toast(msg, StatusTone::Neutral, cx);
                return;
            }
            cx.notify();
        }
    }

    fn toggle_quick_mode(&mut self, cx: &mut Context<Self>) {
        self.settings.quick_mode = !self.settings.quick_mode;
        self.persist_settings();
        cx.notify();
    }

    fn toggle_append_mode(&mut self, cx: &mut Context<Self>) {
        self.settings.append_mode = !self.settings.append_mode;
        self.persist_settings();
        cx.notify();
    }

    fn toggle_source_preview(&mut self, cx: &mut Context<Self>) {
        self.settings.show_source_preview = !self.settings.show_source_preview;
        self.persist_settings();
        cx.notify();
    }

    fn open_smart_url(&mut self, url: &str, cx: &mut Context<Self>) {
        match updater::open_url_in_browser(url) {
            Ok(()) => {
                let msg = format!("{}: {}", self.strings().status_url_opened, compact_url_label(url, 36));
                self.set_toast(msg, StatusTone::Success, cx);
            }
            Err(err) => {
                self.set_toast(err, StatusTone::Danger, cx);
            }
        }
    }

    fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        self.settings.theme = self.settings.theme.toggle();
        let theme = self.settings.theme.to_theme();
        self.source_preview
            .update(cx, |prev, cx| prev.set_theme(theme, cx));
        self.result_editor
            .update(cx, |ed, cx| ed.set_theme(theme, cx));
        self.search_input
            .update(cx, |inp, cx| inp.set_theme(theme, cx));
        self.palette.set_theme(theme, cx);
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
        self.palette.set_placeholder(s.palette_placeholder, cx);
        if self.copied_flash {
            self.status_text = s.status_copied.into();
        } else if self.status_tone == StatusTone::Neutral && !self.is_ocr_running {
            self.status_text = s.status_ready_text(self.settings.capture_hotkey).into();
        }
        self.persist_settings();
        cx.notify();
    }

    fn select_capture_hotkey(&mut self, hotkey: CaptureHotkey, cx: &mut Context<Self>) {
        self.settings.capture_hotkey = hotkey;
        self.hotkey_conflict = None;
        if let Some(guard) = &self.tray_guard {
            guard.set_hotkey(hotkey);
        }
        if self.status_tone == StatusTone::Neutral && !self.is_ocr_running && !self.copied_flash {
            self.status_text = self.strings().status_ready_text(hotkey).into();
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

    #[cfg(not(feature = "offline"))]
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
        if self.is_overlay_locked() || self.is_ocr_running {
            return;
        }
        match onnx_ocr::delete_models() {
            Ok(()) => {
                self.model_status = onnx_ocr::check_model_status();
                #[cfg(not(feature = "offline"))]
                {
                    self.model_download_state = ModelDownloadUiState::Idle;
                }
                let msg = self.strings().model_deleted_toast;
                self.set_toast(msg, StatusTone::Warning, cx);
            }
            Err(err) => {
                #[cfg(not(feature = "offline"))]
                {
                    self.model_download_state = ModelDownloadUiState::Error(err);
                }
                #[cfg(feature = "offline")]
                {
                    self.set_toast(err, StatusTone::Danger, cx);
                }
                cx.notify();
            }
        }
    }

    // ========================================================================
    // Self-Updater Flow (BoardDesk WinHTTP + BCrypt SHA-256)
    // ========================================================================
    #[cfg(not(feature = "offline"))]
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

    #[cfg(not(feature = "offline"))]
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

    #[cfg(not(feature = "offline"))]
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

    #[cfg(not(feature = "offline"))]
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
        #[cfg(not(feature = "offline"))]
        let has_update = self.update_available.is_some();
        let show_tooltips = self.overlay == ActiveOverlay::None && !self.palette.open;
        #[cfg(not(feature = "offline"))]
        let update_tooltip: SharedString = match &self.update_available {
            Some(info) => format!("{} (v{})", s.update_available_prefix, info.version).into(),
            None => format!("{} (v{CURRENT_VERSION})", s.tooltip_update).into(),
        };
        let snip_tooltip: SharedString = s.tooltip_snip_text(self.settings.capture_hotkey).into();
        let palette_tooltip: SharedString = s.tooltip_palette.into();
        let settings_tooltip: SharedString = s.tooltip_settings.into();
        let engine_tooltip: SharedString = s.tooltip_ocr_engine.into();
        let quick_tooltip: SharedString = s.tooltip_quick_mode.into();
        let append_tooltip: SharedString = s.tooltip_append_mode.into();
        let quick_on = self.settings.quick_mode;
        let append_on = self.settings.append_mode;
        let ocr_engine_label = self.current_ocr_engine_badge(s);
        let ppocr_active = self.is_ppocr_effectively_active() && self.model_status.is_installed();
        let theme_label = if t.is_dark { "Dark" } else { "Light" };
        let ui_lang_code = self.settings.ui_language.code();

        div()
            .w_full()
            .h(px(46.0))
            .px(px(10.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(6.0))
            .bg(t.bar_bg)
            .border_b_1()
            .border_color(t.border)
            .child(
                // Left: Brand + 3 primary input actions + Quick/Append mode toggles
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .flex_shrink_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .mr(px(2.0))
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
                                    .text_size(px(13.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child("KiriOCR"),
                            ),
                    )
                    .child(
                        div()
                            .id("btn-snip-ocr")
                            .h(px(28.0))
                            .px(px(9.0))
                            .rounded(px(6.0))
                            .bg(t.accent)
                            .hover(|st| st.bg(t.accent_hover))
                            .cursor(CursorStyle::PointingHand)
                            .flex()
                            .items_center()
                            .text_size(px(12.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(t.accent_text)
                            .when(show_tooltips, |el| {
                                el.tooltip(move |_, cx| {
                                    let text = snip_tooltip.clone();
                                    cx.new(|_| HoverTooltip { text, theme: t }).into()
                                })
                            })
                            .on_click(cx.listener(|this, ev: &gpui::ClickEvent, _, cx| {
                                this.start_snip_ocr(ev.modifiers().shift, cx);
                            }))
                            .child(s.btn_snip),
                    )
                    .child(
                        div()
                            .id("btn-paste-ocr")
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
                            .text_size(px(12.0))
                            .text_color(t.text_primary)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.start_clipboard_ocr(false, cx);
                            }))
                            .child(s.btn_paste),
                    )
                    .child(
                        div()
                            .id("btn-open-image")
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
                            .text_size(px(12.0))
                            .text_color(t.text_primary)
                            .on_click(cx.listener(|this, _, _, cx| this.open_image_dialog(cx)))
                            .child(s.btn_open),
                    )
                    .child(
                        div()
                            .id("btn-toggle-quick")
                            .h(px(28.0))
                            .px(px(7.0))
                            .rounded(px(6.0))
                            .bg(if quick_on { t.accent_soft } else { t.card_bg })
                            .border_1()
                            .border_color(if quick_on { t.accent } else { t.border })
                            .hover(|st| st.bg(t.card_hover).border_color(t.accent))
                            .cursor(CursorStyle::PointingHand)
                            .flex()
                            .items_center()
                            .text_size(px(11.5))
                            .font_weight(if quick_on {
                                gpui::FontWeight::SEMIBOLD
                            } else {
                                gpui::FontWeight::NORMAL
                            })
                            .text_color(if quick_on { t.accent } else { t.text_secondary })
                            .when(show_tooltips, |el| {
                                el.tooltip(move |_, cx| {
                                    let text = quick_tooltip.clone();
                                    cx.new(|_| HoverTooltip { text, theme: t }).into()
                                })
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_quick_mode(cx)))
                            .gap(px(5.0))
                            .child(
                                div()
                                    .size(px(6.0))
                                    .rounded(px(999.0))
                                    .bg(if quick_on { t.accent } else { t.text_muted }),
                            )
                            .child(s.btn_quick_mode),
                    )
                    .child(
                        div()
                            .id("btn-toggle-append")
                            .h(px(28.0))
                            .px(px(7.0))
                            .rounded(px(6.0))
                            .bg(if append_on { t.warning_bg } else { t.card_bg })
                            .border_1()
                            .border_color(if append_on { t.warning } else { t.border })
                            .hover(|st| st.bg(t.card_hover).border_color(t.warning))
                            .cursor(CursorStyle::PointingHand)
                            .flex()
                            .items_center()
                            .text_size(px(11.5))
                            .font_weight(if append_on {
                                gpui::FontWeight::SEMIBOLD
                            } else {
                                gpui::FontWeight::NORMAL
                            })
                            .text_color(if append_on { t.warning } else { t.text_secondary })
                            .when(show_tooltips, |el| {
                                el.tooltip(move |_, cx| {
                                    let text = append_tooltip.clone();
                                    cx.new(|_| HoverTooltip { text, theme: t }).into()
                                })
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_append_mode(cx)))
                            .child(s.btn_append_mode),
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
                            .id("btn-command-palette")
                            .h(px(28.0))
                            .px(px(7.0))
                            .rounded(px(6.0))
                            .bg(if self.palette.open {
                                t.accent_soft
                            } else {
                                t.card_bg
                            })
                            .border_1()
                            .border_color(if self.palette.open {
                                t.accent
                            } else {
                                t.border
                            })
                            .hover(|st| st.bg(t.card_hover).border_color(t.accent))
                            .cursor(CursorStyle::PointingHand)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(11.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(if self.palette.open {
                                t.accent
                            } else {
                                t.text_secondary
                            })
                            .when(show_tooltips, |el| {
                                el.tooltip(move |_, cx| {
                                    let text = palette_tooltip.clone();
                                    cx.new(|_| HoverTooltip { text, theme: t }).into()
                                })
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_palette(window, cx);
                            }))
                            .child(">_"),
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
                                this.sendto_registered = sendto::is_registered();
                                this.overlay = if this.overlay == ActiveOverlay::Settings {
                                    ActiveOverlay::None
                                } else {
                                    ActiveOverlay::Settings
                                };
                                cx.notify();
                            }))
                            .child("⚙"),
                    )
                    .when(cfg!(not(feature = "offline")), |el| {
                        #[cfg(not(feature = "offline"))]
                        {
                            el.child(
                                div()
                                    .id("btn-open-updater")
                                    .relative()
                                    .size(px(28.0))
                                    .rounded(px(6.0))
                                    .bg(if has_update { t.accent_soft } else { t.card_bg })
                                    .border_1()
                                    .border_color(
                                        if has_update || self.overlay == ActiveOverlay::Update {
                                            t.accent
                                        } else {
                                            t.border
                                        },
                                    )
                                    .hover(|st| st.bg(t.card_hover).border_color(t.accent))
                                    .cursor(CursorStyle::PointingHand)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(13.5))
                                    .text_color(if has_update {
                                        t.accent
                                    } else {
                                        t.text_secondary
                                    })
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
                            )
                        }
                        #[cfg(feature = "offline")]
                        {
                            el
                        }
                    }),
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

        let has_preview = self.source_preview.read(cx).has_image();
        let preview_open = has_preview && self.settings.show_source_preview;
        let preview_box_count = self.source_preview.read(cx).box_count();
        let show_tooltips = self.overlay == ActiveOverlay::None && !self.palette.open;
        let preview_tooltip: SharedString = s.tooltip_preview_toggle.into();
        let smart_chip = detect_smart_chip(&current_text, self.active_doc.as_ref());
        let has_content = !current_text.trim().is_empty() || self.active_doc.is_some();
        let show_onboarding = !has_content && !self.is_ocr_running;
        let try_sample_tooltip: SharedString = s.onboarding_try_sample_tooltip.into();
        let primary_shortcut_key = if self.settings.capture_hotkey.is_enabled() {
            self.settings.capture_hotkey.display_label()
        } else {
            "Ctrl+V"
        };
        let primary_shortcut_label = if self.settings.capture_hotkey.is_enabled() {
            s.onboarding_shortcut_snip
        } else {
            s.onboarding_shortcut_paste
        };

        let modes = [
            ("mode-standard", FormatMode::Standard, s.tab_standard, s.mode_standard),
            ("mode-single", FormatMode::SingleLine, s.tab_single_line, s.mode_single_line),
            ("mode-table", FormatMode::TableTsv, s.tab_table_tsv, s.mode_table_tsv),
            ("mode-markdown", FormatMode::Markdown, s.tab_markdown, s.mode_markdown),
            ("mode-code", FormatMode::CodeSerial, s.tab_code_serial, s.mode_code_serial),
        ];

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                // Mode selector + Preview toggle + stats + Copy button
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .flex_shrink_0()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(2.0))
                                    .p(px(2.0))
                                    .rounded(px(7.0))
                                    .bg(t.bar_bg)
                                    .border_1()
                                    .border_color(t.border)
                                    .children(modes.into_iter().map(|(id, mode, tab_label, full_label)| {
                                        let active = self.settings.format_mode == mode;
                                        let tip: SharedString = full_label.into();
                                        div()
                                            .id(id)
                                            .h(px(24.0))
                                            .px(px(7.0))
                                            .rounded(px(5.0))
                                            .bg(if active {
                                                t.accent
                                            } else {
                                                gpui::rgba(0x00000000).into()
                                            })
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
                                            .flex_shrink_0()
                                            .text_size(px(11.0))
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
                                            .when(show_tooltips, |btn| {
                                                btn.tooltip(move |_, cx| {
                                                    let text = tip.clone();
                                                    cx.new(|_| HoverTooltip { text, theme: t }).into()
                                                })
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.set_format_mode(mode, cx);
                                            }))
                                            .child(tab_label)
                                    })),
                            )
                            .when(has_preview, |el| {
                                el.child(
                                    div()
                                        .id("btn-toggle-preview")
                                        .h(px(28.0))
                                        .px(px(8.0))
                                        .rounded(px(6.0))
                                        .bg(if preview_open {
                                            t.accent_soft
                                        } else {
                                            t.card_bg
                                        })
                                        .border_1()
                                        .border_color(if preview_open {
                                            t.accent
                                        } else {
                                            t.border
                                        })
                                        .hover(|st| st.bg(t.card_hover).border_color(t.accent))
                                        .cursor(CursorStyle::PointingHand)
                                        .flex()
                                        .items_center()
                                        .flex_shrink_0()
                                        .text_size(px(11.5))
                                        .font_weight(if preview_open {
                                            gpui::FontWeight::SEMIBOLD
                                        } else {
                                            gpui::FontWeight::NORMAL
                                        })
                                        .text_color(if preview_open {
                                            t.accent
                                        } else {
                                            t.text_secondary
                                        })
                                        .when(show_tooltips, |btn| {
                                            btn.tooltip(move |_, cx| {
                                                let text = preview_tooltip.clone();
                                                cx.new(|_| HoverTooltip { text, theme: t }).into()
                                            })
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.toggle_source_preview(cx);
                                        }))
                                        .child(s.btn_preview_toggle),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .flex_shrink_0()
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(t.text_muted)
                                    .flex_shrink_0()
                                    .child(stats_label),
                            )
                            .child(
                                div()
                                    .id("btn-copy-result")
                                    .h(px(28.0))
                                    .px(px(10.0))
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
                                    .text_size(px(11.5))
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
            .when(has_content, |el| {
                // Quick-export strip: 1-click Markdown / Excel TSV copy + smart URL/table chip
                let is_table_chip = matches!(smart_chip, Some(SmartActionChip::CopyTableTsv));
                let url_chip = match smart_chip {
                    Some(SmartActionChip::OpenUrl(url)) => Some(url),
                    _ => None,
                };
                el.child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .min_w_0()
                                .when_some(url_chip, |row, url| {
                                    let label = format!(
                                        "↗ {} · {}",
                                        s.smart_open_url,
                                        compact_url_label(&url, 28)
                                    );
                                    row.child(
                                        div()
                                            .id("smart-chip-url")
                                            .h(px(23.0))
                                            .px(px(8.0))
                                            .rounded(px(999.0))
                                            .bg(t.accent_soft)
                                            .border_1()
                                            .border_color(t.accent)
                                            .hover(|st| st.bg(t.card_hover))
                                            .cursor(CursorStyle::PointingHand)
                                            .flex()
                                            .items_center()
                                            .text_size(px(10.5))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(t.accent)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.open_smart_url(&url, cx);
                                            }))
                                            .child(label),
                                    )
                                })
                                .when(is_table_chip, |row| {
                                    row.child(
                                        div()
                                            .id("smart-chip-table")
                                            .h(px(23.0))
                                            .px(px(8.0))
                                            .rounded(px(999.0))
                                            .bg(t.accent_soft)
                                            .border_1()
                                            .border_color(t.accent)
                                            .hover(|st| st.bg(t.card_hover))
                                            .cursor(CursorStyle::PointingHand)
                                            .flex()
                                            .items_center()
                                            .gap(px(5.0))
                                            .flex_shrink_0()
                                            .text_size(px(10.5))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(t.accent)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.set_format_mode_internal(
                                                    FormatMode::TableTsv,
                                                    true,
                                                    cx,
                                                );
                                            }))
                                            .child(
                                                div()
                                                    .size(px(6.0))
                                                    .rounded(px(2.0))
                                                    .bg(t.accent),
                                            )
                                            .child(s.smart_table_tsv),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .flex_shrink_0()
                                .child(
                                    div()
                                        .id("btn-quick-copy-md")
                                        .h(px(23.0))
                                        .px(px(8.0))
                                        .rounded(px(5.0))
                                        .bg(t.card_bg)
                                        .border_1()
                                        .border_color(t.border)
                                        .hover(|st| st.bg(t.card_hover).border_color(t.accent))
                                        .cursor(CursorStyle::PointingHand)
                                        .flex()
                                        .items_center()
                                        .flex_shrink_0()
                                        .text_size(px(10.5))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(t.text_secondary)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.copy_formatted_as(FormatMode::Markdown, cx);
                                        }))
                                        .child(s.btn_copy_markdown),
                                )
                                .child(
                                    div()
                                        .id("btn-quick-copy-tsv")
                                        .h(px(23.0))
                                        .px(px(8.0))
                                        .rounded(px(5.0))
                                        .bg(t.card_bg)
                                        .border_1()
                                        .border_color(t.border)
                                        .hover(|st| st.bg(t.card_hover).border_color(t.accent))
                                        .cursor(CursorStyle::PointingHand)
                                        .flex()
                                        .items_center()
                                        .flex_shrink_0()
                                        .text_size(px(10.5))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(t.text_secondary)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.copy_formatted_as(FormatMode::TableTsv, cx);
                                        }))
                                        .child(s.btn_copy_tsv),
                                ),
                        ),
                )
            })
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
            .when(show_onboarding, |el| {
                // 3-second zero-learning onboarding card on empty state
                el.child(
                    div()
                        .id("empty-onboarding-card")
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .p(px(18.0))
                        .rounded(px(10.0))
                        .bg(t.panel_bg)
                        .border_1()
                        .border_color(t.border_subtle)
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child(s.onboarding_title),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(t.text_muted)
                                        .child(s.onboarding_subtitle),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .id("btn-try-sample")
                                        .h(px(34.0))
                                        .px(px(14.0))
                                        .rounded(px(7.0))
                                        .bg(t.accent)
                                        .hover(|st| st.bg(t.accent_hover))
                                        .cursor(CursorStyle::PointingHand)
                                        .flex()
                                        .items_center()
                                        .flex_shrink_0()
                                        .text_size(px(12.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(t.accent_text)
                                        .when(show_tooltips, |btn| {
                                            btn.tooltip(move |_, cx| {
                                                let text = try_sample_tooltip.clone();
                                                cx.new(|_| HoverTooltip { text, theme: t }).into()
                                            })
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.start_sample_ocr(cx);
                                        }))
                                        .child(s.onboarding_try_sample),
                                )
                                .child(
                                    div()
                                        .id("btn-onboarding-open")
                                        .h(px(34.0))
                                        .px(px(12.0))
                                        .rounded(px(7.0))
                                        .bg(t.card_bg)
                                        .border_1()
                                        .border_color(t.border)
                                        .hover(|st| st.bg(t.card_hover).border_color(t.border_subtle))
                                        .cursor(CursorStyle::PointingHand)
                                        .flex()
                                        .items_center()
                                        .flex_shrink_0()
                                        .text_size(px(12.0))
                                        .text_color(t.text_primary)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.open_image_dialog(cx);
                                        }))
                                        .child(s.onboarding_shortcut_open),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .gap(px(14.0))
                                .pt(px(2.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(5.0))
                                        .child(keycap(primary_shortcut_key, t))
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(t.text_muted)
                                                .child(primary_shortcut_label),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(5.0))
                                        .child(keycap("Ctrl+O", t))
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(t.text_muted)
                                                .child(s.onboarding_shortcut_open),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(5.0))
                                        .child(keycap("Ctrl+K", t))
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(t.text_muted)
                                                .child(s.onboarding_shortcut_palette),
                                        ),
                                ),
                        ),
                )
            })
            .when(!show_onboarding, |el| {
                el.child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .flex()
                        .flex_row()
                        .gap(px(8.0))
                        .when(preview_open, |el| {
                            el.child(
                                div()
                                    .w(gpui::relative(0.44))
                                    .min_w(px(180.0))
                                    .h_full()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(6.0))
                                            .child(
                                                div()
                                                    .text_size(px(11.0))
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(t.text_secondary)
                                                    .flex_shrink_0()
                                                    .child(format!(
                                                        "{} ({preview_box_count})",
                                                        s.preview_header_title
                                                    )),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(10.5))
                                                    .text_color(t.text_muted)
                                                    .overflow_hidden()
                                                    .child(s.preview_header_hint),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_h_0()
                                            .w_full()
                                            .child(self.source_preview.clone()),
                                    ),
                            )
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .min_h_0()
                                .h_full()
                                .child(self.result_editor.clone()),
                        ),
                )
            })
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
        let has_unpinned = self.history.entries.iter().any(|e| !e.pinned);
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
                    .when(has_unpinned, |el| {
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
                        let is_pinned = entry.pinned;
                        let id = entry.id;
                        let rel = format_relative_time(entry.timestamp_epoch, now, s.is_ja);
                        let src_short = truncate_chars(&entry.source_label, 14);
                        let preview = truncate_chars(&entry.text.replace(['\r', '\n', '\t'], " "), 48);
                        let thumb_img = entry
                            .thumb_file
                            .as_deref()
                            .and_then(|tf| self.thumb_cache.get(tf).cloned());
                        let show_tooltips = self.overlay == ActiveOverlay::None;
                        let pin_tooltip: SharedString = if is_pinned {
                            s.tooltip_unpin_entry.into()
                        } else {
                            s.tooltip_pin_entry.into()
                        };

                        div()
                            .id(("hist-card", id))
                            .w_full()
                            .p(px(7.0))
                            .rounded(px(7.0))
                            .bg(if is_selected {
                                t.card_selected
                            } else {
                                t.card_bg
                            })
                            .border_1()
                            .border_color(if is_selected {
                                t.accent
                            } else if is_pinned {
                                t.warning
                            } else {
                                t.border
                            })
                            .hover(|st| st.bg(t.card_hover).border_color(t.border_subtle))
                            .cursor(CursorStyle::PointingHand)
                            .flex()
                            .flex_col()
                            .gap(px(5.0))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.select_history_entry(id, cx);
                            }))
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .items_start()
                                    .gap(px(7.0))
                                    .when_some(thumb_img, |el, render_img| {
                                        el.child(
                                            div()
                                                .w(px(46.0))
                                                .h(px(36.0))
                                                .flex_shrink_0()
                                                .rounded(px(4.0))
                                                .bg(t.bar_bg)
                                                .border_1()
                                                .border_color(t.border)
                                                .overflow_hidden()
                                                .child(
                                                    img(render_img)
                                                        .size_full()
                                                        .object_fit(ObjectFit::Cover),
                                                ),
                                        )
                                    })
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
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
                                                            .text_size(px(10.5))
                                                            .font_weight(gpui::FontWeight::MEDIUM)
                                                            .text_color(t.text_secondary)
                                                            .child(src_short),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_shrink_0()
                                                            .text_size(px(10.0))
                                                            .text_color(t.text_muted)
                                                            .child(rel),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .w_full()
                                                    .text_size(px(11.0))
                                                    .line_height(px(15.0))
                                                    .text_color(t.text_primary)
                                                    .child(preview),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_size(px(10.0))
                                            .text_color(t.text_muted)
                                            .child(format!(
                                                "{} · {}",
                                                truncate_chars(&entry.ocr_language, 10),
                                                mode_label(entry.mode, s)
                                            )),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(3.0))
                                            .flex_shrink_0()
                                            .child(
                                                div()
                                                    .id(("hist-pin", id))
                                                    .px(px(5.0))
                                                    .py(px(1.0))
                                                    .rounded(px(4.0))
                                                    .bg(if is_pinned {
                                                        t.warning_bg
                                                    } else {
                                                        gpui::rgba(0x00000000).into()
                                                    })
                                                    .hover(|st| st.bg(t.warning_bg).text_color(t.warning))
                                                    .text_size(px(11.0))
                                                    .text_color(if is_pinned {
                                                        t.warning
                                                    } else {
                                                        t.text_muted
                                                    })
                                                    .when(show_tooltips, |btn| {
                                                        btn.tooltip(move |_, cx| {
                                                            let text = pin_tooltip.clone();
                                                            cx.new(|_| HoverTooltip { text, theme: t })
                                                                .into()
                                                        })
                                                    })
                                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                        cx.stop_propagation();
                                                    })
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.toggle_pin_history_entry(id, cx);
                                                    }))
                                                    .child(if is_pinned { "★" } else { "☆" }),
                                            )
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
                    .child(s.status_hotkey_hint_text(self.settings.capture_hotkey))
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
            #[cfg(not(feature = "offline"))]
            ActiveOverlay::Update => Some(self.render_update_modal(t, s, cx).into_any_element()),
        }
    }

    fn render_ocr_lang_modal(
        &self,
        t: Theme,
        s: &Strings,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let busy = self.is_overlay_locked();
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

        #[cfg(not(feature = "offline"))]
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

        #[cfg(feature = "offline")]
        let model_section: gpui::AnyElement = match &self.model_status {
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
                        .child(format!(
                            "{}: {}",
                            s.model_cache_label,
                            truncate_chars(&cache_dir_str, 58)
                        )),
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
                    .gap(px(6.0))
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
                    .into_any_element()
            }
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
        let quick_mode = self.settings.quick_mode;
        let close_to_tray = self.settings.close_to_tray;
        #[cfg(not(feature = "offline"))]
        let auto_update = self.settings.auto_check_updates;
        let current_hotkey = self.settings.capture_hotkey;
        let sendto_reg = self.sendto_registered;
        let conflict_msg = self
            .hotkey_conflict
            .filter(|&hk| hk == current_hotkey && hk.is_enabled())
            .map(|hk| s.hotkey_conflict_inline(hk));

        type ToggleAction = Box<dyn Fn(&mut MainView, &mut Context<MainView>)>;
        let toggle_row = |id: &'static str,
                          title: &'static str,
                          desc: SharedString,
                          checked: bool,
                          on_toggle: ToggleAction| {
            div()
                .id(id)
                .w_full()
                .p(px(9.0))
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

        let hotkey_section = div()
            .w_full()
            .p(px(9.0))
            .rounded(px(7.0))
            .bg(t.card_bg)
            .border_1()
            .border_color(if conflict_msg.is_some() {
                t.warning
            } else {
                t.border
            })
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(t.text_primary)
                            .child(s.setting_capture_hotkey),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(t.text_muted)
                            .child(s.setting_capture_hotkey_desc),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .children(CaptureHotkey::ALL.into_iter().map(|preset| {
                        let active = current_hotkey == preset;
                        let btn_id = match preset {
                            CaptureHotkey::CtrlAltK => "hotkey-preset-ctrl-alt-k",
                            CaptureHotkey::CtrlAltO => "hotkey-preset-ctrl-alt-o",
                            CaptureHotkey::AltShiftO => "hotkey-preset-alt-shift-o",
                            CaptureHotkey::Off => "hotkey-preset-off",
                        };
                        div()
                            .id(btn_id)
                            .flex_1()
                            .h(px(28.0))
                            .px(px(6.0))
                            .rounded(px(6.0))
                            .bg(if active { t.accent } else { t.panel_bg })
                            .border_1()
                            .border_color(if active { t.accent } else { t.border })
                            .hover(|st| {
                                if active {
                                    st.bg(t.accent_hover)
                                } else {
                                    st.bg(t.card_hover).border_color(t.accent)
                                }
                            })
                            .cursor(CursorStyle::PointingHand)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(11.5))
                            .font_weight(if active {
                                gpui::FontWeight::SEMIBOLD
                            } else {
                                gpui::FontWeight::MEDIUM
                            })
                            .text_color(if active {
                                t.accent_text
                            } else {
                                t.text_primary
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.select_capture_hotkey(preset, cx);
                            }))
                            .child(preset.display_label())
                    })),
            )
            .when_some(conflict_msg, |el, msg| {
                el.child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.warning)
                        .child(msg),
                )
            });

        let sendto_section = div()
            .w_full()
            .p(px(9.0))
            .rounded(px(7.0))
            .bg(t.card_bg)
            .border_1()
            .border_color(if sendto_reg { t.success } else { t.border })
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.0))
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
                            .child(s.sendto_section_title),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(if sendto_reg { t.success } else { t.text_muted })
                            .child(if sendto_reg {
                                s.sendto_status_registered
                            } else {
                                s.sendto_status_not_registered
                            }),
                    ),
            )
            .child(
                div()
                    .id("btn-sendto-toggle")
                    .flex_shrink_0()
                    .h(px(28.0))
                    .px(px(10.0))
                    .rounded(px(6.0))
                    .bg(if sendto_reg {
                        t.danger_bg
                    } else {
                        t.accent_soft
                    })
                    .border_1()
                    .border_color(if sendto_reg { t.danger } else { t.accent })
                    .hover(|st| st.bg(t.card_hover))
                    .cursor(CursorStyle::PointingHand)
                    .flex()
                    .items_center()
                    .text_size(px(11.5))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(if sendto_reg { t.danger } else { t.accent })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_sendto(cx);
                    }))
                    .child(if sendto_reg {
                        s.sendto_btn_unregister
                    } else {
                        s.sendto_btn_register
                    }),
            );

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
                    .w(px(476.0))
                    .max_h(px(416.0))
                    .p(px(14.0))
                    .rounded(px(10.0))
                    .bg(t.panel_bg)
                    .border_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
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
                    .child(
                        div()
                            .id("settings-modal-scroll")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(hotkey_section)
                            .child(sendto_section)
                            .child(toggle_row(
                                "toggle-auto-copy",
                                s.setting_auto_copy,
                                s.setting_auto_copy_desc.into(),
                                auto_copy,
                                Box::new(|this, cx| {
                                    this.settings.auto_copy = !this.settings.auto_copy;
                                    this.persist_settings();
                                    cx.notify();
                                }),
                            ))
                            .child(toggle_row(
                                "toggle-quick-mode-setting",
                                s.setting_quick_mode,
                                s.setting_quick_mode_desc.into(),
                                quick_mode,
                                Box::new(|this, cx| {
                                    this.toggle_quick_mode(cx);
                                }),
                            ))
                            .child(toggle_row(
                                "toggle-close-to-tray",
                                s.setting_close_to_tray,
                                s.setting_close_to_tray_desc_text(current_hotkey).into(),
                                close_to_tray,
                                Box::new(|this, cx| {
                                    this.settings.close_to_tray = !this.settings.close_to_tray;
                                    this.persist_settings();
                                    cx.notify();
                                }),
                            ))
                            .when(cfg!(not(feature = "offline")), |el| {
                                #[cfg(not(feature = "offline"))]
                                {
                                    el.child(toggle_row(
                                        "toggle-auto-update",
                                        s.setting_auto_update,
                                        s.setting_auto_update_desc.into(),
                                        auto_update,
                                        Box::new(|this, cx| {
                                            this.settings.auto_check_updates =
                                                !this.settings.auto_check_updates;
                                            this.persist_settings();
                                            cx.notify();
                                        }),
                                    ))
                                }
                                #[cfg(feature = "offline")]
                                {
                                    el
                                }
                            }),
                    )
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

    #[cfg(not(feature = "offline"))]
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
            .on_action(cx.listener(|this, _: &TriggerSnipCtrlAltK, _, cx| {
                if this.settings.capture_hotkey == CaptureHotkey::CtrlAltK {
                    this.start_snip_ocr(false, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &TriggerSnipCtrlAltO, _, cx| {
                if this.settings.capture_hotkey == CaptureHotkey::CtrlAltO {
                    this.start_snip_ocr(false, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &TriggerSnipAltShiftO, _, cx| {
                if this.settings.capture_hotkey == CaptureHotkey::AltShiftO {
                    this.start_snip_ocr(false, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &TriggerPasteOcr, _, cx| {
                this.start_clipboard_ocr(false, cx);
            }))
            .on_action(cx.listener(|this, _: &TriggerOpenImage, _, cx| {
                this.open_image_dialog(cx);
            }))
            .on_action(cx.listener(|this, _: &TriggerCopyAll, _, cx| {
                let txt = this.result_editor.read(cx).text().to_string();
                this.copy_to_clipboard(&txt, None, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleCommandPalette, window, cx| {
                this.toggle_palette(window, cx);
            }))
            .on_action(cx.listener(|this, _: &CloseOverlay, window, cx| {
                if this.palette.open {
                    this.close_palette(window, cx);
                } else if this.overlay != ActiveOverlay::None && !this.is_overlay_locked() {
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
            .children(if self.palette.open {
                let items = self.build_palette_items(cx);
                let labels = PaletteLabels {
                    empty_message: s.palette_empty.into(),
                    hint_navigate: s.palette_hint_navigate.into(),
                    hint_run: s.palette_hint_run.into(),
                    hint_close: s.palette_hint_close.into(),
                };
                render_command_palette(
                    &self.palette,
                    &items,
                    t,
                    labels,
                    |this, window, cx| this.close_palette(window, cx),
                    |this, _: &PaletteSelectPrev, _, cx| {
                        let items = this.build_palette_items(cx);
                        let len = filter_items(&items, this.palette.query(cx)).len();
                        this.palette.move_selection(-1, len);
                        cx.notify();
                    },
                    |this, _: &PaletteSelectNext, _, cx| {
                        let items = this.build_palette_items(cx);
                        let len = filter_items(&items, this.palette.query(cx)).len();
                        this.palette.move_selection(1, len);
                        cx.notify();
                    },
                    |this, pos, cx| {
                        if this.palette.selected_index != pos {
                            this.palette.selected_index = pos;
                            cx.notify();
                        }
                    },
                    |this, action, window, cx| {
                        this.execute_palette_action(action, window, cx);
                    },
                    cx,
                )
            } else {
                None
            })
    }
}
