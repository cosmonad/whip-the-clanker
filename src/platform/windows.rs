use super::*;
use whip_the_clanker::Point;
use windows_sys::Win32::{
    Foundation::POINT,
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON},
        WindowsAndMessaging::GetCursorPos,
    },
};

pub struct Desktop;
impl Pointer for Desktop {
    fn connect() -> Result<Self, String> {
        Ok(Self)
    }
    fn sample(&self, scale: f32) -> Result<Input, String> {
        let mut p = POINT { x: 0, y: 0 };
        // SAFETY: p is writable and the virtual key takes no pointers.
        unsafe {
            if GetCursorPos(&mut p) == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            Ok(Input {
                position: Point(p.x as f32 / scale, p.y as f32 / scale),
                down: GetAsyncKeyState(VK_LBUTTON.into()) < 0,
                pressed: false,
            })
        }
    }
}

mod overlay;
mod tray;
pub use overlay::run_overlay;

pub fn dialog(message: &str) {
    use windows_sys::{
        Win32::UI::WindowsAndMessaging::{MB_OK, MessageBoxW},
        w,
    };
    let wide: Vec<u16> = message.encode_utf16().chain([0]).collect();
    // SAFETY: both strings are terminated and live through the call.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            wide.as_ptr(),
            w!("Whip the Clanker"),
            MB_OK,
        );
    }
}

pub fn attach_terminal() {
    use windows_sys::Win32::System::Console::*;
    // A GUI executable has no console under Explorer. Preserve inherited
    // pipe/file handles when the shell has redirected standard output.
    unsafe {
        if GetStdHandle(STD_OUTPUT_HANDLE).is_null() && GetStdHandle(STD_ERROR_HANDLE).is_null() {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}
pub fn has_stderr() -> bool {
    use windows_sys::Win32::System::Console::*;
    unsafe { !GetStdHandle(STD_ERROR_HANDLE).is_null() }
}
