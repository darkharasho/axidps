//! Plugin sounds and copying to the clipboard, for the page's `{"sound": ...}` and
//! `{"clipboard": ...}` asks. The page has already checked the plugin and its rate; the host
//! checks what only it can: the plugin's files, and that a copy follows a real click.
//!
//! Sounds are 16-bit PCM WAV: a few tones made here, or a plugin's own file. They play on
//! Windows with `PlaySoundW`, elsewhere with the first of `pw-play`, `paplay`, `aplay` found.

use std::path::Path;
use std::time::{Duration, Instant};

/// The built-in sounds a plugin can name.
pub const TONES: [&str; 4] = ["ping", "alert", "done", "error"];
/// A plugin's sound file: at most this many bytes, and this long.
pub const MAX_WAV_BYTES: u64 = 512 * 1024;
const MAX_SECONDS: u32 = 10;
/// A copy is only taken this soon after a click on the overlay.
pub const COPY_AFTER_CLICK: Duration = Duration::from_millis(1500);
/// At most this much text is copied.
pub const MAX_COPY: usize = 4096;
/// At most this much of a profile code (Options > Profiles) is copied or pasted.
pub const MAX_CODE: usize = 65_536;

/// Mono 16-bit samples at `rate` Hz.
#[derive(Debug, Clone, PartialEq)]
pub struct Pcm {
    pub rate: u32,
    pub channels: u16,
    pub samples: Vec<i16>,
}

/// A built-in sound by name.
pub fn tone(name: &str) -> Option<Pcm> {
    // (frequency Hz, milliseconds) steps.
    let steps: &[(f32, u32)] = match name {
        "ping" => &[(880.0, 120)],
        "alert" => &[(660.0, 140), (0.0, 40), (880.0, 160)],
        "done" => &[(523.0, 110), (784.0, 160)],
        "error" => &[(330.0, 160), (0.0, 40), (262.0, 200)],
        _ => return None,
    };
    let rate = 22050;
    let mut samples = Vec::new();
    for &(f, ms) in steps {
        let n = rate * ms / 1000;
        for i in 0..n {
            // A short fade in and out on each step, so it doesn't click.
            let edge = (i.min(n - 1 - i) as f32 / (rate as f32 * 0.008)).min(1.0);
            let t = i as f32 / rate as f32;
            let v = if f > 0.0 { (t * f * std::f32::consts::TAU).sin() * 0.35 * edge } else { 0.0 };
            samples.push((v * f32::from(i16::MAX)) as i16);
        }
    }
    Some(Pcm { rate, channels: 1, samples })
}

/// A 16-bit PCM WAV file's sound, or why it isn't one we play.
pub fn read_wav(b: &[u8]) -> Result<Pcm, &'static str> {
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err("not a WAV file");
    }
    let (mut fmt, mut data) = (None, None);
    let mut at = 12;
    while at + 8 <= b.len() {
        let id = &b[at..at + 4];
        let len = u32::from_le_bytes(b[at + 4..at + 8].try_into().unwrap()) as usize;
        let body = b.get(at + 8..(at + 8).saturating_add(len)).ok_or("a WAV chunk runs past the end")?;
        match id {
            b"fmt " => fmt = Some(body),
            b"data" => data = Some(body),
            _ => {}
        }
        at += 8 + len + (len & 1);
    }
    let fmt = fmt.filter(|f| f.len() >= 16).ok_or("no WAV format chunk")?;
    let data = data.ok_or("no WAV data")?;
    let u16_at = |o: usize| u16::from_le_bytes([fmt[o], fmt[o + 1]]);
    let (format, channels, bits) = (u16_at(0), u16_at(2), u16_at(14));
    let rate = u32::from_le_bytes(fmt[4..8].try_into().unwrap());
    if format != 1 || bits != 16 {
        return Err("only 16-bit PCM WAV plays");
    }
    if !(1..=2).contains(&channels) || !(8000..=48000).contains(&rate) {
        return Err("only mono or stereo at 8000 to 48000 Hz plays");
    }
    let samples: Vec<i16> = data.as_chunks::<2>().0.iter().map(|s| i16::from_le_bytes(*s)).collect();
    if samples.len() as u64 > u64::from(rate) * u64::from(channels) * u64::from(MAX_SECONDS) {
        return Err("longer than 10 seconds");
    }
    Ok(Pcm { rate, channels, samples })
}

/// A plugin's sound file `path`: checked, read and decoded.
pub fn read_wav_file(path: &Path) -> Result<Pcm, String> {
    let len = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if len > MAX_WAV_BYTES {
        return Err(format!("larger than {} KB", MAX_WAV_BYTES / 1024));
    }
    read_wav(&std::fs::read(path).map_err(|e| e.to_string())?).map_err(str::to_string)
}

