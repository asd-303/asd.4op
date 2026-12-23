//! WAV files: any common one is read, mixed down to one channel; ours are written as 32-bit float.
//!
//! What is read may come from anywhere. Every size in a file is checked against the bytes there
//! are before it is used, and a file that is broken, empty, huge or of a kind we do not read is an
//! error.

use std::fs::File;
use std::io::Read;
use std::path::Path;

/// Larger files are refused before they are read. An hour of 24-bit stereo at 48 kHz is about
/// this size.
pub const LARGEST_FILE: u64 = 1 << 30;

/// More frames are refused before they are decoded: 46 minutes at 48 kHz, 512 MB as samples.
pub const LONGEST_FRAMES: usize = 1 << 27;

const MOST_CHANNELS: u16 = 64;
/// The sample rates of the files that are read and written.
pub const SAMPLE_RATES: std::ops::RangeInclusive<u32> = 1_000..=768_000;

const PCM: u16 = 1;
const FLOAT: u16 = 3;
const EXTENSIBLE: u16 = 0xFFFE;
/// The sub-format of an extensible file is a GUID whose first two bytes are the format and whose
/// rest is always this.
const SUBFORMAT_TAIL: [u8; 14] = [0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71];

/// One channel of sound.
#[derive(Clone, Debug, PartialEq)]
pub struct Audio {
    pub sample_rate: u32,
    pub samples: Vec<f32>,
}

#[derive(Clone, Copy, Debug)]
enum Encoding {
    Unsigned8,
    Signed16,
    Signed24,
    Signed32,
    Float32,
    Float64,
}

impl Encoding {
    fn bytes(self) -> usize {
        match self {
            Self::Unsigned8 => 1,
            Self::Signed16 => 2,
            Self::Signed24 => 3,
            Self::Signed32 | Self::Float32 => 4,
            Self::Float64 => 8,
        }
    }

