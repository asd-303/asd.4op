//! A song made with any asd.4op opens in every later one and plays the same, and its automation means
//! the same. What is here holds that, for every version that is out.
//!
//! `releases/` has a folder for each version:
//!
//! - `table.txt`: everything that songs and hosts depend on, such as the parameters with their ranges
//!   and curves. All of it has to be there in every later version, unchanged. More may be added.
//! - Its factory sounds as they were, and in `sounds.f32` what [`performance`] makes of each in the
//!   order of their names, as bare little-endian samples.
//! - `format/`: sounds that together use all that a sound can be saved with, a project as the plugin
//!   saved it, and in `sounds.f32` what [`Sound::performance`] makes of them. 0.1.0 has none.
//!
//! The folder of a version that is out is never changed. **A test that fails here is not mended by
//! editing it**: a wider range or another curve is a new parameter, beside the old one, and another
//! sound of the same values is a new rule, see `asd4op-engine/src/rules.rs`.
//!
//! 0.2.0 is the newest that is out, so no folder here changes any more. The first addition after it makes
//! the folder of the next version. Until that one is out, its folder follows what is added, and may be
//! written again: when something is missing, the tests here write it to `releases` in cargo's
//! `target/tmp`, to be looked at and copied from there.
//!
//! # To release a version
//!
//! 1. Begin with a `main` on which all tests pass. Set the version in `Cargo.toml` and in the
//!    `Info.plist` of `asd4op-clap`, `asd4op-vst3` and `asd4op-au`: `asd4op-au/tests/mac_plugins.rs`
//!    finds what is forgotten, and says which number the Audio Unit has. If the newest folder in
//!    `releases/` has another version, rename it.
//! 2. Run `cargo test -p asd4op-clap --test releases`. It asks for the factory sounds of the version,
//!    and for a project if there is none, and writes them. Copy them into its folder, and run it again
//!    until it asks for nothing.
//! 3. Say above which version is not out yet.
//! 4. Merge that, and put the tag `v` with the version on it. `.github/workflows/release.yml` makes the
//!    downloads and a draft of the release.

mod saved_format;
mod support;

use asd4op_clap::factory_sounds::FACTORY_SOUNDS;
use asd4op_clap::params::Params;
use asd4op_engine::{Engine, Transport};
use saved_format::plugin::Plugin;
use saved_format::sounds::{Played, Sound, needs, unused};
use saved_format::{maker, table};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const SR: f32 = 48_000.0;
const BLOCK: usize = 250;

/// What 0.1.0 had otherwise. Its songs play the same, but a VST3 or Audio Unit host keeps automation
/// as a share of the range, so what was recorded there of these may have shifted. That was accepted
/// once, before the format was frozen. Never add to it.
///
/// The times of the envelopes, which go further too, are not here: songs of 0.1.0 have the first
/// rules, and by these the times are what they were.
const CHANGED_AFTER_0_1_0: [(&str, &str, &str); 6] = [
    // Higher ratios.
    ("1 | A Coarse | Operator A | ", "0 to 16", "0 to 48"),
    ("8 | B Coarse | Operator B | ", "0 to 16", "0 to 48"),
    ("17 | C Coarse | Operator C | ", "0 to 16", "0 to 48"),
    ("24 | D Coarse | Operator D | ", "0 to 16", "0 to 48"),
    // Quiet sounds can be made louder.
    ("0 | Gain | - | ", "-48 to 0", "-48 to 6"),
    // A twelfth algorithm.
    ("16 | Algorithm | - | ", "1 to 11", "1 to 12"),
];

type Version = [u32; 3];

fn version(name: &str) -> Version {
    let numbers = name.split('.').map(|number| number.parse().unwrap());
    numbers.collect::<Vec<u32>>().try_into().unwrap()
}

/// The version that is being built. It is out, or about to be.
fn this_version() -> Version {
    version(env!("CARGO_PKG_VERSION"))
}

struct Release {
    version: Version,
    name: String,
    folder: PathBuf,
}

impl Release {
    fn table(&self) -> String {
        let file = self.folder.join("table.txt");
        fs::read_to_string(&file).unwrap_or_else(|error| panic!("{}: {error}", file.display()))
    }

    fn format(&self) -> PathBuf {
        self.folder.join("format")
    }
}

/// All of them, the oldest first.
fn releases() -> Vec<Release> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/releases");
    let release = |entry: fs::DirEntry| {
        let name = entry.file_name().into_string().unwrap();
        Release {
            version: version(&name),
            folder: entry.path(),
            name,
        }
    };
    let entries = fs::read_dir(folder).unwrap();
    let mut releases: Vec<Release> = entries.map(|entry| release(entry.unwrap())).collect();
    releases.sort_unstable_by_key(|release| release.version);
    assert!(!releases.is_empty());
    releases
}

