//! What is played on the screen, on its way to the audio thread, and what is played anywhere, on its
//! way to the screen.
//!
//! As with the parameters, the window's thread and the audio thread share the latest state in atomics,
//! so no one waits and nothing piles up while the host plays nothing. The pointer holds one key at a
//! time, so that is all there is to share. The host hears nothing of it.

use asd4op_engine::Engine;
use asd4op_ui::{Play, Played};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};

/// What keys and wheels play: the engine, or something that passes it on to an engine elsewhere. The
/// functions are those of [`Engine`].
pub trait Playable {
    fn note_on(&mut self, key: u8, velocity: f32);
    fn note_off(&mut self, key: u8);
    fn bend(&mut self, position: f32);
    fn mod_wheel(&mut self, position: f32);
    fn aftertouch(&mut self, pressure: f32);
    fn key_aftertouch(&mut self, key: u8, pressure: f32);
    fn reset_controllers(&mut self);
    fn release_all(&mut self);
    fn reset(&mut self);
}

impl Playable for Engine {
    fn note_on(&mut self, key: u8, velocity: f32) {
        self.note_on(key, velocity);
    }

    fn note_off(&mut self, key: u8) {
        self.note_off(key);
    }

    fn bend(&mut self, position: f32) {
        self.bend(position);
    }

    fn mod_wheel(&mut self, position: f32) {
        self.mod_wheel(position);
    }

    fn aftertouch(&mut self, pressure: f32) {
        self.aftertouch(pressure);
    }

    fn key_aftertouch(&mut self, key: u8, pressure: f32) {
        self.key_aftertouch(key, pressure);
    }

    fn reset_controllers(&mut self) {
        self.reset_controllers();
    }

    fn release_all(&mut self) {
        self.release_all();
    }

    fn reset(&mut self) {
        self.reset();
    }
}

/// The key that the pointer pressed last.
#[derive(Clone, Copy, Default)]
struct ScreenKey {
    velocity: f32,
    key: u8,
    held: bool,
    /// How many were pressed so far. Tells a key pressed again from one that is still held.
    presses: u16,
}

impl ScreenKey {
    fn to_bits(self) -> u64 {
        let [a, b, c, d] = self.velocity.to_le_bytes();
        let [low, high] = self.presses.to_le_bytes();
        u64::from_le_bytes([a, b, c, d, self.key, self.held.into(), low, high])
    }

    fn from_bits(bits: u64) -> Self {
        let [a, b, c, d, key, held, low, high] = bits.to_le_bytes();
        Self {
            velocity: f32::from_le_bytes([a, b, c, d]),
            key,
            held: held != 0,
            presses: u16::from_le_bytes([low, high]),
        }
    }
}

/// Where a wheel stands: the one on the screen and the player's own are the same one, and the last
/// move counts.
#[derive(Clone, Copy, Default)]
struct WheelState {
    position: f32,
    /// The last move was one on the screen.
    by_screen: bool,
    /// How often it was moved on the screen, without the highest bit.
    moves: u32,
}

impl WheelState {
    fn to_bits(self) -> u64 {
        let high = self.moves << 1 | u32::from(self.by_screen);
        u64::from(high) << 32 | u64::from(self.position.to_bits())
    }

    fn from_bits(bits: u64) -> Self {
        let high = (bits >> 32) as u32;
        Self {
            position: f32::from_bits(bits as u32),
            by_screen: high & 1 != 0,
            moves: high >> 1,
        }
    }
}

#[derive(Default)]
struct SharedWheel(AtomicU64);

impl SharedWheel {
    fn get(&self) -> WheelState {
        WheelState::from_bits(self.0.load(Ordering::Relaxed))
    }

    /// The user moves it on the screen.
    fn turn(&self, position: f32) {
        let relaxed = Ordering::Relaxed;
        let mut current = self.0.load(relaxed);
        loop {
            let new = WheelState {
                position,
                by_screen: true,
                moves: WheelState::from_bits(current).moves.wrapping_add(1),
            };
            match (self.0).compare_exchange_weak(current, new.to_bits(), relaxed, relaxed) {
                Ok(_) => return,
                // The host has moved it at the same time.
                Err(actual) => current = actual,
            }
        }
    }

