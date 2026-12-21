//! Windows desktop mode owns its message pump and a top-down 32-bit bitmap.
use super::{Desktop, Pointer, tray::Tray};
use crate::{
    HALF, sound,
    words::{Effects, dib},
};
use std::{
    io,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use whip_the_clanker::{Config, Point, Whip};
use windows_sys::{
    Win32::{
        Foundation::{HWND, POINT, SIZE},
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    w,
};

struct Overlay {
    hwnd: HWND,
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u8,
    side: i32,
}
impl Overlay {
    fn new(side: i32) -> io::Result<Self> {
        // SAFETY: the class and title are static UTF-16 strings. All handles
        // belong to this thread. Drop also releases partially created objects.
        unsafe {
            let instance = GetModuleHandleW(null());
            let class = WNDCLASSW {
                lpfnWndProc: Some(DefWindowProcW),
                hInstance: instance,
                lpszClassName: w!("ClankerLayer"),
                ..zeroed()
            };
            if RegisterClassW(&class) == 0 {
                return Err(io::Error::last_os_error());
            }
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE,
                class.lpszClassName,
                w!("Whip the Clanker"),
                WS_POPUP,
                0,
                0,
                side,
                side,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            if hwnd.is_null() {
                return Err(io::Error::last_os_error());
            }
            let mut window = Self {
                hwnd,
                dc: CreateCompatibleDC(null_mut()),
                bitmap: null_mut(),
                bits: null_mut(),
                side,
            };
            if window.dc.is_null() {
                return Err(io::Error::last_os_error());
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: side,
                    biHeight: -side,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..zeroed()
                },
                ..zeroed()
            };
            let mut bits = null_mut();
            window.bitmap =
                CreateDIBSection(window.dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if window.bitmap.is_null()
                || bits.is_null()
                || SelectObject(window.dc, window.bitmap).is_null()
            {
                return Err(io::Error::last_os_error());
            }
            window.bits = bits.cast();
            Ok(window)
        }
    }
    fn pixels(&mut self) -> tiny_skia::PixmapMut<'_> {
        let n = self.side as usize;
        // SAFETY: the DIB has n rows of n 32-bit pixels with no row padding.
        // This exclusive borrow ends before UpdateLayeredWindow reads it.
        let bytes = unsafe { std::slice::from_raw_parts_mut(self.bits, n * n * 4) };
        tiny_skia::PixmapMut::from_bytes(bytes, n as u32, n as u32).unwrap()
    }
    fn present(&self, hand: Point, scale: f32, show: bool) -> io::Result<()> {
        let dst = POINT {
            x: (hand.0 * scale).round() as i32 - self.side / 2,
            y: (hand.1 * scale).round() as i32 - self.side / 2,
        };
        let size = SIZE {
            cx: self.side,
            cy: self.side,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        // SAFETY: the memory DC holds our valid premultiplied bitmap. Windows
        // copies it synchronously. Show only after the first successful copy.
        unsafe {
            if UpdateLayeredWindow(
                self.hwnd,
                null_mut(),
                &dst,
                &size,
                self.dc,
                &POINT { x: 0, y: 0 },
                0,
                &blend,
                ULW_ALPHA,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            if show
                && SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
                ) == 0
            {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(())
    }
}
impl Drop for Overlay {
    fn drop(&mut self) {
        // SAFETY: deleting the DC first releases its selection of the bitmap.
        unsafe {
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
            DestroyWindow(self.hwnd);
        }
    }
}

fn pump() -> bool {
    // SAFETY: dispatch only messages retrieved for this thread.
    unsafe {
        let mut message = zeroed();
        while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
            if message.message == WM_QUIT {
                return false;
            }
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    true
}

pub fn run_overlay(config: &Config, effects: &mut Effects) -> io::Result<()> {
    // Use physical desktop coordinates, including negative monitor origins.
    let scale = unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        GetDpiForSystem().max(96) as f32 / 96.
    };
    let mut window = Overlay::new(2 * (HALF * scale).round() as i32)?;
    let tray = Tray::new()?;
    let sound = (!config.muted).then(sound::start);
    let mut whip = Whip::new(Point::default());
    let mut last = Instant::now();
    let mut visible = false;
    let mut previous = None;
    let mut raised = last;
    eprintln!("Whip the Clanker is on duty. Ctrl+Alt+W pauses. Ctrl+Alt+Q quits.");
    while pump() && !tray.quitting() {
        let now = Instant::now();
        let mut wait = 24;
        if tray.paused() {
            if visible {
                unsafe {
                    ShowWindow(window.hwnd, SW_HIDE);
                }
                visible = false;
                previous = None;
            }
            wait = u32::MAX;
        } else {
            let input = Desktop.sample(scale).map_err(io::Error::other)?;
            let hand = input.position;
            let sample = (hand, input.down);
            if !visible {
                whip = Whip::new(hand);
                whip.sync_button(input.down);
                last = now;
            }
            if whip.awake() || previous != Some(sample) {
                if whip.advance(input, now - last) {
                    effects.trigger(whip.impact(), now);
                    if let Some(tx) = &sound {
                        let _ = tx.try_send(());
                    }
                }
                previous = Some(sample);
                dib::draw(&mut window.pixels(), &whip, effects, hand, now);
                let raise = !visible || now - raised >= Duration::from_secs(2);
                window.present(hand, scale, raise)?;
                if raise {
                    raised = now;
                }
                visible = true;
                wait = 16u32.saturating_sub(now.elapsed().as_millis() as u32);
            }
        }
        last = now;
        // No kernel handles. Tray and hotkey messages interrupt the wait.
        unsafe {
            MsgWaitForMultipleObjects(0, null(), 0, wait, QS_ALLINPUT);
        }
    }
    Ok(())
}
