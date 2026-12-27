//! Dynamically generates a crisp Japanese + Table + PCB/Serial OCR test PNG
//! at `%TEMP%\KiriOCR\sample-demo.png` (zero bundled binary assets, zero extra crates).

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::{ImageFormat, RgbaImage};

pub const SAMPLE_WIDTH: u32 = 960;
pub const SAMPLE_HEIGHT: u32 = 540;
pub const SAMPLE_FILE_NAME: &str = "sample-demo.png";

/// Generates (or reuses) `%TEMP%\KiriOCR\sample-demo.png` for 1-click onboarding.
pub fn ensure_sample_demo_png() -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join("KiriOCR");
    ensure_sample_demo_png_in(&dir)
}

/// Generates (or reuses) `sample-demo.png` inside an arbitrary directory (for tests & isolated QA).
pub fn ensure_sample_demo_png_in(dir: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(dir)
        .map_err(|e| format!("Failed to create sample directory '{}': {e}", dir.display()))?;
    let path = dir.join(SAMPLE_FILE_NAME);

    if is_valid_existing_png(&path) {
        return Ok(path);
    }

    let png_bytes = generate_sample_demo_png_bytes()?;
    let tmp = dir.join(format!("{SAMPLE_FILE_NAME}.{}.tmp", std::process::id()));
    fs::write(&tmp, &png_bytes)
        .map_err(|e| format!("Failed to write temporary sample PNG: {e}"))?;
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    if let Err(err) = fs::rename(&tmp, &path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Failed to move sample PNG into place: {err}"));
    }
    Ok(path)
}

fn is_valid_existing_png(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if meta.len() < 4_096 {
        return false;
    }
    image::image_dimensions(path)
        .map(|(w, h)| w == SAMPLE_WIDTH && h == SAMPLE_HEIGHT)
        .unwrap_or(false)
}

/// Generates a high-contrast 960x540 document PNG containing:
/// - Japanese title & memo lines
/// - 3-column aligned BOM table (triggers Table TSV & GFM Markdown table formatting)
/// - PCB silkscreen part IDs, hex register address & serial number (showcases Code / Serial mode)
pub fn generate_sample_demo_png_bytes() -> Result<Vec<u8>, String> {
    let rgba = render_sample_rgba()?;
    let mut bytes = Vec::new();
    rgba.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
        .map_err(|e| format!("Failed to encode sample PNG: {e}"))?;
    Ok(bytes)
}

