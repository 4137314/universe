//! Procedural sound effects: synthesised from parameters, so the game ships
//! no audio files and every planet and species can sound different.
//!
//! Output is mono `f32` samples in `[-1, 1]` at [`RATE`]; [`to_wav`] wraps
//! them in a 16-bit PCM WAV for any audio backend.

use universe_core::Seed;

use crate::voxel::Voxel;

/// Sample rate of every generated sound.
pub const RATE: u32 = 22_050;

/// What a sound effect is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Effect {
    Step(Voxel),
    Mine(Voxel),
    Place,
    Hurt,
    Jump,
    /// A chemical gunshot.
    Gunshot,
    /// A coilgun or laser discharge.
    Discharge,
}

use std::f32::consts::TAU;

fn len(seconds: f32) -> usize {
    (seconds * RATE as f32) as usize
}

/// White noise in `[-1, 1]`.
fn noise(rng: &mut universe_core::SplitMix64) -> f32 {
    rng.next_f32() * 2.0 - 1.0
}

/// Scales to `peak` and fades the last 5 ms to silence (no end clicks).
fn finish(mut s: Vec<f32>, peak: f32) -> Vec<f32> {
    let max = s.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
    if max > 0.0 {
        let k = peak / max;
        for v in &mut s {
            *v *= k;
        }
    }
    let fade = len(0.005).min(s.len());
    let n = s.len();
    for i in 0..fade {
        s[n - 1 - i] *= i as f32 / fade as f32;
    }
    s
}

/// Noise burst through a one-pole low-pass (`cutoff` in `(0, 1]`), with an
/// exponential decay of `decay` per second, plus an optional ringing tone.
fn burst(
    rng: &mut universe_core::SplitMix64,
    seconds: f32,
    cutoff: f32,
    decay: f32,
    resonance: Option<(f32, f32)>,
) -> Vec<f32> {
    let mut y = 0.0;
    (0..len(seconds))
        .map(|i| {
            let t = i as f32 / RATE as f32;
            y += cutoff * (noise(rng) - y);
            let tone = resonance.map_or(0.0, |(f, gain)| gain * (TAU * f * t).sin());
            (y + tone) * (-decay * t).exp()
        })
        .collect()
}

/// A sine sweeping from `f0` to `f1` Hz with a decaying envelope.
fn sweep(seconds: f32, f0: f32, f1: f32, decay: f32) -> Vec<f32> {
    let mut phase = 0.0;
    let n = len(seconds);
    (0..n)
        .map(|i| {
            let k = i as f32 / n as f32;
            phase += TAU * (f0 + (f1 - f0) * k) / RATE as f32;
            let t = i as f32 / RATE as f32;
            let attack = (t / 0.005).min(1.0);
            phase.sin() * attack * (-decay * t).exp()
        })
        .collect()
}

fn mix(a: &mut [f32], b: &[f32], gain: f32) {
    for (x, y) in a.iter_mut().zip(b) {
        *x += y * gain;
    }
}

/// Synthesises an effect; `seed` adds variation between repeats.
#[must_use]
pub fn effect(effect: Effect, seed: Seed) -> Vec<f32> {
    let mut rng = seed.derive("sfx").rng();
    let jitter = rng.range_f32(0.9, 1.1);
    match effect {
        Effect::Step(material) => {
            let (cutoff, resonance) = match material {
                Voxel::SAND | Voxel::SNOW | Voxel::MOSS | Voxel::LEAF => (0.12, None),
                Voxel::PANEL | Voxel::GLASS | Voxel::NEON => (0.5, Some((1_150.0 * jitter, 0.35))),
                Voxel::ICE => (0.6, Some((2_400.0 * jitter, 0.2))),
                _ => (0.3 * jitter, None),
            };
            finish(burst(&mut rng, 0.09, cutoff, 45.0, resonance), 0.5)
        }
        Effect::Mine(material) => {
            let bright = if material == Voxel::GLASS || material == Voxel::ICE {
                0.8
            } else {
                0.4
            };
            let mut s = burst(&mut rng, 0.18, bright * jitter, 22.0, None);
            mix(&mut s, &sweep(0.18, 110.0 * jitter, 60.0, 25.0), 0.8);
            finish(s, 0.7)
        }
        Effect::Place => {
            let mut s = sweep(0.1, 140.0 * jitter, 90.0, 35.0);
            mix(&mut s, &burst(&mut rng, 0.1, 0.6, 90.0, None), 0.4);
            finish(s, 0.6)
        }
        Effect::Hurt => {
            let mut s = sweep(0.3, 230.0 * jitter, 100.0, 9.0);
            mix(&mut s, &burst(&mut rng, 0.3, 0.2, 14.0, None), 0.5);
            finish(s, 0.8)
        }
        Effect::Jump => finish(sweep(0.12, 220.0 * jitter, 480.0, 18.0), 0.35),
        // Muzzle blast: a sharp broadband crack with a short low thump.
        Effect::Gunshot => {
            let mut s = burst(&mut rng, 0.35, 0.9 * jitter, 16.0, None);
            mix(&mut s, &sweep(0.35, 90.0 * jitter, 45.0, 20.0), 0.5);
            finish(s, 0.9)
        }
        // Capacitor discharge: a falling whine with a little hiss.
        Effect::Discharge => {
            let mut s = sweep(0.25, 1_800.0 * jitter, 300.0, 10.0);
            mix(&mut s, &burst(&mut rng, 0.25, 0.3, 30.0, None), 0.15);
            finish(s, 0.7)
        }
    }
}

