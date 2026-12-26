# KiriOCR

Windows 10/11 向けの超軽量・完全オフライン・単一実行ファイル OCR ユーティリティ（Rust + GPUI + ONNX PP-OCRv6 / `Windows.Media.Ocr`）。

## 主な特徴
- **3 つの入力経路**:
  - **画面範囲切り抜き (`Ctrl+Alt+K`)**: `UpdateLayeredWindow` 暗転オーバーレイでドラッグ範囲選択 → 即 OCR（設定から `Ctrl+Alt+K` / `Ctrl+Alt+O` / `Alt+Shift+O` / `Off` に再起動なしで即時切替可能）
  - **クリップボード画像 (`Ctrl+V`)**: コピー済みスクリーンショットや画像ファイルをそのまま OCR
  - **画像ファイル (`Ctrl+O` / ドラッグ＆ドロップ)**: PNG / JPEG / BMP / WebP / TIFF / GIF 対応
- **デュアル完全オフライン OCR エンジン（単一 exe 維持）**:
  - **高精度ローカル ONNX (PP-OCRv6 Small)**: Pure-Rust 推論（外部 DLL 不要）、50 言語（日本語・英語含む）対応。`%LOCALAPPDATA%\KiriOCR\models\` へワンクリック自動取得・SHA-256 検証後は完全オフライン動作
  - **前処理強化 Windows 標準 OCR フォールバック**: モデル未導入時も小文字アップスケール・ダークモード反転・余白パディング前処理で高精度に即利用可能
- **日本語スペース自動除去＆3 モード即時切替**:
  - **標準**: CJK 文字間・句読点間の不要な半角スペースを自動除去しつつ英単語間スペースを維持
  - **1行連結**: 複数行を自然な日本語/英語境界で 1 行へ結合
  - **表 (TSV)**: 単語座標 (`BoundingRect`) の Y 行クラスタリング＋X 列揃えで Excel 貼り付け用タブ区切りに変換
- **自動コピー＆履歴 (最大 50 件)**: 認識完了と同時に自動コピー。過去の履歴から検索・ワンクリック再コピー・モード再整形が可能
- **タスクトレイ常駐 / 日英 UI / Dark・Light テーマ / SHA-256 検証付き自己更新**

## ビルド
```powershell
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
```

## ライセンス
MIT License — Copyright (c) 2026 deku