#[cfg(target_os = "windows")]
fn render_sample_rgba() -> Result<RgbaImage, String> {
    use std::ffi::c_void;
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
        CreateCompatibleDC, CreateDIBSection, CreateFontW, CreatePen, CreateSolidBrush, DeleteDC,
        DeleteObject, DIB_RGB_COLORS, DEFAULT_CHARSET, DEFAULT_PITCH, FF_DONTCARE, FillRect,
        FW_BOLD, FW_NORMAL, FW_SEMIBOLD, HBITMAP, HDC, HGDIOBJ, LineTo, MoveToEx,
        OUT_DEFAULT_PRECIS, PS_SOLID, SelectObject, SetBkMode, SetTextColor, TRANSPARENT, TextOutW,
    };

    struct DcGuard(HDC);
    impl Drop for DcGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                unsafe {
                    let _ = DeleteDC(self.0);
                }
            }
        }
    }

    struct ObjGuard(HGDIOBJ);
    impl Drop for ObjGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                unsafe {
                    let _ = DeleteObject(self.0);
                }
            }
        }
    }

    fn rgb_colorref(r: u8, g: u8, b: u8) -> windows::Win32::Foundation::COLORREF {
        windows::Win32::Foundation::COLORREF(
            u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16),
        )
    }

    fn make_font(height: i32, weight: u32, face: &str) -> Result<ObjGuard, String> {
        let mut wide: Vec<u16> = face.encode_utf16().chain(std::iter::once(0)).collect();
        if wide.len() > 32 {
            wide.truncate(31);
            wide.push(0);
        }
        let hfont = unsafe {
            CreateFontW(
                -height,
                0,
                0,
                0,
                weight as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
                windows::core::PCWSTR(wide.as_ptr()),
            )
        };
        if hfont.is_invalid() {
            return Err(format!("CreateFontW failed for '{face}'"));
        }
        Ok(ObjGuard(HGDIOBJ(hfont.0)))
    }

    fn draw_str(dc: HDC, x: i32, y: i32, text: &str, color: windows::Win32::Foundation::COLORREF) {
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            SetTextColor(dc, color);
            let _ = TextOutW(dc, x, y, &wide);
        }
    }

    fn fill_box(dc: HDC, rect: RECT, rgb: (u8, u8, u8)) {
        unsafe {
            let brush = CreateSolidBrush(rgb_colorref(rgb.0, rgb.1, rgb.2));
            if !brush.is_invalid() {
                let _ = FillRect(dc, &rect, brush);
                let _ = DeleteObject(HGDIOBJ(brush.0));
            }
        }
    }

    fn draw_hline(dc: HDC, x0: i32, x1: i32, y: i32, r: u8, g: u8, b: u8) {
        unsafe {
            let pen = CreatePen(PS_SOLID, 1, rgb_colorref(r, g, b));
            if !pen.is_invalid() {
                let old = SelectObject(dc, HGDIOBJ(pen.0));
                let _ = MoveToEx(dc, x0, y, None);
                let _ = LineTo(dc, x1, y);
                let _ = SelectObject(dc, old);
                let _ = DeleteObject(HGDIOBJ(pen.0));
            }
        }
    }

    let w = SAMPLE_WIDTH as i32;
    let h = SAMPLE_HEIGHT as i32;

    let dc = unsafe { CreateCompatibleDC(None) };
    if dc.is_invalid() {
        return Err("CreateCompatibleDC failed".into());
    }
    let _dc_guard = DcGuard(dc);

    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bits_ptr: *mut c_void = std::ptr::null_mut();
    let hbm: HBITMAP = unsafe {
        CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0)
            .map_err(|e| format!("CreateDIBSection failed: {e}"))?
    };
    if hbm.is_invalid() || bits_ptr.is_null() {
        return Err("CreateDIBSection returned null bitmap".into());
    }
    let _bm_guard = ObjGuard(HGDIOBJ(hbm.0));

    let old_bm = unsafe { SelectObject(dc, HGDIOBJ(hbm.0)) };
    unsafe {
        SetBkMode(dc, TRANSPARENT);
    }

    // Crisp pure-white page background with subtle top accent stripe
    fill_box(
        dc,
        RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        },
        (255, 255, 255),
    );
    fill_box(
        dc,
        RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: 10,
        },
        (2, 132, 199),
    );

    let title_font = make_font(36, FW_BOLD.0, "Meiryo UI")?;
    let header_font = make_font(28, FW_BOLD.0, "Meiryo UI")?;
    let body_font = make_font(28, FW_NORMAL.0, "Meiryo UI")?;
    let code_font = make_font(28, FW_SEMIBOLD.0, "Segoe UI")?;

    let ink_dark = rgb_colorref(15, 23, 42);
    let ink_muted = rgb_colorref(30, 41, 59);

    // 1. Japanese heading
    let old_font = unsafe { SelectObject(dc, title_font.0) };
    draw_str(dc, 48, 36, "部品発注リスト・基板検査メモ", ink_dark);

    // Clean high-contrast header rules (pure white cell background maximizes OCR accuracy)
    draw_hline(dc, 44, w - 44, 102, 148, 163, 184);
    draw_hline(dc, 44, w - 44, 160, 100, 116, 139);

    // 2. 3-column aligned table (generous column gaps so Table TSV & GFM Markdown align cleanly)
    let col0_x = 64;
    let col1_x = 290;
    let col2_x = 760;

    unsafe {
        let _ = SelectObject(dc, header_font.0);
    }
    draw_str(dc, col0_x, 116, "部品番号", ink_dark);
    draw_str(dc, col1_x, 116, "品名", ink_dark);
    draw_str(dc, col2_x, 116, "数量", ink_dark);

    let rows: [(&str, &str, &str); 3] = [
        ("R102", "チップ抵抗 10k", "20"),
        ("C04", "セラミックコンデンサ", "15"),
        ("U12", "マイコン STM32F401", "4"),
    ];

    for (idx, (part, name, qty)) in rows.iter().enumerate() {
        let row_y = 182 + (idx as i32) * 72;
        unsafe {
            let _ = SelectObject(dc, code_font.0);
        }
        draw_str(dc, col0_x, row_y, part, ink_dark);
        unsafe {
            let _ = SelectObject(dc, body_font.0);
        }
        draw_str(dc, col1_x, row_y, name, ink_dark);
        unsafe {
            let _ = SelectObject(dc, code_font.0);
        }
        draw_str(dc, col2_x, row_y, qty, ink_dark);
        draw_hline(dc, 44, w - 44, row_y + 48, 203, 213, 225);
    }

    // 3. Single-column serial / PCB hex register / lot metadata footer
    unsafe {
        let _ = SelectObject(dc, code_font.0);
    }
    draw_str(dc, 64, 412, "SN-2026-0418 / 0x1A0F / LOT-A108", ink_dark);
    unsafe {
        let _ = SelectObject(dc, body_font.0);
    }
    draw_str(dc, 64, 466, "出荷前テスト合格 (KiriOCRサンプル)", ink_muted);

    unsafe {
        let _ = SelectObject(dc, old_font);
        let _ = SelectObject(dc, old_bm);
    }

    let pixel_count = (SAMPLE_WIDTH as usize) * (SAMPLE_HEIGHT as usize);
    let bgra = unsafe { std::slice::from_raw_parts(bits_ptr as *const u8, pixel_count * 4) };
    let mut rgba = vec![0u8; pixel_count * 4];
    for (src, dst) in bgra
        .as_chunks::<4>()
        .0
        .iter()
        .zip(rgba.as_chunks_mut::<4>().0.iter_mut())
    {
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
        dst[3] = 255;
    }

    RgbaImage::from_raw(SAMPLE_WIDTH, SAMPLE_HEIGHT, rgba)
        .ok_or_else(|| "Failed to construct RGBA image from GDI DIB".to_string())
}

