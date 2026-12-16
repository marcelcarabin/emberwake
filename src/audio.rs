//! Every sound is synthesized here at start-up: no sound files ship with the game.

use crate::sim::Rng;
use macroquad::audio::{load_sound_from_bytes, play_sound, stop_sound, PlaySoundParams, Sound};
use std::f32::consts::TAU;

const RATE: u32 = 44_100;

pub struct Audio {
    pub flare: Sound,
    pub pickup: [Sound; 3],
    pub hit: Sound,
    pub kill: Sound,
    pub hurt: Sound,
    pub levelup: Sound,
    pub brazier: Sound,
    pub spark: Sound,
    pub swarm: Sound,
    pub boss: Sound,
    pub dawn: Sound,
    pub death: Sound,
    pub click: Sound,
    pub music: Sound,
    pub muted: bool,
    music_on: bool,
    pickup_i: usize,
    /// Seconds before each kind of short sound may play again, so crowds don't roar.
    gaps: [f32; 4],
}

impl Audio {
    pub async fn load() -> Audio {
        let mut rng = Rng::new(99);
        let s = |v: Vec<f32>| async move { load_sound_from_bytes(&wav(&v)).await.expect("synth sound") };
        Audio {
            flare: s(flare(&mut rng)).await,
            pickup: [s(bell(1320.0, 0.14, 0.35)).await, s(bell(1480.0, 0.14, 0.35)).await, s(bell(1760.0, 0.14, 0.35)).await],
            hit: s(thud(&mut rng)).await,
            kill: s(poof(&mut rng)).await,
            hurt: s(hurt()).await,
            levelup: s(arpeggio()).await,
            brazier: s(fire(&mut rng)).await,
            spark: s(zap(&mut rng)).await,
            swarm: s(horn(110.0, 1.8)).await,
            boss: s(boss(&mut rng)).await,
            dawn: s(dawn()).await,
            death: s(death()).await,
            click: s(bell(900.0, 0.06, 0.25)).await,
            music: s(music(&mut rng)).await,
            muted: false,
            music_on: false,
            pickup_i: 0,
            gaps: [0.0; 4],
        }
    }

    pub fn tick(&mut self, dt: f32) {
        for g in &mut self.gaps {
            *g -= dt;
        }
    }

    pub fn play(&self, s: &Sound, volume: f32) {
        if !self.muted {
            play_sound(s, PlaySoundParams { looped: false, volume });
        }
    }

    /// Plays a sound that may come many times a second, at most once per `gap` seconds.
    pub fn play_gapped(&mut self, which: usize, gap: f32, volume: f32) {
        if self.gaps[which] > 0.0 || self.muted {
            return;
        }
        self.gaps[which] = gap;
        let s = match which {
            0 => &self.hit,
            1 => &self.kill,
            2 => {
                self.pickup_i = (self.pickup_i + 1) % 3;
                &self.pickup[self.pickup_i]
            }
            _ => &self.spark,
        };
        play_sound(s, PlaySoundParams { looped: false, volume });
    }

    pub fn set_music(&mut self, on: bool) {
        let on = on && !self.muted;
        if on != self.music_on {
            self.music_on = on;
            if on {
                play_sound(&self.music, PlaySoundParams { looped: true, volume: 0.5 });
            } else {
                stop_sound(&self.music);
            }
        }
    }

    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        if self.muted && self.music_on {
            stop_sound(&self.music);
            self.music_on = false;
        }
    }
}

fn wav(samples: &[f32]) -> Vec<u8> {
    let data_len = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32000.0) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

fn buf(secs: f32) -> Vec<f32> {
    vec![0.0; (secs * RATE as f32) as usize]
}

fn t_of(i: usize) -> f32 {
    i as f32 / RATE as f32
}

/// One-pole low-pass filter, in place.
fn lowpass(v: &mut [f32], cutoff: impl Fn(f32) -> f32) {
    let mut y = 0.0;
    for (i, s) in v.iter_mut().enumerate() {
        let a = 1.0 - (-TAU * cutoff(t_of(i)) / RATE as f32).exp();
        y += a * (*s - y);
        *s = y;
    }
}

fn env(t: f32, attack: f32, decay: f32) -> f32 {
    if t < attack {
        t / attack
    } else {
        (-(t - attack) / decay).exp()
    }
}

