use std::f32::consts::TAU;

pub const SFX_SAMPLE_RATE: u32 = 48_000;

#[derive(Clone, Copy, Debug)]
pub struct BuiltinSfxInfo {
    pub key: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub duration_sec: f32,
}

pub const BUILTIN_SFX: &[BuiltinSfxInfo] = &[
    BuiltinSfxInfo { key: "pop", name: "Bubble Pop", category: "UI", duration_sec: 0.25 },
    BuiltinSfxInfo { key: "click", name: "Crisp Click", category: "UI", duration_sec: 0.12 },
    BuiltinSfxInfo { key: "whoosh", name: "Fast Whoosh", category: "Transition", duration_sec: 0.65 },
    BuiltinSfxInfo { key: "riser", name: "Cinematic Riser", category: "Transition", duration_sec: 2.0 },
    BuiltinSfxInfo { key: "impact", name: "Sub Impact", category: "Cinematic", duration_sec: 1.2 },
    BuiltinSfxInfo { key: "chime", name: "Success Chime", category: "Notification", duration_sec: 0.9 },
    BuiltinSfxInfo { key: "beep", name: "Countdown Beep", category: "Alert", duration_sec: 0.35 },
    BuiltinSfxInfo { key: "pad", name: "Ambient Chord", category: "Music", duration_sec: 4.0 },
];

/// Synthesizes interleaved stereo f32 PCM at 48kHz for a built-in sound effect.
pub fn synthesize_sfx(key: &str) -> (Vec<f32>, f64) {
    let sr = SFX_SAMPLE_RATE as f32;
    let info = BUILTIN_SFX.iter().find(|s| s.key == key).unwrap_or(&BUILTIN_SFX[0]);
    let frames = (info.duration_sec * sr) as usize;
    let mut samples = Vec::with_capacity(frames * 2);
    let mut rng_state: u32 = 0x1234_5678;

    let mut next_noise = || -> f32 {
        rng_state = rng_state.wrapping_mul(1664525).wrapping_add(1013904223);
        ((rng_state >> 9) as f32 / ((1u32 << 23) as f32)) * 2.0 - 1.0
    };

    let mut lp = 0.0f32;
    for i in 0..frames {
        let t = i as f32 / sr;
        let norm = i as f32 / frames.max(1) as f32;
        let v = match key {
            "pop" => {
                let freq = 240.0 + 620.0 * (-t * 18.0).exp();
                let env = (t * 80.0).min(1.0) * (-t * 16.0).exp();
                (TAU * freq * t).sin() * env * 0.7
            }
            "click" => {
                let env = (-t * 55.0).exp();
                let tone = (TAU * 1800.0 * t).sin() * 0.5 + next_noise() * 0.5;
                tone * env * 0.65
            }
            "whoosh" => {
                let env = (std::f32::consts::PI * norm).sin().powf(1.4);
                let cutoff = 0.02 + 0.28 * env;
                lp += cutoff * (next_noise() - lp);
                lp * env * 1.1
            }
            "riser" => {
                let env = norm.powf(1.8) * (1.0 - ((norm - 0.95).max(0.0) * 20.0)).clamp(0.0, 1.0);
                let freq = 90.0 * (2.0f32).powf(norm * 3.8);
                let phase = TAU * freq * t * 0.5;
                let tone = (phase).sin() * 0.5 + (phase * 1.5).sin() * 0.25;
                lp += (0.04 + 0.2 * norm) * (next_noise() - lp);
                (tone + lp * 0.6) * env * 0.6
            }
            "impact" => {
                let freq = 42.0 + 130.0 * (-t * 9.0).exp();
                let env = (t * 200.0).min(1.0) * (-t * 3.2).exp();
                let sub = (TAU * freq * t).sin();
                lp += 0.12 * (next_noise() - lp);
                (sub * 0.8 + lp * (-t * 12.0).exp() * 0.7).clamp(-1.0, 1.0) * env * 0.85
            }
            "chime" => {
                let env1 = (-t * 4.5).exp();
                let env2 = if t > 0.12 { (-(t - 0.12) * 4.2).exp() } else { 0.0 };
                let s1 = (TAU * 523.25 * t).sin() * env1;
                let s2 = (TAU * 659.25 * t).sin() * env1 * 0.6;
                let s3 = if t > 0.12 { (TAU * 783.99 * (t - 0.12)).sin() * env2 } else { 0.0 };
                (s1 + s2 + s3) * 0.35
            }
            "beep" => {
                let env = (t * 100.0).min(1.0) * (1.0 - ((norm - 0.75).max(0.0) * 4.0)).clamp(0.0, 1.0);
                (TAU * 880.0 * t).sin() * env * 0.55
            }
            "pad" => {
                let env = (norm * 4.0).min(1.0) * ((1.0 - norm) * 4.0).min(1.0);
                let freqs = [220.0f32, 277.18, 329.63, 440.0];
                let sum: f32 = freqs.iter().enumerate().map(|(k, &f)| {
                    let detune = 1.0 + (k as f32 - 1.5) * 0.002;
                    (TAU * f * detune * t).sin()
                }).sum();
                sum * 0.15 * env
            }
            _ => 0.0,
        };
        let clamped = v.clamp(-0.98, 0.98);
        samples.push(clamped);
        samples.push(clamped);
    }
    (samples, info.duration_sec as f64)
}