#[cfg(not(target_os = "windows"))]
fn render_sample_rgba() -> Result<RgbaImage, String> {
    let mut img = RgbaImage::from_pixel(SAMPLE_WIDTH, SAMPLE_HEIGHT, image::Rgba([255, 255, 255, 255]));
    for y in 0..10 {
        for x in 0..SAMPLE_WIDTH {
            img.put_pixel(x, y, image::Rgba([2, 132, 199, 255]));
        }
    }
    Ok(img)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_decodable_sample_demo_png_in_dir() {
        let dir = std::env::temp_dir().join(format!(
            "kiriocr_sample_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        let _ = fs::remove_dir_all(&dir);

        let path = ensure_sample_demo_png_in(&dir).unwrap();
        assert!(path.is_file());
        let bytes = fs::read(&path).unwrap();
        assert!(bytes.len() > 4_096, "sample PNG should contain rendered text");

        let decoded = image::load_from_memory(&bytes).unwrap().to_rgba8();
        assert_eq!(decoded.dimensions(), (SAMPLE_WIDTH, SAMPLE_HEIGHT));

        // Verify dark text pixels exist on the white background.
        let dark_pixels = decoded
            .pixels()
            .filter(|p| p[0] < 80 && p[1] < 80 && p[2] < 80)
            .count();
        assert!(
            dark_pixels > 1_000,
            "expected crisp dark text pixels in sample PNG, found {dark_pixels}"
        );

        // Calling again reuses the cached file cleanly.
        let path2 = ensure_sample_demo_png_in(&dir).unwrap();
        assert_eq!(path, path2);

        let _ = fs::remove_dir_all(&dir);
    }
}