fn bell(freq: f32, len: f32, vol: f32) -> Vec<f32> {
    let mut v = buf(len + 0.3);
    for (i, s) in v.iter_mut().enumerate() {
        let t = t_of(i);
        let e = env(t, 0.003, len * 0.6);
        *s = vol * e * ((TAU * freq * t).sin() + 0.4 * (TAU * freq * 2.76 * t).sin() * (-t * 12.0).exp() + 0.2 * (TAU * freq * 5.4 * t).sin() * (-t * 25.0).exp());
    }
    v
}

fn flare(rng: &mut Rng) -> Vec<f32> {
    let mut noise: Vec<f32> = (0..buf(0.9).len()).map(|_| rng.range(-1.0, 1.0)).collect();
    lowpass(&mut noise, |t| 300.0 + 3500.0 * (t / 0.25).min(1.0) * (-t * 2.5).exp());
    for (i, s) in noise.iter_mut().enumerate() {
        let t = t_of(i);
        let boom = (TAU * (90.0 - 40.0 * t) * t).sin() * env(t, 0.005, 0.18);
        *s = *s * 1.4 * env(t, 0.05, 0.28) + 0.6 * boom;
    }
    noise
}

fn thud(rng: &mut Rng) -> Vec<f32> {
    let mut v: Vec<f32> = (0..buf(0.12).len()).map(|_| rng.range(-1.0, 1.0)).collect();
    lowpass(&mut v, |_| 900.0);
    for (i, s) in v.iter_mut().enumerate() {
        let t = t_of(i);
        *s = (*s * 1.2 + 0.5 * (TAU * 150.0 * t).sin()) * env(t, 0.002, 0.03);
    }
    v
}

fn poof(rng: &mut Rng) -> Vec<f32> {
    let mut v: Vec<f32> = (0..buf(0.35).len()).map(|_| rng.range(-1.0, 1.0)).collect();
    lowpass(&mut v, |t| 2400.0 * (-t * 9.0).exp() + 200.0);
    for (i, s) in v.iter_mut().enumerate() {
        let t = t_of(i);
        let f = 520.0 * (-t * 5.0).exp() + 120.0;
        *s = (*s * 0.9 + 0.35 * (TAU * f * t).sin()) * env(t, 0.004, 0.08);
    }
    v
}

fn hurt() -> Vec<f32> {
    let mut v = buf(0.25);
    for (i, s) in v.iter_mut().enumerate() {
        let t = t_of(i);
        let saw = |f: f32| 2.0 * ((f * t) % 1.0) - 1.0;
        *s = 0.3 * (saw(98.0) + saw(104.0)) * env(t, 0.005, 0.08);
    }
    lowpass(&mut v, |_| 1100.0);
    v
}

fn arpeggio() -> Vec<f32> {
    let mut v = buf(1.4);
    for (n, f) in [523.25, 659.25, 783.99, 1046.5].iter().enumerate() {
        let b = bell(*f, 0.5, 0.3);
        let start = (n as f32 * 0.09 * RATE as f32) as usize;
        for (i, s) in b.iter().enumerate() {
            if let Some(o) = v.get_mut(start + i) {
                *o += s;
            }
        }
    }
    v
}

fn fire(rng: &mut Rng) -> Vec<f32> {
    let len = buf(1.4).len();
    let mut v: Vec<f32> = (0..len).map(|_| rng.range(-1.0, 1.0)).collect();
    lowpass(&mut v, |t| 600.0 + 2000.0 * (-t * 3.0).exp());
    for (i, s) in v.iter_mut().enumerate() {
        let t = t_of(i);
        *s *= 1.3 * env(t, 0.08, 0.5);
    }
    // Crackles.
    for _ in 0..30 {
        let at = rng.below(len - 600);
        let amp = rng.range(0.2, 0.6);
        for k in 0..300 {
            v[at + k] += amp * rng.range(-1.0, 1.0) * (-(k as f32) / 40.0).exp();
        }
    }
    v
}

fn zap(rng: &mut Rng) -> Vec<f32> {
    let mut v = buf(0.1);
    for (i, s) in v.iter_mut().enumerate() {
        let t = t_of(i);
        let f = 2400.0 - 15000.0 * t;
        *s = 0.25 * ((TAU * f * t).sin() + 0.3 * rng.range(-1.0, 1.0)) * env(t, 0.002, 0.025);
    }
    v
}

