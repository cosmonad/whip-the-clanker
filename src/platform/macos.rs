use super::*;
use core_graphics::{
    event::CGEvent,
    event_source::{CGEventSource, CGEventSourceStateID},
};
use whip_the_clanker::Point;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceButtonState(state: i32, button: u32) -> bool;
}
pub struct Desktop(CGEventSource);
impl Pointer for Desktop {
    fn connect() -> Result<Self, String> {
        CGEventSource::new(CGEventSourceStateID::CombinedSessionState)
            .map(Self)
            .map_err(|_| "cannot open Quartz session".into())
    }
    fn sample(&self, _scale: f32) -> Result<Input, String> {
        let p = CGEvent::new(self.0.clone())
            .map_err(|_| "cannot read Quartz pointer")?
            .location();
        // SAFETY: combined session state and left mouse button are both zero.
        let down = unsafe { CGEventSourceButtonState(0, 0) };
        Ok(Input {
            position: Point(p.x as f32, p.y as f32),
            down,
            pressed: false,
        })
    }
}
