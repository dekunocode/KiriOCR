//! Bilingual UI strings (Japanese / English).

use crate::formatter::FormatMode;
use crate::settings::{CaptureHotkey, UiLanguage};

pub struct Strings {
    pub is_ja: bool,
    pub btn_snip: &'static str,
    pub btn_paste: &'static str,
    pub btn_open: &'static str,
    pub btn_copy: &'static str,
    pub btn_copied: &'static str,
    pub btn_clear: &'static str,
    pub btn_close: &'static str,
    pub btn_quit: &'static str,
    pub btn_quick_mode: &'static str,
    pub btn_append_mode: &'static str,
    pub btn_preview_toggle: &'static str,
    pub tooltip_quick_mode: &'static str,
    pub tooltip_append_mode: &'static str,
    pub tooltip_preview_toggle: &'static str,
    pub preview_header_title: &'static str,
    pub preview_header_hint: &'static str,
    pub status_line_copied_prefix: &'static str,
    pub status_appended_copied: &'static str,
    pub status_cleared_unpinned: &'static str,
    pub smart_open_url: &'static str,
    pub smart_table_tsv: &'static str,
    pub status_url_opened: &'static str,
    pub toast_copied_header: &'static str,
    pub toast_appended_header: &'static str,
    pub toast_btn_single_line: &'static str,
    pub toast_btn_table_tsv: &'static str,
    pub toast_btn_open_edit: &'static str,
    pub tooltip_pin_entry: &'static str,
    pub tooltip_unpin_entry: &'static str,
    pub snip_append_hint: &'static str,
    pub setting_quick_mode: &'static str,
    pub setting_quick_mode_desc: &'static str,
    pub mode_standard: &'static str,
    pub mode_single_line: &'static str,
    pub mode_table_tsv: &'static str,
    pub history_title: &'static str,
    pub history_search_placeholder: &'static str,
    pub history_empty: &'static str,
    pub history_no_match: &'static str,
    pub editor_placeholder: &'static str,
    pub status_processing: &'static str,
    pub status_copied: &'static str,
    pub status_ocr_done_copied: &'static str,
    pub status_ocr_done: &'static str,
    pub status_no_text: &'static str,
    pub status_snip_cancelled: &'static str,
    pub ocr_lang_auto: &'static str,
    pub ocr_lang_title: &'static str,
    pub ocr_lang_missing_ja: &'static str,
    pub ocr_lang_none: &'static str,
    pub ocr_engine_modal_title: &'static str,
    pub ocr_engine_section: &'static str,
    pub ocr_engine_auto: &'static str,
    pub ocr_engine_auto_desc: &'static str,
    pub ocr_engine_onnx: &'static str,
    pub ocr_engine_onnx_desc: &'static str,
    pub ocr_engine_windows: &'static str,
    pub ocr_engine_windows_desc: &'static str,
    pub model_section_title: &'static str,
    pub model_status_not_installed: &'static str,
    pub model_status_incomplete: &'static str,
    pub model_status_installed: &'static str,
    pub model_btn_download: &'static str,
    pub model_btn_retry: &'static str,
    pub model_btn_delete: &'static str,
    pub model_downloading: &'static str,
    pub model_verifying: &'static str,
    pub model_downloaded_toast: &'static str,
    pub model_deleted_toast: &'static str,
    pub model_cache_label: &'static str,
    pub snip_hint: &'static str,
    pub drop_hint: &'static str,
    pub settings_title: &'static str,
    pub setting_capture_hotkey: &'static str,
    pub setting_capture_hotkey_desc: &'static str,
    pub setting_auto_copy: &'static str,
    pub setting_auto_copy_desc: &'static str,
    pub setting_close_to_tray: &'static str,
    pub setting_auto_update: &'static str,
    pub setting_auto_update_desc: &'static str,
    pub tooltip_update: &'static str,
    pub tooltip_settings: &'static str,
    pub tooltip_ocr_engine: &'static str,
    pub update_title: &'static str,
    pub update_checking: &'static str,
    pub update_up_to_date: &'static str,
    pub update_available_prefix: &'static str,
    pub update_download_now: &'static str,
    pub update_open_page: &'static str,
    pub update_recheck: &'static str,
    pub update_downloading: &'static str,
    pub update_verifying: &'static str,
    pub update_ready: &'static str,
    pub update_restart_now: &'static str,
    pub update_no_self_asset: &'static str,
    pub source_clipboard: &'static str,
    pub source_region_prefix: &'static str,
    pub dialog_open_title: &'static str,
    pub dialog_filter_images: &'static str,
}

