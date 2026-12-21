//! A single-slot worker keeps audio and process startup off the UI thread.
use std::{
    io,
    sync::mpsc::{self, SyncSender},
};

pub fn start() -> SyncSender<()> {
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let wave = synthesize();
        while rx.recv().is_ok() {
            if let Err(e) = play(&wave) {
                eprintln!("Sound disabled: {e}");
                break;
            }
        }
    });
    tx
}
fn synthesize() -> Vec<u8> {
    const N: u32 = 4410;
    let mut data = b"RIFF".to_vec();
    data.extend((36 + 2 * N).to_le_bytes());
    data.extend(b"WAVEfmt ");
    data.extend(16_u32.to_le_bytes());
    data.extend([1, 0, 1, 0]);
    data.extend(22050_u32.to_le_bytes());
    data.extend(44100_u32.to_le_bytes());
    data.extend([2, 0, 16, 0]);
    data.extend(b"data");
    data.extend((2 * N).to_le_bytes());
    let mut seed = 1234567_u32;
    for i in 0..N {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let noise = seed as i32 as f32 / i32::MAX as f32;
        let t = i as f32 / N as f32;
        let envelope = (-9. * t).exp() + 0.32 * (-32. * (t - 0.22).abs()).exp();
        data.extend(((noise * envelope * 24000.) as i16).to_le_bytes());
    }
    data
}

#[cfg(windows)]
fn play(wave: &[u8]) -> io::Result<()> {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT, SND_SYNC};
    // SAFETY: the complete WAV buffer lives through synchronous playback.
    if unsafe {
        PlaySoundW(
            wave.as_ptr().cast(),
            std::ptr::null_mut(),
            SND_MEMORY | SND_SYNC | SND_NODEFAULT,
        )
    } == 0
    {
        return Err(io::Error::other("PlaySound failed"));
    }
    Ok(())
}

#[cfg(unix)]
fn play(wave: &[u8]) -> io::Result<()> {
    use std::io::Write;
    let mut file = tempfile::Builder::new().suffix(".wav").tempfile()?;
    file.write_all(wave)?;
    #[cfg(target_os = "linux")]
    let players = ["paplay", "pw-play", "aplay"];
    #[cfg(target_os = "macos")]
    let players = ["/usr/bin/afplay"];
    for player in players {
        if std::process::Command::new(player)
            .arg(file.path())
            .status()
            .is_ok_and(|s| s.success())
        {
            return Ok(());
        }
    }
    Err(io::Error::other("no working WAV player"))
}