/// An alien phrase: one voiced syllable per word, pitched by species.
#[must_use]
pub fn voice(species: Seed, words: &[&str]) -> Vec<f32> {
    let mut rng = species.derive("voice").rng();
    let pitch = rng.range_f32(90.0, 320.0);
    let vibrato = rng.range_f32(3.0, 9.0);
    // Harmonic weights shape the timbre: from hollow to buzzing.
    let harmonics: Vec<f32> = (1..=6)
        .map(|h| rng.range_f32(0.1, 1.0) / h as f32)
        .collect();
    let mut out = Vec::new();
    for word in words {
        let vowels = word
            .chars()
            .filter(|c| "aeiouy".contains(*c))
            .count()
            .max(1);
        let seconds = 0.1 + 0.035 * word.chars().count() as f32;
        // Each word glides in pitch; vowels brighten it.
        let start = pitch * (1.0 + 0.15 * (word.len() % 3) as f32);
        let n = len(seconds);
        let mut phase = 0.0;
        for i in 0..n {
            let t = i as f32 / RATE as f32;
            let k = i as f32 / n as f32;
            let f = start * (1.0 - 0.2 * k) * (1.0 + 0.03 * (TAU * vibrato * t).sin());
            phase += TAU * f / RATE as f32;
            let sample: f32 = harmonics
                .iter()
                .enumerate()
                .take(2 + vowels.min(4))
                .map(|(h, w)| w * ((h + 1) as f32 * phase).sin())
                .sum();
            let envelope = (k * 12.0).min(1.0) * ((1.0 - k) * 8.0).min(1.0);
            out.push(sample * envelope);
        }
        out.extend(std::iter::repeat_n(0.0, len(0.05)));
    }
    finish(out, 0.6)
}

/// A seamless ambient loop (wind, distant hum) of `seconds` for a planet.
#[must_use]
pub fn ambience(planet: Seed, seconds: f32) -> Vec<f32> {
    let mut rng = planet.derive("ambience").rng();
    let n = len(seconds);
    let fade = len(0.5).min(n / 2);
    // Hum: partials with a whole number of cycles per loop, so they wrap.
    let hum: Vec<(f32, f32)> = (0..3)
        .map(|_| {
            let cycles = (rng.range_f32(40.0, 140.0) * seconds).round();
            (cycles / seconds, rng.range_f32(0.1, 0.3))
        })
        .collect();
    // Wind: slowly swelling low-passed noise, generated past the end and
    // cross-faded over the start so it wraps without a seam.
    let mut y = 0.0;
    let wind: Vec<f32> = (0..n + fade)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            y += 0.02 * (noise(&mut rng) - y);
            y * (1.0 + 0.5 * (TAU * t / seconds).sin())
        })
        .collect();
    let out: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let w = if i < fade {
                let k = i as f32 / fade as f32;
                wind[i] * k + wind[n + i] * (1.0 - k)
            } else {
                wind[i]
            };
            let h: f32 = hum.iter().map(|(f, g)| g * (TAU * f * t).sin()).sum();
            4.0 * w + 0.15 * h
        })
        .collect();
    let max = out.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
    out.into_iter().map(|v| v * 0.3 / max.max(1e-6)).collect()
}

