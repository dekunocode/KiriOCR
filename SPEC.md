# KiriOCR v0.1.0 SPEC（画面切り抜き＋Windows 標準オフライン OCR）

## 1. 目的・対象ユーザー
- Windows 10/11 向けの超軽量・完全オフライン・単一実行ファイル OCR ユーティリティ **KiriOCR**（MIT / `deku`）。
- 既存の標準 Snipping Tool や PowerToys Text Extractor が抱える **「日本語の文字間に不要な半角スペースが入る」「表を Excel に貼れない」「履歴から再コピーできない」** ストレスを解消し、公開配布（GitHub / ブログ `/apps/kiriocr/`）まで見据えた品質で構築する。

## 2. MVP スコープ（やること）
1. **3 つの入力経路**:
   - **画面範囲切り抜き**：グローバルホットキー（既定 `Ctrl+Alt+K`、設定で `Ctrl+Alt+K` / `Ctrl+Alt+O` / `Alt+Shift+O` / `Off` に即時切替・トレイ/ボタン起動可）→ SlimRec 実績の `UpdateLayeredWindow`（32bit ARGB・くり抜き `alpha=1` でクリック貫通ゼロ）暗転オーバーレイでドラッグ範囲選択 → 切り抜き領域をキャプチャして即 OCR。
   - **クリップボード画像（`Ctrl+V`）**：スクリーンショットやコピー済み画像（`CF_DIB` / `CF_HDROP`）をそのまま OCR。
   - **画像ファイル（D&D / `rfd::AsyncFileDialog`）**：PNG / JPEG / BMP / WebP 等をドロップまたは選択して OCR。
2. **Windows 標準オフライン OCR エンジン（`Windows.Media.Ocr`）**:
   - `windows 0.62` の `OcrEngine` + `SoftwareBitmap` のみで完全オフライン実行（外部モデル DL 不要）。
   - インストール済み OCR 言語（日本語 / 英語 等）を自動検出・切替可能（日本語言語パック未導入時は親切な案内を表示）。
3. **気が利くテキスト整形エンジン（純粋 Rust・ユニットテスト完備）**:
   - **日本語不要スペース自動除去**（CJK 文字間・CJK と句読点間の余計な半角スペースを除去しつつ、英単語間スペースは維持）
   - **3 モード切替**：`標準（改行維持）` / `1行連結` / `表（TSV・Excel貼り付け用）`（`OcrWord::BoundingRect` の Y 行クラスタリング＋X 列揃えでタブ区切り生成）
   - 切り抜き完了と同時に **整形後テキストを自動でクリップボードへコピー**。
4. **操作体験（コンパクト結果ウィンドウ＋トレイ常駐）**:
   - 範囲選択完了 → 自動コピー＋コンパクトな結果ウィンドウを表示（テキスト編集・3 モード即切替＆再コピー・直近 30〜50 件の履歴リストからワンクリック再コピー／検索）。
   - `✕` でタスクトレイへ格納（設定でオン/オフ可）、トレイ左クリックで復帰、右クリックメニューから範囲 OCR・表示・終了（`TaskbarCreated` 自動再登録＋終了時 `NIM_DELETE` 漏れゼロ）。
5. **UI・共通基盤**:
   - **日 / 英 UI 切替**＋**Dark / Light テーマ**。
   - **アプリ内更新チェック＆SHA-256 自己更新**：BoardDesk 実績のゼロ追加クレート WinHTTP/BCrypt `src/updater.rs`（`dekunocode/KiriOCR`, `kiriocr.exe`, `https://inakabito.net/apps/kiriocr/`、ツールバー `↻` アイコン＋ツールチップ＋`.occlude()` モーダル＋起動時 `.old` 自動掃除）。
   - カスタム幾何学アイコン（`.ico` / PNG）＋UTF-8 `resources/app.rc`（`ProductName=KiriOCR`, `CompanyName=deku`, `OriginalFilename=kiriocr.exe`, `0.1.0.0`）。

## 3. Non-Goals（今回やらないこと）
- クラウド OCR / 外部 LLM 連携・翻訳 API・PDF 全ページ一括 OCR・QR/バーコード専用デコード。
- リモート GitHub リポジトリ作成・`git push`・ブログ記事作成（ローカル実機確認後に実施）。

## 4. UI / UX・品質方針
- `gpui-windows-dev` 厳守（`rfd::AsyncFileDialog`、モーダル `.occlude()`、`0xc0000409` RefCell 再入防止、日本語 IME 編集対応）。
- 普段はトレイで静かに待機し、呼び出した瞬間だけミニマル＆高視認性で動く設計（デフォルトサイズ・最小サイズで文字切れ・はみ出しゼロ）。

## 5. 技術方針・制約
- Rust edition 2024 / `gpui 0.3.0` / `windows 0.62` / `rfd` / `image` / `serde` + `serde_json` の最小依存構成（`reqwest` / `tokio` 等の重いクレート追加禁止）。
- 配置先：`C:\Users\makab\OneDrive\ドキュメント\Program\KiriOCR`（参考資産：`Program/SlimRec/src/win32.rs`, `Program/BoardDesk/src/updater.rs`）。

## 6. 完了条件（Acceptance Criteria）
1. `cargo test`（日本語スペース除去・1行連結・座標ベース表 TSV 整形・履歴管理・設定・updater テスト全通過）と `cargo clippy --all-targets -- -D warnings` がグリーン。
2. `cargo build --release` で単一 `kiriocr.exe` が生成され、`verify-version-info.ps1` で `VERSION_INFO_OK`（`KiriOCR` / `deku` / `0.1.0.0`, UTF-8 clean）を確認。
3. `ponytail-review`（0 Must-Fix）および `windows-app-qa`（隔離 APPDATA 環境での実機起動、テスト画像からの実 OCR・3 モード切替・クリップボード自動コピー・履歴再コピー・日/英＆Dark/Light 切替・`#32770` 3.5 秒保持・トレイ格納/終了、スクショ目視＋`ui-qa` 0 欠陥、Event ID 1000=0、残留プロセス/トレイ 0）を完走。
4. `git init -b main` でローカルコミットまで完了（`git push` 禁止）。
