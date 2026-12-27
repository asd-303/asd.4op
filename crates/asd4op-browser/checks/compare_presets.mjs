// Compares wasm with the native build: every factory preset, its samples and its picture. Fails if they
// differ by more than rounding.
//
//   cargo run --release -p asd4op-browser --example play_presets -- FOLDER
//   node checks/compare_presets.mjs asd4op.wasm FOLDER

import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { PRESET_NAMES } from "./preset_names.mjs";
import { SCORE, newSynth } from "./synth.mjs";

const [wasm, folder] = process.argv.slice(2);
const module = new WebAssembly.Module(readFileSync(wasm));

const play = newSynth(module, SCORE.sampleRate);

// How many pixels differ, and by how much at most.
function comparePicture(name) {
  const native = readFileSync(join(folder, `${name}.rgba`));
  const pixels = play.pixels();
  let [differ, most] = [0, 0];
  for (let at = 0; at < pixels.length; at += 4) {
    let far = 0;
    for (let n = at; n < at + 4; n += 1) far = Math.max(far, Math.abs(pixels[n] - native[n]));
    if (far > 0) differ += 1;
    most = Math.max(most, far);
  }
  return `${differ} pixels differ, by at most ${most}`;
}

console.log(`new sound: ${comparePicture("new")}`);
const decibels = (ratio) => (ratio > 0 ? 20 * Math.log10(ratio) : -Infinity);
let same = 0;
let failures = 0;
// By the last bit of the maths functions they differ. Where that bit is one of the pitch of a detuned copy,
// the copy drifts away, the faster the higher it is and the more FM it has: one bit is -69 dB for the ride
// with fixed frequencies up to 5 kHz. More than this is something else.
const MOST_DECIBELS = -65;
for (let number = 0; existsSync(join(folder, `${number}.f32`)); number += 1) {
  play.nextPreset();
  const picture = comparePicture(number);
  for (const key of SCORE.chord) play.synth.page_note_pressed(key, 0.8);
  play.tell();
  const bytes = readFileSync(join(folder, `${number}.f32`));
  const native = new Float32Array(bytes.buffer, bytes.byteOffset, bytes.length / 4);
  const [left, right] = [play.left(), play.right()];
  let [difference, power, most, peak, at] = [0, 0, 0, 0, 0];
  for (let block = 0; block < SCORE.blocks; block += 1) {
    if (block === SCORE.released) {
      for (const key of SCORE.chord) play.synth.page_note_released(key);
      play.tell();
    }
    play.synth.player_render(SCORE.frames);
    for (let n = 0; n < SCORE.frames; n += 1) {
      for (const sample of [left[n], right[n]]) {
        const off = sample - native[at];
        difference += off * off;
        power += native[at] ** 2;
        most = Math.max(most, Math.abs(off));
        peak = Math.max(peak, Math.abs(native[at]));
        at += 1;
      }
    }
  }
  if (most === 0) same += 1;
  const level = decibels(Math.sqrt(difference / power));
  if (level > MOST_DECIBELS || !picture.startsWith("0 ")) failures += 1;
  const below = level.toFixed(0);
  console.log(
    `${String(below).padStart(9)} dB  largest ${most.toExponential(1)} of peak ${peak.toFixed(2)}  ` +
      `${PRESET_NAMES[number]}  (${picture})`,
  );
  play.silence();
}
console.log(`${same} presets are the same to the bit`);
if (failures) console.log(`WRONG  ${failures} presets differ too much`);
process.exit(failures ? 1 : 0);