pub fn strings(lang: UiLanguage) -> Strings {
    match lang {
        UiLanguage::Ja => Strings {
            is_ja: true,
            btn_snip: "範囲OCR",
            btn_paste: "貼付",
            btn_open: "画像",
            btn_copy: "コピー",
            btn_copied: "コピー済",
            btn_clear: "全消去",
            btn_close: "閉じる",
            btn_quit: "KiriOCR を終了",
            btn_quick_mode: "クイック",
            btn_append_mode: "+追記",
            btn_preview_toggle: "元画像",
            tooltip_quick_mode: "クイックモード: 画面範囲OCR後にメイン画面を出さず即コピー＆3秒ミニ通知",
            tooltip_append_mode: "連続スニップ（追記モード）: 直前のOCR結果の末尾へ改行追記（Shift+ドラッグでも可）",
            tooltip_preview_toggle: "元画像プレビューとボックス連動の表示切替",
            preview_header_title: "元画像プレビュー",
            preview_header_hint: "枠をクリックで1行コピー",
            status_line_copied_prefix: "行コピー",
            status_appended_copied: "追記OCR完了 · 結合テキストをコピーしました",
            status_cleared_unpinned: "ピン留め以外の履歴を削除しました",
            smart_open_url: "URLを開く",
            smart_table_tsv: "表を検出 → TSVでコピー",
            status_url_opened: "URLをブラウザで開きました",
            toast_copied_header: "コピー完了",
            toast_appended_header: "追記コピー完了",
            toast_btn_single_line: "1行",
            toast_btn_table_tsv: "表TSV",
            toast_btn_open_edit: "開いて編集",
            tooltip_pin_entry: "ピン留め（上位固定・上限保護）",
            tooltip_unpin_entry: "ピン留めを解除",
            snip_append_hint: " [追記モード] ドラッグでOCR範囲を選択 · 末尾へ自動追記 · Escでキャンセル ",
            setting_quick_mode: "クイックモード（サイレント即コピー＋3秒ミニ通知）",
            setting_quick_mode_desc: "範囲OCR完了時にメイン画面を出さず即コピーし、画面右下に3秒のミニカードを表示します",
            mode_standard: "標準",
            mode_single_line: "1行連結",
            mode_table_tsv: "表 (TSV)",
            history_title: "履歴",
            history_search_placeholder: "履歴を検索...",
            history_empty: "まだOCR履歴はありません",
            history_no_match: "一致する履歴がありません",
            editor_placeholder: "ここに OCR 結果が表示されます（編集可能）",
            status_processing: "OCR 解析中...",
            status_copied: "クリップボードにコピーしました",
            status_ocr_done_copied: "OCR完了 · 自動コピーしました",
            status_ocr_done: "OCR完了",
            status_no_text: "文字が検出されませんでした",
            status_snip_cancelled: "範囲選択をキャンセルしました",
            ocr_lang_auto: "自動",
            ocr_lang_title: "Windows OCR 認識言語 (フォールバック)",
            ocr_lang_missing_ja: "日本語 OCR パックが未導入です（PP-OCR モデルを導入するか Windows 設定で日本語を追加できます）",
            ocr_lang_none: "Windows OCR 言語パックが見つかりません",
            ocr_engine_modal_title: "OCR エンジン & ローカルモデル",
            ocr_engine_section: "認識エンジン",
            ocr_engine_auto: "自動（高精度 PP-OCR 優先 / WinOCR フォールバック）",
            ocr_engine_auto_desc: "モデル導入済みなら PP-OCRv6、未導入時は前処理強化 Windows OCR を使用",
            ocr_engine_onnx: "高精度ローカル ONNX (PP-OCRv6 Small)",
            ocr_engine_onnx_desc: "日本語・英語を含む50言語を高精度オフライン認識（小文字・ダークUI・表に強い）",
            ocr_engine_windows: "Windows 標準 OCR（前処理強化）",
            ocr_engine_windows_desc: "モデル不要・超高速（小文字拡大・ダーク反転・余白パディング適用）",
            model_section_title: "PP-OCRv6 ローカルモデル（SHA-256 検証付き）",
            model_status_not_installed: "未導入（約 31 MB · ワンクリック自動取得・以後は完全オフライン）",
            model_status_incomplete: "一部ファイルが未完了です",
            model_status_installed: "導入済み · オフライン利用可能",
            model_btn_download: "モデルを自動ダウンロード (SHA-256検証)",
            model_btn_retry: "再試行",
            model_btn_delete: "キャッシュ削除",
            model_downloading: "ダウンロード中",
            model_verifying: "SHA-256 検証中",
            model_downloaded_toast: "PP-OCRv6 モデルの導入と SHA-256 検証が完了しました",
            model_deleted_toast: "PP-OCRv6 モデルキャッシュを削除しました",
            model_cache_label: "保存先",
            snip_hint: " ドラッグで OCR 範囲を選択 · Esc / 右クリックでキャンセル ",
            drop_hint: "ここに画像ファイルをドロップして OCR を実行",
            settings_title: "設定",
            setting_capture_hotkey: "グローバルホットキー（範囲OCR）",
            setting_capture_hotkey_desc: "他アプリと衝突する場合は変更または Off にできます（再起動不要・即時反映）",
            setting_auto_copy: "OCR 完了時に自動でコピー",
            setting_auto_copy_desc: "切り抜き・貼付・モード切替時に整形後テキストを自動コピーします",
            setting_close_to_tray: "✕ ボタンでタスクトレイに格納",
            setting_auto_update: "起動時に更新を自動確認（24時間間隔）",
            setting_auto_update_desc: "GitHub Releases から最新バージョンを確認します",
            tooltip_update: "更新を確認",
            tooltip_settings: "設定",
            tooltip_ocr_engine: "OCR エンジン・PP-OCR モデル管理",
            update_title: "アップデート",
            update_checking: "最新バージョンを確認しています...",
            update_up_to_date: "最新バージョンをお使いです。",
            update_available_prefix: "新しいバージョンが利用可能です",
            update_download_now: "今すぐ更新 (SHA-256検証)",
            update_open_page: "ダウンロードページを開く",
            update_recheck: "再確認",
            update_downloading: "ダウンロード中...",
            update_verifying: "SHA-256 チェックサムを検証中...",
            update_ready: "検証完了！再起動して新バージョンを適用できます。",
            update_restart_now: "再起動して適用",
            update_no_self_asset: "このリリースには自動更新用アセットが含まれていません。配布ページからダウンロードしてください。",
            source_clipboard: "クリップボード",
            source_region_prefix: "画面範囲",
            dialog_open_title: "OCR する画像を選択",
            dialog_filter_images: "画像ファイル",
        },
        UiLanguage::En => Strings {
            is_ja: false,
            btn_snip: "Snip OCR",
            btn_paste: "Paste",
            btn_open: "Open",
            btn_copy: "Copy",
            btn_copied: "Copied",
            btn_clear: "Clear",
            btn_close: "Close",
            btn_quit: "Quit KiriOCR",
            btn_quick_mode: "Quick",
            btn_append_mode: "+Append",
            btn_preview_toggle: "Image",
            tooltip_quick_mode: "Quick Mode: Silent copy + 3s mini floating card without raising the main window",
            tooltip_append_mode: "Append Mode: Append new OCR results onto the previous text (or hold Shift while dragging)",
            tooltip_preview_toggle: "Toggle side-by-side source image preview & box sync",
            preview_header_title: "Source Preview",
            preview_header_hint: "Click a box to copy line",
            status_line_copied_prefix: "Copied line",
            status_appended_copied: "Appended OCR · Combined text copied",
            status_cleared_unpinned: "Cleared unpinned history items",
            smart_open_url: "Open URL",
            smart_table_tsv: "Table detected → Copy TSV",
            status_url_opened: "Opened URL in browser",
            toast_copied_header: "Copied",
            toast_appended_header: "Appended & Copied",
            toast_btn_single_line: "1-Line",
            toast_btn_table_tsv: "Table TSV",
            toast_btn_open_edit: "Open & Edit",
            tooltip_pin_entry: "Pin to top (protected from 50-item limit)",
            tooltip_unpin_entry: "Unpin item",
            snip_append_hint: " [APPEND MODE] Drag to select OCR region · Appends with newline · Esc to cancel ",
            setting_quick_mode: "Quick Mode (silent copy + 3s mini toast)",
            setting_quick_mode_desc: "After screen snip, copy immediately and show a 3-second floating mini card without raising the window",
            mode_standard: "Standard",
            mode_single_line: "1-Line",
            mode_table_tsv: "Table (TSV)",
            history_title: "History",
            history_search_placeholder: "Search history...",
            history_empty: "No OCR history yet",
            history_no_match: "No matching history",
            editor_placeholder: "OCR text appears here (editable)",
            status_processing: "Running OCR...",
            status_copied: "Copied to clipboard",
            status_ocr_done_copied: "OCR complete · Auto-copied",
            status_ocr_done: "OCR complete",
            status_no_text: "No text detected in image",
            status_snip_cancelled: "Screen snip cancelled",
            ocr_lang_auto: "Auto",
            ocr_lang_title: "Windows OCR Language (Fallback)",
            ocr_lang_missing_ja: "Japanese OCR pack not installed (download PP-OCR model or add Japanese in Windows Settings)",
            ocr_lang_none: "No Windows OCR language packs found",
            ocr_engine_modal_title: "OCR Engine & Local Models",
            ocr_engine_section: "Recognition Engine",
            ocr_engine_auto: "Auto (PP-OCR preferred / WinOCR fallback)",
            ocr_engine_auto_desc: "Uses PP-OCRv6 when cached; falls back to enhanced Windows OCR otherwise",
            ocr_engine_onnx: "High-Accuracy ONNX (PP-OCRv6 Small)",
            ocr_engine_onnx_desc: "50-language offline neural OCR (excels on small JP text, dark UI, tables)",
            ocr_engine_windows: "Windows Built-in OCR (Enhanced)",
            ocr_engine_windows_desc: "Zero-download & fast (with small-text upscale, dark inversion & padding)",
            model_section_title: "PP-OCRv6 Local Model Cache (SHA-256 Verified)",
            model_status_not_installed: "Not installed (~31 MB · 1-click download, then 100% offline)",
            model_status_incomplete: "Incomplete model cache",
            model_status_installed: "Installed · Ready for offline OCR",
            model_btn_download: "Download Models (SHA-256 Verified)",
            model_btn_retry: "Retry",
            model_btn_delete: "Delete Cache",
            model_downloading: "Downloading",
            model_verifying: "Verifying SHA-256",
            model_downloaded_toast: "PP-OCRv6 models downloaded and SHA-256 verified",
            model_deleted_toast: "PP-OCRv6 model cache deleted",
            model_cache_label: "Cache",
            snip_hint: " Drag to select OCR region · Esc or Right-click to cancel ",
            drop_hint: "Drop image file here to run OCR",
            settings_title: "Settings",
            setting_capture_hotkey: "Global Hotkey (Region OCR)",
            setting_capture_hotkey_desc: "Change or set to Off if it conflicts with another app (applies immediately)",
            setting_auto_copy: "Auto-copy after OCR",
            setting_auto_copy_desc: "Automatically copy formatted text after capture or mode switch",
            setting_close_to_tray: "Minimize to tray on close (✕)",
            setting_auto_update: "Auto-check updates on startup (24h)",
            setting_auto_update_desc: "Check GitHub Releases for newer versions once per day",
            tooltip_update: "Check for updates",
            tooltip_settings: "Settings",
            tooltip_ocr_engine: "OCR Engine & PP-OCR Model Cache",
            update_title: "Updates",
            update_checking: "Checking for updates...",
            update_up_to_date: "You are on the latest version.",
            update_available_prefix: "New version available",
            update_download_now: "Update Now (SHA-256 verified)",
            update_open_page: "Open Download Page",
            update_recheck: "Check Again",
            update_downloading: "Downloading...",
            update_verifying: "Verifying SHA-256 checksum...",
            update_ready: "Verified! Restart now to apply the new version.",
            update_restart_now: "Restart & Apply",
            update_no_self_asset: "This release does not include self-update assets. Please download from the release page.",
            source_clipboard: "Clipboard",
            source_region_prefix: "Region",
            dialog_open_title: "Select Image for OCR",
            dialog_filter_images: "Image Files",
        },
    }
}

