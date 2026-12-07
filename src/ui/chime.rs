use crate::ui::attention::Cue;
use std::sync::Mutex;
use std::sync::mpsc;
use std::thread;

const SAMPLE_RATE: f32 = 22_050.0;

struct Note {
    hz: f32,
    ms: u32,
}

/// 在后台线程里顺序播放短提示，避免挡住 HUD 刷新。
pub struct ChimePlayer {
    tx: Mutex<Option<mpsc::SyncSender<(Cue, f32)>>>,
}

impl ChimePlayer {
    pub fn new() -> Self {
        Self {
            tx: Mutex::new(None),
        }
    }

    pub fn play(&self, cue: Cue, volume_percent: u8) {
        let volume = f32::from(volume_percent) / 100.0;
        if volume <= 0.0 {
            return;
        }
        let Some(tx) = self.sender() else {
            return;
        };
        let _ = tx.try_send((cue, volume));
    }

    fn sender(&self) -> Option<mpsc::SyncSender<(Cue, f32)>> {
        let mut slot = self.tx.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(tx) = slot.as_ref() {
            return Some(tx.clone());
        }
        let (tx, rx) = mpsc::sync_channel(4);
        let spawned = thread::Builder::new()
            .name("dota2-tips-chime".to_string())
            .spawn(move || {
                while let Ok((cue, volume)) = rx.recv() {
                    let wav = synthesize(cue, volume);
                    play_blocking(&wav);
                }
            })
            .is_ok();
        if !spawned {
            return None;
        }
        *slot = Some(tx.clone());
        Some(tx)
    }
}

impl Default for ChimePlayer {
    fn default() -> Self {
        Self::new()
    }
}

pub fn synthesize(cue: Cue, volume: f32) -> Vec<u8> {
    let notes: &[Note] = match cue {
        Cue::Power => &[Note { hz: 988.0, ms: 110 }],
        Cue::Stack => &[Note { hz: 740.0, ms: 70 }, Note { hz: 988.0, ms: 100 }],
        Cue::ItemReady => &[Note { hz: 523.0, ms: 140 }],
    };
    encode_wav(&render_notes(notes, volume))
}

fn render_notes(notes: &[Note], volume: f32) -> Vec<i16> {
    let amp = volume.clamp(0.0, 1.0) * 0.28 * f32::from(i16::MAX);
    let mut out = Vec::new();
    for (index, note) in notes.iter().enumerate() {
        let count = ((note.ms as f32 / 1000.0) * SAMPLE_RATE).round() as usize;
        for i in 0..count {
            let t = i as f32 / SAMPLE_RATE;
            let sample = (t * note.hz * std::f32::consts::TAU).sin() * envelope(i, count) * amp;
            out.push(sample.clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16);
        }
        if index + 1 < notes.len() {
            let gap = (0.028 * SAMPLE_RATE).round() as usize;
            out.extend(std::iter::repeat_n(0, gap));
        }
    }
    out
}

fn envelope(index: usize, len: usize) -> f32 {
    let attack = (SAMPLE_RATE * 0.008).round() as usize;
    let attack_gain = if index < attack {
        index as f32 / attack.max(1) as f32
    } else {
        1.0
    };
    let progress = index as f32 / len.max(1) as f32;
    attack_gain * (1.0 - progress).powf(1.35)
}

fn encode_wav(samples: &[i16]) -> Vec<u8> {
    let data_len = samples.len() * 2;
    let mut out = Vec::with_capacity(44 + data_len);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&22_050u32.to_le_bytes());
    out.extend_from_slice(&(22_050u32 * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_len as u32).to_le_bytes());
    for sample in samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

fn play_blocking(wav: &[u8]) {
    #[cfg(windows)]
    {
        if wav.is_empty() {
            return;
        }
        let mut aligned = vec![0u32; wav.len().div_ceil(4)];
        unsafe {
            std::ptr::copy_nonoverlapping(
                wav.as_ptr(),
                aligned.as_mut_ptr().cast::<u8>(),
                wav.len(),
            );
            let _ = PlaySoundW(
                aligned.as_ptr().cast::<u16>(),
                std::ptr::null_mut(),
                SND_SYNC | SND_NODEFAULT | SND_MEMORY,
            );
        }
    }
    #[cfg(not(windows))]
    {
        let _ = wav;
    }
}

#[cfg(windows)]
const SND_SYNC: u32 = 0x0000;
#[cfg(windows)]
const SND_NODEFAULT: u32 = 0x0002;
#[cfg(windows)]
const SND_MEMORY: u32 = 0x0004;

#[cfg(windows)]
#[link(name = "winmm")]
unsafe extern "system" {
    fn PlaySoundW(sound: *const u16, module: *mut core::ffi::c_void, flags: u32) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peak(wav: &[u8]) -> u16 {
        wav[44..]
            .chunks_exact(2)
            .map(|pair| i16::from_le_bytes([pair[0], pair[1]]).unsigned_abs())
            .max()
            .unwrap_or(0)
    }

    #[test]
    fn synthesized_cues_are_wavs_and_follow_volume() {
        let silent = synthesize(Cue::Power, 0.0);
        let quiet = synthesize(Cue::Power, 0.25);
        let loud = synthesize(Cue::Power, 1.0);
        let stack = synthesize(Cue::Stack, 1.0);
        assert!(silent.starts_with(b"RIFF"));
        assert_eq!(peak(&silent), 0);
        assert!(peak(&quiet) > 0);
        assert!(peak(&quiet) < peak(&loud));
        assert!(stack.len() > loud.len());
        assert!(synthesize(Cue::ItemReady, 1.0).len() > loud.len());
    }
}