    /// Whether the screen moved it last, and away from its rest.
    fn is_held_by_screen(&self) -> bool {
        let state = self.get();
        state.by_screen && state.position != 0.0
    }

    /// The host moves it, after the screen moved it `seen` times. If the screen has moved it again
    /// meanwhile, that was the last move.
    fn follow(&self, position: f32, seen: u32) {
        let state = self.get();
        if state.moves == seen {
            let new = WheelState {
                position,
                by_screen: false,
                moves: seen,
            };
            let relaxed = Ordering::Relaxed;
            let _ = (self.0).compare_exchange(state.to_bits(), new.to_bits(), relaxed, relaxed);
        }
    }
}

/// A set of keys, in the two halves that fit into an atomic. A key is in one half only, so it does not
/// matter if one half is read before a change and the other after it.
#[derive(Default)]
struct SharedKeys([AtomicU64; 2]);

impl SharedKeys {
    fn halves(keys: u128) -> [u64; 2] {
        [keys as u64, (keys >> 64) as u64]
    }

    fn whole([low, high]: [u64; 2]) -> u128 {
        u128::from(high) << 64 | u128::from(low)
    }

    fn get(&self) -> u128 {
        Self::whole(self.0.each_ref().map(|half| half.load(Ordering::Relaxed)))
    }

    fn set(&self, keys: u128) {
        for (half, keys) in self.0.iter().zip(Self::halves(keys)) {
            half.store(keys, Ordering::Relaxed);
        }
    }

    fn add(&self, keys: u128) {
        for (half, keys) in self.0.iter().zip(Self::halves(keys)) {
            half.fetch_or(keys, Ordering::Relaxed);
        }
    }

    fn take(&self) -> u128 {
        Self::whole(
            self.0
                .each_ref()
                .map(|half| half.swap(0, Ordering::Relaxed)),
        )
    }
}

const SHOW: u8 = 1;
const HIDE: u8 = 2;

/// What the window, the audio thread and the main thread share about the keyboard.
#[derive(Default)]
pub struct SharedKeyboard {
    key: AtomicU64,
    bend: SharedWheel,
    mod_wheel: SharedWheel,
    /// The keys that are down, on the screen or for the host.
    down: SharedKeys,
    /// The keys that went down since the screen last looked. A drum's key may be up again by then.
    struck: SharedKeys,
    /// The keyboard is on the screen, so a key may be pressed at any time.
    open: AtomicBool,
    /// The audio thread has yet to see what the screen did.
    waiting: AtomicBool,
    /// The same for the main thread, which wakes a host that has stopped playing.
    asleep: AtomicBool,
    /// The user wants it shown or hidden, and the window has not been given the room yet.
    room: AtomicU8,
}

impl SharedKeyboard {
    fn screen_key(&self) -> ScreenKey {
        ScreenKey::from_bits(self.key.load(Ordering::Relaxed))
    }

    fn wait(&self) {
        // Whoever sees that something waits also sees what it is.
        self.waiting.store(true, Ordering::Release);
        self.asleep.store(true, Ordering::Relaxed);
    }

    /// The keyboard is on the screen from now on.
    pub fn open(&self) {
        // Too long ago to be shown.
        self.struck.take();
        self.open.store(true, Ordering::Relaxed);
        self.wait();
    }

    /// It is hidden, or the window is closed: no one is left to let go of anything.
    pub fn close(&self) {
        self.open.store(false, Ordering::Relaxed);
        if self.screen_key().held {
            self.play(Play::LetGo);
        }
        if self.bend.is_held_by_screen() {
            self.play(Play::Bend(0.0));
        }
    }

    pub fn is_open(&self) -> bool {
        self.open.load(Ordering::Relaxed)
    }

