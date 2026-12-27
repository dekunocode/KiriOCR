# KiriOCR

日本語 | [English](README.en.md) | [简体中文](README.zh-CN.md)

**Rust + GPUI** で構築された、Windows 10/11 向けの超軽量・完全オフライン画面切り抜き OCR ユーティリティです。

単一実行ファイル（`kiriocr.exe`）で即座に起動し、ローカル完結の **ONNX PP-OCRv6 Small** と前処理強化 **Windows 標準 OCR** のデュアルエンジンで、日本語スペースの自動除去から表（TSV）抽出までをワンアクションで完結させます。

- 公式紹介ページ: https://inakabito.net/apps/kiriocr/
- GitHub リポジトリ: https://github.com/dekunocode/KiriOCR

![KiriOCR Dark Theme — Markdown Table Mode, Source Preview & Thumbnail History](docs/images/kiriocr-dark.png)

<details>
<summary>ライトテーマ（コード・数値モード）＆ コマンドパレット（Ctrl+K）のスクリーンショット</summary>

![KiriOCR Light Theme — Code & Serial Mode](docs/images/kiriocr-light.png)

![KiriOCR Command Palette — Ctrl+K](docs/images/kiriocr-palette.png)

</details>

---

## 主な機能

### 1. デュアル完全オフライン OCR エンジン（単一実行ファイル維持）
- **ローカル完結 ONNX PP-OCRv6 Small**: Pure-Rust 推論（外部 DLL 不要）、日本語・英語を含む 50 言語に対応。アプリ内メニューからワンクリックで自動ダウンロードし、**SHA-256 検証**のうえ `%LOCALAPPDATA%\KiriOCR\models\ppocrv6_small\` にキャッシュした後は完全オフラインで動作します（不要時のモデル削除にも対応）。
- **Windows 標準 OCR (`Windows.Media.Ocr`) フォールバック**: モデル未導入時でも、小文字アップスケール・ダークモード反転・余白パディングの自動前処理により高精度ですぐに利用できます。

### 2. 3 つの入力経路 & グローバルホットキー（プリセット切替）
- **画面範囲切り抜き（既定 `Ctrl+Alt+K`）**: `UpdateLayeredWindow` 暗転オーバーレイでドラッグ範囲選択 → 即 OCR。設定画面から `Ctrl+Alt+K` / `Ctrl+Alt+O` / `Alt+Shift+O` / `Off` へ再起動なしで即時切替できます（既定 `Ctrl+Alt+K` は AMD Adrenalin 等の `Ctrl+Shift+O` 競合を回避）。
- **クリップボード画像（`Ctrl+V`）**: コピー済みのスクリーンショットや画像ファイルをそのまま OCR。
- **画像ファイル（`Ctrl+O` / ドラッグ＆ドロップ / CLI 引数）**: PNG / JPEG / BMP / WebP / TIFF / GIF に対応しています。

### 3. 日本語スペース自動除去 & 整形 5 モード即時切替（v0.2.0 強化）
認識結果をワンクリックで何度でも再整形できます。
- **標準**: CJK 文字間・句読点間の不要な半角スペースを自動除去しつつ、英単語間スペースを維持します。
- **1行連結**: 複数行の認識結果を自然な日本語 / 英語境界で 1 行に結合します。
- **表 (TSV)**: 単語座標（`BoundingRect`）の Y 行クラスタリング＋X 列揃えで、Excel やスプレッドシートへそのまま貼り付けられるタブ区切り（TSV）に変換します。
- **Markdown**: 表構造を **GFM Markdown テーブル**へ自動変換します。連続切り抜き（`+追記`）後の差し込み出力にも対応し、右上の **MDコピー / TSVコピー** からワンクリックでコピーできます。
- **コード・数値**: 全角半角正規化と基板シルク・型番・シリアル番号向けの **O/0・I/1 誤認低減フィルタ**、記号（`-` / `/`）周辺のスペース整理を適用します。

### 4. クイックモード & 3 秒フローティングトースト
- **クイックモード**を有効にすると、画面範囲切り抜き後にメインウィンドウを前面へ出さず結果を自動コピーし、3 秒間の**フローティングミニカード**でプレビューと即時操作を表示します。タスクトレイ常駐と組み合わせることで、作業中のウィンドウを邪魔せず OCR できます。

### 5. 元画像 × テキスト双方向ハイライト & 部分コピー
- **元画像プレビュー**上に認識された各行の枠（バウンディングボックス）をオーバーレイ表示します。
- テキスト側と元画像側が双方向でハイライト連動し、画像上の枠をクリックするだけでその 1 行だけをクリップボードへ**部分コピー**できます。

### 6. 連続追記モード（`+追記`）
- **`+追記`** をオンにすると、新しい OCR 結果を前回テキストの末尾へ改行付きで自動追記します。複数の画面やページにまたがるテキストを 1 か所へまとめて収集できます。

### 7. URL / 表スマートチップ
- 認識結果に URL や表構造が含まれると、テキストエリア上部にワンクリックの**スマートチップ**（「URL を開く」「表を検出 → TSV でコピー」）を自動表示します。

### 8. サムネイル付き履歴（最大 50 件） & ピン留め
- OCR 結果を軽量 PNG サムネイル付きで自動保存します（`%APPDATA%\KiriOCR\history.json` / `thumbs\`、最大 50 件）。
- 履歴のインクリメンタル検索、重要な項目の**ピン留め**（上限超過時の自動削除から保護）、ワンクリック再コピー、過去履歴の整形モード再適用に対応しています。

### 9. コマンドパレット（`Ctrl+K`）・SendTo 連携・サンプル画像オンボーディング（v0.2.0 新機能）
- **コマンドパレット（`Ctrl+K` / `>_`）**: 画面切り抜き・整形モード切替・MD/TSV コピー・テーマ/言語切替・SendTo 登録・サンプル OCR などをキーボードから即座に検索・実行できます。
- **エクスプローラー「送る (SendTo)」連携**: 設定またはコマンドパレットからワンクリックで右クリック「送る」メニューへ登録/解除でき、画像ファイルを右クリックから直接 OCR できます。
- **サンプル画像 OCR 試用オンボーディング**: 初回起動時の画面から **「サンプル画像で OCR を試す」** を押すと、日本語・表・型番/シリアル入りのテスト PNG を動的生成して即座に OCR 体験ができます。

### 10. 日 / 英 UI・Dark / Light テーマ・タスクトレイ常駐・SHA-256 自己更新
- ツールバーから **日本語 / 英語 UI** および **Dark / Light テーマ** を即座に切り替えられます（設定・ウィンドウ位置は `%APPDATA%\KiriOCR\settings.json` へ自動保存）。
- ウィンドウを閉じてもタスクトレイに常駐でき、いつでもグローバルホットキーやトレイメニューから切り抜きを開始できます。
- ツールバーの更新ボタン（`↻`）および起動時チェックから GitHub Releases の最新版を確認でき、**SHA-256 検証付きのアプリ内自己更新**（次回起動時の `.old` 自動掃除対応）を行えます。

---

## 動作環境

- **OS**: Windows 10 / 11 (x64)
- **外部ランタイム**: 不要（単一実行ファイル `kiriocr.exe`）
- **ビルド環境**: Rust ツールチェーン（Edition 2024 対応・MSVC ターゲット `x86_64-pc-windows-msvc`）および Windows SDK（リソースコンパイラ `rc.exe`）

---

## ダウンロード（Windows x64）

[Releases](https://github.com/dekunocode/KiriOCR/releases) から `kiriocr.exe` をダウンロードして、そのまま起動できます（インストール不要の単一実行ファイル）。各リリースには検証用の `SHA256SUMS.txt` も同梱しています。

---

## キーボードショートカット

| キー | 動作 |
| --- | --- |
| `Ctrl+Alt+K`（既定） | 画面範囲切り抜き OCR（設定で `Ctrl+Alt+K` / `Ctrl+Alt+O` / `Alt+Shift+O` / `Off` に切替可能） |
| `Ctrl+V` | クリップボードの画像・ファイルを OCR |
| `Ctrl+O` | 画像ファイルを開いて OCR |
| `Ctrl+K` | コマンドパレットを開く（モード切替・コピー・設定・SendTo など） |
| `Ctrl+Shift+C` | 認識テキスト全体をコピー |
| `Esc` | 範囲切り抜きオーバーレイ／モーダル・メニューを閉じる |

---

## ビルド・テスト・実行

```powershell
# ユニットテストの実行
cargo test --locked

