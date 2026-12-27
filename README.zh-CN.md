# KiriOCR

[日本語](README.md) | [English](README.en.md) | 简体中文

基于 **Rust + GPUI** 构建的 Windows 10/11 超轻量、完全离线截屏 OCR 工具。

免安装单文件可执行程序（`kiriocr.exe`），结合本地 **ONNX PP-OCRv6 Small** 与预处理增强 **Windows 原生 OCR** 双引擎，一键完成日语多余空格自动清理、单行拼接与表格（TSV）提取。

- 官方介绍页：https://inakabito.net/apps/kiriocr/
- GitHub 仓库：https://github.com/dekunocode/KiriOCR

![KiriOCR 深色主题 — Markdown 表格模式、原图联动与缩略图历史记录](docs/images/kiriocr-dark.png)

<details>
<summary>浅色主题（代码・数值模式）与命令面板（Ctrl+K）截图</summary>

![KiriOCR 浅色主题 — 代码・数值模式](docs/images/kiriocr-light.png)

![KiriOCR 命令面板 — Ctrl+K](docs/images/kiriocr-palette.png)

</details>

---

## 主要功能

### 1. 完全离线双 OCR 引擎（保持单文件可执行）
- **本地 ONNX PP-OCRv6 Small**：纯 Rust 推理（无需外部 DLL），支持包括日语、英语在内的 50 种语言。在应用内菜单一键自动下载，经 **SHA-256 校验**后缓存至 `%LOCALAPPDATA%\KiriOCR\models\ppocrv6_small\`，之后可完全离线运行（亦支持一键删除模型）。
- **Windows 原生 OCR（`Windows.Media.Ocr`）回退**：未下载 ONNX 模型时也可立即使用，内置小字放大、深色模式反色与留白填充预处理，显著提升识别准确率。

### 2. 三种输入方式 & 全局快捷键（支持预设切换）
- **屏幕框选识别（默认 `Ctrl+Alt+K`）**：通过 `UpdateLayeredWindow` 暗化遮罩拖拽框选区域即可立即 OCR。可在设置中免重启切换 `Ctrl+Alt+K` / `Ctrl+Alt+O` / `Alt+Shift+O` / `Off`（默认 `Ctrl+Alt+K` 可避免与 AMD Adrenalin 等软件的 `Ctrl+Shift+O` 冲突）。
- **剪贴板图片（`Ctrl+V`）**：直接识别剪贴板中的截图或图片文件。
- **图片文件（`Ctrl+O` / 拖放 / 命令行参数）**：支持 PNG / JPEG / BMP / WebP / TIFF / GIF。

### 3. 日语空格自动清理 & 5 种整理模式即时切换（v0.2.0 增强）
随时一键切换当前或历史结果的文本格式：
- **标准**：自动去除 CJK 字符与标点之间多余的半角空格，同时保留英文单词间的空格。
- **单行拼接**：按自然的日英边界将多行识别结果合并为单行。
- **表格 (TSV)**：基于词框坐标（`BoundingRect`）进行 Y 轴行聚类与 X 轴列对齐，输出可直接粘贴到 Excel 等电子表格的制表符分隔（TSV）文本。
- **Markdown**：自动将表格转换为 **GFM Markdown 表格**，支持连续框选（`+追加`）结果的整理输出，并提供一键 **MD 复制 / TSV 复制**。
- **代码・数值**：执行全角半角归一化，并针对 PCB 丝印、型号与序列号应用 **O/0・I/1 误认降低过滤**及分隔符空格整理。

### 4. 快速模式 & 3 秒浮动提示卡片
- 开启**快速模式**后，框选截屏完成即静默自动复制，不抢占主窗口焦点，并弹出 **3 秒浮动迷你提示卡片**展示预览与快捷操作。配合系统托盘常驻，不打断当前工作流即可连续取词。

### 5. 原图 × 文本双向高亮 & 单行局部复制
- **原图预览**面板在截图上直接叠加识别行的边界框。
- 原图与文本编辑区支持双向高亮联动，点击原图上的任意行框即可一键**单独复制该行**。

### 6. 连续追加模式（`+追加`）
- 开启**连续追加**后，新的 OCR 识别结果会自动以换行符追加到上一次结果末尾，方便跨窗口、跨页面批量收集文本。

### 7. URL / 表格智能提示条
- 自动检测识别结果中的 URL 与表格结构，在文本区上方显示一键**智能提示条**（“打开 URL” / “检测到表格 → 复制为 TSV”）。

### 8. 缩略图历史记录（最多 50 条） & 置顶固定
- 自动保存带轻量 PNG 缩略图的识别历史（`%APPDATA%\KiriOCR\history.json` 及 `thumbs\`，最多 50 条）。
- 支持即时搜索、重要条目**置顶固定**（不受自动淘汰影响）、一键再次复制以及对历史记录重新应用整理模式。

### 9. 命令面板（`Ctrl+K`）、SendTo 右键联动与示例图片引导（v0.2.0 新功能）
- **命令面板（`Ctrl+K` / `>_`）**：通过键盘即时搜索并执行框选识别、整理模式切换、MD/TSV 复制、主题/语言切换、SendTo 注册与示例 OCR 等操作。
- **资源管理器“发送到 (SendTo)”联动**：可在设置或命令面板中一键注册/取消注册右键“发送到”菜单，直接对图片文件执行 OCR。
- **示例图片 OCR 试用引导**：在首次启动界面点击**“使用示例图片试用 OCR”**，即可动态生成包含日语、表格与型号/序列号的测试 PNG 并立即体验识别效果。

### 10. 日 / 英界面、深浅主题、托盘常驻 & SHA-256 自更新
- 可在工具栏一键切换 **日语 / 英语界面** 及 **深色 / 浅色主题**（设置与窗口位置自动保存于 `%APPDATA%\KiriOCR\settings.json`）。
- 支持关闭窗口时最小化到系统托盘常驻，随时响应全局快捷键。
- 可通过工具栏更新按钮（`↻`）或启动自动检查获取 GitHub Releases 最新版本，并提供 **SHA-256 校验的应用内自更新**（下次启动自动清理 `.old` 旧文件）。

---

## 运行环境

- **操作系统**：Windows 10 / 11 (x64)
- **外部运行时**：无需额外安装（单文件可执行程序 `kiriocr.exe`）
- **构建环境**：Rust 工具链（支持 Edition 2024，MSVC 目标 `x86_64-pc-windows-msvc`）及 Windows SDK（资源编译器 `rc.exe`）

---

## 下载（Windows x64）

从 [Releases](https://github.com/dekunocode/KiriOCR/releases) 下载 `kiriocr.exe` 即可直接运行（免安装单文件可执行程序）。每个版本均附带用于校验的 `SHA256SUMS.txt`。

---

## 键盘快捷键

| 快捷键 | 功能 |
| --- | --- |
| `Ctrl+Alt+K`（默认） | 屏幕框选 OCR（可在设置中切换 `Ctrl+Alt+K` / `Ctrl+Alt+O` / `Alt+Shift+O` / `Off`） |
| `Ctrl+V` | 识别剪贴板中的图片或文件 |
| `Ctrl+O` | 打开本地图片文件进行 OCR |
| `Ctrl+K` | 打开命令面板（模式切换、复制、设置、SendTo 等） |
| `Ctrl+Shift+C` | 复制全部识别文本 |
| `Esc` | 取消框选遮罩 / 关闭弹窗与菜单 |

---

## 构建、测试与运行

```powershell
# 运行单元测试
cargo test --locked

