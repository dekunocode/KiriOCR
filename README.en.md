# KiriOCR

[日本語](README.md) | English | [简体中文](README.zh-CN.md)

An ultra-lightweight, completely offline Windows 10/11 screen snipping OCR utility built with **Rust + GPUI**.

Distributed as a single portable executable (`kiriocr.exe`), KiriOCR combines a local **ONNX PP-OCRv6 Small** engine with a preprocessed **Windows OCR** fallback—delivering instant Japanese space cleanup, one-line joining, and TSV table extraction in a single workflow.

- Official Website: https://inakabito.net/apps/kiriocr/
- GitHub Repository: https://github.com/dekunocode/KiriOCR

![KiriOCR Dark Theme — Markdown Table Mode, Source Preview & Thumbnail History](docs/images/kiriocr-dark.png)

<details>
<summary>Screenshots of Light Theme (Code & Serial Mode) & Command Palette (Ctrl+K)</summary>

![KiriOCR Light Theme — Code & Serial Mode](docs/images/kiriocr-light.png)

![KiriOCR Command Palette — Ctrl+K](docs/images/kiriocr-palette.png)

</details>

---

## Key Features

### 1. Dual Completely Offline OCR Engines (Single Portable Executable)
- **Local ONNX PP-OCRv6 Small**: Pure-Rust inference (no external DLLs required) supporting 50 languages including Japanese and English. Download with one click from the in-app menu, verified via **SHA-256** and cached under `%LOCALAPPDATA%\KiriOCR\models\ppocrv6_small\` for 100% offline operation (model deletion is also supported).
- **Windows OCR (`Windows.Media.Ocr`) Fallback**: Ready to use immediately even before downloading ONNX models, enhanced with automatic small-text upscaling, dark-mode inversion, and border padding preprocessing.

### 2. Three Input Paths & Configurable Global Hotkey Presets
- **Screen Region Snip (default `Ctrl+Alt+K`)**: Drag to select any region over a dimmed `UpdateLayeredWindow` overlay for instant OCR. Switch presets between `Ctrl+Alt+K`, `Ctrl+Alt+O`, `Alt+Shift+O`, or `Off` live in Settings without restarting (default `Ctrl+Alt+K` avoids AMD Adrenalin's `Ctrl+Shift+O` conflict).
- **Clipboard Image (`Ctrl+V`)**: Run OCR directly on copied screenshots or image files.
- **Image File (`Ctrl+O` / Drag & Drop / CLI Argument)**: Supports PNG, JPEG, BMP, WebP, TIFF, and GIF.

### 3. Japanese Space Cleanup & 5 Instant Formatting Modes (Enhanced in v0.2.0)
Re-format any recognition result on the fly with one click:
- **Standard**: Automatically removes unwanted half-width spaces between CJK characters and punctuation while preserving spaces between English words.
- **Single Line**: Joins multi-line output into a single clean line with natural Japanese/English spacing rules.
- **Table (TSV)**: Clusters word bounding boxes (`BoundingRect`) into Y rows and aligned X columns, outputting tab-separated values ready to paste straight into Excel or spreadsheets.
- **Markdown**: Automatically converts tables into **GFM Markdown tables** and formats multi-snip (`+Append`) captures cleanly, with one-click **Copy MD / Copy TSV** actions.
- **Code / Serial**: Normalizes full-width/half-width characters and applies an **O/0 & I/1 confusion-reduction filter** tailored for PCB silkscreens, part numbers, serial codes, and numeric values (plus separator spacing cleanup).

### 4. Quick Mode & 3-Second Floating Toast
- Enable **Quick Mode** to copy OCR results silently after a screen snip without raising the main window, displaying a **3-second floating mini card** with a preview and quick actions. Combined with system tray residency, you can capture text without interrupting your current workflow.

### 5. Source Image × Text Bidirectional Highlight & Line Copy
- **Source Preview** overlays detected line bounding boxes directly on the captured image.
- Hovering or selecting syncs highlights bidirectionally between the source image and text editor; click any bounding box on the image to copy just that line immediately.

### 6. Continuous Append Mode (`+Append`)
- Toggle **`+Append`** to concatenate each new OCR result onto the previous text with a newline—ideal for collecting snippets across multiple windows or pages.

### 7. URL & Table Smart Chips
- Automatically detects URLs and tabular layouts in OCR output, surfacing one-click **smart chips** above the editor (*Open URL* / *Table detected → Copy as TSV*).

### 8. Thumbnail History (Up to 50 Entries) & Pinning
- Automatically saves results with lightweight PNG thumbnails (`%APPDATA%\KiriOCR\history.json` & `thumbs\`, up to 50 entries).
- Supports incremental search, **pinning** important items (protected from auto-eviction), one-click re-copy, and re-formatting past entries in any mode.

### 9. Command Palette (`Ctrl+K`), SendTo Integration & Sample OCR Onboarding (New in v0.2.0)
- **Command Palette (`Ctrl+K` / `>_`)**: Search and run any action from the keyboard—screen snipping, format mode switching, MD/TSV copy, theme/language toggle, SendTo registration, and sample OCR.
- **Windows SendTo Integration**: One-click register/unregister KiriOCR in the Explorer **Send to** context menu from Settings or the Command Palette to OCR any image file directly.
- **Sample Image OCR Onboarding**: Click **Try OCR with Sample Image** on the start screen to dynamically generate a test PNG containing Japanese text, a table, and PCB/serial codes for instant hands-on testing.

### 10. Bilingual UI, Dark / Light Themes, System Tray & SHA-256 Self-Updater
- Switch between **Japanese / English UI** and **Dark / Light themes** directly from the toolbar (preferences and window bounds are saved in `%APPDATA%\KiriOCR\settings.json`).
- Keep KiriOCR running in the system tray on close for instant hotkey snips.
- Check GitHub Releases via the toolbar update button (`↻`) or startup check, with **SHA-256 verified in-app self-update** and automatic `.old` cleanup on next launch.

---

## Requirements

- **OS**: Windows 10 / 11 (x64)
- **External runtime**: None required (single executable `kiriocr.exe`)
- **Build environment**: Rust toolchain (Edition 2024, MSVC target `x86_64-pc-windows-msvc`) and Windows SDK (resource compiler `rc.exe`)

---

## Download (Windows x64)

Download `kiriocr.exe` from [Releases](https://github.com/dekunocode/KiriOCR/releases) and run it directly (a single portable executable with no installer required). Each release also includes `SHA256SUMS.txt` for verification.

---

## Keyboard Shortcuts

| Key | Action |
| --- | --- |
| `Ctrl+Alt+K` (default) | Screen region snip OCR (switchable in Settings: `Ctrl+Alt+K` / `Ctrl+Alt+O` / `Alt+Shift+O` / `Off`) |
| `Ctrl+V` | OCR image or file from clipboard |
| `Ctrl+O` | Open image file for OCR |
| `Ctrl+K` | Open Command Palette (modes, copy, settings, SendTo, etc.) |
| `Ctrl+Shift+C` | Copy all recognized text |
| `Esc` | Cancel snip overlay / close modal or menu |

---

## Build, Test & Run

```powershell
# Run unit tests
cargo test --locked