# 静的解析（警告ゼロチェック）
cargo clippy --all-targets -- -D warnings

# リリースビルド（アイコン・バージョン情報埋め込み済み）
cargo build --release --locked

# 実行（CLI 引数で画像ファイルを直接指定可能）
.\target\release\kiriocr.exe [image_path]
```

---

## プロジェクト構成

```text
├── .github/workflows/    # Windows x64 リリース自動ビルドワークフロー
├── docs/images/          # README 用スクリーンショット (Dark / Light / Palette)
├── resources/            # Win32 アプリケーションアイコン・バージョン情報 (.rc / .ico / .png)
└── src/
    ├── main.rs           # アプリ起動・CLI 引数・ウィンドウ状態復元/保存
    ├── capture.rs        # 画面切り抜き・クリップボード・画像ファイル読込
    ├── preprocess.rs     # アップスケール・ダークモード反転・余白パディング前処理
    ├── onnx_ocr.rs       # ローカル ONNX PP-OCRv6 Small 推論・SHA-256 モデルキャッシュ
    ├── ocr.rs            # Windows.Media.Ocr 連携・デュアルエンジン切替
    ├── formatter.rs      # 日本語スペース除去・1行連結・TSV / GFM Markdown・コード/数値フィルタ
    ├── sample_image.rs   # 初回試用向けサンプル PNG 動的生成（日本語・表・型番/シリアル）
    ├── sendto.rs         # エクスプローラー「送る (SendTo)」ショートカット登録/解除
    ├── ux_logic.rs       # URL/表スマートチップ検出・連続追記・クイックモード補助
    ├── history.rs        # サムネイル付き履歴管理（最大 50 件）・ピン留め・検索
    ├── settings.rs       # JSON 設定の読み書き・ホットキープリセット・画面境界検証
    ├── updater.rs        # WinHTTP / BCrypt による SHA-256 検証付き自己更新
    ├── win32.rs          # グローバルホットキー・暗転オーバーレイ・タスクトレイ・クリップボード
    └── ui/               # GPUI メイン画面・コマンドパレット・元画像プレビュー・3秒トースト・i18n・テーマ
```

---

## ライセンス

This project is licensed under the **MIT License** (Copyright (c) 2026 deku) — 詳細は [LICENSE](LICENSE) を参照してください。
