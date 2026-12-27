// Uses the page as a visitor does and says what does not work, in chromium, or in firefox with
// BROWSER_TO_CHECK=firefox.
//
//   node checks/use_page.mjs FOLDER_OF_THE_PAGE [SCREENSHOT.png]

import { readFileSync, writeFileSync } from "node:fs";
import { serve } from "../serve.mjs";

const { openPage } = await import(`./${process.env.BROWSER_TO_CHECK ?? "chromium"}.mjs`);
const [folder, screenshot] = process.argv.slice(2);
// In a folder of its own, as on another site.
const address = `${await serve(folder)}some/folder/`;
const wait = (ms) => new Promise((later) => setTimeout(later, ms));
let failures = 0;
function check(what, isRight, more = "") {
  if (!isRight) failures += 1;
  console.log(`${isRight ? "ok    " : "WRONG "} ${what}${more === "" ? "" : `: ${more}`}`);
}

// A MIDI keyboard that the check plays.
const onLoad = `
  window.midiInput = { type: "input", name: "check", state: "connected" };
  window.midiAccess = { inputs: new Map([["1", midiInput]]) };
  navigator.requestMIDIAccess = async () => midiAccess;
`;
const page = await openPage(address, { width: 960, height: 760, onLoad });
await page.evaluate(`
  window.meter = new AnalyserNode(asd4op.inside.audio, { fftSize: 2048 });
  asd4op.inside.engine.connect(meter);
  window.loudest = () => {
    const wave = new Float32Array(2048);
    meter.getFloatTimeDomainData(wave);
    return Math.max(...wave.map(Math.abs));
  };
  window.values = () => {
    const { wasm: synth } = asd4op.inside;
    return [...new Float32Array(synth.memory.buffer, synth.page_values(), synth.page_values_len())];
  };
  1;
`);
const loudest = () => page.evaluate("loudest()");
const values = () => page.evaluate("values()");
// The places in the table of the values that changed.
const changed = (before, after) => before.flatMap((v, n) => (v === after[n] ? [] : [n]));

// A place on the screen, in its logical pixels, on the page.
async function place(x, y) {
  const [left, top, width] = await page.evaluate(
    "(() => { const r = asd4op.inside.screen.getBoundingClientRect(); return [r.left, r.top, r.width]; })()",
  );
  return [left + (x * width) / 960, top + (y * width) / 960];
}
async function click(x, y, count = 1) {
  const at = await place(x, y);
  await page.mouse("mouseMoved", ...at);
  for (let n = 1; n <= count; n += 1) {
    await page.press(...at);
    await page.release(...at);
  }
  await wait(60);
}
async function type(text) {
  for (const letter of text) {
    const code = /[a-z]/i.test(letter) ? `Key${letter.toUpperCase()}` : "";
    await page.key("keyDown", code, letter);
    await page.key("keyUp", code, letter);
  }
}
async function tap(key) {
  await page.key("keyDown", key, key);
  await page.key("keyUp", key, key);
  await wait(60);
}
const { resize } = page;

const KEYBOARD_BUTTON = [823, 31];
const PRESET_NAME = [394, 31];
const SEARCH = [793, 88];
const FIRST_FOUND = [345, 140];
const ATTACK = [338, 372];
const ATTACK_TEXT = [338, 412];
const MIDDLE_C = [610, 610];

// A sound device may take its time.
async function audioIs(state) {
  for (let n = 0; n < 50; n += 1) {
    if ((await page.evaluate("asd4op.inside.audio.state")) === state) return true;
    await wait(100);
  }
  return false;
}

// ---- Sound only after a click, and nothing played before it

check("silent before a click", (await page.evaluate("asd4op.inside.audio.state")) === "suspended");
const said = () => page.evaluate("[asd4op.inside.news, asd4op.inside.sound].map((part) => part.innerText).join('')");
check("and says so", /^Click .* to turn the sound on\.$/.test(await said()), await said());
const isOverKeys = await page.evaluate(`(() => {
  const [screen, sound] = [asd4op.inside.screen, asd4op.inside.sound].map((part) => part.getBoundingClientRect());
  // The keys are the lowest eighth.
  return sound.top >= screen.bottom - screen.height / 8 && sound.bottom <= screen.bottom;
})()`);
check("over the keys and nothing else", isOverKeys);
const fonts = await page.evaluate(`(() => {
  const { root, tempo, midi, sound } = asd4op.inside;
  const isLoaded = [...document.fonts].some((font) => /asd\\.4op/.test(font.family) && font.status === "loaded");
  return [isLoaded, ...[root, tempo, midi, sound].map((part) => /^"?asd\\.4op/.test(getComputedStyle(part).fontFamily))];
})()`);
check("in the font of the screen, as all of its text", fonts.every(Boolean), fonts.join());

// ---- The picture

