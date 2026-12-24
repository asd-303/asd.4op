//! What goes into the zips for downloading beside the plugins: the licences of others and the steps
//! to install. The scripts run on every system, but Linux is enough to check them. The finished
//! zips are checked by `.github/workflows/release.yml`.
#![cfg(target_os = "linux")]

use std::process::Command;

const REPOSITORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const README: &str = include_str!("../../../README.md");
const WORKFLOW: &str = include_str!("../../../.github/workflows/release.yml");

/// System, format, the plugin, and the folder it goes to.
const DOWNLOADS: [[&str; 4]; 7] = [
    [
        "Windows",
        "CLAP",
        "asd.4op.clap",
        r"C:\Program Files\Common Files\CLAP",
    ],
    [
        "Windows",
        "VST3",
        "asd.4op.vst3",
        r"C:\Program Files\Common Files\VST3",
    ],
    [
        "macOS",
        "CLAP",
        "asd.4op.clap",
        "~/Library/Audio/Plug-Ins/CLAP",
    ],
    [
        "macOS",
        "VST3",
        "asd.4op.vst3",
        "~/Library/Audio/Plug-Ins/VST3",
    ],
    [
        "macOS",
        "AU",
        "asd.4op.component",
        "~/Library/Audio/Plug-Ins/Components",
    ],
    ["Linux", "CLAP", "asd.4op.clap", "~/.clap"],
    ["Linux", "VST3", "asd.4op.vst3", "~/.vst3"],
];

/// What the program prints. Panics with its errors if it fails.
fn output_of(command: &mut Command) -> String {
    let output = command.current_dir(REPOSITORY).output().unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{command:?}:\n{errors}");
    String::from_utf8(output.stdout).unwrap()
}

/// The names and versions of all crates in a plugin that are not ours, as cargo tells them.
fn dependencies(package: &str, target: &str) -> Vec<String> {
    let tree = output_of(Command::new(env!("CARGO")).args([
        "tree",
        "--locked",
        "--edges=normal",
        "--prefix=none",
        "--format={p}",
        "--package",
        package,
        "--target",
        target,
    ]));
    let mut names: Vec<_> = tree
        .lines()
        .filter(|line| !line.starts_with("asd4op-"))
        .map(|line| {
            let mut words = line.split(' ');
            let name = words.next().unwrap();
            format!("{name} {}", &words.next().unwrap()[1..])
        })
        .collect();
    names.sort();
    names.dedup();
    names
}

/// The script fails by itself if a dependency has no text. This makes sure that it misses none.
#[test]
fn every_dependency_comes_with_its_licence() {
    for [system, format, ..] in DOWNLOADS {
        let targets: &[&str] = match system {
            "Windows" => &["x86_64-pc-windows-msvc"],
            "macOS" => &["aarch64-apple-darwin", "x86_64-apple-darwin"],
            _ => &["x86_64-unknown-linux-gnu"],
        };
        let package = format!("asd4op-{}", format.to_lowercase());
        let mut script = Command::new("scripts/third-party.sh");
        let text = output_of(script.arg(&package).args(targets));
        let has_text = |name: &str| text.contains(&format!("\nFor: {name}\n"));
        for target in targets {
            let names = dependencies(&package, target);
            assert!(names.len() > 15, "{system} {format}: only {names:?}");
            for name in names {
                assert!(has_text(&name), "{system} {format}: {name}");
            }
        }
        // What cargo does not know of, and whether it is in this plugin.
        for (name, inside) in [
            ("vello, which the filling of shapes follows", true),
            ("kurbo, which the outlines of lines follow", true),
            ("DM Sans, a font", true),
            ("Fira Sans, a font", true),
            ("CLAP headers", format != "CLAP"),
            ("clap-wrapper, the C++ code", format != "CLAP"),
            ("ARA declarations in clap-wrapper", format != "CLAP"),
            ("{fmt}", format != "CLAP"),
            ("VST 3 SDK", format == "VST3"),
            ("PreSonus Plug-In Extensions", format == "VST3"),
            ("AudioUnitSDK", format == "AU"),
            ("ghc::filesystem", system == "macOS" && format != "CLAP"),
        ] {
            assert_eq!(has_text(name), inside, "{system} {format}: {name}");
        }
        assert!(text.contains("\nFor: Rust standard library, rustc "));
        for words in [
            "SIL OPEN FONT LICENSE Version 1.1",
            "Copyright notices for The Rust Standard Library",
        ] {
            assert!(text.contains(words), "{system} {format}: {words}");
        }
        assert!(!text.contains("&#"), "left over from a web page");
    }
}

