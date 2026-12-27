// Uses the page with fingers on a phone, and as a part of a longer page, in chromium, or in firefox with
// BROWSER_TO_CHECK=firefox.
//
//   node checks/use_phone.mjs FOLDER_OF_THE_PAGE [FOLDER_FOR_SCREENSHOTS]

import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { serve } from "../serve.mjs";

const isFirefox = process.env.BROWSER_TO_CHECK === "firefox";
const { openPage } = await import(isFirefox ? "./firefox.mjs" : "./chromium.mjs");
const [folder, screenshots] = process.argv.slice(2);
const address = `${await serve(folder)}?preset=strings+violins`;
const wait = (ms) => new Promise((later) => setTimeout(later, ms));
let failures = 0;
function check(what, isRight, more = "") {
  if (!isRight) failures += 1;
  console.log(`${isRight ? "ok    " : "WRONG "} ${what}${more === "" ? "" : `: ${more}`}`);
}

let page = await openPage(address, { width: 390, height: 844, scale: 2, phone: true });
const evaluate = (what) => page.evaluate(what);
async function keep(name) {
  await wait(200);
  if (screenshots) writeFileSync(join(screenshots, `${name}.png`), await page.screenshot());
}
async function tap(x, y) {
  await page.finger("Start", 1, x, y);
  await page.finger("End", 1);
  await wait(80);
}
async function drag(from, to) {
  await page.finger("Start", 1, ...from);
  for (let n = 1; n <= 10; n += 1) {
    await page.finger("Move", 1, from[0] + ((to[0] - from[0]) * n) / 10, from[1] + ((to[1] - from[1]) * n) / 10);
    await wait(16);
  }
  await page.finger("End", 1);
  await wait(300);
}
// A sound device may take its time.
async function audioIs(state) {
  for (let n = 0; n < 50; n += 1) {
    if ((await page.evaluate("asd4op.inside.audio.state")) === state) return true;
    await wait(100);
  }
  return false;
}
const values = () => evaluate(`(() => {
  const { wasm } = asd4op.inside;
  return [...new Float32Array(wasm.memory.buffer, wasm.page_values(), wasm.page_values_len())];
})()`);
const changed = (before, after) => before.flatMap((value, n) => (value === after[n] ? [] : [n]));
// The colour of the screen at a point of the page.
const colour = (x, y) => evaluate(`(() => {
  const { screen } = asd4op.inside;
  const { left, top } = screen.getBoundingClientRect();
  const at = [${x} - left, ${y} - top].map((way) => way * screen.width / screen.clientWidth);
  return [...screen.getContext("2d").getImageData(...at, 1, 1).data].slice(0, 3).join();
})()`);
const LIME = "191,255,0";
const isTyping = () => evaluate("Boolean(asd4op.inside.wasm.page_is_typing())");
const hasField = () => evaluate("asd4op.inside.root.getRootNode().activeElement === asd4op.inside.typed");
const scrolled = () => evaluate("Math.round(scrollY)");

const KEYS = [20, 98, 176].map((x) => [x, 685]);
const [ATTACK, ATTACK_NUMBER] = [[48, 336], [48, 374]];
const [PLOT, PRESET_NAME, SEARCH] = [[200, 200], [137, 22], [200, 160]];

// ---- Upright, as a part of a longer page

const [width, across, tallest] = await evaluate(
  "[asd4op.inside.screen.clientWidth, document.documentElement.scrollWidth, asd4op.inside.screen.clientHeight]",
);
check("it is as wide as the phone and no wider", width === 390 && across === 390, `${width} by ${tallest}`);
const bar = await evaluate("asd4op.inside.sound.getBoundingClientRect().top");
check("the line about the sound is over the keys", bar > 600 && bar < tallest, bar);
await keep("upright-before-a-tap");
await evaluate("document.body.style.paddingBottom = '1200px'; 1");
await tap(...KEYS[0]);
await wait(300);
check("a tap turns the sound on", await audioIs("running"));
await keep("upright");

for (const [n, at] of KEYS.entries()) await page.finger("Start", n + 1, ...at);
await wait(300);
const held = await Promise.all(KEYS.map((at) => colour(at[0], at[1] - 10)));
check("three fingers hold three keys", held.every((own) => own === LIME), held.join(" "));
await keep("upright-with-keys-held");
await page.finger("End", 2);
if (isFirefox) {
  // The other one only lets go of all at once.
  await wait(200);
  const left = await Promise.all(KEYS.map((at) => colour(at[0], at[1] - 10)));
  check("and let go of one", left[0] === LIME && left[1] !== LIME && left[2] === LIME, left.join(" "));
}
await page.finger("End", 1);
await page.finger("End", 3);

let before = await values();
await drag(ATTACK, [ATTACK[0], ATTACK[1] - 90]);
let after = await values();
check("a finger turns a knob", changed(before, after).length === 1);
check("and the page stays", (await scrolled()) === 0, await scrolled());
await drag(KEYS[0], [KEYS[2][0], KEYS[2][1] - 80]);
check("nor does it move from the keys", (await scrolled()) === 0, await scrolled());
if (!isFirefox) {
  // Fingers from outside do not scroll firefox.
  before = await values();
  await drag(PLOT, [PLOT[0], PLOT[1] - 150]);
  check("from the plot the page moves", (await scrolled()) > 50, await scrolled());
  check("which changes nothing in the sound", changed(before, await values()).length === 0);
}
await evaluate("scrollTo(0, 0); 1");
await wait(100);

