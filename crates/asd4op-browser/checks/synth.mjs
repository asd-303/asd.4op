// Plays the module without the page around it: both of its halves in one memory, block after block. Runs
// in node, and in a browser, for which `inBrowser` gives the source.

// As in `examples/play_presets.rs`.
export const SCORE = { sampleRate: 48000, frames: 128, blocks: 1125, released: 750, chord: [48, 60, 67] };

export function newSynth(module, sampleRate) {
  const synth = new WebAssembly.Instance(module).exports;
  synth.player_new(sampleRate);
  synth.page_new();
  synth.page_resize(960, 640, false, 1);
  synth.page_update(0);
  const floats = (place, length) => new Float32Array(synth.memory.buffer, place, length);
  let latestRules = 0;
  const tell = () => {
    const rules = synth.page_collect_values();
    if (rules >= 0) {
      const length = synth.page_values_len();
      floats(synth.player_values(), length).set(floats(synth.page_values(), length));
      synth.player_take_values(rules);
      latestRules = rules;
    }
    for (let operator; (operator = synth.page_collect_tables()) >= 0;) {
      const length = synth.page_tables_len();
      floats(synth.player_tables(), length).set(floats(synth.page_tables(), length));
      synth.player_take_tables(operator);
    }
    const length = synth.page_played_len();
    const played = floats(synth.page_played(), length);
    for (let at = 0; at < length; at += 3) {
      synth.player_play(played[at], played[at + 1], played[at + 2]);
    }
    synth.page_forget_played();
  };
  let presets = 0;
  return {
    synth,
    tell,
    floats,
    // Changes values, by their places in the table, that the screen then knows nothing of.
    change(values) {
      const all = floats(synth.player_values(), synth.player_values_len());
      for (const [place, value] of Object.entries(values)) all[place] = value;
      synth.player_take_values(latestRules);
    },
    // The arrow to the next preset.
    nextPreset() {
      presets += 1;
      const now = 1000 * presets;
      synth.page_pointer_moved(489, 31, 0);
      synth.page_button_pressed(true, 0, now);
      synth.page_button_released(true);
      synth.page_pointer_left();
      synth.page_update(now);
      tell();
    },
    silence() {
      synth.page_midi(0xb0, 120, 0);
      tell();
    },
    rules: () => latestRules,
    pixels: () => new Uint8Array(synth.memory.buffer, synth.page_pixels(), 960 * 640 * 4),
    left: () => floats(synth.player_left(), 128),
    right: () => floats(synth.player_right(), 128),
  };
}

// The share of real time, in percent, that so many held notes take, and the longest single block in
// milliseconds. Each sound is the number of a preset in the order of the arrow, from 0, or -1 for a new
// sound; `values` are changes of it, by the places in the table. Sounds with a higher number come later.
export function measureSpeed(module, sounds, counts, { seconds = 2, rounds = 3 } = {}) {
  const sampleRate = 48000;
  const play = newSynth(module, sampleRate);
  play.tell();
  const blocks = Math.round((seconds * sampleRate) / 128);
  const results = [];
  let at = -1;
  for (const { preset, values = {} } of sounds) {
    for (; at < preset; at += 1) play.nextPreset();
    play.change(values);
    for (const count of counts) {
      let share = Infinity;
      let longest = Infinity;
      for (let round = 0; round < rounds; round += 1) {
        play.silence();
        for (let n = 0; n < count; n += 1) play.synth.page_note_pressed(40 + 5 * n, 0.8);
        play.tell();
        let slowest = 0;
        const start = performance.now();
        let before = start;
        for (let block = 0; block < blocks; block += 1) {
          play.synth.player_render(128);
          const now = performance.now();
          slowest = Math.max(slowest, now - before);
          before = now;
        }
        const taken = performance.now() - start;
        // The best round is the one that other programs disturbed least.
        share = Math.min(share, (100 * taken) / (1000 * seconds));
        longest = Math.min(longest, slowest);
        play.synth.page_focus_lost();
        play.tell();
      }
      results.push({ preset, values, count, share, longest });
    }
  }
  return results;
}

export const inBrowser = `${newSynth}\n${measureSpeed}\n`;
