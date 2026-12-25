//! Screen region capture (Win32 GDI BitBlt) and Windows clipboard image/text helpers.

use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct CapturedImage {
    pub width: u32,
    pub height: u32,
    /// Top-down 32-bit premultiplied BGRA pixels.
    pub bgra: Vec<u8>,
}

#[derive(Debug, Clone)]
pub enum ClipboardImagePayload {
    Bitmap(CapturedImage),
    FilePath(PathBuf),
}

/// Captures a screen rectangle in virtual-desktop coordinates using GDI `BitBlt` into a top-down 32-bit DIB.
#[cfg(target_os = "windows")]
pub fn capture_screen_region(
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) -> Result<CapturedImage, String> {
    use std::ffi::c_void;
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleDC,
        CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetDC, ReleaseDC,
        SRCCOPY, SelectObject,
    };

    if width == 0 || height == 0 {
        return Err("Capture region must have positive width and height.".into());
    }
    let w = width as i32;
    let h = height as i32;
    let byte_len = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "Capture region dimensions overflow.".to_string())?;

    unsafe {
        let screen_dc = GetDC(None);
        if screen_dc.is_invalid() {
            return Err("Failed to acquire screen DC.".into());
        }

        let mem_dc = CreateCompatibleDC(Some(screen_dc));
        if mem_dc.is_invalid() {
            let _ = ReleaseDC(None, screen_dc);
            return Err("Failed to create memory DC.".into());
        }

        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h; // Top-down DIB
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB.0;

        let mut bits: *mut c_void = std::ptr::null_mut();
        let dib_res = CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0);
        let Ok(dib) = dib_res else {
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(None, screen_dc);
            return Err("Failed to create capture DIB section.".into());
        };
        if bits.is_null() {
            let _ = DeleteObject(dib.into());
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(None, screen_dc);
            return Err("Capture DIB returned null pixel pointer.".into());
        }

        let old_obj = SelectObject(mem_dc, dib.into());
        let blt_res = BitBlt(mem_dc, 0, 0, w, h, Some(screen_dc), x, y, SRCCOPY | CAPTUREBLT);
        let _ = GdiFlush();

        let mut bgra = Vec::new();
        if blt_res.is_ok() {
            let raw = std::slice::from_raw_parts(bits.cast::<u8>(), byte_len);
            bgra.extend_from_slice(raw);
            // GDI BitBlt often leaves alpha channel at 0; normalize to fully opaque 0xFF.
            for px in bgra.as_chunks_mut::<4>().0 {
                px[3] = 0xFF;
            }
        }

        SelectObject(mem_dc, old_obj);
        let _ = DeleteObject(dib.into());
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);

        blt_res.map_err(|e| format!("Screen BitBlt failed: {e}"))?;
        Ok(CapturedImage {
            width,
            height,
            bgra,
        })
    }
}

#[cfg(not(target_os = "windows"))]
pub fn capture_screen_region(
    _x: i32,
    _y: i32,
    _width: u32,
    _height: u32,
) -> Result<CapturedImage, String> {
    Err("Screen capture is only supported on Windows.".into())
}