async function comparePicture(name) {
  const file = new URL(`../../asd4op-ui/tests/reference/${name}.png`, import.meta.url);
  const png = readFileSync(file).toString("base64");
  return page.evaluate(`(async () => {
    const bytes = Uint8Array.from(atob("${png}"), (letter) => letter.charCodeAt(0));
    const options = { colorSpaceConversion: "none" };
    const image = await createImageBitmap(new Blob([bytes], { type: "image/png" }), options);
    const other = new OffscreenCanvas(image.width, image.height).getContext("2d");
    other.drawImage(image, 0, 0);
    const { screen: canvas } = asd4op.inside;
    if (canvas.width !== image.width || canvas.height !== image.height) {
      return "the canvas is " + canvas.width + " by " + canvas.height;
    }
    const [a, b] = [canvas.getContext("2d"), other]
      .map((context) => context.getImageData(0, 0, image.width, image.height).data);
    let [differ, most] = [0, 0];
    for (let at = 0; at < a.length; at += 4) {
      const far = Math.max(...[0, 1, 2].map((n) => Math.abs(a[at + n] - b[at + n])));
      if (far > 0) differ += 1;
      most = Math.max(most, far);
    }
    return { differ, most, of: a.length / 4 };
  })()`);
}

await click(...KEYBOARD_BUTTON);
await page.mouse("mouseMoved", 480, 755);
for (const [scale, name] of [[1, "100"], [1.5, "150"], [2, "200"]]) {
  await resize(960, 700, scale);
  await wait(300);
  const result = await comparePicture(`new-sound-${name}`);
  check(`the plugin's reference picture at ${name} %`, result.most <= 8, JSON.stringify(result));
}
await resize(1280, 860, 1);
await wait(300);
await click(...KEYBOARD_BUTTON);
await wait(300);
const shape = await page.evaluate("asd4op.inside.screen.width / asd4op.inside.screen.height");
check("the keyboard is shown again", shape === 1.5);

// ---- Pointer, wheel and typing

let before = await values();
let at = await place(...ATTACK);
await page.mouse("mouseMoved", ...at);
await page.press(...at);
for (let n = 1; n <= 10; n += 1) {
  await page.mouse("mouseMoved", at[0], at[1] - 5 * n, { button: "left", buttons: 1 });
}
await page.release(at[0], at[1] - 50);
await wait(60);
let after = await values();
const attack = changed(before, after);
check("a drag turns one knob", attack.length === 1, `${before[attack[0]]} to ${after[attack[0]]}`);
await wait(500);
await click(...ATTACK, 2);
check("a double click puts it back", changed(before, await values()).length === 0);
at = await place(...ATTACK);
await page.mouse("mouseWheel", ...at, { deltaX: 0, deltaY: -120 });
await wait(700);
after = await values();
check("the wheel turns it", changed(before, after).join() === attack.join(), after[attack[0]]);
await wait(500);
await click(...ATTACK_TEXT, 2);
const isTyping = await page.evaluate("Boolean(asd4op.inside.wasm.page_is_typing())");
check("a double click on the number opens its field", isTyping);
before = await values();
await type("250");
await tap("Enter");
after = await values();
check("a typed number is taken", changed(before, after).join() === attack.join(), after[attack[0]]);
check("typing plays no notes", (await loudest()) === 0);

// ---- Notes

const room = await page.evaluate("asd4op.inside.news.offsetHeight + asd4op.inside.sound.offsetHeight");
check("nothing is said while all is well", (await said()) === "" && room === 0, await said());
await page.key("keyDown", "KeyQ", "q");
await wait(500);
check("a key of the computer sounds", (await loudest()) > 0.01, await loudest());
await page.evaluate("window.dispatchEvent(new Event('blur'))");
await wait(1500);
check("and stops when the window loses the focus", (await loudest()) < 1e-4, await loudest());
await page.key("keyUp", "KeyQ", "q");

at = await place(...MIDDLE_C);
await page.mouse("mouseMoved", ...at);
await page.press(...at);
await wait(400);
check("a key on the screen sounds", (await loudest()) > 0.01, await loudest());
await page.release(...at);
await wait(1500);
check("and stops", (await loudest()) < 1e-4, await loudest());

// With the right button down as well, a browser has no event of its own for the left one.
await page.press(...at);
await page.press(...at, 2);
await wait(400);
check("a key sounds with both buttons down", (await loudest()) > 0.01, await loudest());
await page.release(...at);
await wait(1500);
check("and stops with the left one", (await loudest()) < 1e-4, await loudest());
await page.release(...at, 2);
await page.press(...at);
await page.press(...at, 2);
await page.release(...at, 2);
await wait(400);
check("the right one alone does not stop it", (await loudest()) > 0.01, await loudest());
await page.release(...at);
await wait(1500);
check("but the left one after it does", (await loudest()) < 1e-4, await loudest());
at = await place(...ATTACK);
await page.mouse("mouseMoved", ...at);
await page.press(...at);
await page.press(...at, 2);
await page.release(...at);
await page.release(...at, 2);
await wait(60);
before = await values();
for (let n = 1; n <= 10; n += 1) await page.mouse("mouseMoved", at[0], at[1] - 5 * n);
await wait(60);
check("a knob does not follow the pointer after both", changed(before, await values()).length === 0);

