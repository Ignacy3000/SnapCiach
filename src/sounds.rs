//! Krótkie dźwięki interfejsu, generowane w kodzie (bez plików): najechanie, klik, „ciach”.
//! Odtwarzane przez Windows (PlaySound) w tle. Wyłączane w Ustawieniach.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

static ENABLED: AtomicBool = AtomicBool::new(true);

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

#[derive(Clone, Copy)]
pub enum Sound {
    Hover,
    Click,
    Snip,
}

const RATE: u32 = 44_100;

fn wav(samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut v = Vec::with_capacity(44 + data_len as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes()); // PCM
    v.extend_from_slice(&1u16.to_le_bytes()); // mono
    v.extend_from_slice(&RATE.to_le_bytes());
    v.extend_from_slice(&(RATE * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        v.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    v
}

fn tone(ms: f32, f0: f32, f1: f32, amp: f32, decay: f32) -> Vec<f32> {
    let n = (RATE as f32 * ms / 1000.0) as usize;
    let mut phase = 0.0f32;
    (0..n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let f = f0 + (f1 - f0) * t;
            phase += std::f32::consts::TAU * f / RATE as f32;
            let attack = (i as f32 / (RATE as f32 * 0.002)).min(1.0);
            phase.sin() * amp * attack * (-decay * t).exp()
        })
        .collect()
}

/// „Ciach”: dwa krótkie, metaliczne cięcia nożyczek.
fn snip_samples() -> Vec<f32> {
    let n = (RATE as f32 * 0.17) as usize;
    let mut out = vec![0.0f32; n];
    let mut seed = 0x1234_5678u32;
    let mut noise = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed as f32 / u32::MAX as f32) * 2.0 - 1.0
    };
    for (start_ms, amp) in [(0.0f32, 0.30f32), (62.0, 0.24)] {
        let s0 = (RATE as f32 * start_ms / 1000.0) as usize;
        let mut prev = 0.0;
        for i in 0..(RATE as f32 * 0.075) as usize {
            let t = i as f32 / RATE as f32;
            let nz = noise();
            let hp = nz - prev; // ostrzejszy, „metaliczny” szum
            prev = nz;
            let ring = (std::f32::consts::TAU * 3_400.0 * t).sin() * 0.5 + (std::f32::consts::TAU * 5_100.0 * t).sin() * 0.25;
            let env = (-t * 90.0).exp();
            if let Some(o) = out.get_mut(s0 + i) {
                *o += (hp * 0.6 + ring) * amp * env;
            }
        }
    }
    out
}

fn bytes(s: Sound) -> &'static [u8] {
    static HOVER: OnceLock<Vec<u8>> = OnceLock::new();
    static CLICK: OnceLock<Vec<u8>> = OnceLock::new();
    static SNIP: OnceLock<Vec<u8>> = OnceLock::new();
    match s {
        Sound::Hover => HOVER.get_or_init(|| wav(&tone(22.0, 2_300.0, 2_000.0, 0.06, 6.0))),
        Sound::Click => CLICK.get_or_init(|| wav(&tone(45.0, 1_300.0, 650.0, 0.16, 5.0))),
        Sound::Snip => SNIP.get_or_init(|| wav(&snip_samples())),
    }
}

pub fn play(s: Sound) {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    let data = bytes(s);
    #[cfg(any(windows, feature = "wincheck"))]
    unsafe {
        use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
        PlaySoundW(data.as_ptr() as *const u16, std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
    #[cfg(not(any(windows, feature = "wincheck")))]
    let _ = data;
}

#[cfg(test)]
mod tests {
    #[test]
    fn wav_headers() {
        for s in [super::Sound::Hover, super::Sound::Click, super::Sound::Snip] {
            let b = super::bytes(s);
            assert_eq!(&b[..4], b"RIFF");
            assert_eq!(&b[8..12], b"WAVE");
            assert!(b.len() > 1000);
        }
        std::fs::write("/tmp/snapciach_snip.wav", super::bytes(super::Sound::Snip)).unwrap();
    }
}
