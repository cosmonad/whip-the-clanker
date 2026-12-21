# Whip the Clanker - Built for clankers, by a clanker

For when "I’ll run the tests now" was 40,000 tokens ago.

A small, click-through desktop whip. Move the mouse to drag the leather tail.
Left-click to wind up, roll a loop overhead and snap to the left.
**Clicks still reach the application underneath.**

### LLM disclosure

Yes, this entire repo is an LLM punchline. And yes, another LLM is probably reading this line right now.

## Build and run

Install stable Rust and Cargo. Set `WHIP_FONT` to a TTF or OTF file on your
machine. Cargo embeds it in the executable, so you only need the file at build time.

### Linux and macOS

```sh
export WHIP_FONT="/path/to/your/font.ttf"
cargo build --release --locked
./target/release/whip-the-clanker
```

### Windows (PowerShell)

```powershell
$env:WHIP_FONT = 'C:\Windows\Fonts\impact.ttf'
cargo build --release --locked
.\target\release\whip-the-clanker.exe
```

## Controls

In desktop mode the shortcuts work even when another app has focus.

| Platform | Pause or resume | Quit |
| --- | --- | --- |
| Linux (X11) | Ctrl+Alt+W | Ctrl+Alt+Q |
| macOS | Control+Option+W | Control+Option+Q |
| Windows | Ctrl+Alt+W | Ctrl+Alt+Q |

Windowed mode (including Wayland) accepts shortcuts only while focused.
Space pauses and Esc quits there. Windows also has a tray menu.

To run in the background on X11 or macOS and close the terminal, use

```sh
nohup ./target/release/whip-the-clanker >"$HOME/whip-the-clanker.log" 2>&1 </dev/null &
```

If another app owns a shortcut, check the log for registration warnings.

## Options

| Flag | Effect |
| --- | --- |
| `--windowed` | Practice inside a normal window. |
| `--keep-cursor` | Keep the arrow visible in windowed mode. |
| `--no-sound` | Mute the crack. The clanker can read. |
| `--font PATH` | Override the embedded font for this run. |
| `-h`, `--help` | Show controls and examples. |

## Platform notes

- **Linux** needs a C linker, pkg-config, OpenGL and X11 or Wayland libraries. The overlay requires a composited X11 session. Wayland automatically uses windowed mode because it restricts global pointer tracking and window placement.
- **macOS** builds need Xcode Command Line Tools. Fullscreen apps and other Spaces may hide the overlay. Native runtime testing is pending.
- **Windows** builds can use MSVC (C++ Build Tools and Windows SDK) or GNU (MinGW-w64).