// ---- Typing

before = await values();
await tap(...ATTACK_NUMBER);
await tap(ATTACK_NUMBER[0] + 9, ATTACK_NUMBER[1] - 5);
check("two taps on a number open its field", await isTyping());
check("and the phone's keyboard, by a field at that place", await hasField());
const field = await evaluate(`(() => {
  const { top, height } = asd4op.inside.typed.getBoundingClientRect();
  return Math.abs(top + height / 2 - ${ATTACK_NUMBER[1]});
})()`);
check("which the browser keeps in sight", field < 12, `${field} beside`);
// Firefox has only keys.
const write = page.write ?? (async (text) => {
  for (const letter of text) {
    await page.key("keyDown", "", letter);
    await page.key("keyUp", "", letter);
  }
});
await write("250");
await keep("upright-with-a-value-typed");
await page.key("keyDown", "Enter", "Enter");
await page.key("keyUp", "Enter", "Enter");
await wait(100);
check("a typed value is taken", changed(before, await values()).length === 1);
check("and the keyboard goes", !(await hasField()));

before = await values();
await tap(...PRESET_NAME);
await tap(...SEARCH);
check("a tap on the search brings the keyboard", await isTyping());
check("by a field, too", await hasField());
await write("glassyx");
await page.key("keyDown", "Backspace", "Backspace");
await page.key("keyUp", "Backspace", "Backspace");
await keep("upright-search");
await tap(90, 230);
check("a preset is found and taken", changed(before, await values()).length > 5);
check("without the keyboard", !(await hasField()));

// ---- Lying

await page.resize(844, 390, 2);
await wait(300);
const [wide, high] = await evaluate("[asd4op.inside.screen.clientWidth, asd4op.inside.screen.clientHeight]");
check("lying it shows the whole screen", Math.abs(wide / high - 1.5) < 0.01 && high > 380 && high <= 390, `${wide} by ${high}`);
await evaluate("document.body.style.paddingBottom = '0'; 1");
await keep("lying");
for (const [name, ...size] of [["wide-1440", 1440, 900, 1], ["wide-768", 768, 1024, 1]]) {
  await page.resize(...size);
  await keep(name);
}

// ---- Started by a tap, as a site does it

const own = page;
const tapped = `${await serve(folder, 0, (name, content) => {
  if (!name.startsWith("index.") || !name.endsWith(".js")) return content;
  return `${content.toString().split("\n")[0]}
    const element = document.getElementById("synth");
    element.innerHTML = "<button>play</button>";
    Object.assign(element.firstChild.style, { width: "390px", height: "200px" });
    window.said = [];
    element.firstChild.onclick = async () => {
      window.wasActive = navigator.userActivation?.hasBeenActive;
      window.asd4op = await start(element);
      const { sound } = asd4op.inside;
      const note = () => said.push(sound.textContent);
      note();
      new MutationObserver(note).observe(sound, { childList: true });
    };`;
})}`;
page = await openPage(tapped, { width: 390, height: 844, scale: 2, phone: true, waits: false });
await wait(500);
await tap(200, 100);
for (let n = 0; n < 100 && !(await page.evaluate("Boolean(window.asd4op)")); n += 1) await wait(50);
await wait(2500);
const [state, wasActive] = await page.evaluate("[asd4op.inside.audio.state, String(window.wasActive)]");
check("a tap that starts the synth counts as one", wasActive !== "false", wasActive);
if (isFirefox && process.env.FIREFOX_SOUND !== "pulse") {
  // Its sound often does not start at all with the device that takes sound as fast as it comes.
  console.log("       left out without FIREFOX_SOUND=pulse: whether that turns the sound on");
} else {
  check("it turns the sound on", state === "running", state);
  const asked = await page.evaluate("said.join('')");
  check("and no other is asked for", asked === "", asked);
}
await keep("started-by-a-tap");
await page.close();
page = own;

// ---- The end

await evaluate("window.ended = asd4op.inside.audio; document.getElementById('synth').replaceChildren(); 1");
await wait(300);
check("the sound ends with the element", (await evaluate("ended.state")) === "closed");
const log = page.log.filter((line) => !line.includes("404 (Not Found)") && !line.includes("AudioContext was not") && !line.includes("willReadFrequently"));
check("no messages in the console", log.length === 0, log.join(" / "));
await page.close();

for (const [what, onLoad] of [
  ["an AudioWorklet", "delete window.AudioWorkletNode;"],
  ["SIMD", "WebAssembly.validate = () => false;"],
]) {
  page = await openPage(address, { onLoad, waits: false });
  await wait(500);
  const text = await evaluate("document.getElementById('synth').innerText");
  check(`without ${what} it says so`, /^This browser cannot play asd\.4op[^.]*\.$/.test(text), text);
  await page.close();
}
process.exit(failures ? 1 : 0);
