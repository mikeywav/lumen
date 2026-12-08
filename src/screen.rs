//! Screen capture for Screen Ambience (Windows, GDI).
//!
//! The primary screen is scaled straight down to 32x18 with StretchBlt.
//! GDI does the work, so it's cheap on CPU and memory.
//! The result is smoothed over time so the LEDs don't flicker.

use crate::effects::ScreenGrid;
use std::ffi::c_void;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, SetStretchBltMode, StretchBlt, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HALFTONE, HBITMAP, HDC, SRCCOPY,
};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

const W: usize = 32;
const H: usize = 18;
/// 0..1, how much of each new frame gets blended in (lower = calmer)
const SMOOTHING: f32 = 0.35;

pub struct Capturer {
    screen_dc: HDC,
    mem_dc: HDC,
    bitmap: HBITMAP,
    raw: Vec<u8>,
    pub grid: ScreenGrid,
}

impl Capturer {
    pub fn new() -> Option<Capturer> {
        unsafe {
            let screen_dc = GetDC(HWND::default());
            if screen_dc.is_invalid() {
                return None;
            }
            let mem_dc = CreateCompatibleDC(screen_dc);
            let bitmap = CreateCompatibleBitmap(screen_dc, W as i32, H as i32);
            SelectObject(mem_dc, bitmap);
            SetStretchBltMode(mem_dc, HALFTONE);
            Some(Capturer {
                screen_dc,
                mem_dc,
                bitmap,
                raw: vec![0; W * H * 4],
                grid: ScreenGrid {
                    w: W,
                    h: H,
                    px: vec![[0.0; 3]; W * H],
                },
            })
        }
    }

    /// Grabs a new frame and blends it into the grid.
    pub fn capture(&mut self) {
        unsafe {
            let sw = GetSystemMetrics(SM_CXSCREEN);
            let sh = GetSystemMetrics(SM_CYSCREEN);
            let _ = StretchBlt(
                self.mem_dc,
                0,
                0,
                W as i32,
                H as i32,
                self.screen_dc,
                0,
                0,
                sw,
                sh,
                SRCCOPY,
            );
            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: W as i32,
                    biHeight: -(H as i32), // negative = top-down rows
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let lines = GetDIBits(
                self.mem_dc,
                self.bitmap,
                0,
                H as u32,
                Some(self.raw.as_mut_ptr() as *mut c_void),
                &mut info,
                DIB_RGB_COLORS,
            );
            if lines <= 0 {
                return;
            }
        }
        // BGRA -> smoothed RGB
        for (i, px) in self.grid.px.iter_mut().enumerate() {
            let b = self.raw[i * 4] as f32;
            let g = self.raw[i * 4 + 1] as f32;
            let r = self.raw[i * 4 + 2] as f32;
            px[0] += (r - px[0]) * SMOOTHING;
            px[1] += (g - px[1]) * SMOOTHING;
            px[2] += (b - px[2]) * SMOOTHING;
        }
    }
}

impl Drop for Capturer {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.bitmap);
            let _ = DeleteDC(self.mem_dc);
            ReleaseDC(HWND::default(), self.screen_dc);
        }
    }
}