pub fn mode_label(mode: FormatMode, s: &Strings) -> &'static str {
    match mode {
        FormatMode::Standard => s.mode_standard,
        FormatMode::SingleLine => s.mode_single_line,
        FormatMode::TableTsv => s.mode_table_tsv,
    }
}

impl Strings {
    pub fn status_ready_text(&self, hotkey: CaptureHotkey) -> String {
        match (self.is_ja, hotkey) {
            (true, CaptureHotkey::Off) => {
                "待機中 · 画面範囲切り抜き / Ctrl+V / 画像ドロップに対応".to_string()
            }
            (true, _) => format!(
                "待機中 · 画面範囲切り抜き ({}) / Ctrl+V / 画像ドロップに対応",
                hotkey.display_label()
            ),
            (false, CaptureHotkey::Off) => {
                "Ready · Snip, Paste (Ctrl+V), or drop image".to_string()
            }
            (false, _) => format!(
                "Ready · Snip ({}), Paste (Ctrl+V), or drop image",
                hotkey.display_label()
            ),
        }
    }

    pub fn status_hotkey_hint_text(&self, hotkey: CaptureHotkey) -> String {
        match (self.is_ja, hotkey) {
            (true, CaptureHotkey::Off) => "ホットキー: Off".to_string(),
            (true, _) => format!("{}: 範囲OCR", hotkey.display_label()),
            (false, CaptureHotkey::Off) => "Hotkey: Off".to_string(),
            (false, _) => format!("{}: Snip", hotkey.display_label()),
        }
    }

