//! What a state is, byte for byte, and what becomes of one that is older, newer or broken.

use plug_core::meanings::Percent;
use plug_core::{Param, ParamValues, Table, parts};

const LETTERS: [u8; 4] = *b"TEST";

const fn param(id: u32, absent: f64, new: f64) -> Param {
    Param {
        id,
        name: "",
        group: "",
        min: 0.0,
        max: 1.0,
        steps: false,
        absent,
        new,
        meaning: &Percent,
    }
}

/// The last was released later, with an id between the others.
static TABLE: Table = Table::new(&[
    param(3, 0.25, 1.0),
    param(9, 0.5, 0.0),
    param(5, 0.125, 0.75),
]);

fn new() -> ParamValues {
    ParamValues::new(TABLE, 1)
}

fn all(values: &ParamValues) -> (Vec<f64>, u32) {
    (values.all().collect(), values.rules())
}

/// A state as it is described, written without the crate.
fn state(version: u32, count: u32, entries: &[(u32, f32)], parts: &[u8]) -> Vec<u8> {
    let mut state = b"TEST".to_vec();
    state.extend(version.to_le_bytes());
    state.extend(count.to_le_bytes());
    for (id, value) in entries {
        state.extend(id.to_le_bytes());
        state.extend(value.to_le_bytes());
    }
    state.extend(parts);
    state
}

/// Loads a state as a plugin does. Returns whether it was taken on.
fn load(values: &ParamValues, state: &[u8]) -> bool {
    let read = values.read(LETTERS, state);
    if let Ok((saved, _)) = &read {
        values.load(&saved.values, saved.rules);
    }
    read.is_ok()
}

#[test]
fn a_state_is_these_bytes() {
    let values = new();
    values.set(9, 0.375);
    let own = parts::part(b"MINE", b"abc");
    let expected = [
        &state(1, 3, &[(3, 1.0), (9, 0.375), (5, 0.75)], &[])[..],
        b"MINE\x03\0\0\0abc",
        b"RULE\x04\0\0\0\x01\0\0\0",
    ];
    let expected = expected.concat();
    assert_eq!(values.save(LETTERS, &own), expected);

    let (saved, rest) = values.read(LETTERS, &expected).ok().unwrap();
    assert_eq!((saved.values, saved.rules), (vec![1.0, 0.375, 0.75], 1));
    assert_eq!(parts::find(b"MINE", rest), Some(&b"abc"[..]));
}

#[test]
fn what_an_older_version_did_not_have_leaves_it_as_it_was() {
    let values = new();
    assert!(load(&values, &state(1, 1, &[(9, 1.0)], &[])));
    assert_eq!(all(&values), (vec![0.25, 1.0, 0.125], 0));
}

#[test]
fn what_a_newer_version_has_more_is_skipped() {
    let more = [(4, 1.0), (9, 1.0), (1 << 31, 1.0), (u32::MAX, 1.0)];
    let parts = [
        parts::part(b"NEWS", &[7; 300]),
        parts::part(b"RULE", b"\x05\0\0\0more"),
    ];
    let values = new();
    assert!(load(&values, &state(1, 4, &more, &parts.concat())));
    assert_eq!(all(&values), (vec![0.25, 1.0, 0.125], 5));
}

#[test]
fn values_are_brought_into_the_range() {
    let values = new();
    let wild = [(3, f32::NAN), (9, -7.0), (5, f32::INFINITY)];
    assert!(load(&values, &state(1, 3, &wild, &[])));
    assert_eq!(all(&values).0, [0.25, 0.0, 0.125]);
}

#[test]
fn a_broken_state_changes_nothing() {
    let broken = [
        vec![],
        b"TEST".to_vec(),
        b"REST\x01\0\0\0\0\0\0\0".to_vec(),
        state(2, 1, &[(3, 0.5)], &[]),
        // More than are there, up to more than any memory has.
        state(1, 2, &[(3, 0.5)], &[]),
        state(1, 1 << 29, &[(3, 0.5)], &[]),
        state(1, u32::MAX, &[(3, 0.5)], &[]),
        state(1, 1, &[(3, 0.5)], &parts::part(b"RULE", &[1, 0, 0])),
    ];
    for state in broken {
        let values = new();
        assert!(!load(&values, &state), "{state:?}");
        assert_eq!(all(&values), all(&new()));
    }
}

/// Xorshift, always the same numbers.
struct Random(u64);

impl Random {
    fn next(&mut self) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 8) as usize
    }
}

#[test]
fn no_bytes_do_any_harm() {
    let whole = new().save(LETTERS, &parts::part(b"MINE", b"abc"));
    let check = |bytes: &[u8]| {
        let values = new();
        if !load(&values, bytes) {
            assert_eq!(all(&values), all(&new()), "{bytes:?}");
        }
        assert!(
            values.all().all(|value| (0.0..=1.0).contains(&value)),
            "{bytes:?}"
        );
    };
    for end in 0..whole.len() {
        check(&whole[..end]);
    }
    for place in 0..whole.len() {
        for byte in 0..=u8::MAX {
            let mut changed = whole.clone();
            changed[place] = byte;
            check(&changed);
        }
    }
    let mut random = Random(0x2545_F491_4F6C_DD1D);
    for turn in 0..50_000 {
        let length = random.next() % 80;
        let mut bytes: Vec<u8> = (0..length).map(|_| random.next() as u8).collect();
        // Most of them would end at the letters.
        if turn % 4 != 0 && length >= 12 {
            bytes[..8].copy_from_slice(&whole[..8]);
            bytes[8..12].copy_from_slice(&((random.next() % 9) as u32).to_le_bytes());
        }
        check(&bytes);
    }
}
