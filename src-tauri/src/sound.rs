use std::sync::atomic::{AtomicU64, Ordering};

const COMPLETED_WAV: &[u8] = include_bytes!("../../src/assets/sounds/completed.wav");
const WAITING_WAV: &[u8] = include_bytes!("../../src/assets/sounds/waiting.wav");
const FAILED_WAV: &[u8] = include_bytes!("../../src/assets/sounds/failed.wav");

static PLAY_GENERATION: AtomicU64 = AtomicU64::new(0);

fn cue_bytes(kind: &str) -> (&'static str, &'static [u8]) {
    match kind {
        "attention" | "waiting" => ("waiting", WAITING_WAV),
        "failed" => ("failed", FAILED_WAV),
        _ => ("completed", COMPLETED_WAV),
    }
}

/// Returns a copy of a 16-bit PCM WAV buffer with samples scaled by `volume` (0.0..=1.0).
pub fn scale_wav_pcm16(wav: &[u8], volume: f32) -> Vec<u8> {
    let vol = if volume.is_finite() {
        volume.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut out = wav.to_vec();
    if vol >= 0.999 || out.len() < 12 || &out[0..4] != b"RIFF" || &out[8..12] != b"WAVE" {
        return out;
    }

    let mut pos = 12usize;
    let mut bits_per_sample: u16 = 16;
    while pos + 8 <= out.len() {
        let chunk_id = [out[pos], out[pos + 1], out[pos + 2], out[pos + 3]];
        let chunk_size = u32::from_le_bytes([
            out[pos + 4],
            out[pos + 5],
            out[pos + 6],
            out[pos + 7],
        ]) as usize;
        let data_start = pos + 8;
        let data_end = data_start.saturating_add(chunk_size).min(out.len());

        if &chunk_id == b"fmt " && data_start + 16 <= data_end {
            bits_per_sample = u16::from_le_bytes([out[data_start + 14], out[data_start + 15]]);
        } else if &chunk_id == b"data" && bits_per_sample == 16 {
            let mut i = data_start;
            while i + 1 < data_end {
                let sample = i16::from_le_bytes([out[i], out[i + 1]]) as f32;
                let scaled = (sample * vol)
                    .round()
                    .clamp(i16::MIN as f32, i16::MAX as f32) as i16;
                let bytes = scaled.to_le_bytes();
                out[i] = bytes[0];
                out[i + 1] = bytes[1];
                i += 2;
            }
            break;
        }

        // RIFF chunks are padded to even byte boundaries.
        let padded = chunk_size + (chunk_size & 1);
        match data_start.checked_add(padded) {
            Some(next) if next > pos => pos = next,
            _ => break,
        }
    }

    out
}

/// Plays one of the bundled alert chimes natively without spawning a browser AudioService process.
pub fn play_alert_cue(kind: &str, volume: f32) {
    if !volume.is_finite() || volume <= 0.0 {
        return;
    }
    let vol = volume.clamp(0.0, 1.0);
    let (canonical_kind, raw_wav) = cue_bytes(kind);
    let gen = PLAY_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;

    #[cfg(windows)]
    {
        let _ = canonical_kind;
        let scaled = scale_wav_pcm16(raw_wav, vol);
        play_windows_wav(scaled, gen);
    }

    #[cfg(target_os = "macos")]
    {
        play_macos_wav(canonical_kind, raw_wav, vol, gen);
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (canonical_kind, raw_wav, vol, gen);
    }
}

#[cfg(windows)]
fn play_windows_wav(wav: Vec<u8>, gen: u64) {
    use std::sync::{Mutex, OnceLock};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT, SND_PURGE, SND_SYNC};

    static AUDIO_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

    // Stop any currently playing cue immediately so rapid previews stay responsive.
    unsafe {
        let _ = PlaySoundW(PCWSTR::null(), HMODULE::default(), SND_PURGE);
    }

    // Copy into a 2-byte aligned buffer for PlaySoundW's PCWSTR parameter.
    let mut aligned: Vec<u16> = Vec::with_capacity(wav.len().div_ceil(2));
    for chunk in wav.chunks(2) {
        let lo = chunk[0];
        let hi = *chunk.get(1).unwrap_or(&0);
        aligned.push(u16::from_le_bytes([lo, hi]));
    }

    std::thread::spawn(move || {
        let lock = AUDIO_LOCK.get_or_init(|| Mutex::new(()));
        let _guard = match lock.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if PLAY_GENERATION.load(Ordering::SeqCst) != gen {
            return;
        }
        unsafe {
            let _ = PlaySoundW(
                PCWSTR::from_raw(aligned.as_ptr()),
                HMODULE::default(),
                SND_MEMORY | SND_SYNC | SND_NODEFAULT,
            );
        }
    });
}

