use whip_the_clanker::Input;

#[cfg(not(windows))]
pub mod shortcuts;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{Desktop, Overlay};
#[cfg(windows)]
pub mod windows;
#[cfg(windows)]
pub use windows::Desktop;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::Desktop;

pub trait Pointer {
    fn connect() -> Result<Self, String>
    where
        Self: Sized;
    fn sample(&self, scale: f32) -> Result<Input, String>;
}

// Keep polling independent of the swap chain. A quick press survives release
// while the UI is busy, and only the newest position matters.
use eframe::egui;
use std::{
    sync::{Arc, Mutex, Weak},
    time::Duration,
};
#[derive(Default)]
struct State {
    latest: Option<Result<Input, String>>,
    ctx: Option<egui::Context>,
}
pub struct Watch(Arc<Mutex<State>>, std::thread::Thread);
impl Watch {
    pub fn spawn() -> Result<Self, String> {
        let state = Arc::new(Mutex::new(State::default()));
        let weak = Arc::downgrade(&state);
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            let desktop = match Desktop::connect() {
                Ok(d) => d,
                Err(e) => {
                    let _ = tx.send(Err(e));
                    return;
                }
            };
            if tx.send(Ok(())).is_ok() {
                poll(desktop, weak)
            }
        });
        rx.recv().map_err(|_| "desktop worker stopped")??;
        Ok(Self(state, worker.thread().clone()))
    }
    #[cfg(not(windows))]
    pub fn pause(&self) {
        let mut state = self.0.lock().unwrap();
        state.ctx = None;
        if matches!(state.latest, Some(Ok(_))) {
            state.latest = None;
        }
    }
    pub fn read(&self, ctx: &egui::Context) -> Option<Result<Input, String>> {
        let mut state = self.0.lock().unwrap();
        if state.ctx.is_none() {
            state.ctx = Some(ctx.clone());
            self.1.unpark();
        }
        let result = state.latest.clone();
        if let Some(Ok(input)) = &mut state.latest {
            input.pressed = false;
        }
        result
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        self.1.unpark();
    }
}
fn poll(desktop: Desktop, state: Weak<Mutex<State>>) {
    let mut idle = 0u8;
    while let Some(shared) = state.upgrade() {
        let ctx = shared.lock().unwrap().ctx.clone();
        if let Some(ctx) = ctx {
            let sample = desktop.sample(ctx.pixels_per_point());
            let mut data = shared.lock().unwrap();
            if data.ctx.is_none() {
                continue;
            }
            match sample {
                Err(e) => {
                    data.latest = Some(Err(e));
                    drop(data);
                    ctx.request_repaint();
                    return;
                }
                Ok(mut input) => {
                    if data.latest.is_none() {
                        idle = 0;
                    }
                    if let Some(Ok(last)) = &data.latest {
                        input.pressed = last.pressed || input.down && !last.down;
                        if last.position == input.position && last.down == input.down {
                            idle = idle.saturating_add(1);
                        } else {
                            idle = 0
                        }
                    }
                    data.latest = Some(Ok(input));
                    drop(data);
                    if idle == 0 {
                        ctx.request_repaint()
                    }
                }
            }
        } else {
            drop(shared);
            std::thread::park();
            continue;
        }
        drop(shared);
        std::thread::sleep(Duration::from_millis(if idle > 60 { 24 } else { 8 }));
    }
}
