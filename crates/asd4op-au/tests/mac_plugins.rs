//! What a Mac reads about asd.4op before it runs any of it: the `Info.plist` of each plugin. These
//! are plain files, so every system can check them. The finished plugins are checked on a Mac, by
//! `.github/workflows/release.yml`.

const AUDIO_UNIT: &str = include_str!("../Info.plist");
const CLAP: &str = include_str!("../../asd4op-clap/Info.plist");
const VST3: &str = include_str!("../../asd4op-vst3/Info.plist");
const SCRIPT: &str = include_str!("../../../scripts/bundle-macos.sh");

/// The text of the element that follows a key. Every key asked for here is there once.
fn value<'a>(plist: &'a str, key: &str) -> &'a str {
    let key = format!("<key>{key}</key>");
    let mut parts = plist.split(&key);
    let after = parts.nth(1).unwrap_or_else(|| panic!("no {key}"));
    assert!(parts.next().is_none(), "{key} is there twice");
    let start = after.find('>').unwrap() + 1;
    let end = start + after[start..].find('<').unwrap();
    &after[start..end]
}

/// Songs are saved with the three codes, so a host finds asd.4op again only if they never change.
#[test]
fn songs_find_the_audio_unit_again() {
    assert_eq!(value(AUDIO_UNIT, "type"), "aumu");
    assert_eq!(value(AUDIO_UNIT, "subtype"), "A4op");
    assert_eq!(value(AUDIO_UNIT, "manufacturer"), "Asd3");
    assert_eq!(value(AUDIO_UNIT, "name"), "ASD.303: asd.4op");
}

#[test]
fn the_audio_unit_starts_at_the_wrappers_entry() {
    assert_eq!(value(AUDIO_UNIT, "factoryFunction"), "GetPluginFactoryAUV2");
}

#[test]
fn all_plugins_have_the_version_of_the_crates() {
    let version = env!("CARGO_PKG_VERSION");
    for plist in [AUDIO_UNIT, CLAP, VST3] {
        assert_eq!(value(plist, "CFBundleShortVersionString"), version);
        assert_eq!(value(plist, "CFBundleVersion"), version);
    }
    // Macs look at an Audio Unit again only when this number changes: a byte for each part.
    let number = version
        .split('.')
        .fold(0, |number, part| number << 8 | part.parse::<u32>().unwrap());
    assert_eq!(value(AUDIO_UNIT, "version"), number.to_string());
}

#[test]
fn a_mac_can_tell_the_plugins_apart_and_run_them() {
    let identifiers = [AUDIO_UNIT, CLAP, VST3].map(|plist| {
        assert_eq!(value(plist, "CFBundleExecutable"), "asd.4op");
        assert_eq!(value(plist, "CFBundlePackageType"), "BNDL");
        let system = value(plist, "LSMinimumSystemVersion");
        let built_for = format!("MACOSX_DEPLOYMENT_TARGET={system}\n");
        assert!(SCRIPT.contains(&built_for), "not built for {system}");
        value(plist, "CFBundleIdentifier")
    });
    let [au, clap, vst3] = identifiers;
    assert!(au != clap && clap != vst3 && vst3 != au, "{identifiers:?}");
}
