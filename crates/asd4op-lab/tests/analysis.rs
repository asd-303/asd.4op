//! The analysis measures sounds that asd.4op made with known settings.

mod support;

use asd4op_lab::analysis::{TempoFrom, analyse, tempo_in_name};
use asd4op_lab::render::{Note, Score, render};
use asd4op_lab::wav::Audio;
use support::{A1, G1, KICK_NOTES, RATE, kick, pattern, track};

/// The semitones between two frequencies.
fn semitones(from: f64, to: f64) -> f64 {
    12.0 * (to / from).log2()
}

fn hz(key: u8) -> f64 {
    440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0)
}

#[test]
fn finds_the_tempo_and_every_beat_of_a_kick_and_bass() {
    for (tempo, rate) in [(145.0, RATE), (138.0, 44_100), (150.0, 96_000)] {
        let audio = track(tempo, rate, 16, &kick(36.0, 100.0), Some(A1));
        let found = analyse(&audio, None).unwrap();
        let off = (found.tempo - tempo).abs() / tempo;
        assert!(off < 0.02, "{} bpm, not {tempo}", found.tempo);
        assert_eq!(found.tempo_from, TempoFrom::Measured);

        let beat = 60.0 / tempo;
        let starts = pattern(tempo, 16, A1, KICK_NOTES).events(f64::from(rate));
        let starts: Vec<f64> = starts
            .iter()
            .step_by(2)
            .map(|e| e.frame as f64 / f64::from(rate))
            .collect();
        assert_eq!(found.kick_beats, 16, "{tempo} bpm");
        for start in starts {
            let nearest = found
                .beats
                .iter()
                .map(|b| (b - start).abs())
                .fold(f64::INFINITY, f64::min);
            assert!(
                nearest < 0.02 * beat,
                "{tempo} bpm: beat at {start} s missed by {nearest} s"
            );
        }
    }
}

#[test]
fn measures_the_pitch_drop_of_the_kick() {
    // Drop in semitones, how long it takes, the note it ends on.
    for (drop, decay_ms, key) in [(36.0, 100.0, A1), (24.0, 60.0, G1), (48.0, 150.0, A1)] {
        // Held long enough for the slowest drop to settle before the kick fades.
        let score = pattern(145.0, 12, key, &[(0.0, 0.35)]);
        let audio = Audio {
            sample_rate: RATE,
            samples: render(&kick(drop, decay_ms), &score, RATE as f32),
        };
        let found = analyse(&audio, None).unwrap();
        let kick = found.kick.expect("a kick");
        let end = hz(key);
        let start = end * 2f64.powf(drop / 12.0);
        let what = format!("{drop} st in {decay_ms} ms");
        assert!(
            semitones(end, kick.end_hz).abs() < 0.5,
            "{what}: ends at {}",
            kick.end_hz
        );
        assert!(
            semitones(start, kick.start_hz).abs() < 0.5,
            "{what}: starts at {}",
            kick.start_hz
        );
        assert!(
            (kick.drop_st - drop).abs() < 0.5,
            "{what}: drops {}",
            kick.drop_st
        );
        // The envelope falls to -60 dB of the distance in its decay: to half in a tenth of it.
        let half = decay_ms * 2f64.ln() / 1000f64.ln();
        let found_half = kick.half_ms.expect("a half drop");
        assert!(
            (found_half - half).abs() < 0.2 * half + 1.0,
            "{what}: half in {found_half} ms"
        );
    }
}

#[test]
fn measures_the_bass_between_the_kicks() {
    for key in [A1, G1, A1 + 12] {
        let audio = track(145.0, RATE, 16, &kick(36.0, 100.0), Some(key));
        let found = analyse(&audio, None).unwrap();
        let bass = found.bass.expect("a bass");
        assert!(
            semitones(hz(key), bass.hz).abs() < 0.5,
            "{} Hz, not {}",
            bass.hz,
            hz(key)
        );
        assert_eq!(bass.slots.len(), 3, "{:?}", bass.slots);
        for (slot, expected) in bass.slots.iter().zip([0.25, 0.5, 0.75]) {
            assert!((slot - expected).abs() < 0.03, "{:?}", bass.slots);
        }
    }
}

