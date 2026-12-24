//! Every sound that a released asd.4op came with plays in this one as it did there.
//!
//! `releases/` has a folder for each version: its factory sounds as they were, and in `sounds.f32`
//! what [`performance`] makes of each in the order of their names, as bare little-endian samples.
//! Only ever add to it: songs made with these sounds are out there.
//!
//! To add a version, put its factory sounds into a new folder and run this test, which then writes
//! `sounds.f32` for it to cargo's `target/tmp`. Do that with the released code.

use asd4op_clap::params::Params;
use asd4op_engine::{Engine, Transport};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const SR: f32 = 48_000.0;
const BLOCK: usize = 250;

/// The files in a folder with an extension, by their names.
fn files(folder: &Path, extension: &str) -> Vec<PathBuf> {
    let files = fs::read_dir(folder)
        .unwrap()
        .map(|file| file.unwrap().path());
    let mut files: Vec<PathBuf> = files
        .filter(|file| file.extension().is_some_and(|own| own == extension))
        .collect();
    files.sort_unstable();
    files
}

/// A few short stretches of what a sound plays: a low note, a high one beside it with the wheel up,
/// both held, and their release.
fn performance(content: &[u8]) -> Vec<f32> {
    let params = Params::default();
    params.load(content).unwrap();
    let mut engine = Engine::with_drawn_waves(SR, Arc::clone(params.drawn_waves()));
    engine.set_patch(&params.patch());
    engine.set_transport(&Transport {
        tempo: Some(130.0),
        tempo_step: 0.0,
        beats: Some(2.0),
    });
    let mut kept = Vec::new();
    let (mut left, mut right) = ([0.0; BLOCK], [0.0; BLOCK]);
    for block in 0..48 {
        match block {
            0 => engine.note_on(43, 0.8),
            8 => engine.note_on(67, 0.5),
            9 => engine.mod_wheel(0.7),
            32 => engine.release_all(),
            _ => {}
        }
        engine.render_stereo(&mut left, &mut right);
        match block {
            0 | 12 => kept.extend(&left[BLOCK - 48..]),
            31 | 36 => kept.extend(&right[BLOCK - 48..]),
            _ => {}
        }
    }
    kept
}

#[test]
fn the_sounds_of_every_release_render_the_same_samples() {
    // The samples are from Linux. The sines come from the system, and another version of them may
    // differ in the last bit, of which feedback and a falling pitch make more. How much more on other
    // systems has not been measured: 1e-2 there is a guess, wide enough to pass, that only shows that
    // a sound is about the same. That it is exactly the same is tested on Linux alone.
    const ROUNDING: f32 = if cfg!(target_os = "linux") {
        1e-5
    } else {
        1e-2
    };
    let releases = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/releases");
    let mut versions = 0;
    for release in fs::read_dir(releases).unwrap() {
        let release = release.unwrap();
        let version = release.file_name().into_string().unwrap();
        let sounds = files(&release.path(), "4op");
        let plays = |file: &PathBuf| performance(&fs::read(file).unwrap());
        let played: Vec<Vec<f32>> = sounds.iter().map(plays).collect();
        let Ok(expected) = fs::read(release.path().join("sounds.f32")) else {
            let bytes: Vec<u8> = played
                .concat()
                .iter()
                .flat_map(|s| s.to_le_bytes())
                .collect();
            let written = Path::new(env!("CARGO_TARGET_TMPDIR")).join("sounds.f32");
            fs::write(&written, bytes).unwrap();
            panic!("{version} has no sounds.f32 yet: {}", written.display());
        };
        let (expected, _) = expected.as_chunks::<4>();
        assert_eq!(expected.len(), played.concat().len(), "{version}");
        let mut expected = expected.iter().map(|bytes| f32::from_le_bytes(*bytes));
        for (file, played) in sounds.iter().zip(played) {
            let furthest = played
                .iter()
                .zip(&mut expected)
                .fold(0.0f32, |most, (a, b)| most.max((a - b).abs()));
            assert!(furthest <= ROUNDING, "{}: {furthest}", file.display());
        }
        versions += 1;
    }
    assert!(versions >= 1);
}