/// Parses a Windows `CF_DIB` / `CF_DIBV5` memory block into a top-down opaque BGRA8 `CapturedImage`.
pub fn parse_dib_bytes(data: &[u8]) -> Result<CapturedImage, String> {
    if data.len() < 40 {
        return Err("Clipboard DIB header is too small.".into());
    }
    let read_u32 = |off: usize| -> u32 {
        u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]])
    };
    let read_i32 = |off: usize| -> i32 {
        i32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]])
    };
    let read_u16 = |off: usize| -> u16 { u16::from_le_bytes([data[off], data[off + 1]]) };

    let header_size = read_u32(0) as usize;
    if header_size < 40 || header_size > data.len() {
        return Err(format!("Invalid DIB header size: {header_size}"));
    }
    let width_i32 = read_i32(4);
    let height_i32 = read_i32(8);
    let bit_count = read_u16(14);
    let compression = read_u32(16);
    let clr_used = read_u32(32) as usize;

    if width_i32 <= 0 || height_i32 == 0 {
        return Err("Invalid DIB dimensions.".into());
    }
    let width = width_i32 as u32;
    let top_down = height_i32 < 0;
    let height = height_i32.unsigned_abs();
    if width > 16_384 || height > 16_384 {
        return Err("Clipboard image exceeds maximum supported dimensions.".into());
    }

    const BI_RGB: u32 = 0;
    const BI_BITFIELDS: u32 = 3;
    if compression != BI_RGB && compression != BI_BITFIELDS {
        return Err(format!("Unsupported DIB compression format: {compression}"));
    }

    // Determine pixel offset and optional bitfield masks.
    let mut pixel_offset = header_size;
    let mut masks = [0x00FF_0000u32, 0x0000_FF00u32, 0x0000_00FFu32]; // default R, G, B
    if compression == BI_BITFIELDS {
        if header_size == 40 {
            if data.len() < 52 {
                return Err("Truncated BI_BITFIELDS masks.".into());
            }
            masks = [read_u32(40), read_u32(44), read_u32(48)];
            pixel_offset = 52;
        } else if header_size >= 52 {
            // BITMAPV4HEADER / BITMAPV5HEADER store masks inside header at offsets 40..52
            masks = [read_u32(40), read_u32(44), read_u32(48)];
        }
    }
    if bit_count <= 8 {
        return Err(format!("Unsupported indexed DIB bit depth: {bit_count}"));
    }
    if clr_used > 0 && header_size == 40 {
        pixel_offset = pixel_offset.saturating_add(clr_used.saturating_mul(4));
    }

    let pixel_data = data
        .get(pixel_offset..)
        .ok_or_else(|| "DIB pixel offset out of range.".to_string())?;

    let row_bytes: usize = match bit_count {
        32 => (width as usize)
            .checked_mul(4)
            .ok_or_else(|| "DIB stride overflow.".to_string())?,
        24 => ((width as usize)
            .checked_mul(3)
            .ok_or_else(|| "DIB stride overflow.".to_string())?
            + 3)
            & !3,
        other => return Err(format!("Unsupported DIB bit depth: {other}")),
    };

    let needed = row_bytes
        .checked_mul(height as usize)
        .ok_or_else(|| "DIB buffer size overflow.".to_string())?;
    if pixel_data.len() < needed {
        return Err("Clipboard DIB pixel data is truncated.".into());
    }

    let out_len = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "Output BGRA size overflow.".to_string())?;
    let mut bgra = vec![0u8; out_len];

    let extract_channel = |val: u32, mask: u32| -> u8 {
        if mask == 0 {
            return 0;
        }
        let shift = mask.trailing_zeros();
        let max_v = mask >> shift;
        let raw = (val & mask) >> shift;
        if max_v == 255 {
            raw as u8
        } else {
            (raw * 255 + max_v / 2)
                .checked_div(max_v)
                .map_or(0, |v| v.min(255) as u8)
        }
    };

    for dst_y in 0..height as usize {
        let src_y = if top_down {
            dst_y
        } else {
            (height as usize - 1) - dst_y
        };
        let src_row = &pixel_data[src_y * row_bytes..(src_y + 1) * row_bytes];
        let dst_row = &mut bgra[dst_y * (width as usize) * 4..(dst_y + 1) * (width as usize) * 4];

        match bit_count {
            32 => {
                if compression == BI_BITFIELDS {
                    for x in 0..width as usize {
                        let px = u32::from_le_bytes([
                            src_row[x * 4],
                            src_row[x * 4 + 1],
                            src_row[x * 4 + 2],
                            src_row[x * 4 + 3],
                        ]);
                        dst_row[x * 4] = extract_channel(px, masks[2]);
                        dst_row[x * 4 + 1] = extract_channel(px, masks[1]);
                        dst_row[x * 4 + 2] = extract_channel(px, masks[0]);
                        dst_row[x * 4 + 3] = 0xFF;
                    }
                } else {
                    for x in 0..width as usize {
                        dst_row[x * 4] = src_row[x * 4];
                        dst_row[x * 4 + 1] = src_row[x * 4 + 1];
                        dst_row[x * 4 + 2] = src_row[x * 4 + 2];
                        dst_row[x * 4 + 3] = 0xFF;
                    }
                }
            }
            24 => {
                for x in 0..width as usize {
                    dst_row[x * 4] = src_row[x * 3];
                    dst_row[x * 4 + 1] = src_row[x * 3 + 1];
                    dst_row[x * 4 + 2] = src_row[x * 3 + 2];
                    dst_row[x * 4 + 3] = 0xFF;
                }
            }
            _ => unreachable!(),
        }
    }

    Ok(CapturedImage {
        width,
        height,
        bgra,
    })
}

