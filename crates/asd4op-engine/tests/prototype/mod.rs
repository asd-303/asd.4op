//! A frozen copy of the prototype's render function and envelope (commit 4c2fcf9), reduced to
//! one voice. Never change it: it is the reference old projects must keep matching. Shared by
//! the engine's compatibility test and the plugin's host test, so there is only one copy.

use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy)]
pub struct EnvParams {
    pub attack_s: f32,
    pub decay_s: f32,
    pub sustain: f32,
    pub release_s: f32,
}

#[derive(Clone, Copy)]
pub struct ProtoPatch {
    pub ratio: [f32; 2],
    pub level: [f32; 2],
    pub env: [EnvParams; 2],
    pub feedback: f32,
    pub gain: f32,
}

impl Default for ProtoPatch {
    fn default() -> Self {
        Self {
            ratio: [1.0, 2.0],
            level: [1.0, 0.35],
            env: [
                EnvParams {
                    attack_s: 0.002,
                    decay_s: 0.6,
                    sustain: 0.6,
                    release_s: 0.3,
                },
                EnvParams {
                    attack_s: 0.002,
                    decay_s: 0.8,
                    sustain: 0.2,
                    release_s: 0.3,
                },
            ],
            feedback: 0.0,
            gain: 0.25,
        }
    }
}

const SILENCE: f32 = 1e-4;

#[derive(Clone, Copy)]
struct Rates {
    attack_inc: f32,
    decay_coef: f32,
    sustain: f32,
    release_coef: f32,
}

fn exp_coef(time_s: f32, sample_rate: f32) -> f32 {
    let samples = time_s * sample_rate;
    if samples < 1.0 {
        0.0
    } else {
        (-(1000.0f32).ln() / samples).exp()
    }
}

impl Rates {
    fn new(p: &EnvParams, sample_rate: f32) -> Self {
        let attack_samples = p.attack_s * sample_rate;
        Self {
            attack_inc: if attack_samples < 1.0 {
                1.0
            } else {
                1.0 / attack_samples
            },
            decay_coef: exp_coef(p.decay_s, sample_rate),
            sustain: p.sustain.clamp(0.0, 1.0),
            release_coef: exp_coef(p.release_s, sample_rate),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

#[derive(Clone, Copy)]
struct Env {
    stage: Stage,
    level: f32,
}

impl Env {
    fn next(&mut self, r: &Rates) -> f32 {
        match self.stage {
            Stage::Idle => {}
            Stage::Attack => {
                self.level += r.attack_inc;
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => {
                self.level = r.sustain + (self.level - r.sustain) * r.decay_coef;
                if (self.level - r.sustain).abs() < SILENCE {
                    self.level = r.sustain;
                    self.stage = Stage::Sustain;
                }
            }
            Stage::Sustain => self.level = r.sustain,
            Stage::Release => {
                self.level *= r.release_coef;
                if self.level < SILENCE {
                    self.level = 0.0;
                    self.stage = Stage::Idle;
                }
            }
        }
        self.level
    }
}

/// One note on `key` at velocity 1, released after `gate` samples, `len` samples long.
pub fn render(p: &ProtoPatch, key: u8, gate: usize, len: usize, sr: f32) -> Vec<f32> {
    let rates = p.env.map(|e| Rates::new(&e, sr));
    let mut env = [Env {
        stage: Stage::Attack,
        level: 0.0,
    }; 2];
    let mut phase = [0.0f32; 2];
    let mut fb = [0.0f32; 2];
    let hz = 440.0 * 2f32.powf((key as f32 - 69.0) / 12.0);
    let beta = p.feedback.clamp(0.0, 1.0) * PI;
    let index = p.level[1].clamp(0.0, 1.0) * 10.0;
    let amp = p.level[0].clamp(0.0, 1.0) * p.gain;
    let inc_a = hz * p.ratio[0] / sr;
    let inc_b = hz * p.ratio[1] / sr;
    let mut out = vec![0.0; len];
    for (n, s) in out.iter_mut().enumerate() {
        if n == gate {
            for e in &mut env {
                if e.stage != Stage::Idle {
                    e.stage = Stage::Release;
                }
            }
        }
        if env[0].stage == Stage::Idle {
            break;
        }
        let env_b = env[1].next(&rates[1]);
        let fb_in = beta * 0.5 * (fb[0] + fb[1]);
        let op_b = (TAU * phase[1] + fb_in).sin();
        fb = [op_b, fb[0]];
        let modulation = op_b * env_b * index;
        let env_a = env[0].next(&rates[0]);
        *s += (TAU * phase[0] + modulation).sin() * env_a * amp;
        phase[0] = (phase[0] + inc_a).fract();
        phase[1] = (phase[1] + inc_b).fract();
    }
    out
}
