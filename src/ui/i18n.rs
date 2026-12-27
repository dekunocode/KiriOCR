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
    pub toast_btn_markdown: &'static str,
    pub toast_btn_open_edit: &'static str,
    pub tooltip_pin_entry: &'static str,
    pub tooltip_unpin_entry: &'static str,
    pub snip_append_hint: &'static str,
    pub setting_quick_mode: &'static str,
    pub setting_quick_mode_desc: &'static str,
    pub mode_standard: &'static str,
    pub mode_single_line: &'static str,
    pub mode_table_tsv: &'static str,
    pub mode_markdown: &'static str,
    pub mode_code_serial: &'static str,
    pub tab_standard: &'static str,
    pub tab_single_line: &'static str,
    pub tab_table_tsv: &'static str,
    pub tab_markdown: &'static str,
    pub tab_code_serial: &'static str,
    pub btn_copy_markdown: &'static str,
    pub btn_copy_tsv: &'static str,
    pub status_copied_markdown: &'static str,
    pub status_copied_tsv: &'static str,
    pub tooltip_palette: &'static str,
    pub sendto_section_title: &'static str,
    pub sendto_status_registered: &'static str,
    pub sendto_status_not_registered: &'static str,
    pub sendto_btn_register: &'static str,
    pub sendto_btn_unregister: &'static str,
    pub sendto_toast_registered: &'static str,
    pub sendto_toast_unregistered: &'static str,
    pub sendto_toast_failed: &'static str,
    pub onboarding_title: &'static str,
    pub onboarding_subtitle: &'static str,
    pub onboarding_try_sample: &'static str,
    pub onboarding_try_sample_tooltip: &'static str,
    pub onboarding_sample_loaded: &'static str,
    pub onboarding_sample_failed: &'static str,
    pub onboarding_shortcut_snip: &'static str,
    pub onboarding_shortcut_paste: &'static str,
    pub onboarding_shortcut_open: &'static str,
    pub onboarding_shortcut_palette: &'static str,
    pub palette_placeholder: &'static str,
    pub palette_empty: &'static str,
    pub palette_hint_navigate: &'static str,
    pub palette_hint_run: &'static str,
    pub palette_hint_close: &'static str,
    pub pal_snip: &'static str,
    pub pal_snip_sub: &'static str,
    pub pal_paste: &'static str,
    pub pal_paste_sub: &'static str,
    pub pal_open: &'static str,
    pub pal_open_sub: &'static str,
    pub pal_sample: &'static str,
    pub pal_sample_sub: &'static str,
    pub pal_mode_prefix: &'static str,
    pub pal_mode_standard_sub: &'static str,
    pub pal_mode_single_sub: &'static str,
    pub pal_mode_tsv_sub: &'static str,
    pub pal_mode_markdown_sub: &'static str,
    pub pal_mode_code_sub: &'static str,
    pub pal_copy_md: &'static str,
    pub pal_copy_md_sub: &'static str,
    pub pal_copy_tsv: &'static str,
    pub pal_copy_tsv_sub: &'static str,
    pub pal_copy_all: &'static str,
    pub pal_toggle_append: &'static str,
    pub pal_toggle_quick: &'static str,
    pub pal_toggle_preview: &'static str,
    pub pal_toggle_theme: &'static str,
    pub pal_toggle_lang: &'static str,
    pub pal_sendto_register: &'static str,
    pub pal_sendto_unregister: &'static str,
    pub pal_sendto_sub: &'static str,
    pub pal_ocr_engine: &'static str,
    pub pal_settings: &'static str,
    #[cfg(not(feature = "offline"))]
    pub pal_check_updates: &'static str,
    pub pal_clear_history: &'static str,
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
    #[cfg(not(feature = "offline"))]
    pub model_btn_download: &'static str,
    #[cfg(not(feature = "offline"))]
    pub model_btn_retry: &'static str,
    pub model_btn_delete: &'static str,
    #[cfg(not(feature = "offline"))]
    pub model_downloading: &'static str,
    #[cfg(not(feature = "offline"))]
    pub model_verifying: &'static str,
    #[cfg(not(feature = "offline"))]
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
    #[cfg(not(feature = "offline"))]
    pub setting_auto_update: &'static str,
    #[cfg(not(feature = "offline"))]
    pub setting_auto_update_desc: &'static str,
    #[cfg(not(feature = "offline"))]
    pub tooltip_update: &'static str,
    pub tooltip_settings: &'static str,
    pub tooltip_ocr_engine: &'static str,
    #[cfg(not(feature = "offline"))]
    pub update_title: &'static str,
    #[cfg(not(feature = "offline"))]
    pub update_checking: &'static str,
    #[cfg(not(feature = "offline"))]
    pub update_up_to_date: &'static str,
    #[cfg(not(feature = "offline"))]
    pub update_available_prefix: &'static str,
    #[cfg(not(feature = "offline"))]
    pub update_download_now: &'static str,
    #[cfg(not(feature = "offline"))]
    pub update_open_page: &'static str,
    #[cfg(not(feature = "offline"))]
    pub update_recheck: &'static str,
    #[cfg(not(feature = "offline"))]
    pub update_downloading: &'static str,
    #[cfg(not(feature = "offline"))]
    pub update_verifying: &'static str,
    #[cfg(not(feature = "offline"))]
    pub update_ready: &'static str,
    #[cfg(not(feature = "offline"))]
    pub update_restart_now: &'static str,
    #[cfg(not(feature = "offline"))]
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
            toast_btn_markdown: "MD",
            toast_btn_open_edit: "開いて編集",
            tooltip_pin_entry: "ピン留め（上位固定・上限保護）",
            tooltip_unpin_entry: "ピン留めを解除",
            snip_append_hint: " [追記モード] ドラッグでOCR範囲を選択 · 末尾へ自動追記 · Escでキャンセル ",
            setting_quick_mode: "クイックモード（サイレント即コピー＋3秒ミニ通知）",
            setting_quick_mode_desc: "範囲OCR完了時にメイン画面を出さず即コピーし、画面右下に3秒のミニカードを表示します",
            mode_standard: "標準",
            mode_single_line: "1行連結",
            mode_table_tsv: "表 (TSV)",
            mode_markdown: "Markdown",
            mode_code_serial: "コード・数値",
            tab_standard: "標準",
            tab_single_line: "1行",
            tab_table_tsv: "TSV",
            tab_markdown: "MD",
            tab_code_serial: "コード",
            btn_copy_markdown: "MDコピー",
            btn_copy_tsv: "TSVコピー",
            status_copied_markdown: "Markdown 形式でコピーしました",
            status_copied_tsv: "Excel 用 TSV でコピーしました",
            tooltip_palette: "コマンドパレット (Ctrl+K)",
            sendto_section_title: "エクスプローラー「送る (SendTo)」連携",
            sendto_status_registered: "登録済み · 画像を右クリック → 送る → KiriOCR で即時 OCR",
            sendto_status_not_registered: "未登録 · 右クリック「送る」メニューへワンクリック登録できます",
            sendto_btn_register: "「送る」に登録",
            sendto_btn_unregister: "登録を解除",
            sendto_toast_registered: "エクスプローラー「送る」に KiriOCR を登録しました",
            sendto_toast_unregistered: "エクスプローラー「送る」から KiriOCR を解除しました",
            sendto_toast_failed: "「送る」ショートカットの更新に失敗しました",
            onboarding_title: "画面切り抜き・貼り付け・ドロップで即 OCR",
            onboarding_subtitle: "日本語スペース除去 · 表の Markdown / Excel (TSV) 出力 · 型番/コード誤認低減",
            onboarding_try_sample: "サンプル画像で OCR を試す",
            onboarding_try_sample_tooltip: "日本語・表・型番/シリアル入りのテスト画像を生成して即時 OCR を体験します",
            onboarding_sample_loaded: "サンプル画像の OCR が完了しました · モード切替や元画像枠クリックを試せます",
            onboarding_sample_failed: "サンプル画像の生成に失敗しました",
            onboarding_shortcut_snip: "範囲OCR",
            onboarding_shortcut_paste: "貼付OCR",
            onboarding_shortcut_open: "画像を開く",
            onboarding_shortcut_palette: "コマンド",
            palette_placeholder: "コマンドを検索... (例: markdown, code, sendto, サンプル)",
            palette_empty: "一致するコマンドがありません",
            palette_hint_navigate: "↑↓ 移動",
            palette_hint_run: "Enter 実行",
            palette_hint_close: "Esc 閉じる",
            pal_snip: "画面切り抜き OCR を開始",
            pal_snip_sub: "画面上の任意範囲を選択してオフライン OCR",
            pal_paste: "クリップボード画像を OCR",
            pal_paste_sub: "コピー済みのスクリーンショットや画像ファイルを認識",
            pal_open: "画像ファイルを開く",
            pal_open_sub: "PNG / JPEG / WebP / BMP などを選択して OCR",
            pal_sample: "サンプル画像で OCR を試す",
            pal_sample_sub: "日本語・表・型番/シリアル入りのテスト PNG を動的生成して即認識",
            pal_mode_prefix: "整形モード",
            pal_mode_standard_sub: "改行を保持しつつ日本語の不要スペースを除去",
            pal_mode_single_sub: "複数行を自然な1行テキストへ連結",
            pal_mode_tsv_sub: "座標ベースで表を Excel / スプレッドシート用 TSV へ整形",
            pal_mode_markdown_sub: "表を GFM Markdown テーブルへ自動変換・連続追記も整理",
            pal_mode_code_sub: "全角半角化＋基板シルク・シリアル・数値の O/0・I/1 誤認低減",
            pal_copy_md: "Markdown 形式でコピー",
            pal_copy_md_sub: "現在の OCR 結果を GFM Markdown としてクリップボードへコピー",
            pal_copy_tsv: "Excel 用 TSV でコピー",
            pal_copy_tsv_sub: "現在の OCR 結果をタブ区切り表（TSV）としてコピー",
            pal_copy_all: "現在のテキストをすべてコピー",
            pal_toggle_append: "連続追記モードの切替",
            pal_toggle_quick: "クイックモードの切替",
            pal_toggle_preview: "元画像プレビューの表示切替",
            pal_toggle_theme: "テーマ切替 (Dark / Light)",
            pal_toggle_lang: "表示言語切替 (JA / EN)",
            pal_sendto_register: "エクスプローラー「送る (SendTo)」に登録",
            pal_sendto_unregister: "エクスプローラー「送る (SendTo)」の登録を解除",
            pal_sendto_sub: "右クリック「送る」から画像ファイルを即時 OCR",
            pal_ocr_engine: "OCR エンジン・PP-OCR モデル管理を開く",
            pal_settings: "設定を開く",
            #[cfg(not(feature = "offline"))]
            pal_check_updates: "アップデートを確認",
            pal_clear_history: "ピン留め以外の履歴をすべて削除",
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
            #[cfg(not(feature = "offline"))]
            model_status_not_installed: "未導入（約 31 MB · ワンクリック自動取得・以後は完全オフライン）",
            #[cfg(feature = "offline")]
            model_status_not_installed: "未導入（ローカル配置で有効 · 未配置時は Windows OCR を自動使用）",
            model_status_incomplete: "一部ファイルが未完了です",
            model_status_installed: "導入済み · オフライン利用可能",
            #[cfg(not(feature = "offline"))]
            model_btn_download: "モデルを自動ダウンロード (SHA-256検証)",
            #[cfg(not(feature = "offline"))]
            model_btn_retry: "再試行",
            model_btn_delete: "キャッシュ削除",
            #[cfg(not(feature = "offline"))]
            model_downloading: "ダウンロード中",
            #[cfg(not(feature = "offline"))]
            model_verifying: "SHA-256 検証中",
            #[cfg(not(feature = "offline"))]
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
            #[cfg(not(feature = "offline"))]
            setting_auto_update: "起動時に更新を自動確認（24時間間隔）",
            #[cfg(not(feature = "offline"))]
            setting_auto_update_desc: "GitHub Releases から最新バージョンを確認します",
            #[cfg(not(feature = "offline"))]
            tooltip_update: "更新を確認",
            tooltip_settings: "設定",
            tooltip_ocr_engine: "OCR エンジン・PP-OCR モデル管理",
            #[cfg(not(feature = "offline"))]
            update_title: "アップデート",
            #[cfg(not(feature = "offline"))]
            update_checking: "最新バージョンを確認しています...",
            #[cfg(not(feature = "offline"))]
            update_up_to_date: "最新バージョンをお使いです。",
            #[cfg(not(feature = "offline"))]
            update_available_prefix: "新しいバージョンが利用可能です",
            #[cfg(not(feature = "offline"))]
            update_download_now: "今すぐ更新 (SHA-256検証)",
            #[cfg(not(feature = "offline"))]
            update_open_page: "ダウンロードページを開く",
            #[cfg(not(feature = "offline"))]
            update_recheck: "再確認",
            #[cfg(not(feature = "offline"))]
            update_downloading: "ダウンロード中...",
            #[cfg(not(feature = "offline"))]
            update_verifying: "SHA-256 チェックサムを検証中...",
            #[cfg(not(feature = "offline"))]
            update_ready: "検証完了！再起動して新バージョンを適用できます。",
            #[cfg(not(feature = "offline"))]
            update_restart_now: "再起動して適用",
            #[cfg(not(feature = "offline"))]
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
            toast_btn_markdown: "MD",
            toast_btn_open_edit: "Open & Edit",
            tooltip_pin_entry: "Pin to top (protected from 50-item limit)",
            tooltip_unpin_entry: "Unpin item",
            snip_append_hint: " [APPEND MODE] Drag to select OCR region · Appends with newline · Esc to cancel ",
            setting_quick_mode: "Quick Mode (silent copy + 3s mini toast)",
            setting_quick_mode_desc: "After screen snip, copy immediately and show a 3-second floating mini card without raising the window",
            mode_standard: "Standard",
            mode_single_line: "1-Line",
            mode_table_tsv: "Table (TSV)",
            mode_markdown: "Markdown",
            mode_code_serial: "Code / Serial",
            tab_standard: "Std",
            tab_single_line: "1-Line",
            tab_table_tsv: "TSV",
            tab_markdown: "MD",
            tab_code_serial: "Code",
            btn_copy_markdown: "Copy MD",
            btn_copy_tsv: "Copy TSV",
            status_copied_markdown: "Copied as Markdown",
            status_copied_tsv: "Copied as Excel TSV",
            tooltip_palette: "Command Palette (Ctrl+K)",
            sendto_section_title: "Explorer 'Send to' Integration",
            sendto_status_registered: "Registered · Right-click image → Send to → KiriOCR",
            sendto_status_not_registered: "Not registered · Add 1-click shortcut to Explorer 'Send to'",
            sendto_btn_register: "Register SendTo",
            sendto_btn_unregister: "Unregister",
            sendto_toast_registered: "Registered KiriOCR in Explorer 'Send to'",
            sendto_toast_unregistered: "Removed KiriOCR from Explorer 'Send to'",
            sendto_toast_failed: "Failed to update 'Send to' shortcut",
            onboarding_title: "Instant Offline OCR via Snip, Paste, or Drop",
            onboarding_subtitle: "Clean Japanese spacing · GFM Markdown & Excel TSV · PCB/Serial code filter",
            onboarding_try_sample: "Try OCR with Sample Image",
            onboarding_try_sample_tooltip: "Generate a Japanese + table + part/serial test PNG and run OCR immediately",
            onboarding_sample_loaded: "Sample OCR ready · Try switching modes or clicking boxes on the source image",
            onboarding_sample_failed: "Failed to generate sample image",
            onboarding_shortcut_snip: "Snip OCR",
            onboarding_shortcut_paste: "Paste OCR",
            onboarding_shortcut_open: "Open Image",
            onboarding_shortcut_palette: "Commands",
            palette_placeholder: "Search commands... (e.g. markdown, code, sendto, sample)",
            palette_empty: "No matching commands",
            palette_hint_navigate: "↑↓ Navigate",
            palette_hint_run: "Enter Run",
            palette_hint_close: "Esc Close",
            pal_snip: "Start Screen Region OCR",
            pal_snip_sub: "Drag a screen area for instant offline OCR",
            pal_paste: "OCR Clipboard Image",
            pal_paste_sub: "Recognize a copied screenshot or image file",
            pal_open: "Open Image File",
            pal_open_sub: "Pick a PNG / JPEG / WebP / BMP file for OCR",
            pal_sample: "Try OCR with Sample Image",
            pal_sample_sub: "Generate a Japanese + table + serial test PNG and run OCR now",
            pal_mode_prefix: "Format Mode",
            pal_mode_standard_sub: "Preserve line breaks while cleaning spurious Japanese spaces",
            pal_mode_single_sub: "Smartly join lines into a single line",
            pal_mode_tsv_sub: "Align detected columns as Excel / Sheets TSV",
            pal_mode_markdown_sub: "Convert tables to GFM Markdown and structure appended blocks",
            pal_mode_code_sub: "Halfwidth normalization + safe O/0 & I/1 filter for codes and serials",
            pal_copy_md: "Copy as Markdown",
            pal_copy_md_sub: "Copy current OCR result formatted as GFM Markdown",
            pal_copy_tsv: "Copy as Excel TSV",
            pal_copy_tsv_sub: "Copy current OCR result as tab-separated values",
            pal_copy_all: "Copy Current Result Text",
            pal_toggle_append: "Toggle Append Mode",
            pal_toggle_quick: "Toggle Quick Mode",
            pal_toggle_preview: "Toggle Source Image Preview",
            pal_toggle_theme: "Toggle Theme (Dark / Light)",
            pal_toggle_lang: "Toggle Language (JA / EN)",
            pal_sendto_register: "Register in Explorer 'Send to'",
            pal_sendto_unregister: "Remove from Explorer 'Send to'",
            pal_sendto_sub: "Right-click any image → Send to → KiriOCR",
            pal_ocr_engine: "Open OCR Engine & PP-OCR Model Cache",
            pal_settings: "Open Settings",
            #[cfg(not(feature = "offline"))]
            pal_check_updates: "Check for Updates",
            pal_clear_history: "Clear Unpinned History",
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
            #[cfg(not(feature = "offline"))]
            ocr_lang_missing_ja: "Japanese OCR pack not installed (download PP-OCR model or add Japanese in Windows Settings)",
            #[cfg(feature = "offline")]
            ocr_lang_missing_ja: "Japanese OCR pack not installed (place PP-OCR models locally or add Japanese in Windows Settings)",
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
            #[cfg(not(feature = "offline"))]
            model_status_not_installed: "Not installed (~31 MB · 1-click download, then 100% offline)",
            #[cfg(feature = "offline")]
            model_status_not_installed: "Not installed (place models locally to enable; falls back to Windows OCR)",
            model_status_incomplete: "Incomplete model cache",
            model_status_installed: "Installed · Ready for offline OCR",
            #[cfg(not(feature = "offline"))]
            model_btn_download: "Download Models (SHA-256 Verified)",
            #[cfg(not(feature = "offline"))]
            model_btn_retry: "Retry",
            model_btn_delete: "Delete Cache",
            #[cfg(not(feature = "offline"))]
            model_downloading: "Downloading",
            #[cfg(not(feature = "offline"))]
            model_verifying: "Verifying SHA-256",
            #[cfg(not(feature = "offline"))]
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
            #[cfg(not(feature = "offline"))]
            setting_auto_update: "Auto-check updates on startup (24h)",
            #[cfg(not(feature = "offline"))]
            setting_auto_update_desc: "Check GitHub Releases for newer versions once per day",
            #[cfg(not(feature = "offline"))]
            tooltip_update: "Check for updates",
            tooltip_settings: "Settings",
            tooltip_ocr_engine: "OCR Engine & PP-OCR Model Cache",
            #[cfg(not(feature = "offline"))]
            update_title: "Updates",
            #[cfg(not(feature = "offline"))]
            update_checking: "Checking for updates...",
            #[cfg(not(feature = "offline"))]
            update_up_to_date: "You are on the latest version.",
            #[cfg(not(feature = "offline"))]
            update_available_prefix: "New version available",
            #[cfg(not(feature = "offline"))]
            update_download_now: "Update Now (SHA-256 verified)",
            #[cfg(not(feature = "offline"))]
            update_open_page: "Open Download Page",
            #[cfg(not(feature = "offline"))]
            update_recheck: "Check Again",
            #[cfg(not(feature = "offline"))]
            update_downloading: "Downloading...",
            #[cfg(not(feature = "offline"))]
            update_verifying: "Verifying SHA-256 checksum...",
            #[cfg(not(feature = "offline"))]
            update_ready: "Verified! Restart now to apply the new version.",
            #[cfg(not(feature = "offline"))]
            update_restart_now: "Restart & Apply",
            #[cfg(not(feature = "offline"))]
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
        FormatMode::Markdown => s.mode_markdown,
        FormatMode::CodeSerial => s.mode_code_serial,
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

    #[test]
    fn all_five_format_modes_and_v020_strings_are_non_empty_in_ja_and_en() {
        for lang in [UiLanguage::Ja, UiLanguage::En] {
            let s = strings(lang);
            for mode in [
                FormatMode::Standard,
                FormatMode::SingleLine,
                FormatMode::TableTsv,
                FormatMode::Markdown,
                FormatMode::CodeSerial,
            ] {
                assert!(!mode_label(mode, &s).is_empty());
            }
            assert!(!s.onboarding_try_sample.is_empty());
            assert!(!s.palette_placeholder.is_empty());
            assert!(!s.sendto_section_title.is_empty());
            assert!(!s.btn_copy_markdown.is_empty());
            assert!(!s.btn_copy_tsv.is_empty());
        }
    }
}
