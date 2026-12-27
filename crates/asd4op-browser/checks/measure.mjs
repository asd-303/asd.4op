// Measures the page in chromium, or in firefox with BROWSER_TO_CHECK=firefox: its size, how fast it starts, and what notes and pictures cost.
//
//   node checks/measure.mjs FOLDER_OF_THE_PAGE

import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { brotliCompressSync, gzipSync } from "node:zlib";
import { serve } from "../serve.mjs";
import { PRESET_NAMES } from "./preset_names.mjs";
import { inBrowser } from "./synth.mjs";

const { openPage } = await import(`./${process.env.BROWSER_TO_CHECK ?? "chromium"}.mjs`);

const [folder] = process.argv.slice(2);
const address = await serve(folder);
const named = (start, kind) => readdirSync(folder).find((name) => name.startsWith(start) && name.endsWith(kind));
const [WASM, AUDIO] = [named("asd4op.", ".wasm"), named("audio.", ".js")];

const total = { raw: 0, gzip: 0, brotli: 0 };
// What a visitor of another site loads.
const { all } = JSON.parse(readFileSync(join(folder, "files.json"), "utf8"));
for (const name of all.filter((name) => !name.startsWith("index."))) {
  const content = readFileSync(join(folder, name));
  const sizes = {
    raw: content.length,
    gzip: gzipSync(content, { level: 9 }).length,
    brotli: brotliCompressSync(content).length,
  };
  for (const kind in sizes) total[kind] += sizes[kind];
  console.log(name, sizes);
}
console.log("all", total);

const page = await openPage(address);
console.log("ms until the page is ready for a click:", await page.evaluate("Math.round(asd4op.readyAt)"));

// The first sample that is not silent, by the clock of the page.
await page.evaluate(`
  window.meter = new AnalyserNode(asd4op.inside.audio, { fftSize: 32768 });
  asd4op.inside.engine.connect(meter);
  window.firstSound = new Promise((heard) => {
    addEventListener("pointerdown", () => {
      const start = performance.now();
      const wave = new Float32Array(32768);
      const look = () => {
        meter.getFloatTimeDomainData(wave);
        const first = wave.findIndex((sample) => Math.abs(sample) > 1e-5);
        if (first < 0) return setTimeout(look, 1);
        heard(performance.now() - start - ((32768 - first) / asd4op.inside.audio.sampleRate) * 1000);
      };
      look();
    }, { capture: true, once: true });
  });
  1;
`);
const [x, y] = await page.evaluate(
  "(() => { const r = asd4op.inside.screen.getBoundingClientRect(); return [r.left + r.width * 610 / 960, r.top + r.width * 610 / 960]; })()",
);
await page.mouse("mouseMoved", x, y);
await page.press(x, y);
console.log("ms from the first click, on a key of the screen, to its sound leaving the engine:",
  Math.round(await page.evaluate("firstSound")));
await page.release(x, y);
await page.evaluate("asd4op.inside.audio.suspend()");

// The place of the number of voices in unison in the table of parameters.
const UNISON_VOICES = 241;
const [PIANO, PAD] = ["keys electric piano", "pad dark evolving"].map((name) => PRESET_NAMES.indexOf(name));
const sounds = [
  { name: "new sound", preset: -1 },
  { name: "new sound, unison 8", preset: -1, values: { [UNISON_VOICES]: 8 } },
  { name: "keys electric piano", preset: PIANO },
  { name: "pad dark evolving", preset: PAD },
  { name: "pad dark evolving, unison 8", preset: PAD, values: { [UNISON_VOICES]: 8 } },
];
const speeds = await page.evaluate(`(async () => {
  ${inBrowser}
  const module = await WebAssembly.compileStreaming(fetch("${WASM}"));
  // Until the browser has made its fast code.
  measureSpeed(module, [{ preset: 0 }, { preset: ${PIANO} }, { preset: ${PAD} }], [4]);
  return measureSpeed(module, ${JSON.stringify(sounds)}, [1, 4, 8], { rounds: 5 });
})()`);
console.log("notes held: percent of real time (longest block in ms, of 2.67)");
for (const [n, { name }] of sounds.entries()) {
  const row = speeds.slice(3 * n, 3 * n + 3)
    .map(({ count, share, longest }) => `${count}: ${share.toFixed(1)} (${longest.toFixed(1)})`);
  console.log(`  ${name.padEnd(30)}${row.join("   ")}`);
}