    pub fn tooltip_snip_text(&self, hotkey: CaptureHotkey) -> String {
        match (self.is_ja, hotkey) {
            (true, CaptureHotkey::Off) => {
                "画面範囲を切り抜いて OCR（Shift+クリックで追記モード）".to_string()
            }
            (true, _) => format!(
                "画面範囲を切り抜いて OCR ({} · Shift+クリックで追記モード)",
                hotkey.display_label()
            ),
            (false, CaptureHotkey::Off) => {
                "Capture screen region for OCR (Shift+Click for Append Mode)".to_string()
            }
            (false, _) => format!(
                "Capture screen region for OCR ({} · Shift+Click for Append Mode)",
                hotkey.display_label()
            ),
        }
    }

    pub fn setting_close_to_tray_desc_text(&self, hotkey: CaptureHotkey) -> String {
        match (self.is_ja, hotkey) {
            (true, CaptureHotkey::Off) => {
                "ウィンドウを閉じてもバックグラウンド常駐しトレイから即起動できます".to_string()
            }
            (true, _) => format!(
                "ウィンドウを閉じてもバックグラウンド常駐し {} で即起動できます",
                hotkey.display_label()
            ),
            (false, CaptureHotkey::Off) => {
                "Keep KiriOCR running in the system tray for instant tray snips".to_string()
            }
            (false, _) => format!(
                "Keep KiriOCR running in the system tray for instant {} snips",
                hotkey.display_label()
            ),
        }
    }