# 静态检查（警告视为错误）
cargo clippy --all-targets -- -D warnings

# 发布构建（已嵌入图标与版本信息）
cargo build --release --locked

# 运行（可通过命令行参数直接传入图片路径）
.\target\release\kiriocr.exe [image_path]
```

---

## 项目结构

```text
├── .github/workflows/    # Windows x64 发布自动构建工作流
├── docs/images/          # README 截图 (Dark / Light / Palette)
├── resources/            # Win32 应用图标与版本信息 (.rc / .ico / .png)
└── src/
    ├── main.rs           # 应用启动、命令行参数与窗口状态持久化
    ├── capture.rs        # 屏幕框选、剪贴板与图片文件加载
    ├── preprocess.rs     # 放大、深色反色与留白填充预处理
    ├── onnx_ocr.rs       # 本地 ONNX PP-OCRv6 Small 推理与 SHA-256 模型缓存
    ├── ocr.rs            # Windows.Media.Ocr 集成与双引擎调度
    ├── formatter.rs      # 日语空格清理、单行拼接、TSV / GFM Markdown 与代码・数值过滤
    ├── sample_image.rs   # 首次试用示例 PNG 动态生成（日语、表格与型号/序列号）
    ├── sendto.rs         # 资源管理器“发送到 (SendTo)”快捷方式注册/取消
    ├── ux_logic.rs       # URL/表格智能提示检测、追加模式与快速模式逻辑
    ├── history.rs        # 缩略图历史记录管理（最多 50 条）、置顶与搜索
    ├── settings.rs       # JSON 配置持久化、快捷键预设与显示器边界校验
    ├── updater.rs        # 基于 WinHTTP / BCrypt 的 SHA-256 校验自更新模块
    ├── win32.rs          # 全局快捷键、暗化框选遮罩、系统托盘与剪贴板
    └── ui/               # GPUI 主界面、命令面板、原图预览、3 秒浮动卡片、多语言与主题
```

---

## 许可证

This project is licensed under the **MIT License** (Copyright (c) 2026 deku) — 详情请参阅 [LICENSE](LICENSE)。