await page.evaluate("asd4op.inside.midi.click()");
await wait(100);
const midi = (...message) =>
  page.evaluate(`midiInput.onmidimessage({ data: new Uint8Array([${message}]) })`);
await midi(0x90, 64, 100);
await midi(0xe0, 0, 96);
await wait(400);
check("a MIDI key sounds", (await loudest()) > 0.01, await loudest());
await page.evaluate(`
  midiInput.state = "disconnected";
  midiAccess.onstatechange({ port: midiInput });
`);
await wait(1500);
check("and stops when the keyboard is unplugged", (await loudest()) < 1e-4, await loudest());

// ---- Presets

before = await values();
await click(...PRESET_NAME);
await wait(200);
await click(...SEARCH);
await type("violins");
await wait(100);
await click(...FIRST_FOUND);
await wait(200);
check("a preset is found by typing and taken", changed(before, await values()).length > 5);
await page.key("keyDown", "KeyQ", "q");
await page.key("keyDown", "KeyR", "r");
await wait(1000);
check("and sounds", (await loudest()) > 0.01, await loudest());
if (screenshot) {
  await page.mouse("mouseMoved", 640, 850);
  await wait(200);
  writeFileSync(screenshot, await page.screenshot());
}
await page.key("keyUp", "KeyQ", "q");
await page.key("keyUp", "KeyR", "r");

// ---- A tab that nobody sees

const hide = (hidden) => page.evaluate(`
  Object.defineProperty(document, "hidden", { value: ${hidden}, configurable: true });
  document.dispatchEvent(new Event("visibilitychange"));
`);
await page.key("keyDown", "KeyQ", "q");
await wait(100);
await hide(true);
await wait(300);
check("a hidden tab is silent", await audioIs("suspended"));
await hide(false);
await wait(300);
check("and has its sound back later", await audioIs("running"));
await wait(300);
check("without the key held before", (await loudest()) < 1e-4, await loudest());
await page.key("keyUp", "KeyQ", "q");

// But for the one about how the pictures were compared here.
// Nor about the sign of the page, which it has none of, nor that sound waits for a click.
const known = ["willReadFrequently", "404 (Not Found)", "AudioContext was not allowed to start"];
const log = page.log.filter((line) => !known.some((part) => line.includes(part)));
check("no messages in the console", log.length === 0, log.join(" / "));

// ---- Another synth in the page, that does not start or is stopped

await page.evaluate(`(async () => {
  const { entry } = await (await fetch("files.json")).json();
  const { start } = await import(new URL(entry, location.href));
  const [Context, Node] = [AudioContext, AudioWorkletNode];
  // What becomes of a start: how it ended, what the page says, and the state of its sound.
  window.tryStart = async (during, AnyNode = Node) => {
    const element = document.body.appendChild(document.createElement("div"));
    let audio;
    window.AudioContext = function (...options) { return (audio = new Context(...options)); };
    window.AudioWorkletNode = AnyNode;
    const started = start(element).then(() => "resolved", (error) => "rejected: " + error.message);
    const host = element.firstChild;
    during(element);
    const late = new Promise((later) => setTimeout(() => later("nothing in 10 s"), 10000));
    const ended = await Promise.race([started, late]);
    [window.AudioContext, window.AudioWorkletNode] = [Context, Node];
    await new Promise((later) => setTimeout(later, 100));
    const said = host.shadowRoot.getElementById("news").textContent;
    element.remove();
    return [ended, said, audio.state];
  };
  // As if the worklet could not make the engine.
  window.BrokenNode = function (context, name, options) {
    return new Node(context, name, { ...options, processorOptions: { wasm: new Uint8Array([1, 2, 3]) } });
  };
  window.startAndStop = async () => {
    const element = document.body.appendChild(document.createElement("div"));
    const synth = await start(element);
    window.stopped = new WeakRef(synth.inside.wasm);
    synth.stop();
    element.remove();
  };
})()`);
const broken = await page.evaluate("tryStart(() => {}, BrokenNode)");
check("a start without an engine fails", broken[0].startsWith("rejected: "), broken[0]);
check("and says so on the page", broken[1].startsWith("This did not work: "), broken[1]);
check("and closes its sound", broken[2] === "closed", broken[2]);
const removed = await page.evaluate("tryStart((element) => element.replaceChildren())");
check("a start whose element is emptied fails", removed[0].startsWith("rejected: "), removed[0]);
check("and closes its sound, too", removed[2] === "closed", removed[2]);
if (page.collectGarbage) {
  await page.evaluate("startAndStop()");
  // A timer of the page runs for two seconds after the start.
  await wait(2500);
  await page.collectGarbage();
  check("nothing is left of a stopped synth", await page.evaluate("stopped.deref() === undefined"));
}
await page.close();
process.exit(failures ? 1 : 0);
