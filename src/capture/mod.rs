use windows::Win32::{
    Foundation::HWND,
    Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, SRCCOPY,
    },
};

/// Capture a screen region as RGBA8 pixels (row-major, top-to-bottom).
/// Returns None if the capture fails (e.g., no display).
pub fn capture_region(x: i32, y: i32, w: u32, h: u32) -> Option<Vec<u8>> {
    if w == 0 || h == 0 {
        return None;
    }
    // SAFETY: GDI object lifetimes are manually managed below; all handles
    //         are checked for null before use and released in the same scope.
    unsafe {
        let screen_dc = GetDC(HWND(0));
        if screen_dc.is_invalid() {
            return None;
        }

        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc.is_invalid() {
            ReleaseDC(HWND(0), screen_dc);
            return None;
        }

        let bmp = CreateCompatibleBitmap(screen_dc, w as i32, h as i32);
        if bmp.is_invalid() {
            let _ = DeleteDC(mem_dc);
            ReleaseDC(HWND(0), screen_dc);
            return None;
        }

        let old = SelectObject(mem_dc, bmp);
        BitBlt(mem_dc, 0, 0, w as i32, h as i32, screen_dc, x, y, SRCCOPY).ok()?;

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32), // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: 0, // BI_RGB
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [Default::default()],
        };

        let pixel_count = (w * h) as usize;
        let mut bgra: Vec<u8> = vec![0u8; pixel_count * 4];

        let lines = GetDIBits(
            mem_dc,
            bmp,
            0,
            h,
            Some(bgra.as_mut_ptr() as *mut _),
            &bmi as *const _ as *mut _,
            DIB_RGB_COLORS,
        );

        SelectObject(mem_dc, old);
        let _ = DeleteObject(bmp);
        let _ = DeleteDC(mem_dc);
        ReleaseDC(HWND(0), screen_dc);

        if lines == 0 {
            return None;
        }

        // Convert BGRA → RGBA
        let mut rgba = vec![0u8; pixel_count * 4];
        for i in 0..pixel_count {
            rgba[i * 4] = bgra[i * 4 + 2]; // R
            rgba[i * 4 + 1] = bgra[i * 4 + 1]; // G
            rgba[i * 4 + 2] = bgra[i * 4]; // B
            rgba[i * 4 + 3] = 255; // A
        }
        Some(rgba)
    }
}

/// 3×3 box blur on RGBA8 pixel data (w×h).
pub fn box_blur(rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
    let (w, h) = (w as usize, h as usize);
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let mut r = 0u32;
            let mut g = 0u32;
            let mut b = 0u32;
            let mut n = 0u32;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx >= 0 && nx < w as i32 && ny >= 0 && ny < h as i32 {
                        let idx = (ny as usize * w + nx as usize) * 4;
                        r += rgba[idx] as u32;
                        g += rgba[idx + 1] as u32;
                        b += rgba[idx + 2] as u32;
                        n += 1;
                    }
                }
            }
            let idx = (y * w + x) * 4;
            out[idx] = (r / n) as u8;
            out[idx + 1] = (g / n) as u8;
            out[idx + 2] = (b / n) as u8;
            out[idx + 3] = 255;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_blur_identity_on_flat_color() {
        let w = 4u32;
        let h = 4u32;
        let rgba: Vec<u8> = (0..(w * h * 4))
            .map(|i| if i % 4 == 3 { 255 } else { 128 })
            .collect();
        let blurred = box_blur(&rgba, w, h);
        for chunk in blurred.chunks(4) {
            assert_eq!(chunk[0], 128);
            assert_eq!(chunk[1], 128);
            assert_eq!(chunk[2], 128);
            assert_eq!(chunk[3], 255);
        }
    }

    #[test]
    fn capture_region_does_not_panic() {
        // On any Windows machine this should return Some or None, never panic.
        let _ = capture_region(0, 0, 32, 32);
    }
}