#[test]
fn a_kick_alone_has_no_bass() {
    let audio = track(145.0, RATE, 16, &kick(36.0, 100.0), None);
    let found = analyse(&audio, None).unwrap();
    assert!(found.kick.is_some());
    assert!(found.bass.is_none());
}

#[test]
fn a_given_tempo_is_used() {
    let audio = track(145.0, RATE, 16, &kick(36.0, 100.0), Some(A1));
    let found = analyse(&audio, Some(145.0)).unwrap();
    assert_eq!(found.tempo, 145.0);
    assert_eq!(found.tempo_from, TempoFrom::Given);
    assert_eq!(found.kick_beats, 16);
}

#[test]
fn a_file_name_may_give_the_tempo() {
    assert_eq!(tempo_in_name("loop 145bpm.wav"), Some(145.0));
    assert_eq!(tempo_in_name("Loop_138.5_BPM_A.wav"), Some(138.5));
    assert_eq!(tempo_in_name("loop-147 bpm"), Some(147.0));
    assert_eq!(tempo_in_name("track 03.wav"), None);
    assert_eq!(tempo_in_name("bpm.wav"), None);
    assert_eq!(tempo_in_name("9999 bpm.wav"), None);
}

#[test]
fn silence_and_noise_give_an_error_or_a_result_never_a_crash() {
    let silence = Audio {
        sample_rate: RATE,
        samples: vec![0.0; RATE as usize * 4],
    };
    assert!(analyse(&silence, None).is_err());

    // A fixed noise, the same in every run.
    let mut state = 0x1234_5678u32;
    let noise: Vec<f32> = (0..RATE * 4)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as f32 / u32::MAX as f32 - 0.5
        })
        .collect();
    let _ = analyse(
        &Audio {
            sample_rate: RATE,
            samples: noise,
        },
        None,
    );

    let short = Audio {
        sample_rate: RATE,
        samples: vec![0.5; 100],
    };
    assert!(analyse(&short, None).is_err());

    let low_rate = Audio {
        sample_rate: 2_000,
        samples: vec![0.1; 20_000],
    };
    assert!(analyse(&low_rate, None).is_err());
}