/// Checks if the Windows clipboard currently contains an image (`CF_DIB`, `CF_DIBV5`, or image `CF_HDROP`).
#[cfg(target_os = "windows")]
pub fn clipboard_has_image() -> bool {
    use windows::Win32::System::DataExchange::IsClipboardFormatAvailable;

    const CF_DIB: u32 = 8;
    const CF_HDROP: u32 = 15;
    const CF_DIBV5: u32 = 17;

    unsafe {
        IsClipboardFormatAvailable(CF_DIBV5).is_ok()
            || IsClipboardFormatAvailable(CF_DIB).is_ok()
            || IsClipboardFormatAvailable(CF_HDROP).is_ok()
    }
}

#[cfg(not(target_os = "windows"))]
pub fn clipboard_has_image() -> bool {
    false
}

/// Reads an image from the Windows clipboard (`CF_DIBV5`, `CF_DIB`, or image file via `CF_HDROP`).
#[cfg(target_os = "windows")]
pub fn read_clipboard_image() -> Result<ClipboardImagePayload, String> {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};

    const CF_DIB: u32 = 8;
    const CF_HDROP: u32 = 15;
    const CF_DIBV5: u32 = 17;

    unsafe {
        let mut opened = false;
        for _ in 0..6 {
            if OpenClipboard(None).is_ok() {
                opened = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        if !opened {
            return Err("Could not open clipboard (busy).".into());
        }

        let res = (|| -> Result<ClipboardImagePayload, String> {
            // 1. Prefer CF_DIBV5 / CF_DIB bitmap data
            for fmt in [CF_DIBV5, CF_DIB] {
                if IsClipboardFormatAvailable(fmt).is_ok()
                    && let Ok(handle) = GetClipboardData(fmt)
                {
                    let hglobal = HGLOBAL(handle.0);
                    let size = GlobalSize(hglobal);
                    let ptr = GlobalLock(hglobal);
                    if !ptr.is_null() && size >= 40 {
                        let bytes = std::slice::from_raw_parts(ptr.cast::<u8>(), size).to_vec();
                        let _ = GlobalUnlock(hglobal);
                        if let Ok(img) = parse_dib_bytes(&bytes) {
                            return Ok(ClipboardImagePayload::Bitmap(img));
                        }
                    } else if !ptr.is_null() {
                        let _ = GlobalUnlock(hglobal);
                    }
                }
            }

            // 2. Fallback to CF_HDROP (copied image file from Explorer)
            if IsClipboardFormatAvailable(CF_HDROP).is_ok()
                && let Ok(handle) = GetClipboardData(CF_HDROP)
            {
                let hdrop = HDROP(handle.0);
                let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, None);
                if count > 0 {
                    let len = DragQueryFileW(hdrop, 0, None);
                    if len > 0 {
                        let mut buf = vec![0u16; len as usize + 1];
                        let copied = DragQueryFileW(hdrop, 0, Some(&mut buf));
                        if copied > 0 {
                            let s = String::from_utf16_lossy(&buf[..copied as usize]);
                            let path = PathBuf::from(s);
                            if is_supported_image_path(&path) {
                                return Ok(ClipboardImagePayload::FilePath(path));
                            }
                        }
                    }
                }
            }

            Err("No image found in the clipboard.".into())
        })();

        let _ = CloseClipboard();
        res
    }
}

#[cfg(not(target_os = "windows"))]
pub fn read_clipboard_image() -> Result<ClipboardImagePayload, String> {
    Err("Clipboard image reading is only supported on Windows.".into())
}

