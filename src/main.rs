#![cfg_attr(windows, windows_subsystem = "windows")]
mod labels;
const FONT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/whip.font"));
mod platform;
mod render;
mod sound;
mod words;
use eframe::egui::{self, ViewportCommand as Command};
use platform::Watch;
use std::time::{Duration, Instant};
use whip_the_clanker::{Config, Input, Point, Whip};

const HALF: f32 = 404.;
struct App {
    desktop: Option<Watch>,
    #[cfg(not(windows))]
    shortcuts: Option<platform::shortcuts::Shortcuts>,
    #[cfg(target_os = "linux")]
    overlay: Option<platform::Overlay>,
    whip: Whip,
    effects: words::Effects,
    last: Instant,
    pointer: Point,
    paused: bool,
    first: bool,
    config: Config,
    sound: Option<std::sync::mpsc::SyncSender<()>>,
}
impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        if self.desktop.is_some() {
            [0.; 4]
        } else {
            [0.06, 0.08, 0.14, 1.]
        }
    }
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let now = Instant::now();
        let elapsed = now - self.last;
        self.last = now;
        #[cfg(not(windows))]
        if let Some(keys) = &self.shortcuts {
            use platform::shortcuts::Action;
            for event in keys.events.try_iter() {
                match event {
                    Action::Quit => {
                        ctx.send_viewport_cmd(Command::Close);
                        return;
                    }
                    Action::Toggle => {
                        self.paused = !self.paused;
                        if self.paused
                            && let Some(watch) = &self.desktop
                        {
                            watch.pause();
                            self.effects.clear();
                            self.first = true;
                        }
                        eprintln!(
                            "{}",
                            if self.paused {
                                "Whip paused."
                            } else {
                                "Whip resumed."
                            }
                        );
                    }
                }
            }
            // A clear frame erases the whip while keeping the event loop awake
            // for a global resume or quit, even without pointer motion.
            if self.paused {
                return;
            }
        }
        let mut offset = egui::Vec2::ZERO;
        let input = if let Some(desktop) = &self.desktop {
            let Some(result) = desktop.read(ctx) else {
                return;
            };
            let sample = match result {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("Desktop input lost ({e}). Switching to windowed mode.");
                    self.desktop = None;
                    #[cfg(not(windows))]
                    {
                        self.shortcuts = None;
                    }
                    #[cfg(target_os = "linux")]
                    if let Some(overlay) = self.overlay.take()
                        && let Err(e) = overlay.restore()
                    {
                        eprintln!("Could not restore X11 window: {e}. Restart with --windowed.");
                        ctx.send_viewport_cmd(Command::Close);
                        return;
                    }
                    for cmd in [
                        Command::MousePassthrough(false),
                        Command::Decorations(true),
                        Command::WindowLevel(egui::WindowLevel::Normal),
                        Command::OuterPosition(egui::pos2(60., 60.)),
                    ] {
                        ctx.send_viewport_cmd(cmd);
                    }
                    ctx.request_repaint();
                    return;
                }
            };
            if self.first {
                self.whip = Whip::new(sample.position);
                self.whip.sync_button(sample.down);
            }
            let Point(x, y) = sample.position;
            offset = egui::vec2(HALF - x, HALF - y);
            if self.pointer != sample.position || self.first {
                self.first = false;
                #[cfg(target_os = "linux")]
                if let Some(overlay) = &self.overlay
                    && let Err(e) = overlay.raise()
                {
                    eprintln!("Cannot raise overlay: {e}");
                }
                ctx.send_viewport_cmd(Command::OuterPosition(egui::pos2(x - HALF, y - HALF)));
            }
            sample
        } else {
            let (escape, toggle, p, down, pressed) = ctx.input(|i| {
                let chord = i.modifiers.ctrl
                    && i.modifiers.alt
                    && !i.modifiers.shift
                    && !i.modifiers.mac_cmd;
                (
                    i.key_pressed(egui::Key::Escape) || chord && i.key_pressed(egui::Key::Q),
                    i.key_pressed(egui::Key::Space) || chord && i.key_pressed(egui::Key::W),
                    i.pointer.hover_pos(),
                    i.pointer.primary_down(),
                    i.pointer.primary_pressed(),
                )
            });
            if escape {
                ctx.send_viewport_cmd(Command::Close);
            }
            if toggle {
                self.paused = !self.paused;
            }

            if p.is_some() && !self.config.keep_cursor && !self.paused {
                ctx.set_cursor_icon(egui::CursorIcon::None);
            }
            Input {
                position: p.map_or(self.pointer, |p| Point(p.x, p.y)),
                down,
                pressed,
            }
        };
        self.pointer = input.position;
        let painter = ctx.layer_painter(egui::LayerId::background());
        if self.desktop.is_none() {
            painter.text(
                egui::pos2(18., 18.),
                egui::Align2::LEFT_TOP,
                if self.paused {
                    labels::PAUSED
                } else {
                    labels::HELP
                },
                egui::FontId::proportional(15.),
                egui::Color32::LIGHT_BLUE,
            );
        }
        if self.paused {
            return;
        }
        if self.whip.advance(input, elapsed) {
            self.effects.trigger(self.whip.impact(), now);
            if let Some(tx) = &self.sound {
                let _ = tx.try_send(());
            }
        }
        self.whip.draw(&mut render::Ink(painter.clone(), offset));
        self.effects.draw(&painter, offset, now);
        if self.whip.awake() {
            ctx.request_repaint_after(Duration::from_millis(8));
        }
    }
}

