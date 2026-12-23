//! Backwards compatibility of the sound (AC18, engine part): a patch the prototype could
//! express renders the same on the four-operator engine.
//!
//! The reference is the frozen prototype render in `prototype/mod.rs`.

use asd4op_engine::{Engine, OP_A, OP_B, Patch};

mod prototype;

use prototype::ProtoPatch;

const SR: f32 = 48_000.0;

/// The prototype patch on the four-operator engine: C and D keep their defaults (level 0)
/// and the algorithm is the default one.
fn four_op(p: &ProtoPatch) -> Patch {
    let mut q = Patch::default();
    for (x, op) in [OP_A, OP_B].into_iter().enumerate() {
        q.ops[op].ratio = p.ratio[x];
        q.ops[op].level = p.level[x];
        q.ops[op].env.attack_s = p.env[x].attack_s;
        q.ops[op].env.decay_s = p.env[x].decay_s;
        q.ops[op].env.sustain = p.env[x].sustain;
        q.ops[op].env.release_s = p.env[x].release_s;
    }
    q.ops[OP_B].feedback = p.feedback;
    q.gain = p.gain;
    q
}

fn engine_render(p: &Patch, key: u8, gate: usize, len: usize) -> Vec<f32> {
    let mut e = Engine::new(SR);
    e.set_patch(p);
    e.note_on(key, 1.0);
    let mut head = vec![0.0; gate];
    e.render(&mut head);
    e.note_off(key);
    let mut tail = vec![0.0; len - gate];
    e.render(&mut tail);
    head.extend(tail);
    head
}

fn rms_db(x: &[f32]) -> f64 {
    let ms = x.iter().map(|&s| (s as f64).powi(2)).sum::<f64>() / x.len() as f64;
    10.0 * ms.log10()
}

// AC18 (engine part)
#[test]
fn prototype_patch_matches_reference() {
    let default = ProtoPatch::default();
    let mut bright = default;
    bright.ratio[1] = 3.0;
    bright.level[1] = 0.8;
    let mut feedback = default;
    feedback.feedback = 0.5;

    let len = SR as usize; // 1 s
    let gate = len * 6 / 10; // release inside the second
    let first_50ms = len / 20;
    let window = len / 10;
    for (name, p) in [
        ("default", default),
        ("B coarse 3, level 0.8", bright),
        ("feedback 0.5", feedback),
    ] {
        for key in [36, 60, 84] {
            let reference = prototype::render(&p, key, gate, len, SR);
            let ours = engine_render(&four_op(&p), key, gate, len);
            let case = format!("{name}, key {key}");
            let d = reference[..first_50ms]
                .iter()
                .zip(&ours[..first_50ms])
                .fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
            assert!(d <= 2e-3, "{case}: max difference {d} in the first 50 ms");
            for (w, (r, o)) in reference
                .chunks(window)
                .zip(ours.chunks(window))
                .enumerate()
            {
                if r.iter().all(|&s| s == 0.0) && o.iter().all(|&s| s == 0.0) {
                    continue; // both silent
                }
                let (dr, dor) = (rms_db(r), rms_db(o));
                assert!(
                    (dr - dor).abs() <= 0.1,
                    "{case}: window {w}: {dr:.2} dB vs {dor:.2} dB"
                );
            }
        }
    }
}