    /// `bytes` has exactly [`Self::bytes`] of them.
    fn decode(self, bytes: &[u8]) -> f64 {
        let word = |n: usize| -> [u8; 4] {
            let mut word = [0; 4];
            word[4 - n..].copy_from_slice(bytes);
            word
        };
        match self {
            Self::Unsigned8 => (f64::from(bytes[0]) - 128.0) / 128.0,
            Self::Signed16 => f64::from(i16::from_le_bytes([bytes[0], bytes[1]])) / 32_768.0,
            // In the top three bytes of a word, so that the sign is where it belongs.
            Self::Signed24 => f64::from(i32::from_le_bytes(word(3))) / 2_147_483_648.0,
            Self::Signed32 => f64::from(i32::from_le_bytes(word(4))) / 2_147_483_648.0,
            Self::Float32 => f64::from(f32::from_le_bytes(word(4))),
            Self::Float64 => {
                let mut word = [0; 8];
                word.copy_from_slice(bytes);
                f64::from_le_bytes(word)
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Format {
    encoding: Encoding,
    channels: usize,
    sample_rate: u32,
}

/// Reads a WAV file, refusing one larger than [`LARGEST_FILE`] before reading it.
pub fn read(path: &Path) -> Result<Audio, String> {
    let file = File::open(path).map_err(|e| format!("cannot open the file: {e}"))?;
    let size = file
        .metadata()
        .map_err(|e| format!("cannot read the file: {e}"))?
        .len();
    if size > LARGEST_FILE {
        return Err(format!(
            "the file is too large: {size} bytes, more than {LARGEST_FILE}"
        ));
    }
    let mut bytes = Vec::new();
    // The file may grow while it is read.
    file.take(LARGEST_FILE + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("cannot read the file: {e}"))?;
    if bytes.len() as u64 > LARGEST_FILE {
        return Err("the file is too large".into());
    }
    parse(&bytes)
}

/// The sound in the bytes of a WAV file, all of its channels mixed down to one.
pub fn parse(bytes: &[u8]) -> Result<Audio, String> {
    match bytes.get(0..4) {
        Some(b"RIFF") => {}
        Some(b"RF64") => return Err("an RF64 file, which is not read: make a WAV of it".into()),
        _ => return Err("not a WAV file: it does not start with RIFF".into()),
    }
    if bytes.get(8..12) != Some(b"WAVE") {
        return Err("not a WAV file: a RIFF file of another kind".into());
    }
    let mut format = None;
    let mut data = None;
    let mut at = 12;
    while let Some(header) = bytes.get(at..at + 8) {
        let id = &header[0..4];
        let size = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
        let body = at + 8;
        let end = body.checked_add(size).filter(|&end| end <= bytes.len());
        match (id, end) {
            (b"data", None) => return Err("the data chunk runs past the end of the file".into()),
            (b"data", Some(end)) => {
                data.get_or_insert(&bytes[body..end]);
            }
            (b"fmt ", None) => return Err("the fmt chunk runs past the end of the file".into()),
            (b"fmt ", Some(end)) => {
                if format.is_none() {
                    format = Some(parse_format(&bytes[body..end])?);
                }
            }
            // Another chunk, cut off at the end of the file: nothing more follows.
            (_, None) => break,
            (_, Some(_)) => {}
        }
        // Chunks of an odd size are padded to an even one.
        at = match end.and_then(|end| end.checked_add(size % 2)) {
            Some(next) => next,
            None => break,
        };
    }
    let format = format.ok_or("no fmt chunk: the kind of samples is not known")?;
    let data = data.ok_or("no data chunk: the file has no sound")?;
    decode(format, data)
}

fn parse_format(body: &[u8]) -> Result<Format, String> {
    let u16_at = |at: usize| {
        body.get(at..at + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
    };
    let u32_at = |at: usize| {
        body.get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let short = || "the fmt chunk is too short".to_string();
    let mut tag = u16_at(0).ok_or_else(short)?;
    let channels = u16_at(2).ok_or_else(short)?;
    let sample_rate = u32_at(4).ok_or_else(short)?;
    let block_align = u16_at(12).ok_or_else(short)?;
    let bits = u16_at(14).ok_or_else(short)?;
    if tag == EXTENSIBLE {
        let guid = body
            .get(24..40)
            .ok_or("the fmt chunk is too short for its extensible format")?;
        if guid[2..] != SUBFORMAT_TAIL {
            return Err("an extensible format that is not PCM or float".into());
        }
        tag = u16::from_le_bytes([guid[0], guid[1]]);
    }
    let encoding = match (tag, bits) {
        (PCM, 8) => Encoding::Unsigned8,
        (PCM, 16) => Encoding::Signed16,
        (PCM, 24) => Encoding::Signed24,
        (PCM, 32) => Encoding::Signed32,
        (FLOAT, 32) => Encoding::Float32,
        (FLOAT, 64) => Encoding::Float64,
        _ => {
            return Err(format!(
                "samples of format {tag} with {bits} bits, which are not read: \
                 only PCM of 8, 16, 24 or 32 bits and float of 32 or 64"
            ));
        }
    };
    if channels == 0 || channels > MOST_CHANNELS {
        return Err(format!("{channels} channels, not 1 to {MOST_CHANNELS}"));
    }
    if !SAMPLE_RATES.contains(&sample_rate) {
        return Err(format!("a sample rate of {sample_rate} Hz"));
    }
    if usize::from(block_align) != usize::from(channels) * encoding.bytes() {
        return Err("the size of a frame does not match its channels and samples".into());
    }
    Ok(Format {
        encoding,
        channels: usize::from(channels),
        sample_rate,
    })
}

fn decode(format: Format, data: &[u8]) -> Result<Audio, String> {
    let sample = format.encoding.bytes();
    let frame = format.channels * sample;
    // A last frame that is cut off is left out.
    let frames = data.len() / frame;
    if frames == 0 {
        return Err("the file has no sound: its data chunk is empty".into());
    }
    if frames > LONGEST_FRAMES {
        return Err(format!(
            "the sound is too long: {frames} frames, more than {LONGEST_FRAMES}"
        ));
    }
    let mut samples = Vec::with_capacity(frames);
    for frame in data.chunks_exact(frame) {
        let sum: f64 = frame
            .chunks_exact(sample)
            .map(|bytes| format.encoding.decode(bytes))
            .sum();
        let mixed = sum / format.channels as f64;
        if !mixed.is_finite() {
            return Err("a sample is not a number".into());
        }
        samples.push(mixed as f32);
    }
    Ok(Audio {
        sample_rate: format.sample_rate,
        samples,
    })
}

/// A WAV file of 32-bit float samples, which keeps every sample as it is, also above full scale.
pub fn encode(audio: &Audio) -> Vec<u8> {
    let data = audio.samples.len() * 4;
    let mut out = Vec::with_capacity(58 + data);
    chunk_into(&mut out, b"RIFF", 50 + data);
    out.extend(b"WAVE");
    chunk_into(&mut out, b"fmt ", 18);
    out.extend(FLOAT.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(audio.sample_rate.to_le_bytes());
    out.extend((audio.sample_rate * 4).to_le_bytes());
    out.extend(4u16.to_le_bytes());
    out.extend(32u16.to_le_bytes());
    // No extra bytes in the format.
    out.extend(0u16.to_le_bytes());
    // Float files have a fact chunk with the number of frames.
    chunk_into(&mut out, b"fact", 4);
    out.extend((audio.samples.len() as u32).to_le_bytes());
    chunk_into(&mut out, b"data", data);
    for sample in &audio.samples {
        out.extend(sample.to_le_bytes());
    }
    out
}

fn chunk_into(out: &mut Vec<u8>, id: &[u8; 4], size: usize) {
    out.extend(id);
    out.extend((size as u32).to_le_bytes());
}

pub fn write(path: &Path, audio: &Audio) -> Result<(), String> {
    std::fs::write(path, encode(audio)).map_err(|e| format!("cannot write the file: {e}"))
}
