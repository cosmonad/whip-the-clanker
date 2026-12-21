//! Register only while a desktop overlay exists. macOS needs the UI thread.
use eframe::egui;
use global_hotkey::{
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{Code, HotKey, Modifiers},
};
use std::sync::mpsc;

#[derive(Debug, PartialEq)]
pub enum Action {
    Toggle,
    Quit,
}

pub struct Shortcuts {
    _manager: GlobalHotKeyManager,
    pub events: mpsc::Receiver<Action>,
}

impl Shortcuts {
    pub fn register(ctx: &egui::Context) -> Option<Self> {
        let manager = GlobalHotKeyManager::new()
            .map_err(|e| {
                eprintln!(
                    "Global shortcuts unavailable ({e}). Use Ctrl+C in the terminal to quit."
                );
            })
            .ok()?;
        let modifiers = Some(Modifiers::CONTROL | Modifiers::ALT);
        let toggle = HotKey::new(modifiers, Code::KeyW);
        let quit = HotKey::new(modifiers, Code::KeyQ);
        let (tx, events) = mpsc::channel();
        let ctx = ctx.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.state != HotKeyState::Pressed {
                return;
            }
            let action = if event.id == toggle.id() {
                Action::Toggle
            } else if event.id == quit.id() {
                Action::Quit
            } else {
                return;
            };
            if tx.send(action).is_ok() {
                ctx.request_repaint();
            }
        }));
        for (key, name) in [(toggle, "Ctrl+Alt+W"), (quit, "Ctrl+Alt+Q")] {
            if let Err(e) = manager.register(key) {
                eprintln!("{name} unavailable ({e}). Use Ctrl+C in the terminal to quit.");
            }
        }
        Some(Self {
            _manager: manager,
            events,
        })
    }
}
