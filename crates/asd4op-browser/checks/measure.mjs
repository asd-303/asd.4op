// Measures the page in chromium, or in firefox with BROWSER_TO_CHECK=firefox: its size, how fast it starts, and what notes and pictures cost.
//
//   node checks/measure.mjs ADDRESS FOLDER_OF_THE_PAGE

import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { brotliCompressSync, gzipSync } from "node:zlib";
import { inBrowser } from "./synth.mjs";

const { openPage } = await import(`./${process.env.BROWSER_TO_CHECK ?? "chromium"}.mjs`);

const [address, folder] = process.argv.slice(2);

const total = { raw: 0, gzip: 0, brotli: 0 };
for (const name of readdirSync(folder)) {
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
  window.meter = new AnalyserNode(asd4op.audio, { fftSize: 32768 });
  asd4op.engine.connect(meter);
  window.firstSound = new Promise((heard) => {
    addEventListener("pointerdown", () => {
      const start = performance.now();
      const wave = new Float32Array(32768);
      const look = () => {
        meter.getFloatTimeDomainData(wave);
        const first = wave.findIndex((sample) => Math.abs(sample) > 1e-5);
        if (first < 0) return setTimeout(look, 1);
        heard(performance.now() - start - ((32768 - first) / asd4op.audio.sampleRate) * 1000);
      };
      look();
    }, { capture: true, once: true });
  });
  1;
`);
const [x, y] = await page.evaluate(
  "(() => { const r = asd4op.canvas.getBoundingClientRect(); return [r.left + r.width * 610 / 960, r.top + r.width * 610 / 960]; })()",
);
await page.mouse("mouseMoved", x, y);
await page.press(x, y);
console.log("ms from the first click, on a key of the screen, to its sound leaving the engine:",
  Math.round(await page.evaluate("firstSound")));
await page.release(x, y);
await page.evaluate("asd4op.audio.suspend()");

const UNISON_VOICES = 238;
const sounds = [
  { name: "new sound", preset: -1 },
  { name: "new sound, unison 8", preset: -1, values: { [UNISON_VOICES]: 8 } },
  { name: "keys electric piano", preset: 28 },
  { name: "pad dark evolving", preset: 46 },
  { name: "pad dark evolving, unison 8", preset: 46, values: { [UNISON_VOICES]: 8 } },
];
const speeds = await page.evaluate(`(async () => {
  ${inBrowser}
  const module = await WebAssembly.compileStreaming(fetch("asd4op.wasm"));
  // Until the browser has made its fast code.
  measureSpeed(module, [{ preset: 0 }, { preset: 28 }, { preset: 46 }], [4]);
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
  const module = await WebAssembly.compileStreaming(fetch("asd4op.wasm"));
  const play = newSynth(module, 48000);
  for (let n = 0; n <= 46; n += 1) play.nextPreset();
  const { synth, floats } = play;
  const offline = new OfflineAudioContext(2, 48000 * 4, 48000);
  await offline.audioWorklet.addModule("audio.js");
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
  const module = await WebAssembly.compileStreaming(fetch("asd4op.wasm"));
  const results = {};
  for (const [width, height] of [[960, 640], [1920, 1280], [2880, 1920]]) {
    const synth = new WebAssembly.Instance(module).exports;
    synth.page_new();
    const whole = [];
    for (let n = 0; n < 24; n += 1) {
      synth.page_resize(width - 12 * (n % 2), height - 8 * (n % 2));
      const start = performance.now();
      synth.page_update(n);
      whole.push(performance.now() - start);
    }
    synth.page_resize(width, height);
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
await page.close();