    pub fn hotkey_applied_toast(&self, hotkey: CaptureHotkey) -> String {
        match (self.is_ja, hotkey) {
            (true, CaptureHotkey::Off) => "グローバルホットキーを Off にしました".to_string(),
            (true, _) => format!(
                "グローバルホットキーを {} に変更しました",
                hotkey.display_label()
            ),
            (false, CaptureHotkey::Off) => "Global hotkey disabled".to_string(),
            (false, _) => format!("Global hotkey changed to {}", hotkey.display_label()),
        }
    }

    pub fn hotkey_conflict_toast(&self, hotkey: CaptureHotkey) -> String {
        if self.is_ja {
            format!(
                "{} の登録に失敗しました（他アプリと衝突している可能性があります）。設定から別キーへ変更してください",
                hotkey.display_label()
            )
        } else {
            format!(
                "Failed to register {} (may conflict with another app). Choose another preset in Settings",
                hotkey.display_label()
            )
        }
    }

    pub fn hotkey_conflict_inline(&self, hotkey: CaptureHotkey) -> String {
        if self.is_ja {
            format!(
                "⚠ {} は他アプリと衝突して登録できませんでした。別のプリセットまたは Off を選択してください。",
                hotkey.display_label()
            )
        } else {
            format!(
                "⚠ {} could not be registered (conflict with another app). Select another preset or Off.",
                hotkey.display_label()
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkey_dependent_strings_reflect_active_preset_in_ja_and_en() {
        let ja = strings(UiLanguage::Ja);
        let en = strings(UiLanguage::En);

        assert!(ja.status_hotkey_hint_text(CaptureHotkey::CtrlAltK).contains("Ctrl+Alt+K"));
        assert!(en.status_hotkey_hint_text(CaptureHotkey::CtrlAltK).contains("Ctrl+Alt+K"));
        assert!(en.status_ready_text(CaptureHotkey::CtrlAltO).contains("Ctrl+Alt+O"));
        assert!(ja.setting_close_to_tray_desc_text(CaptureHotkey::AltShiftO).contains("Alt+Shift+O"));
        assert!(!ja.status_ready_text(CaptureHotkey::Off).contains("Ctrl+Shift+O"));
        assert!(!en.status_ready_text(CaptureHotkey::Off).contains("Ctrl+Shift+O"));
        assert!(ja.status_hotkey_hint_text(CaptureHotkey::Off).contains("Off"));
        assert!(en.status_hotkey_hint_text(CaptureHotkey::Off).contains("Off"));
    }
}