/// Kick and bass in a mix: metallic hats on the off-beats, a chord held over all of it, and a
/// break of eight beats without the kick.
#[test]
fn finds_the_kick_and_bass_inside_a_mix_with_a_break() {
    let tempo = 145.0;
    let beats = 40;
    let kicks: Vec<f64> = (0..beats)
        .filter(|b| !(16..24).contains(b))
        .map(|b| b as f64)
        .collect();
    let score = |key: u8, notes: &[(f64, f64)], on: &[f64]| Score {
        tempo,
        notes: on
            .iter()
            .flat_map(|beat| {
                notes.iter().map(move |&(start, length)| Note {
                    key,
                    start: beat + start,
                    length,
                    velocity: 1.0,
                })
            })
            .collect(),
        beats: beats as f64 + 1.0,
    };
    let every: Vec<f64> = (0..beats).map(|b| b as f64).collect();
    let hat = support::sound(&[
        "A Coarse=x16",
        "B Coarse=x11",
        "B Level=0 dB",
        "B Feedback=80 %",
        "A Attack=0",
        "A Decay=40 ms",
        "A Sustain=0",
        "Gain=-18 dB",
    ]);
    let pad = support::sound(&["A Attack=200 ms", "A Sustain=100 %", "Gain=-24 dB"]);
    let parts = [
        render(
            &kick(36.0, 100.0),
            &score(A1, KICK_NOTES, &kicks),
            RATE as f32,
        ),
        render(
            &support::bass(),
            &score(A1, support::BASS_NOTES, &every),
            RATE as f32,
        ),
        render(&hat, &score(96, &[(0.5, 0.05)], &every), RATE as f32),
        render(
            &pad,
            &score(57, &[(0.0, beats as f64)], &[0.0]),
            RATE as f32,
        ),
        render(
            &pad,
            &score(64, &[(0.0, beats as f64)], &[0.0]),
            RATE as f32,
        ),
    ];
    let mut samples = vec![0.0; parts[0].len()];
    for part in &parts {
        for (sum, s) in samples.iter_mut().zip(part) {
            *sum += s;
        }
    }
    let found = analyse(
        &Audio {
            sample_rate: RATE,
            samples,
        },
        None,
    )
    .unwrap();
    assert!(
        (found.tempo - tempo).abs() / tempo < 0.02,
        "{}",
        found.summary()
    );
    assert_eq!(found.kick_beats, kicks.len(), "{}", found.summary());
    let kick = found.kick.as_ref().unwrap();
    assert!((kick.drop_st - 36.0).abs() < 1.0, "{}", found.summary());
    assert!(
        semitones(hz(A1), kick.end_hz).abs() < 0.5,
        "{}",
        found.summary()
    );
    let bass = found.bass.as_ref().unwrap();
    assert!(
        semitones(hz(A1), bass.hz).abs() < 0.5,
        "{}",
        found.summary()
    );
    assert_eq!(bass.slots.len(), 3, "{}", found.summary());
}

/// A bass that rings for as long as it is held, the last note into the next kick.
fn held_bass() -> asd4op_clap::params::Params {
    support::sound(&[
        "B Coarse=1",
        "B Level=-10 dB",
        "B Decay=60 ms",
        "B Sustain=0",
        "A Attack=1 ms",
        "A Decay=300 ms",
        "A Sustain=0",
        "A Release=15 ms",
        "Gain=-6 dB",
    ])
}

/// A kick held past the first sixteenth, so that its tail is under the first bass note.
const LONG_KICK_NOTES: &[(f64, f64)] = &[(0.0, 0.3)];
/// The bass on the three sixteenths after each kick, each held until the next.
const HELD_BASS_NOTES: &[(f64, f64)] = &[(0.25, 0.24), (0.5, 0.24), (0.75, 0.24)];

/// Sounds played together.
fn mix(parts: &[Vec<f32>]) -> Vec<f32> {
    let mut samples = vec![0.0; parts.iter().map(Vec::len).max().unwrap_or(0)];
    for part in parts {
        for (sum, s) in samples.iter_mut().zip(part) {
            *sum += s;
        }
    }
    samples
}

/// Louder by `gain_db`, then kept below full scale the way a mastering limiter does: the gain
/// falls at once where a sample would go over, and comes back up in about 50 ms.
fn limit(samples: &[f32], gain_db: f32) -> Vec<f32> {
    let gain = 10f32.powf(gain_db / 20.0);
    let ceiling = 0.98;
    let recover = (-1.0 / (0.05 * RATE as f32)).exp();
    let mut reduction = 1.0f32;
    samples
        .iter()
        .map(|&s| {
            let louder = s * gain;
            reduction = 1.0 - (1.0 - reduction) * recover;
            if louder.abs() * reduction > ceiling {
                reduction = ceiling / louder.abs();
            }
            louder * reduction
        })
        .collect()
}