fn horn(freq: f32, len: f32) -> Vec<f32> {
    let mut v = buf(len);
    for (i, s) in v.iter_mut().enumerate() {
        let t = t_of(i);
        let e = (t / 0.5).min(1.0) * ((len - t) / 0.7).clamp(0.0, 1.0);
        let vib = 1.0 + 0.004 * (TAU * 5.0 * t).sin();
        let mut x = 0.0;
        for h in 1..7 {
            x += (TAU * freq * h as f32 * vib * t).sin() / h as f32;
        }
        *s = 0.25 * e * x;
    }
    lowpass(&mut v, |t| 400.0 + 900.0 * (t / 0.6).min(1.0));
    v
}

fn boss(rng: &mut Rng) -> Vec<f32> {
    let len = buf(3.5).len();
    let mut rumble: Vec<f32> = (0..len).map(|_| rng.range(-1.0, 1.0)).collect();
    lowpass(&mut rumble, |_| 120.0);
    let mut v = buf(3.5);
    for (i, s) in v.iter_mut().enumerate() {
        let t = t_of(i);
        let e = (t / 0.8).min(1.0) * ((3.5 - t) / 1.2).clamp(0.0, 1.0);
        let chord = [55.0, 58.27, 82.41].iter().map(|f| (TAU * f * t).sin() + 0.5 * (TAU * f * 2.0 * t).sin()).sum::<f32>();
        *s = e * (0.22 * chord + 3.0 * rumble[i]);
    }
    v
}

fn dawn() -> Vec<f32> {
    let mut v = buf(4.0);
    for (i, s) in v.iter_mut().enumerate() {
        let t = t_of(i);
        let e = (t / 1.0).min(1.0) * ((4.0 - t) / 1.5).clamp(0.0, 1.0);
        let chord = [261.63, 329.63, 392.0, 523.25].iter().map(|f| (TAU * f * t).sin()).sum::<f32>();
        *s = 0.12 * e * chord;
    }
    for (n, f) in [1046.5, 1318.5, 1568.0, 2093.0].iter().enumerate() {
        let b = bell(*f, 0.8, 0.15);
        let start = ((0.6 + n as f32 * 0.25) * RATE as f32) as usize;
        for (i, s) in b.iter().enumerate() {
            if let Some(o) = v.get_mut(start + i) {
                *o += s;
            }
        }
    }
    v
}

fn death() -> Vec<f32> {
    let mut v = buf(2.2);
    for (i, s) in v.iter_mut().enumerate() {
        let t = t_of(i);
        let f = 330.0 * (-t * 0.5).exp();
        *s = 0.3 * ((TAU * f * t).sin() + 0.5 * (TAU * f * 1.5 * t).sin()) * env(t, 0.02, 0.8);
    }
    lowpass(&mut v, |t| 2000.0 * (-t).exp() + 200.0);
    v
}

/// A slow, dark 32-second loop: a pad over four chords and a few plucked notes.
fn music(rng: &mut Rng) -> Vec<f32> {
    let len_s = 32.0;
    let n = buf(len_s).len();
    let mut v = vec![0.0f32; n];
    // A minor, F, C, E minor; each chord 8 s.
    let chords: [[f32; 3]; 4] = [[110.0, 130.81, 164.81], [87.31, 110.0, 130.81], [65.41, 98.0, 130.81], [82.41, 98.0, 123.47]];
    for (i, s) in v.iter_mut().enumerate() {
        let t = t_of(i);
        let c = ((t / 8.0) as usize).min(3);
        let local = t - c as f32 * 8.0;
        // Crossfade the chords so the loop has no clicks.
        let fade = (local / 1.5).min(1.0) * ((8.0 - local) / 1.5).min(1.0);
        let lfo = 0.75 + 0.25 * (TAU * t / 8.0).sin();
        let mut x = 0.0;
        for f in chords[c] {
            x += (TAU * f * t).sin() + 0.3 * (TAU * f * 2.003 * t).sin() + 0.15 * (TAU * f * 0.5 * t).sin();
        }
        *s = 0.07 * x * fade * lfo;
    }
    lowpass(&mut v, |_| 900.0);
    // Sparse plucks from the A minor pentatonic, high and soft.
    let notes = [440.0, 523.25, 587.33, 659.25, 783.99, 880.0];
    let mut at = 1.0;
    while at < len_s - 2.0 {
        let f = notes[rng.below(notes.len())];
        let b = bell(f, 0.9, 0.06);
        let start = (at * RATE as f32) as usize;
        for (i, s) in b.iter().enumerate() {
            if let Some(o) = v.get_mut(start + i) {
                *o += s;
            }
        }
        at += rng.range(1.2, 3.2);
    }
    v
}