#[cfg(target_os = "macos")]
fn play_macos_wav(kind: &str, raw_wav: &'static [u8], volume: f32, gen: u64) {
    let path = std::env::temp_dir().join(format!("t3-peek-cue-{kind}.wav"));
    let needs_write = std::fs::metadata(&path)
        .map(|m| m.len() != raw_wav.len() as u64)
        .unwrap_or(true);
    if needs_write {
        if let Err(err) = std::fs::write(&path, raw_wav) {
            log::warn!("Failed to stage alert WAV for macOS playback: {err}");
            return;
        }
    }

    let vol_arg = format!("{:.3}", volume);
    std::thread::spawn(move || {
        if PLAY_GENERATION.load(Ordering::SeqCst) != gen {
            return;
        }
        let _ = std::process::Command::new("/usr/bin/afplay")
            .arg("-v")
            .arg(&vol_arg)
            .arg(&path)
            .status();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first_pcm_samples(wav: &[u8], count: usize) -> Vec<i16> {
        let mut pos = 12usize;
        while pos + 8 <= wav.len() {
            let id = &wav[pos..pos + 4];
            let size =
                u32::from_le_bytes([wav[pos + 4], wav[pos + 5], wav[pos + 6], wav[pos + 7]])
                    as usize;
            let start = pos + 8;
            let end = start.saturating_add(size).min(wav.len());
            if id == b"data" {
                return wav[start..end]
                    .chunks_exact(2)
                    .take(count)
                    .map(|c| i16::from_le_bytes([c[0], c[1]]))
                    .collect();
            }
            pos = start + size + (size & 1);
        }
        Vec::new()
    }

    #[test]
    fn scale_wav_preserves_full_volume_and_zeroes_muted() {
        assert_eq!(scale_wav_pcm16(COMPLETED_WAV, 1.0), COMPLETED_WAV);

        let muted = scale_wav_pcm16(COMPLETED_WAV, 0.0);
        assert_eq!(muted.len(), COMPLETED_WAV.len());
        assert_eq!(&muted[0..12], &COMPLETED_WAV[0..12]);
        let samples = first_pcm_samples(&muted, 64);
        assert!(!samples.is_empty());
        assert!(samples.iter().all(|&s| s == 0));
    }

    #[test]
    fn scale_wav_attenuates_pcm16_samples() {
        let orig = first_pcm_samples(WAITING_WAV, 256);
        let half = first_pcm_samples(&scale_wav_pcm16(WAITING_WAV, 0.5), 256);
        assert_eq!(orig.len(), half.len());
        let non_zero = orig.iter().filter(|&&s| s.abs() > 100).count();
        assert!(non_zero > 0, "expected audible PCM samples in waiting.wav");
        for (&o, &h) in orig.iter().zip(half.iter()) {
            let expected = (o as f32 * 0.5).round() as i16;
            assert_eq!(h, expected);
        }
    }

    #[test]
    fn scale_wav_handles_invalid_input_safely() {
        let bogus = b"not-a-wav";
        assert_eq!(scale_wav_pcm16(bogus, 0.4), bogus);
    }
}
