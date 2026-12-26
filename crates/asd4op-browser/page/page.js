// The page's thread: draws the screen, passes on what the user does, and tells the engine in the audio
// worklet what has changed.

import { TypedNotes, connectMidi } from "./notes.js";

const canvas = document.getElementById("screen");
const room = document.getElementById("room");
const sound = document.getElementById("sound");
const octave = document.getElementById("octave");
const midi = document.getElementById("midi");
const picture = canvas.getContext("2d", { alpha: false });
const isMac = /mac|iphone|ipad/i.test(navigator.platform);

function say(text, kind = "") {
  sound.textContent = text;
  sound.className = kind;
}

function fail(error) {
  say(`This did not work: ${error?.message ?? error}`, "failed");
}
addEventListener("error", ({ error, message }) => fail(error ?? message));
addEventListener("unhandledrejection", ({ reason }) => fail(reason));

const module = await WebAssembly.compileStreaming(fetch("asd4op.wasm"));
const synth = new WebAssembly.Instance(module).exports;
synth.page_new();
const floats = (place, length) => new Float32Array(synth.memory.buffer, place, length);

// ---- The engine

const audio = new AudioContext({ latencyHint: "interactive" });
let engine;
// The user has done what a browser demands before it lets a page sound. What is played before that is
// forgotten, or all of it would sound at once.
let allowed = audio.state === "running";

// Sends the engine whatever is new since the last call.
function tell() {
  // The length first: asking for it writes down what was played on the screen.
  const length = synth.page_played_len();
  const played = floats(synth.page_played(), length).slice();
  if (!engine) {
    if (!allowed) synth.page_forget_played();
    return;
  }
  synth.page_forget_played();
  const message = { rules: synth.page_collect_values(), waves: [], played: allowed ? played : [] };
  const moved = [];
  const own = (numbers) => {
    moved.push(numbers.buffer);
    return numbers;
  };
  if (message.rules >= 0) {
    message.values = own(floats(synth.page_values(), synth.page_values_len()).slice());
  }
  for (let operator; (operator = synth.page_collect_tables()) >= 0;) {
    const tables = own(floats(synth.page_tables(), synth.page_tables_len()).slice());
    message.waves.push({ operator, tables });
  }
  if (message.values || message.waves.length || message.played.length) {
    engine.port.postMessage(message, moved);
  }
}

function newEngine(wasm) {
  return new AudioWorkletNode(audio, "asd4op", {
    numberOfInputs: 0,
    outputChannelCount: [2],
    processorOptions: { wasm },
  });
}

async function startEngine() {
  await audio.audioWorklet.addModule("audio.js");
  let node;
  try {
    node = newEngine(module);
  } catch {
    // A browser that cannot pass on what it has compiled.
    node = newEngine(await (await fetch("asd4op.wasm")).arrayBuffer());
  }
  node.onprocessorerror = () => fail("the engine has stopped");
  await new Promise((ready) => (node.port.onmessage = ready));
  node.port.onmessage = null;
  node.connect(audio.destination);
  engine = node;
  tell();
}

function showSound() {
  if (audio.state === "running") {
    const delay = 1000 * (audio.baseLatency + (audio.outputLatency || 0));
    say(`sound on, ${audio.sampleRate / 1000} kHz, delay about ${delay.toFixed(0)} ms`);
  } else {
    say("No sound yet: browsers wait for a click. Click here or on the synth, or press a key.", "off");
  }
}

function allowSound() {
  allowed = true;
  if (audio.state !== "running") audio.resume();
}
audio.onstatechange = () => {
  // A phone may take the sound away, for a call.
  allowed = audio.state === "running";
  showSound();
  // The delay to the speakers is known a little later.
  if (allowed) setTimeout(showSound, 1000);
};
// A press counts for browsers with its end only on a touch screen.
for (const event of ["pointerdown", "pointerup", "keydown"]) {
  addEventListener(event, allowSound, { capture: true });
}

// ---- The screen

let keyboard = true;
let fittedScale;
let image;

// The largest that fits, in the plugin's own steps, so that a pixel of the picture is one of the
// display.
function fitCanvas() {
  const scale = devicePixelRatio;
  fittedScale = scale;
  const { clientWidth, clientHeight } = room;
  const rows = keyboard ? 8 : 7;
  const fitting = Math.floor(Math.min((clientWidth * scale) / 12, (clientHeight * scale) / rows));
  const steps = Math.min(Math.max(fitting, 20), 320);
  const [width, height] = [12 * steps, rows * steps];
  if (canvas.width !== width || canvas.height !== height) {
    canvas.width = width;
    canvas.height = height;
    synth.page_resize(width, height);
    image = undefined;
  }
  canvas.style.width = `${width / scale}px`;
  canvas.style.height = `${height / scale}px`;
  const left = Math.max(0, Math.round((clientWidth * scale - width) / 2));
  canvas.style.marginLeft = `${left / scale}px`;
}