fn install_text(system: &str, format: &str) -> String {
    output_of(Command::new("scripts/install-text.sh").args([system, format]))
}

#[test]
fn each_download_has_the_steps_for_its_plugin_only() {
    for [system, format, plugin, folder] in DOWNLOADS {
        let text = install_text(system, format);
        let zip = format!("asd.4op-{system}-{format}");
        let steps = match system {
            "Windows" => vec![
                format!("Right-click {zip}.zip"),
                format!("Copy {plugin} to this folder"),
                format!("\n    {folder}\n"),
                format!("\n    %LOCALAPPDATA%\\Programs\\Common\\{format}\n"),
            ],
            _ => vec![
                format!("Unzip {zip}.zip"),
                format!("\n    mkdir -p {folder}\n"),
                format!("\n    rm -rf {folder}/{plugin}\n"),
                format!("\n    cp -R ~/Downloads/{zip}/{plugin} {folder}/\n"),
            ],
        };
        for step in steps {
            assert!(text.contains(&step), "{zip}: {step}\n{text}");
        }
        let unmark = format!("\n    xattr -dr com.apple.quarantine {folder}/{plugin}\n");
        assert_eq!(text.contains(&unmark), system == "macOS", "{zip}");
        // The one that needs help to open the window.
        let garage_band = text.contains("click the middle of the slot");
        assert_eq!(garage_band, format == "AU", "{zip}");
        for [_, _, other, _] in DOWNLOADS {
            // The texts for the other Mac formats say who needs the Audio Unit, by that name.
            assert_eq!(text.contains(other), other == plugin, "{zip}: {other}");
        }
        let presets = match system {
            "Windows" => r"%APPDATA%\asd.4op\presets",
            "macOS" => "~/Library/Application Support/asd.4op/presets",
            _ => "~/.local/share/asd.4op/presets",
        };
        assert!(text.contains(&format!("Your presets are in {presets}\n")));
        assert_eq!(text.contains("Go > Go to Folder"), system == "macOS");
        // Nothing is left to fill in or to take out.
        assert!(!text.contains('@') && !text.contains("\n["), "{text}");
        assert!(!text.contains("\n\n\n\n"), "{text}");
    }
}

/// Whoever downloads it for Windows reads this first.
#[test]
fn windows_is_said_to_be_untested() {
    let note = "We don't use Windows in this house, so the Windows version is untested. If \
                something breaks, please tell us on GitHub";
    let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    for [system, format, ..] in DOWNLOADS {
        let text = install_text(system, format);
        let start = words(text.split("Install\n---").next().unwrap());
        assert_eq!(start.contains(note), system == "Windows", "{start}");
    }
    assert!(words(README).contains(note));
}

/// The names are part of links on other pages, so they never change.
#[test]
fn the_downloads_keep_their_names() {
    let zips = DOWNLOADS.map(|[system, format, ..]| format!("asd.4op-{system}-{format}.zip"));
    for name in zips.iter().map(String::as_str).chain(["SHA256SUMS.txt"]) {
        assert!(WORKFLOW.contains(name), "{name}");
        let link = format!("https://github.com/asd-303/asd.4op/releases/latest/download/{name}");
        assert!(README.contains(&link), "{link}");
    }
}
