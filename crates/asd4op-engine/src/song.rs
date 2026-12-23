//! The song as the host plays it: its tempo and its position, for what follows the beat.

/// What the host says about the song at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Transport {
    /// Beats per minute, or `None` if the host does not say.
    pub tempo: Option<f64>,
    /// By how much the tempo changes with every sample until the host says something else.
    pub tempo_step: f64,
    /// The position while the song plays, or `None` while it is stopped.
    pub beats: Option<f64>,
}

/// Before any host has said something.
const FIRST_TEMPO: f64 = 120.0;
/// Whatever a host says, the song goes forward, and slowly enough for an LFO to follow.
const TEMPOS: std::ops::RangeInclusive<f64> = 1.0..=1000.0;
const LARGEST_TEMPO_STEP: f64 = 1.0;

/// The song from one word of the host to the next. While it is stopped it runs on, so that
/// what follows it does not stand still.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Song {
    beats: f64,
    tempo: f64,
    tempo_step: f64,
}

impl Default for Song {
    fn default() -> Self {
        Self {
            beats: 0.0,
            tempo: FIRST_TEMPO,
            tempo_step: 0.0,
        }
    }
}

impl Song {
    pub(crate) fn follow(&mut self, transport: &Transport) {
        let finite = |value: Option<f64>| value.filter(|v| v.is_finite());
        if let Some(tempo) = finite(transport.tempo) {
            self.tempo = tempo.clamp(*TEMPOS.start(), *TEMPOS.end());
        }
        let step = finite(Some(transport.tempo_step)).unwrap_or(0.0);
        self.tempo_step = step.clamp(-LARGEST_TEMPO_STEP, LARGEST_TEMPO_STEP);
        if let Some(beats) = finite(transport.beats) {
            self.beats = beats;
        }
    }

    /// The position some samples from now, in beats.
    pub(crate) fn beats_after(&self, samples: u64, sample_rate: f32) -> f64 {
        let samples = samples as f64;
        let average_tempo = self.tempo + self.tempo_step * samples / 2.0;
        self.beats + average_tempo * samples / (60.0 * f64::from(sample_rate))
    }

    pub(crate) fn advance(&mut self, samples: u64, sample_rate: f32) {
        self.beats = self.beats_after(samples, sample_rate);
        let tempo = self.tempo + self.tempo_step * samples as f64;
        self.tempo = tempo.clamp(*TEMPOS.start(), *TEMPOS.end());
    }
}
