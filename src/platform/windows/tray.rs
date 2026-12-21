//! The hidden owner window shares the overlay thread and message pump.
use std::{
    cell::Cell,
    io,
    mem::{size_of, zeroed},
    ptr::null_mut,
    rc::Rc,
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    w,
};

const CALLBACK: u32 = WM_APP + 1;
const PAUSE: usize = 1;
const QUIT: usize = 2;

struct State {
    paused: Cell<bool>,
    quit: Cell<bool>,
    recreated: u32,
    icon: HICON,
}
thread_local! {
    static OWNER: Cell<Option<Rc<State>>> = const { Cell::new(None) };
}

pub struct Tray {
    hwnd: HWND,
    state: Rc<State>,
}

impl Tray {
    pub fn new() -> io::Result<Self> {
        // SAFETY: STATIC is a system class. All window, icon and hotkey
        // operations stay on this thread until Drop.
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!("Whip the Clanker"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            );
            if hwnd.is_null() {
                return Err(io::Error::last_os_error());
            }
            let icon = load_icon();
            let state = Rc::new(State {
                paused: Cell::new(false),
                quit: Cell::new(false),
                recreated: RegisterWindowMessageW(w!("TaskbarCreated")),
                icon,
            });
            let tray = Self { hwnd, state };
            OWNER.set(Some(tray.state.clone()));
            if icon.is_null()
                || SetWindowSubclass(hwnd, Some(dispatch), 1, 0) == 0
                || !add_icon(hwnd, icon)
            {
                return Err(io::Error::other(
                    "Could not create the Windows tray icon. Try --windowed.",
                ));
            }
            let flags = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
            let pause = RegisterHotKey(hwnd, PAUSE as i32, flags, VK_W.into()) != 0;
            let quit = RegisterHotKey(hwnd, QUIT as i32, flags, VK_Q.into()) != 0;
            if !pause || !quit {
                super::dialog(&format!(
                    "Shortcut unavailable: {}{}\nUse the Whip the Clanker tray menu instead.",
                    if pause { "" } else { "Ctrl+Alt+W " },
                    if quit { "" } else { "Ctrl+Alt+Q" }
                ));
            }
            if pause && quit {
                let mut note = notification(hwnd);
                note.uFlags = NIF_INFO;
                for (dst, c) in note
                    .szInfoTitle
                    .iter_mut()
                    .zip("Whip the Clanker".encode_utf16())
                {
                    *dst = c
                }
                for (dst, c) in note.szInfo.iter_mut().zip(
                    "Left-click to crack. Ctrl+Alt+W pauses or resumes. Ctrl+Alt+Q quits."
                        .encode_utf16(),
                ) {
                    *dst = c
                }
                Shell_NotifyIconW(NIM_MODIFY, &note);
            }
            Ok(tray)
        }
    }
    pub fn paused(&self) -> bool {
        self.state.paused.get()
    }
    pub fn quitting(&self) -> bool {
        self.state.quit.get()
    }
}

fn load_icon() -> HICON {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    // SAFETY: resource 1 is the icon group linked by build/icon.rs.
    // LoadImage returns a private icon, released when the tray is dropped.
    unsafe {
        LoadImageW(
            GetModuleHandleW(std::ptr::null()),
            std::ptr::without_provenance(1),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            0,
        )
    }
}

fn notification(hwnd: HWND) -> NOTIFYICONDATAW {
    // SAFETY: this Win32 descriptor permits zero initialization.
    let mut data: NOTIFYICONDATAW = unsafe { zeroed() };
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = 1;
    data
}
fn add_icon(hwnd: HWND, icon: HICON) -> bool {
    let mut data = notification(hwnd);
    data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    data.uCallbackMessage = CALLBACK;
    data.hIcon = icon;
    for (dst, c) in data
        .szTip
        .iter_mut()
        .zip("Whip the Clanker | click to pause, resume or quit".encode_utf16())
    {
        *dst = c
    }
    // SAFETY: the shell copies the descriptor and the icon stays live.
    unsafe { Shell_NotifyIconW(NIM_ADD, &data) != 0 }
}

fn menu(hwnd: HWND, paused: bool) -> usize {
    // SAFETY: this callback runs on the owning UI thread. TrackPopupMenu
    // completes synchronously before the menu is destroyed.
    unsafe {
        let popup = CreatePopupMenu();
        if popup.is_null() {
            return 0;
        }
        AppendMenuW(
            popup,
            MF_STRING,
            PAUSE,
            if paused { w!("Resume") } else { w!("Pause") },
        );
        AppendMenuW(popup, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(popup, MF_STRING, QUIT, w!("Quit"));
        let mut p = POINT { x: 0, y: 0 };
        GetCursorPos(&mut p);
        SetForegroundWindow(hwnd);
        let command = TrackPopupMenu(
            popup,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            p.x,
            p.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(popup);
        command as usize
    }
}

unsafe extern "system" fn dispatch(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    // Release the thread-local slot before entering a nested menu message loop.
    let state = OWNER.take();
    OWNER.set(state.clone());
    if let Some(s) = state {
        let command = match msg {
            WM_HOTKEY => wp,
            CALLBACK if matches!(lp as u32, WM_LBUTTONUP | WM_RBUTTONUP) => {
                menu(hwnd, s.paused.get())
            }
            _ if msg != 0 && msg == s.recreated => {
                if !add_icon(hwnd, s.icon) {
                    super::dialog("Tray icon lost. Restart Whip the Clanker.");
                    QUIT
                } else {
                    0
                }
            }
            _ => return unsafe { DefSubclassProc(hwnd, msg, wp, lp) },
        };
        match command {
            PAUSE => s.paused.set(!s.paused.get()),
            QUIT => s.quit.set(true),
            _ => return 0,
        }
        return 0;
    }
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

impl Drop for Tray {
    fn drop(&mut self) {
        OWNER.set(None);
        // SAFETY: these handles belong to this tray and are released once.
        unsafe {
            UnregisterHotKey(self.hwnd, PAUSE as i32);
            UnregisterHotKey(self.hwnd, QUIT as i32);
            Shell_NotifyIconW(NIM_DELETE, &notification(self.hwnd));
            RemoveWindowSubclass(self.hwnd, Some(dispatch), 1);
            DestroyWindow(self.hwnd);
            if !self.state.icon.is_null() {
                DestroyIcon(self.state.icon);
            }
        }
    }
}