/// `pcm` at `volume` percent (0-100), as a WAV file.
pub fn wav_bytes(pcm: &Pcm, volume: u32) -> Vec<u8> {
    let k = volume.min(100) as f32 / 100.0;
    let data_len = pcm.samples.len() * 2;
    let mut b = Vec::with_capacity(44 + data_len);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len as u32).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&pcm.channels.to_le_bytes());
    b.extend_from_slice(&pcm.rate.to_le_bytes());
    b.extend_from_slice(&(pcm.rate * u32::from(pcm.channels) * 2).to_le_bytes());
    b.extend_from_slice(&(pcm.channels * 2).to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&(data_len as u32).to_le_bytes());
    for s in &pcm.samples {
        b.extend_from_slice(&((f32::from(*s) * k) as i16).to_le_bytes());
    }
    b
}

/// Play a WAV file's bytes, cutting off whatever plays now. Errors are logged, not returned:
/// a missing player is not the plugin's fault.
pub fn play(wav: Vec<u8>) {
    #[cfg(windows)]
    {
        use std::sync::Mutex;
        use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
        // PlaySoundW plays from this buffer while it runs: it lives until the next sound, which
        // is only swapped in after the old one is stopped.
        static PLAYING: Mutex<Vec<u8>> = Mutex::new(Vec::new());
        let mut cur = PLAYING.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0);
            *cur = wav;
            PlaySoundW(cur.as_ptr() as *const u16, std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
        }
    }
    #[cfg(not(windows))]
    {
        let dir = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let file = dir.join("axidps-plugin-sound.wav");
        if let Err(e) = std::fs::write(&file, &wav) {
            println!("sound: could not write {}: {e}", file.display());
            return;
        }
        for player in ["pw-play", "paplay", "aplay"] {
            let mut c = std::process::Command::new(player);
            if player == "aplay" {
                c.arg("-q");
            }
            c.arg(&file).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
            if let Ok(mut child) = c.spawn() {
                // Reap it in the background so it doesn't linger as a zombie.
                std::thread::spawn(move || { let _ = child.wait(); });
                return;
            }
        }
        println!("sound: no pw-play, paplay or aplay to play plugin sounds with");
    }
}

/// Whether a copy asked for `now` follows a click on the overlay closely enough.
pub fn copy_allowed(last_click: Option<Instant>, now: Instant) -> bool {
    last_click.is_some_and(|t| now.saturating_duration_since(t) <= COPY_AFTER_CLICK)
}

/// Put `text` on the clipboard. The clipboard object stays alive for the host's life: on X11
/// the text is served from it.
pub fn copy(text: &str) -> bool {
    use std::sync::Mutex;
    static CLIP: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);
    let mut c = CLIP.lock().unwrap_or_else(|e| e.into_inner());
    if c.is_none() {
        match arboard::Clipboard::new() {
            Ok(n) => *c = Some(n),
            Err(e) => {
                println!("clipboard: {e}");
                return false;
            }
        }
    }
    let text: String = text.chars().filter(|ch| !ch.is_control() || *ch == '\n' || *ch == '\t').collect();
    match c.as_mut().map(|c| c.set_text(text)) {
        Some(Ok(())) => true,
        Some(Err(e)) => {
            println!("clipboard: {e}");
            false
        }
        None => false,
    }
}

/// The text on the clipboard (for pasting the GW2 API key in the hub), or None.
pub fn paste() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tones_make_valid_wavs() {
        for t in TONES {
            let p = tone(t).unwrap();
            assert!(!p.samples.is_empty());
            let back = read_wav(&wav_bytes(&p, 100)).unwrap();
            assert_eq!(back, p, "{t}");
        }
        assert_eq!(tone("siren"), None);
    }

    #[test]
    fn volume_scales_and_wav_checks() {
        let p = Pcm { rate: 8000, channels: 1, samples: vec![1000, -1000] };
        assert_eq!(read_wav(&wav_bytes(&p, 50)).unwrap().samples, vec![500, -500]);
        assert_eq!(read_wav(&wav_bytes(&p, 0)).unwrap().samples, vec![0, 0]);
        assert!(read_wav(b"nope").is_err());
        let mut eight = wav_bytes(&p, 100);
        eight[34] = 8; // bits per sample
        assert_eq!(read_wav(&eight), Err("only 16-bit PCM WAV plays"));
        let long = Pcm { rate: 8000, channels: 1, samples: vec![0; 8000 * 11] };
        assert_eq!(read_wav(&wav_bytes(&long, 100)), Err("longer than 10 seconds"));
        let mut cut = wav_bytes(&p, 100);
        cut.truncate(cut.len() - 1);
        assert!(read_wav(&cut).is_err(), "a data chunk past the end");
    }

    #[test]
    fn copy_needs_a_recent_click() {
        let now = Instant::now();
        assert!(!copy_allowed(None, now));
        assert!(copy_allowed(Some(now), now + Duration::from_millis(1000)));
        assert!(!copy_allowed(Some(now), now + Duration::from_millis(2000)));
    }
}
