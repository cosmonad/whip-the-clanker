use super::*;
use whip_the_clanker::Point;
use x11rb::{
    connection::Connection,
    protocol::{
        shape,
        xproto::{ConnectionExt, KeyButMask},
    },
    rust_connection::RustConnection,
};

pub struct Desktop(RustConnection, u32);
impl Pointer for Desktop {
    fn connect() -> Result<Self, String> {
        if std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var_os("WAYLAND_SOCKET").is_some()
            || std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland")
        {
            return Err("Wayland has no portable global pointer or window placement API".into());
        }
        probe().map_err(|e| format!("X11 overlay unavailable: {e}"))
    }
    fn sample(&self, scale: f32) -> Result<Input, String> {
        let p = self
            .0
            .query_pointer(self.1)
            .map_err(|e| e.to_string())?
            .reply()
            .map_err(|e| e.to_string())?;
        if !p.same_screen {
            return Err("pointer left this X screen".into());
        }
        Ok(Input {
            position: Point(p.root_x as f32 / scale, p.root_y as f32 / scale),
            down: p.mask.contains(KeyButMask::BUTTON1),
            pressed: false,
        })
    }
}
fn probe() -> Result<Desktop, Box<dyn std::error::Error>> {
    let (c, i) = x11rb::connect(None)?;
    let screen = &c.setup().roots[i];
    let atom = c
        .intern_atom(false, format!("_NET_WM_CM_S{i}").as_bytes())?
        .reply()?
        .atom;
    if c.get_selection_owner(atom)?.reply()?.owner == 0 {
        return Err("no compositing manager".into());
    }
    if !screen
        .allowed_depths
        .iter()
        .any(|d| d.depth == 32 && !d.visuals.is_empty())
    {
        return Err("no 32-bit visual".into());
    }
    let v = shape::query_version(&c)?.reply()?;
    if (v.major_version, v.minor_version) < (1, 1) {
        return Err("need SHAPE 1.1 for click-through".into());
    }
    let root = screen.root;
    Ok(Desktop(c, root))
}

// eframe creates the GL window hidden. Set override-redirect before the
// first MapWindow so Mutter and tiling extensions never manage the overlay.
pub struct Overlay {
    connection: RustConnection,
    id: u32,
    kind: u32,
}
type ResultX<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;
impl Overlay {
    pub fn attach(window: &impl raw_window_handle::HasWindowHandle) -> ResultX<Self> {
        use raw_window_handle::RawWindowHandle;
        use x11rb::{protocol::xproto::*, wrapper::ConnectionExt as _};
        let id = match window.window_handle()?.as_raw() {
            RawWindowHandle::Xlib(h) => h.window as u32,
            RawWindowHandle::Xcb(h) => h.window.get(),
            _ => return Err("expected X11 window".into()),
        };
        let (connection, _) = x11rb::connect(None)?;
        let kind = connection
            .intern_atom(false, b"_NET_WM_WINDOW_TYPE")?
            .reply()?
            .atom;
        let tooltip = connection
            .intern_atom(false, b"_NET_WM_WINDOW_TYPE_TOOLTIP")?
            .reply()?
            .atom;
        connection
            .change_property32(PropMode::REPLACE, id, kind, AtomEnum::ATOM, &[tooltip])?
            .check()?;
        connection
            .change_window_attributes(id, &ChangeWindowAttributesAux::new().override_redirect(1))?
            .check()?;
        let overlay = Self {
            connection,
            id,
            kind,
        };
        overlay.raise()?;
        Ok(overlay)
    }
    pub fn raise(&self) -> ResultX<()> {
        use x11rb::protocol::xproto::{ConfigureWindowAux, StackMode};
        self.connection.configure_window(
            self.id,
            &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
        )?;
        self.connection.flush()?;
        Ok(())
    }
    pub fn restore(self) -> ResultX<()> {
        use x11rb::protocol::xproto::ChangeWindowAttributesAux;
        self.connection.unmap_window(self.id)?.check()?;
        self.connection
            .delete_property(self.id, self.kind)?
            .check()?;
        self.connection
            .change_window_attributes(
                self.id,
                &ChangeWindowAttributesAux::new().override_redirect(0),
            )?
            .check()?;
        self.connection.map_window(self.id)?.check()?;
        Ok(())
    }
}
