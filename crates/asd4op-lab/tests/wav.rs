//! WAV files in and out. Files to read may come from anywhere: a broken, empty, huge or odd one
//! is an error, never a crash.

use asd4op_lab::wav::{Audio, LARGEST_FILE, LONGEST_FRAMES, encode, parse, read};
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    out.extend((body.len() as u32).to_le_bytes());
    out.extend(body);
    if body.len() % 2 == 1 {
        out.push(0);
    }
    out
}

fn fmt(tag: u16, channels: u16, rate: u32, bits: u16) -> Vec<u8> {
    let align = channels * bits / 8;
    let mut body = Vec::new();
    body.extend(tag.to_le_bytes());
    body.extend(channels.to_le_bytes());
    body.extend(rate.to_le_bytes());
    body.extend((rate * u32::from(align)).to_le_bytes());
    body.extend(align.to_le_bytes());
    body.extend(bits.to_le_bytes());
    chunk(b"fmt ", &body)
}

fn riff(chunks: &[Vec<u8>]) -> Vec<u8> {
    let body: Vec<u8> = chunks.concat();
    let mut out = b"RIFF".to_vec();
    out.extend((body.len() as u32 + 4).to_le_bytes());
    out.extend(b"WAVE");
    out.extend(body);
    out
}

fn pcm16(samples: &[i16]) -> Vec<u8> {
    samples.iter().flat_map(|s| s.to_le_bytes()).collect()
}

fn temporary(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name)
}

#[test]
fn what_is_written_reads_back_the_same() {
    let audio = Audio {
        sample_rate: 44_100,
        samples: vec![0.0, 0.5, -1.0, 1.5, -0.25],
    };
    assert_eq!(parse(&encode(&audio)).unwrap(), audio);
}

#[test]
fn reads_every_common_sample_format_and_mixes_channels_to_one() {
    let half = 0.5f32;
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("8 bit", riff(&[fmt(1, 1, 8000, 8), chunk(b"data", &[192])])),
        (
            "16 bit",
            riff(&[fmt(1, 1, 8000, 16), chunk(b"data", &pcm16(&[16384]))]),
        ),
        (
            "24 bit",
            riff(&[fmt(1, 1, 8000, 24), chunk(b"data", &[0, 0, 0x40])]),
        ),
        (
            "32 bit",
            riff(&[
                fmt(1, 1, 8000, 32),
                chunk(b"data", &(1i32 << 30).to_le_bytes()),
            ]),
        ),
        (
            "float",
            riff(&[fmt(3, 1, 8000, 32), chunk(b"data", &half.to_le_bytes())]),
        ),
        (
            "double",
            riff(&[fmt(3, 1, 8000, 64), chunk(b"data", &0.5f64.to_le_bytes())]),
        ),
        (
            "stereo",
            riff(&[fmt(1, 2, 8000, 16), chunk(b"data", &pcm16(&[32767, 0]))]),
        ),
    ];
    for (what, bytes) in &cases[..6] {
        let audio = parse(bytes).unwrap_or_else(|e| panic!("{what}: {e}"));
        assert_eq!(audio.sample_rate, 8000);
        assert_eq!(audio.samples, [0.5], "{what}");
    }
    let stereo = parse(&cases[6].1).unwrap();
    assert_eq!(stereo.samples.len(), 1);
    assert!((stereo.samples[0] - 0.5).abs() < 1e-4);
}

#[test]
fn reads_the_extensible_format_and_skips_other_chunks() {
    let mut body = Vec::new();
    body.extend(0xFFFEu16.to_le_bytes());
    body.extend(1u16.to_le_bytes());
    body.extend(48_000u32.to_le_bytes());
    body.extend((48_000u32 * 3).to_le_bytes());
    body.extend(3u16.to_le_bytes());
    body.extend(24u16.to_le_bytes());
    body.extend(22u16.to_le_bytes());
    body.extend(24u16.to_le_bytes());
    body.extend(4u32.to_le_bytes());
    // The PCM sub-format.
    body.extend([
        1, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71,
    ]);
    let bytes = riff(&[
        chunk(b"LIST", b"odd"),
        chunk(b"fmt ", &body),
        chunk(b"bext", &[7; 9]),
        chunk(b"data", &[0, 0, 0xC0]),
    ]);
    assert_eq!(parse(&bytes).unwrap().samples, [-0.5]);
}