    /// The user plays on the screen. Only one thread at a time does so: that of the window, or the
    /// main thread once the window is closed.
    pub fn play(&self, play: Play) {
        let last = self.screen_key();
        match play {
            Play::Press { key, velocity } => {
                let new = ScreenKey {
                    velocity,
                    key,
                    held: true,
                    presses: last.presses.wrapping_add(1),
                };
                self.key.store(new.to_bits(), Ordering::Relaxed);
            }
            Play::LetGo => {
                let new = ScreenKey {
                    held: false,
                    ..last
                };
                self.key.store(new.to_bits(), Ordering::Relaxed);
            }
            Play::Bend(position) => self.bend.turn(position),
            Play::ModWheel(position) => self.mod_wheel.turn(position),
        }
        self.wait();
    }

    /// What is played now, for the screen, which has to show it: a key that is up again is among
    /// the keys only once.
    pub fn look(&self) -> Played {
        Played {
            keys: self.down.get() | self.struck.take(),
            bend: self.bend.get().position,
            mod_wheel: self.mod_wheel.get().position,
        }
    }

    fn is_waiting(&self) -> bool {
        self.waiting.load(Ordering::Relaxed)
    }

    /// Whether to ask the host to play: the audio thread has yet to see something, and since the
    /// last call there is more of it. A host may stop calling it while nothing sounds.
    pub fn needs_waking(&self) -> bool {
        self.asleep.swap(false, Ordering::Relaxed) && self.is_waiting()
    }

    /// The user wants the keyboard shown or hidden, for which the window has to change its size.
    pub fn ask_for_room(&self, shown: bool) {
        let room = if shown { SHOW } else { HIDE };
        self.room.store(room, Ordering::Relaxed);
    }

    /// Whether to make room for the keyboard or to take it back, if the user has asked since the
    /// last call.
    pub fn take_asked_room(&self) -> Option<bool> {
        match self.room.swap(0, Ordering::Relaxed) {
            SHOW => Some(true),
            HIDE => Some(false),
            _ => None,
        }
    }
}

/// The position of the bend wheel, -1..=1, from the two halves of its 14 bits. The middle is
/// 8192, so there is one step less above it than below.
fn bend(low: u8, high: u8) -> f32 {
    let steps = f32::from(u16::from(high & 0x7F) << 7 | u16::from(low & 0x7F)) - 8192.0;
    steps / if steps > 0.0 { 8191.0 } else { 8192.0 }
}

fn bit(key: u8) -> u128 {
    1u128.checked_shl(key.into()).unwrap_or(0)
}

/// The two who play the engine, the host and the screen, as the audio thread knows them. A key that
/// both hold sounds until both have let go.
pub struct Players {
    /// The keys that the host holds.
    host: u128,
    /// The key that sounds because the screen holds it.
    screen: Option<u8>,
    /// How much of what the screen did was heard.
    presses: u16,
    bends: u32,
    mod_moves: u32,
}

impl Players {
    /// For a new engine, whose wheels are at rest. What was pressed before is not played.
    pub fn new(keyboard: &SharedKeyboard) -> Self {
        let new = Self {
            host: 0,
            screen: None,
            presses: keyboard.screen_key().presses,
            bends: keyboard.bend.get().moves,
            mod_moves: keyboard.mod_wheel.get().moves,
        };
        new.tell(keyboard);
        keyboard.bend.follow(0.0, new.bends);
        keyboard.mod_wheel.follow(0.0, new.mod_moves);
        new
    }

    fn tell(&self, keyboard: &SharedKeyboard) {
        keyboard.down.set(self.host | self.screen.map_or(0, bit));
    }