const USAGE: &str = "whip-the-clanker [--windowed] [--keep-cursor] [--no-sound] [--font PATH]";
const HELP: &str = r#"Whip the Clanker
For when "I'll run the tests now" was 40,000 tokens ago.

The whip follows your cursor. Desktop clicks still reach the app underneath,
so aim carefully around the Merge button. Wayland and desktops without
overlay support get a normal window.

Options
  --windowed       Keep the whip in a practice window.
  --keep-cursor    Keep the arrow visible in that window. The desktop
                   overlay always leaves it visible.
  --no-sound       Mute the crack. The clanker can read.
  --font PATH      Use a TTF or OTF for captions and hints this run.
                   Otherwise, use the embedded font.
  -h, --help       Read the manual. Already ahead of the clanker.

Controls
  Left-click       Crack the whip. Click during wind-up to queue one more.
  Ctrl+Alt+W       Pause or resume. On macOS, Alt is Option.
  Ctrl+Alt+Q       Quit. Both shortcuts are global in desktop mode.
  Ctrl+C           Quit from the terminal. The clanker clocks out.
  Space            Pause or resume in windowed mode.
  Esc              Quit in windowed mode.

Examples
  whip-the-clanker
  whip-the-clanker --windowed --keep-cursor
  whip-the-clanker --no-sound --font "Comic Sans MS.ttf""#;

fn usage_error(message: impl std::fmt::Display) -> ! {
    eprintln!(
        "Error: {message}\n\nUsage: {USAGE}\nRun 'whip-the-clanker --help' for options and examples."
    );
    std::process::exit(2)
}

fn main() {
    #[cfg(windows)]
    platform::windows::attach_terminal();
    if let Err(e) = run() {
        #[cfg(windows)]
        if !platform::windows::has_stderr() {
            platform::windows::dialog(&e.to_string());
        }
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn run() -> eframe::Result {
    let mut config = Config::default();
    let mut args = std::env::args_os().skip(1);
    let mut font_path = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--windowed") => config.windowed = true,
            Some("--keep-cursor") => config.keep_cursor = true,
            Some("--no-sound") => config.muted = true,
            Some("--font") => {
                let path = args
                    .next()
                    .filter(|p| !p.is_empty() && !p.to_string_lossy().starts_with("--"))
                    .unwrap_or_else(|| usage_error("--font requires a file path"));
                font_path = Some(std::path::PathBuf::from(path));
            }
            Some("-h" | "--help") => {
                println!("Usage: {USAGE}\n\n{HELP}");
                return Ok(());
            }
            _ => usage_error(format!("Unknown option {}", arg.to_string_lossy())),
        }
    }
    let font = if let Some(path) = font_path {
        let bytes = std::fs::read(&path)
            .unwrap_or_else(|e| usage_error(format!("Cannot read --font {}: {e}", path.display())));
        labels::validate_font(&bytes)
            .unwrap_or_else(|e| usage_error(format!("Invalid --font {}: {e}", path.display())));
        egui::FontData::from_owned(bytes)
    } else {
        egui::FontData::from_static(FONT)
    };
    let effects = words::Effects::new(&font.font)
        .unwrap_or_else(|e| usage_error(format!("Invalid font: {e}")));
    #[cfg(windows)]
    let mut effects = effects;
    #[cfg(windows)]
    if !config.windowed {
        match platform::windows::run_overlay(&config, &mut effects) {
            Ok(()) => return Ok(()),
            Err(error) => {
                platform::windows::dialog(&format!(
                    "Desktop overlay failed: {error}\nOpening practice mode."
                ));
                config.windowed = true;
            }
        }
    }
    let desktop = if config.windowed {
        None
    } else {
        Watch::spawn()
            .map_err(|e| eprintln!("{e}. Using windowed mode."))
            .ok()
    };
    let start = Point(380., 255.);
    let mut viewport = egui::ViewportBuilder::default().with_inner_size([800., 600.]);
    if desktop.is_some() {
        eprintln!("Whip the Clanker is on duty. Ctrl+Alt+W pauses. Ctrl+Alt+Q quits.");
        viewport = viewport
            .with_inner_size([HALF * 2.; 2])
            .with_decorations(false)
            .with_transparent(true)
            .with_mouse_passthrough(true)
            .with_active(false)
            .with_always_on_top()
            .with_resizable(false);
    }
    let options = eframe::NativeOptions {
        viewport,
        #[cfg(target_os = "macos")]
        event_loop_builder: if desktop.is_some() {
            Some(Box::new(|builder| {
                use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
                builder
                    .with_activation_policy(ActivationPolicy::Accessory)
                    .with_activate_ignoring_other_apps(false);
            }))
        } else {
            None
        },
        ..Default::default()
    };
    eframe::run_native(
        "Whip the Clanker",
        options,
        Box::new(move |cc| {
            let mut fonts = egui::FontDefinitions::empty();
            fonts.font_data.insert("whip".into(), font.into());
            for family in fonts.families.values_mut() {
                family.push("whip".into());
            }
            cc.egui_ctx.set_fonts(fonts);
            cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
            let sound = (!config.muted).then(sound::start);
            Ok(Box::new(App {
                #[cfg(target_os = "linux")]
                overlay: desktop
                    .as_ref()
                    .map(|_| platform::Overlay::attach(cc))
                    .transpose()?,
                #[cfg(not(windows))]
                shortcuts: desktop
                    .as_ref()
                    .and_then(|_| platform::shortcuts::Shortcuts::register(&cc.egui_ctx)),
                desktop,
                whip: Whip::new(start),
                effects,
                last: Instant::now(),
                pointer: start,
                paused: false,
                first: true,
                config,
                sound,
            }))
        }),
    )
}