/// Writes UTF-16 text to the Windows clipboard (`CF_UNICODETEXT`) with brief retry on contention.
#[cfg(target_os = "windows")]
pub fn write_clipboard_text(text: &str) -> Result<(), String> {
    use windows::Win32::Foundation::{GlobalFree, HANDLE};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{
        GMEM_MOVEABLE, GMEM_ZEROINIT, GlobalAlloc, GlobalLock, GlobalUnlock,
    };

    const CF_UNICODETEXT: u32 = 13;

    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    let byte_len = wide.len() * std::mem::size_of::<u16>();

    unsafe {
        let hglobal = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, byte_len)
            .map_err(|e| format!("GlobalAlloc failed: {e}"))?;
        let ptr = GlobalLock(hglobal);
        if ptr.is_null() {
            let _ = GlobalFree(Some(hglobal));
            return Err("GlobalLock returned null.".into());
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr().cast::<u8>(), ptr.cast::<u8>(), byte_len);
        let _ = GlobalUnlock(hglobal);

        let mut opened = false;
        for _ in 0..6 {
            if OpenClipboard(None).is_ok() {
                opened = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        if !opened {
            let _ = GlobalFree(Some(hglobal));
            return Err("Clipboard is currently busy.".into());
        }

        let res = (|| -> Result<(), String> {
            EmptyClipboard().map_err(|e| format!("EmptyClipboard failed: {e}"))?;
            SetClipboardData(CF_UNICODETEXT, Some(HANDLE(hglobal.0)))
                .map_err(|e| format!("SetClipboardData failed: {e}"))?;
            Ok(())
        })();

        let _ = CloseClipboard();
        if res.is_err() {
            let _ = GlobalFree(Some(hglobal));
        }
        res
    }
}

#[cfg(not(target_os = "windows"))]
pub fn write_clipboard_text(_text: &str) -> Result<(), String> {
    Err("Clipboard text writing is only supported on Windows.".into())
}

pub fn is_supported_image_path(path: &std::path::Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "bmp" | "webp" | "tif" | "tiff" | "gif"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bottom_up_24bit_dib_with_row_padding() {
        // 3x2 24-bit bottom-up DIB: row = 9 bytes + 3 padding = 12 bytes
        let mut data = vec![0u8; 40 + 24];
        data[0..4].copy_from_slice(&40u32.to_le_bytes());
        data[4..8].copy_from_slice(&3i32.to_le_bytes());
        data[8..12].copy_from_slice(&2i32.to_le_bytes()); // bottom-up
        data[12..14].copy_from_slice(&1u16.to_le_bytes());
        data[14..16].copy_from_slice(&24u16.to_le_bytes());
        data[16..20].copy_from_slice(&0u32.to_le_bytes()); // BI_RGB

        // Bottom row (src y=0 -> dst y=1): pixel (0,1) = BGR(10, 20, 30)
        data[40] = 10;
        data[41] = 20;
        data[42] = 30;
        // Top row (src y=1 -> dst y=0): pixel (0,0) = BGR(100, 150, 200)
        data[52] = 100;
        data[53] = 150;
        data[54] = 200;

        let img = parse_dib_bytes(&data).unwrap();
        assert_eq!((img.width, img.height), (3, 2));
        // Top-left pixel (dst y=0, x=0)
        assert_eq!(&img.bgra[0..4], &[100, 150, 200, 255]);
        // Bottom-left pixel (dst y=1, x=0)
        assert_eq!(&img.bgra[12..16], &[10, 20, 30, 255]);
    }

    #[test]
    fn parses_top_down_32bit_dib_and_forces_opaque_alpha() {
        let mut data = vec![0u8; 40 + 16];
        data[0..4].copy_from_slice(&40u32.to_le_bytes());
        data[4..8].copy_from_slice(&2i32.to_le_bytes());
        data[8..12].copy_from_slice(&(-2i32).to_le_bytes()); // top-down
        data[12..14].copy_from_slice(&1u16.to_le_bytes());
        data[14..16].copy_from_slice(&32u16.to_le_bytes());
        data[40..44].copy_from_slice(&[5, 6, 7, 0]); // alpha=0 from GDI

        let img = parse_dib_bytes(&data).unwrap();
        assert_eq!(&img.bgra[0..4], &[5, 6, 7, 255]);
    }

    #[test]
    fn supported_image_extensions_check() {
        assert!(is_supported_image_path(std::path::Path::new("shot.PNG")));
        assert!(is_supported_image_path(std::path::Path::new("photo.webp")));
        assert!(!is_supported_image_path(std::path::Path::new("doc.pdf")));
    }
}