    /// Plays what the screen did since the last block.
    pub fn play_screen(&mut self, keyboard: &SharedKeyboard, engine: &mut impl Playable) {
        if !keyboard.is_waiting() {
            return;
        }
        // Before looking, so that what comes meanwhile waits for the next block.
        keyboard.waiting.swap(false, Ordering::Acquire);
        let bend = keyboard.bend.get();
        if bend.moves != self.bends {
            self.bends = bend.moves;
            engine.bend(bend.position);
        }
        let mod_wheel = keyboard.mod_wheel.get();
        if mod_wheel.moves != self.mod_moves {
            self.mod_moves = mod_wheel.moves;
            engine.mod_wheel(mod_wheel.position);
        }

        let now = keyboard.screen_key();
        if now.presses != self.presses {
            self.presses = now.presses;
            let before = self.screen.replace(now.key);
            engine.note_on(now.key, now.velocity);
            keyboard.struck.add(bit(now.key));
            if let Some(before) = before
                && before != now.key
                && self.host & bit(before) == 0
            {
                engine.note_off(before);
            }
            if !now.held {
                // Up again already. In one block with its beginning, a note would not be heard.
                keyboard.wait();
            }
        } else if !now.held
            && let Some(key) = self.screen.take()
            && self.host & bit(key) == 0
        {
            engine.note_off(key);
        }
        self.tell(keyboard);
    }

    pub fn press(
        &mut self,
        key: u8,
        velocity: f32,
        keyboard: &SharedKeyboard,
        engine: &mut impl Playable,
    ) {
        engine.note_on(key, velocity);
        self.host |= bit(key);
        keyboard.struck.add(bit(key));
        self.tell(keyboard);
    }

    pub fn release(&mut self, key: u8, keyboard: &SharedKeyboard, engine: &mut impl Playable) {
        self.host &= !bit(key);
        if self.screen != Some(key) {
            engine.note_off(key);
        }
        self.tell(keyboard);
    }

    /// The host lets go of every key, also of one on the screen.
    pub fn release_all(&mut self, keyboard: &SharedKeyboard, engine: &mut impl Playable) {
        engine.release_all();
        self.forget_keys(keyboard);
    }

    /// The host wants silence.
    pub fn silence(&mut self, keyboard: &SharedKeyboard, engine: &mut impl Playable) {
        engine.reset();
        self.forget_keys(keyboard);
    }

    fn forget_keys(&mut self, keyboard: &SharedKeyboard) {
        self.host = 0;
        self.screen = None;
        self.tell(keyboard);
    }

    pub fn bend(&mut self, position: f32, keyboard: &SharedKeyboard, engine: &mut impl Playable) {
        engine.bend(position);
        keyboard.bend.follow(position, self.bends);
    }

    pub fn mod_wheel(
        &mut self,
        position: f32,
        keyboard: &SharedKeyboard,
        engine: &mut impl Playable,
    ) {
        engine.mod_wheel(position);
        keyboard.mod_wheel.follow(position, self.mod_moves);
    }

    pub fn reset_wheels(&mut self, keyboard: &SharedKeyboard, engine: &mut impl Playable) {
        engine.reset_controllers();
        keyboard.bend.follow(0.0, self.bends);
        keyboard.mod_wheel.follow(0.0, self.mod_moves);
    }

    /// The host sends a MIDI message.
    pub fn midi(
        &mut self,
        [status, d1, d2]: [u8; 3],
        keyboard: &SharedKeyboard,
        engine: &mut impl Playable,
    ) {
        let share = |value: u8| f32::from(value) / 127.0;
        match (status & 0xF0, d1, d2) {
            (0x90, key, vel) if vel > 0 => self.press(key, share(vel), keyboard, engine),
            (0x80, key, _) | (0x90, key, 0) => self.release(key, keyboard, engine),
            (0xA0, key, pressure) => engine.key_aftertouch(key, share(pressure)),
            (0xD0, pressure, _) => engine.aftertouch(share(pressure)),
            (0xE0, low, high) => self.bend(bend(low, high), keyboard, engine),
            (0xB0, 1, position) => self.mod_wheel(share(position), keyboard, engine),
            // All sound off / all notes off.
            (0xB0, 120, _) => self.silence(keyboard, engine),
            (0xB0, 123, _) => self.release_all(keyboard, engine),
            (0xB0, 121, _) => self.reset_wheels(keyboard, engine),
            _ => {}
        }
    }

    /// The host begins to play again. A key that was let go of meanwhile is not played any more.
    pub fn begin(&mut self, keyboard: &SharedKeyboard) {
        let now = keyboard.screen_key();
        if !now.held {
            self.presses = now.presses;
        }
    }
}