/// Wraps samples in a 16-bit mono PCM WAV file.
#[must_use]
pub fn to_wav(samples: &[f32]) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut w = Vec::with_capacity(44 + data as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
    w.extend_from_slice(&1u16.to_le_bytes()); // PCM
    w.extend_from_slice(&1u16.to_le_bytes()); // mono
    w.extend_from_slice(&RATE.to_le_bytes());
    w.extend_from_slice(&(RATE * 2).to_le_bytes()); // byte rate
    w.extend_from_slice(&2u16.to_le_bytes()); // block align
    w.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        let v = (s.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16;
        w.extend_from_slice(&v.to_le_bytes());
    }
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peak(s: &[f32]) -> f32 {
        s.iter().fold(0.0, |m, v| m.max(v.abs()))
    }

    fn secs(s: &[f32]) -> f32 {
        s.len() as f32 / RATE as f32
    }

    #[test]
    fn effects_are_short_loud_enough_and_never_clip() {
        for e in [
            Effect::Step(Voxel::SAND),
            Effect::Step(Voxel::PANEL),
            Effect::Mine(Voxel::ROCK),
            Effect::Place,
            Effect::Hurt,
            Effect::Jump,
            Effect::Gunshot,
            Effect::Discharge,
        ] {
            let s = effect(e, Seed(1));
            assert!((0.03..=0.6).contains(&secs(&s)), "{e:?} lasts {}", secs(&s));
            assert!(peak(&s) <= 1.0 && peak(&s) > 0.2, "{e:?} peak {}", peak(&s));
            assert!(s.last().unwrap().abs() < 0.02, "{e:?} ends with a click");
        }
    }

    #[test]
    fn materials_and_seeds_change_the_sound() {
        let sand = effect(Effect::Step(Voxel::SAND), Seed(1));
        let metal = effect(Effect::Step(Voxel::PANEL), Seed(1));
        assert_ne!(sand, metal);
        assert_ne!(sand, effect(Effect::Step(Voxel::SAND), Seed(2)));
        assert_eq!(sand, effect(Effect::Step(Voxel::SAND), Seed(1)));
    }

    #[test]
    fn gunshots_are_broadband_discharges_are_tonal() {
        // Zero crossings per second: noise crosses far more often than a tone.
        let zc = |s: &[f32]| {
            s.windows(2)
                .filter(|w| w[0].signum() != w[1].signum())
                .count() as f32
                / secs(s)
        };
        let bang = effect(Effect::Gunshot, Seed(1));
        let zap = effect(Effect::Discharge, Seed(1));
        assert!(zc(&bang) > 2.0 * zc(&zap), "{} vs {}", zc(&bang), zc(&zap));
    }

    #[test]
    fn voices_follow_the_words() {
        let one = voice(Seed(3), &["ka"]);
        let three = voice(Seed(3), &["ka", "zor", "ith"]);
        assert!(secs(&three) > 2.0 * secs(&one));
        assert!(peak(&three) <= 1.0);
        assert_ne!(
            voice(Seed(3), &["ka"]),
            voice(Seed(4), &["ka"]),
            "species pitch"
        );
    }

    #[test]
    fn ambience_loops_without_a_seam() {
        let a = ambience(Seed(5), 4.0);
        assert_eq!(a.len(), 4 * RATE as usize);
        assert!(peak(&a) <= 1.0 && peak(&a) > 0.05);
        let seam = (a[a.len() - 1] - a[0]).abs();
        assert!(seam < 0.05, "loop seam jump {seam}");
    }

    #[test]
    fn wav_header_is_valid() {
        let w = to_wav(&[0.0, 1.0, -1.0, 0.5]);
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(&w[8..16], b"WAVEfmt ");
        assert_eq!(
            u32::from_le_bytes(w[4..8].try_into().unwrap()) as usize,
            w.len() - 8
        );
        assert_eq!(u32::from_le_bytes(w[24..28].try_into().unwrap()), RATE);
        assert_eq!(&w[36..40], b"data");
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()), 8);
        assert_eq!(i16::from_le_bytes([w[46], w[47]]), i16::MAX);
        assert_eq!(i16::from_le_bytes([w[48], w[49]]), -i16::MAX);
    }
}