/// Writes a file that is missing to where it can be copied from, and says where.
fn propose(name: &str, content: &[u8]) -> String {
    let file = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("releases")
        .join(name);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, content).unwrap();
    file.display().to_string()
}

fn bytes(samples: &[f32]) -> Vec<u8> {
    samples
        .iter()
        .flat_map(|sample| sample.to_le_bytes())
        .collect()
}

/// The files in a folder with an extension, by their names. None if there is no folder.
fn files(folder: &Path, extension: &str) -> Vec<PathBuf> {
    let Ok(files) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let files = files.map(|file| file.unwrap().path());
    let mut files: Vec<PathBuf> = files
        .filter(|file| file.extension().is_some_and(|own| own == extension))
        .collect();
    files.sort_unstable();
    files
}

/// The sounds in the folder `format` of a release, and after them its project.
fn format_files(release: &Release) -> Vec<PathBuf> {
    let folder = release.format();
    [files(&folder, "4op"), files(&folder, "state")].concat()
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

/// Compares what sounds play with the samples kept in `folder`, which is named `name`.
fn play_the_same(
    folder: &Path,
    name: &str,
    sounds: &[PathBuf],
    performance: fn(&[u8]) -> Vec<f32>,
) {
    // The samples are from Linux. The sines come from the system, and another version of them may
    // differ in the last bit, of which feedback and a falling pitch make more. How much more on other
    // systems has not been measured: 1e-2 there is a guess, wide enough to pass, that only shows that
    // a sound is about the same. That it is exactly the same is tested on Linux alone.
    const ROUNDING: f32 = if cfg!(target_os = "linux") {
        1e-5
    } else {
        1e-2
    };
    let plays = |file: &PathBuf| performance(&fs::read(file).unwrap());
    let played: Vec<Vec<f32>> = sounds.iter().map(plays).collect();
    let Ok(expected) = fs::read(folder.join("sounds.f32")) else {
        let written = propose(&format!("{name}/sounds.f32"), &bytes(&played.concat()));
        panic!("{name} has no sounds.f32 yet: {written}");
    };
    let (expected, _) = expected.as_chunks::<4>();
    assert_eq!(
        expected.len(),
        played.concat().len(),
        "{name}/sounds.f32 is of other sounds than are there"
    );
    let mut expected = expected.iter().map(|bytes| f32::from_le_bytes(*bytes));
    for (file, played) in sounds.iter().zip(played) {
        let furthest = played
            .iter()
            .zip(&mut expected)
            .fold(0.0f32, |most, (a, b)| most.max((a - b).abs()));
        assert!(
            furthest <= ROUNDING,
            "{} played otherwise when it was made, by {furthest}. If that is meant, the old way \
             stays for old sounds and the new one is a new rule, see asd4op-engine/src/rules.rs.",
            file.display()
        );
    }
}

#[test]
fn the_sounds_of_every_release_render_the_same_samples() {
    for release in releases() {
        let sounds = files(&release.folder, "4op");
        // Those of a version that is not out come with it.
        if !sounds.is_empty() {
            play_the_same(&release.folder, &release.name, &sounds, performance);
        }
        let sounds = format_files(&release);
        if !sounds.is_empty() {
            let name = format!("{}/format", release.name);
            let performance = |content: &[u8]| Sound::read(content).performance();
            play_the_same(&release.format(), &name, &sounds, performance);
        }
    }
}

/// The table of this build. The parts that a project has are those of the newest one here.
fn table_of_this_build() -> String {
    let mut plugin = Plugin::new();
    let ports = plugin.ports();
    let projects = releases()
        .into_iter()
        .rev()
        .flat_map(|release| files(&release.format(), "state"));
    for project in projects.take(1) {
        plugin.load(&fs::read(project).unwrap());
    }
    table::of_this_build(&ports, &plugin.save())
}

#[test]
fn what_a_release_had_is_still_there_unchanged() {
    let now = table_of_this_build();
    let mut broken = String::new();
    for release in releases() {
        let mut table = release.table();
        if release.name == "0.1.0" {
            for (parameter, was, is) in CHANGED_AFTER_0_1_0 {
                let line = format!("\n{parameter}{was} | ");
                assert_eq!(table.matches(&line).count(), 1, "{line}");
                table = table.replace(&line, &format!("\n{parameter}{is} | "));
            }
        }
        for change in table::broken(&table, &now) {
            broken += &format!("\n{} {change}", release.name);
        }
    }
    assert!(
        broken.is_empty(),
        "Songs, or the automation in them, that were made with an earlier version would change:\n\
         {broken}\n\n\
         Never edit the table of a version that is out. Leave what was there as it is and add to it: \
         a new parameter for another range, default or curve, a new rule for another sound of the \
         same values, a new number at the end of a list. If the version is not out yet and this is \
         meant, the test of the newest table writes it anew."
    );
}

#[test]
fn the_newest_table_has_all_that_this_build_has() {
    let newest = releases().pop().unwrap();
    let now = table_of_this_build();
    // A folder that was just made has none yet.
    let written = fs::read_to_string(newest.folder.join("table.txt")).unwrap_or_default();
    if table::are_same(&written, &now) {
        return;
    }
    if newest.version > this_version() {
        let written = propose(&format!("{}/table.txt", newest.name), now.as_bytes());
        panic!(
            "{} is not out yet, and its table does not say what this build has. If the change is \
             meant, take this one: {written}",
            newest.name
        );
    }
    let written = propose("next/table.txt", now.as_bytes());
    panic!(
        "Something was added since {} came out. Make a folder for the next version beside it, with \
         this table: {written}",
        newest.name
    );
}

#[test]
fn the_sounds_of_the_format_leave_nothing_out() {
    let releases = releases();
    let files = releases.iter().flat_map(format_files);
    let sounds: Vec<Played> = files
        .map(|file| Played::new(Sound::read(&fs::read(file).unwrap())))
        .collect();
    let unused = unused(needs(), &sounds);
    if unused.is_empty() {
        return;
    }
    let newest = releases.last().unwrap();
    let folder = if newest.version > this_version() {
        &newest.name
    } else {
        "next"
    };
    let names: Vec<String> = unused.iter().map(|need| need.name()).collect();
    let mut written = Vec::new();
    for (number, sound) in (sounds.len() + 1..).zip(maker::sounds_with(unused)) {
        let file = format!("{folder}/format/{number:02}.4op");
        written.push(propose(&file, &maker::file_of(&sound)));
    }
    panic!(
        "No sound here uses:\n{}\n\nThese use it, or as much of it as was found. Put them into the \
         folder of the version that is not out yet, and take away its format/sounds.f32, which is \
         then written again. If something is left out, nothing may be heard of it yet, or \
         tests/saved_format has to play or make sounds in another way:\n{}",
        names.join("\n"),
        written.join("\n")
    );
}

#[test]
fn a_project_of_every_release_is_saved_again_with_all_it_had() {
    for release in releases() {
        for file in files(&release.format(), "state") {
            let project = fs::read(&file).unwrap();
            let mut plugin = Plugin::new();
            plugin.load(&project);
            let again = plugin.save();
            let entries = |project: &[u8]| {
                let count = u32::from_le_bytes(project[8..12].try_into().unwrap()) as usize;
                project[12..12 + 8 * count].as_chunks::<8>().0.to_vec()
            };
            let now = entries(&again);
            for entry in entries(&project) {
                let id = u32::from_le_bytes(*entry.first_chunk().unwrap());
                assert!(now.contains(&entry), "{}: parameter {id}", file.display());
            }
            let now = table::parts(&again);
            for part in table::parts(&project) {
                assert!(now.contains(&part), "{}: {}", file.display(), part.0);
            }
        }
    }
}

/// So that no version comes out without what holds the songs that are made with it.
#[test]
fn this_version_has_its_table_and_its_sounds() {
    let name = env!("CARGO_PKG_VERSION");
    let releases = releases();
    let this = releases.iter().find(|release| release.name == name);
    let this = this.unwrap_or_else(|| {
        panic!(
            "tests/releases has no folder {name}. If there is one for a version that is not out, \
             rename it. The head of this file has the steps for a release."
        )
    });
    this.table();
    // 0.1.0 came out before this was here.
    if files(&this.format(), "state").is_empty() && name != "0.1.0" {
        let sounds = releases
            .iter()
            .flat_map(|release| files(&release.format(), "4op"));
        let sounds = sounds.map(|file| fs::read(file).unwrap());
        // A newer one, and with all that can follow after the values.
        let fullest = sounds
            .max_by_key(|sound| table::parts(sound).len())
            .unwrap();
        let project = maker::project_of(&fullest);
        let written = propose(&format!("{name}/format/project.state"), &project);
        panic!(
            "{name} has no project yet. Put this one there, and take away format/sounds.f32 if there \
             is one, which is then written again: {written}"
        );
    }
    if files(&this.folder, "4op").is_empty() {
        let mut samples = Vec::new();
        for sound in FACTORY_SOUNDS {
            propose(&format!("{name}/{}.4op", sound.name), sound.content);
            samples.extend(performance(sound.content));
        }
        let written = propose(&format!("{name}/sounds.f32"), &bytes(&samples));
        panic!(
            "{name} has no factory sounds yet. They are beside {written}: put all of them into its \
             folder."
        );
    }
    assert!(
        this.folder.join("sounds.f32").exists(),
        "{name} has no sounds.f32"
    );
}