# Static analysis (fail on warnings)
cargo clippy --all-targets -- -D warnings

# Release build (with embedded icon and version info)
cargo build --release --locked

# Run (optionally pass an image file via CLI)
.\target\release\kiriocr.exe [image_path]
```

---

## Project Structure

```text
├── .github/workflows/    # Automated Windows x64 release build workflow
├── docs/images/          # Screenshots for README (Dark / Light / Palette)
├── resources/            # Win32 application icon & version info (.rc / .ico / .png)
└── src/
    ├── main.rs           # App startup, CLI args & window bounds persistence
    ├── capture.rs        # Screen snipping, clipboard & image file loading
    ├── preprocess.rs     # Upscaling, dark-mode inversion & border padding
    ├── onnx_ocr.rs       # Local ONNX PP-OCRv6 Small inference & SHA-256 model cache
    ├── ocr.rs            # Windows.Media.Ocr integration & dual-engine dispatch
    ├── formatter.rs      # Japanese space cleanup, single-line, TSV/GFM Markdown & code/serial filter
    ├── sample_image.rs   # Dynamic sample demo PNG generator (Japanese, table & PCB/serial)
    ├── sendto.rs         # Windows Explorer SendTo shortcut register/unregister
    ├── ux_logic.rs       # URL/table smart chip detection, append mode & quick-mode helpers
    ├── history.rs        # Thumbnail history store (up to 50 items), pinning & search
    ├── settings.rs       # JSON settings persistence, hotkey presets & monitor validation
    ├── updater.rs        # WinHTTP / BCrypt SHA-256 verified in-app self-updater
    ├── win32.rs          # Global hotkey, dimmed snip overlay, system tray & clipboard
    └── ui/               # GPUI main view, command palette, source preview, 3s toast, i18n & themes
```

---

## License

This project is licensed under the **MIT License** (Copyright (c) 2026 deku) — see [LICENSE](LICENSE) for details.