function paint() {
  const count = synth.page_update(performance.now());
  const asked = synth.page_asked_keyboard();
  if (asked >= 0) {
    keyboard = asked === 1;
    fitCanvas();
    return paint();
  }
  if (count === 0) return;
  const { buffer } = synth.memory;
  if (image?.data.buffer !== buffer) {
    const { width, height } = canvas;
    const pixels = new Uint8ClampedArray(buffer, synth.page_pixels(), 4 * width * height);
    image = new ImageData(pixels, width, height);
  }
  const areas = new Uint32Array(buffer, synth.page_areas(), 4 * count);
  for (let at = 0; at < areas.length; at += 4) {
    picture.putImageData(image, 0, 0, ...areas.subarray(at, at + 4));
  }
}

function everyFrame() {
  // Zoomed, or on another display. Not every browser has an event for it.
  if (devicePixelRatio !== fittedScale) fitCanvas();
  paint();
  tell();
  requestAnimationFrame(everyFrame);
}

// ---- What the user does

const held = (event) =>
  (event.shiftKey ? 1 : 0) | (event.altKey ? 2 : 0) | ((isMac ? event.metaKey : event.ctrlKey) ? 4 : 0);

function movePointer(event) {
  const { left, top } = canvas.getBoundingClientRect();
  const scale = canvas.width / canvas.clientWidth;
  synth.page_pointer_moved((event.clientX - left) * scale, (event.clientY - top) * scale, held(event));
}

canvas.addEventListener("pointermove", (event) => {
  if (!event.isPrimary) return;
  movePointer(event);
  tell();
});
canvas.addEventListener("pointerdown", (event) => {
  if (!event.isPrimary) return;
  canvas.setPointerCapture(event.pointerId);
  movePointer(event);
  synth.page_button_pressed(event.button === 0, held(event), performance.now());
  tell();
  const length = synth.page_address_to_open();
  if (length > 0) {
    const address = new Uint8Array(synth.memory.buffer, synth.page_text(), length);
    open(new TextDecoder().decode(address), "_blank", "noopener");
  }
});
for (const end of ["pointerup", "pointercancel"]) {
  canvas.addEventListener(end, (event) => {
    if (!event.isPrimary) return;
    synth.page_button_released(event.button <= 0);
    tell();
  });
}
canvas.addEventListener("pointerleave", () => synth.page_pointer_left());
canvas.addEventListener("contextmenu", (event) => event.preventDefault());
canvas.addEventListener("wheel", (event) => {
  event.preventDefault();
  // 120 is a notch in every browser. A Mac turns the wheel sideways while Shift is held.
  const way = event.wheelDeltaY || (event.shiftKey ? event.wheelDeltaX : 0);
  if (!way) return;
  movePointer(event);
  synth.page_scrolled(way / 120, held(event), performance.now());
  tell();
}, { passive: false });

const NAMED = ["Enter", "Escape", "Tab", "Backspace", "Delete", "ArrowLeft", "ArrowRight"];

// Returns whether the screen had a use for the key.
function pressKeyOnScreen(event) {
  if ([...event.key].length === 1) {
    const text = new Uint8Array(synth.memory.buffer, synth.page_text(), synth.page_text_room());
    const { written } = new TextEncoder().encodeInto(event.key, text);
    return synth.page_key_pressed(0, written, held(event));
  }
  // One more than the last of them is any other key.
  const place = NAMED.indexOf(event.key);
  return synth.page_key_pressed(place < 0 ? 1 + NAMED.length : 1 + place, 0, held(event));
}

const notes = new TypedNotes(synth);
octave.textContent = notes.name;

addEventListener("keydown", (event) => {
  if (event.isComposing) return;
  const isShortcut = event.ctrlKey || event.altKey || event.metaKey;
  // A Mac does not tell of keys that are let go of while Command is held.
  if (event.metaKey) notes.releaseAll();
  if (pressKeyOnScreen(event) || (!isShortcut && !synth.page_is_typing() && notes.press(event))) {
    event.preventDefault();
    octave.textContent = notes.name;
  }
  tell();
});
addEventListener("keyup", ({ code }) => {
  notes.release(code);
  tell();
});

function loseFocus() {
  notes.releaseAll();
  synth.page_focus_lost();
  tell();
}
addEventListener("blur", loseFocus);
document.addEventListener("visibilitychange", () => {
  if (document.hidden) loseFocus();
});

if (navigator.requestMIDIAccess) {
  const connect = async () => {
    midi.disabled = true;
    const show = (names) => {
      midi.textContent = names.length ? `MIDI: ${names.join(", ")}` : "MIDI: no keyboard yet";
    };
    try {
      await connectMidi(synth, tell, show);
    } catch {
      midi.textContent = "MIDI is not allowed";
    }
  };
  midi.hidden = false;
  midi.onclick = connect;
}

// ---- Start

new ResizeObserver(fitCanvas).observe(room);
fitCanvas();
paint();
showSound();
await startEngine();
showSound();
requestAnimationFrame(everyFrame);

// For the checks.
window.asd4op = { audio, engine, synth, canvas, readyAt: performance.now() };