/// The kick and the held bass on `bass_key` at `tempo`, and whether to add a hat and master it.
fn groove(tempo: f64, bass_key: u8, mastered: bool) -> Audio {
    let beats = 16;
    let kick = render(
        &kick(36.0, 100.0),
        &pattern(tempo, beats, A1, LONG_KICK_NOTES),
        RATE as f32,
    );
    let bass = render(
        &held_bass(),
        &pattern(tempo, beats, bass_key, HELD_BASS_NOTES),
        RATE as f32,
    );
    let samples = if mastered {
        let hat = support::sound(&[
            "A Coarse=x16",
            "B Coarse=x11",
            "B Level=0 dB",
            "B Feedback=80 %",
            "A Attack=0",
            "A Decay=40 ms",
            "A Sustain=0",
            "Gain=-18 dB",
        ]);
        let hat = render(
            &hat,
            &pattern(tempo, beats, 96, &[(0.5, 0.05)]),
            RATE as f32,
        );
        limit(&mix(&[kick, bass, hat]), 9.0)
    } else {
        mix(&[kick, bass])
    };
    Audio {
        sample_rate: RATE,
        samples,
    }
}

/// The kick's drop and note, and the bass's places and note, as the groove was made.
fn assert_kick_and_bass(audio: &Audio, bass_key: u8, what: &str) {
    for tempo in [None, Some(145.0)] {
        let found = analyse(audio, tempo).unwrap();
        let summary = format!("{what}, tempo {tempo:?}:\n{}", found.summary());
        let kick = found.kick.as_ref().expect(&summary);
        assert!((kick.drop_st - 36.0).abs() < 0.5, "{summary}");
        assert!(semitones(hz(A1), kick.end_hz).abs() < 0.5, "{summary}");
        let bass = found.bass.as_ref().expect(&summary);
        assert!(semitones(hz(bass_key), bass.hz).abs() < 0.5, "{summary}");
        assert_eq!(bass.slots.len(), 3, "{summary}");
        for (slot, expected) in bass.slots.iter().zip([0.25, 0.5, 0.75]) {
            assert!((slot - expected).abs() < 0.03, "{summary}");
        }
    }
}

/// The kick's tail under the first bass note, and the last bass note held into the next kick.
#[test]
fn finds_the_kick_and_a_bass_held_into_the_next_kick() {
    for bass_key in [A1, A1 - 3] {
        let audio = groove(145.0, bass_key, false);
        assert_kick_and_bass(&audio, bass_key, &format!("bass on {bass_key}"));
    }
}

/// The same groove with a hat, summed and limited the way a finished track is.
#[test]
fn finds_the_kick_and_a_held_bass_in_a_mastered_mix() {
    for bass_key in [A1, A1 - 3] {
        let audio = groove(145.0, bass_key, true);
        assert_kick_and_bass(&audio, bass_key, &format!("mastered, bass on {bass_key}"));
    }
}

#[test]
fn says_why_the_kick_or_the_bass_is_missing() {
    let alone = analyse(&track(145.0, RATE, 16, &kick(36.0, 100.0), None), None).unwrap();
    assert!(alone.why_no_kick.is_none(), "{}", alone.summary());
    assert!(
        alone
            .summary()
            .contains("bass none found: nothing starts between the kicks"),
        "{}",
        alone.summary()
    );

    // A low kick, whose periods are long, and a bass right after it: too little of the kick to
    // measure before the bass.
    let low_kick = render(
        &kick(5.0, 100.0),
        &pattern(145.0, 16, A1 - 7, LONG_KICK_NOTES),
        RATE as f32,
    );
    let soon = render(
        &held_bass(),
        &pattern(145.0, 16, A1, &[(0.14, 0.24), (0.5, 0.24), (0.75, 0.24)]),
        RATE as f32,
    );
    let found = analyse(
        &Audio {
            sample_rate: RATE,
            samples: mix(&[low_kick, soon]),
        },
        None,
    )
    .unwrap();
    let summary = found.summary();
    assert!(found.kick.is_none(), "{summary}");
    assert!(
        summary.contains("kick none found: the bass comes in 5"),
        "{summary}"
    );
    assert!(
        summary.contains("too soon to measure its pitch"),
        "{summary}"
    );
    assert!(
        summary.contains("bass none found: there is no kick to measure it against"),
        "{summary}"
    );
}