#[test]
fn broken_and_odd_files_are_errors() {
    let data = chunk(b"data", &pcm16(&[1, 2, 3]));
    let good_fmt = fmt(1, 1, 48_000, 16);
    let mut truncated_data = riff(&[good_fmt.clone(), chunk(b"data", &pcm16(&[1; 100]))]);
    truncated_data.truncate(truncated_data.len() - 10);
    let mut huge_claim = riff(&[good_fmt.clone(), data.clone()]);
    let size_at = huge_claim.len() - data.len() + 4;
    huge_claim[size_at..size_at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut short_fmt = chunk(b"fmt ", &[1, 0, 1, 0]);
    short_fmt.extend(data.clone());
    let nan = riff(&[
        fmt(3, 1, 48_000, 32),
        chunk(b"data", &f32::NAN.to_le_bytes()),
    ]);
    let mut bad_align = fmt(1, 2, 48_000, 16);
    bad_align[20] = 3;

    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("empty", Vec::new()),
        ("only a few bytes", b"RIFF".to_vec()),
        ("not a WAV", b"this is plain text, not a sound".to_vec()),
        ("another RIFF", {
            let mut avi = riff(&[good_fmt.clone(), data.clone()]);
            avi[8..12].copy_from_slice(b"AVI ");
            avi
        }),
        ("no fmt", riff(std::slice::from_ref(&data))),
        ("no data", riff(std::slice::from_ref(&good_fmt))),
        ("no frames", riff(&[good_fmt.clone(), chunk(b"data", &[])])),
        (
            "half a frame",
            riff(&[good_fmt.clone(), chunk(b"data", &[1])]),
        ),
        ("data past the end", truncated_data),
        ("a data size of 4 GB", huge_claim),
        ("a short fmt", riff(&[short_fmt])),
        ("compressed", riff(&[fmt(2, 1, 48_000, 4), data.clone()])),
        ("12 bit", riff(&[fmt(1, 1, 48_000, 12), data.clone()])),
        ("no channels", riff(&[fmt(1, 0, 48_000, 16), data.clone()])),
        (
            "200 channels",
            riff(&[fmt(1, 200, 48_000, 16), data.clone()]),
        ),
        ("no sample rate", riff(&[fmt(1, 1, 0, 16), data.clone()])),
        (
            "a sample rate of 4 GHz",
            riff(&[fmt(1, 1, u32::MAX / 4, 16), data.clone()]),
        ),
        (
            "a block that does not fit",
            riff(&[bad_align, data.clone()]),
        ),
        ("not a number", nan),
        ("RF64", {
            let mut rf64 = riff(&[good_fmt.clone(), data.clone()]);
            rf64[0..4].copy_from_slice(b"RF64");
            rf64
        }),
    ];
    for (what, bytes) in cases {
        let error = parse(&bytes).expect_err(what);
        assert!(!error.is_empty(), "{what}");
    }
}

#[test]
fn every_cut_of_a_good_file_is_read_or_refused_without_a_crash() {
    let good = riff(&[fmt(1, 2, 48_000, 24), chunk(b"data", &[9; 60])]);
    for end in 0..good.len() {
        let _ = parse(&good[..end]);
    }
    for at in 0..good.len() {
        for value in [0, 1, 0x7F, 0x80, 0xFF] {
            let mut changed = good.clone();
            changed[at] = value;
            let _ = parse(&changed);
        }
    }
}

#[test]
fn a_huge_file_is_refused_before_it_is_read() {
    let path = temporary("huge.wav");
    let file = File::create(&path).unwrap();
    // Sparse: no disk space is used.
    file.set_len(LARGEST_FILE + 1).unwrap();
    let error = read(&path).unwrap_err();
    assert!(error.contains("large"), "{error}");
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn a_file_with_too_many_frames_is_refused() {
    let path = temporary("long.wav");
    let frames = LONGEST_FRAMES + 1;
    let header = riff(&[fmt(1, 1, 48_000, 8)]);
    let mut file = File::create(&path).unwrap();
    file.write_all(&header).unwrap();
    file.write_all(b"data").unwrap();
    file.write_all(&(frames as u32).to_le_bytes()).unwrap();
    // Sparse again: the frames are never written, they are zeros.
    file.set_len(header.len() as u64 + 8 + frames as u64)
        .unwrap();
    let error = read(&path).unwrap_err();
    assert!(error.contains("long"), "{error}");
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn a_missing_file_is_an_error() {
    assert!(read(&temporary("nothing here.wav")).is_err());
}