// The same through the worklet itself, as fast as it goes, and whether the samples are the same.
const worklet = await page.evaluate(`(async () => {
  ${inBrowser}
  const module = await WebAssembly.compileStreaming(fetch("${WASM}"));
  const play = newSynth(module, 48000);
  for (let n = 0; n <= ${PAD}; n += 1) play.nextPreset();
  const { synth, floats } = play;
  const offline = new OfflineAudioContext(2, 48000 * 4, 48000);
  await offline.audioWorklet.addModule("${AUDIO}");
  const options = { numberOfInputs: 0, outputChannelCount: [2], processorOptions: { wasm: module } };
  const node = new AudioWorkletNode(offline, "asd4op", options);
  await new Promise((ready) => (node.port.onmessage = ready));
  node.connect(offline.destination);
  const values = floats(synth.page_values(), synth.page_values_len()).slice();
  const played = [40, 45, 50, 55].flatMap((key) => [0, key, Math.fround(0.8)]);
  node.port.postMessage({ rules: play.rules(), values, waves: [], played });
  await new Promise((later) => setTimeout(later, 100));
  const start = performance.now();
  const heard = await offline.startRendering();
  const share = (performance.now() - start) / 40;
  for (const key of [40, 45, 50, 55]) synth.page_note_pressed(key, 0.8);
  play.tell();
  let [most, peak] = [0, 0];
  const [left, right] = [play.left(), play.right()];
  const both = [heard.getChannelData(0), heard.getChannelData(1)];
  for (let at = 0; at < 48000 * 4; at += 128) {
    synth.player_render(128);
    for (let n = 0; n < 128; n += 1) {
      most = Math.max(most, Math.abs(left[n] - both[0][at + n]), Math.abs(right[n] - both[1][at + n]));
      peak = Math.max(peak, Math.abs(left[n]));
    }
  }
  return { percentOfRealTime: share, largestDifference: most, peak };
})()`);
console.log("4 notes of pad dark evolving through the worklet, with the browser's fast code not yet made:", worklet);

// A picture drawn whole, and one knob while it is turned.
const pictures = await page.evaluate(`(async () => {
  const module = await WebAssembly.compileStreaming(fetch("${WASM}"));
  const results = {};
  for (const [width, height] of [[960, 640], [1920, 1280], [2880, 1920]]) {
    const synth = new WebAssembly.Instance(module).exports;
    synth.page_new();
    const whole = [];
    for (let n = 0; n < 24; n += 1) {
      synth.page_resize(width - 12 * (n % 2), height - 8 * (n % 2), false, 1);
      const start = performance.now();
      synth.page_update(n);
      whole.push(performance.now() - start);
    }
    synth.page_resize(width, height, false, 1);
    synth.page_update(30);
    const scale = width / 960;
    synth.page_pointer_moved(338 * scale, 372 * scale, 0);
    synth.page_button_pressed(true, 0, 1000);
    const turned = [];
    for (let n = 1; n < 60; n += 1) {
      synth.page_pointer_moved(338 * scale, (372 - n) * scale, 0);
      const start = performance.now();
      synth.page_update(1000 + n);
      turned.push(performance.now() - start);
    }
    const middle = (times) => Number(times.sort((a, b) => a - b)[times.length >> 1].toFixed(1));
    results[width + " wide"] = { whole: middle(whole), turningAKnob: middle(turned) };
  }
  return results;
})()`);
console.log("ms to draw:", pictures);

const upright = await page.evaluate(`(async () => {
  const module = await WebAssembly.compileStreaming(fetch("${WASM}"));
  const synth = new WebAssembly.Instance(module).exports;
  synth.page_new();
  const middle = (times) => Number(times.sort((a, b) => a - b)[times.length >> 1].toFixed(1));
  const results = {};
  for (const density of [2, 3]) {
    const [width, height] = [390 * density, 700 * density];
    synth.page_resize(width, height, true, density);
    synth.page_update(0);
    const took = (act) => {
      act();
      const start = performance.now();
      synth.page_update(performance.now());
      return performance.now() - start;
    };
    const [pages, turned, keys] = [[], [], []];
    for (let n = 0; n < 20; n += 1) {
      pages.push(took(() => {
        synth.page_finger_down(1, (n % 2 ? 115 : 300) * density, 75 * density, 1000 * n);
        synth.page_finger_up(1, true, 1000 * n);
      }));
    }
    synth.page_finger_down(1, 65 * density, 340 * density, 50000);
    for (let n = 9; n < 60; n += 1) turned.push(took(() => synth.page_finger_moved(1, 65 * density, (340 - n) * density)));
    synth.page_finger_up(1, true, 50000);
    for (let n = 0; n < 40; n += 1) {
      keys.push(took(() => (n % 2 ? synth.page_finger_up(1, true, 0)
        : synth.page_finger_down(1, 20 * density, 690 * density, 60000 + 1000 * n))));
    }
    results["upright, " + density + " pixels for one"] = { page: middle(pages), turningAKnob: middle(turned), key: middle(keys) };
  }
  return results;
})()`);
console.log("ms to draw:", upright);
await page.close();
process.exit(0);
