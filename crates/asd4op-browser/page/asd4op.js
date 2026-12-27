// asd.4op in an element of a page. README.md says how to use it.

import { TypedNotes, connectMidi } from "./notes.js";

// The files beside this one, by whatever address the page has it from.
const WASM = new URL("./asd4op.wasm", import.meta.url);
const WORKLET = new URL("./audio.js", import.meta.url);
const STYLE = new URL("./asd4op.css", import.meta.url);

const TOO_OLD = "This browser cannot play asd.4op: it needs a newer one.";
const PARTS = `
  <p id="news" role="status">loading</p>
  <div id="stage">
    <canvas id="screen" width="0" height="0" role="img" aria-label="The screen of asd.4op"></canvas>
    <p id="sound" role="status"></p>
  </div>
  <input id="typed" type="text" tabindex="-1" aria-label="Value or search" autocomplete="off"
    autocorrect="off" autocapitalize="off" spellcheck="false" enterkeyhint="done">
  <div id="more">
    <span class="keys">Keys: <kbd>Z</kbd> to <kbd>/</kbd> and <kbd>Q</kbd> to <kbd>P</kbd></span>
    <span class="keys"><kbd>↑</kbd> <kbd>↓</kbd> octave, now <kbd>Z</kbd> is <b id="octave"></b></span>
    <label>tempo <input id="tempo" type="number" min="20" max="400" inputmode="numeric"></label>
    <button id="midi" hidden>connect MIDI keyboards</button>
  </div>
  <div id="window"></div>
`;
// Narrower than this, and higher than wide, is a phone that is held upright.
const NARROW = 600;
// Lower than this is one that lies.
const LOW = 500;

// A module with one SIMD instruction, which only a browser that has them takes.
const SIMD = new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0, 1, 5, 1, 96, 0, 1, 123, 3, 2, 1, 0, 10, 10, 1, 8,
  0, 65, 0, 253, 15, 253, 98, 11]);
const canPlay = () => typeof AudioWorkletNode === "function" && WebAssembly.validate(SIMD);

// While it loads, the synth looks this often whether its element is still in the page.
const LOOK_MS = 250;

// So long may a sound device take before the page asks for a tap that is not needed.
const PATIENCE_MS = 2000;

const isMac = /mac|iphone|ipad/i.test(navigator.platform);

// The font of the screen, for the text around it. The module has the file, so nothing more is loaded. It
// is the same for every synth of the page.
let font;
function useFont(wasm) {
  const file = new Uint8Array(wasm.memory.buffer, wasm.page_font(), wasm.page_font_len()).slice();
  font ??= new FontFace("asd.4op", file).load().then(
    (loaded) => document.fonts.add(loaded),
    // Then it is one of the system.
    () => {},
  );
  return font;
}

// Shows the synth in `element` and resolves once it can be played. `preset` is the name of the one it
// opens with, and `tempo` is for sounds that follow a song. In a browser that is too old it writes one
// sentence into the element and resolves to null. It rejects if anything goes wrong, which is written there
// too, or if the element is no longer in the page before the synth is ready.
export async function start(element, { preset, tempo = 120 } = {}) {
  if (!canPlay()) {
    element.textContent = TOO_OLD;
    return null;
  }
  const host = document.createElement("div");
  const synth = new Synth(host, tempo);
  element.replaceChildren(host);
  try {
    await synth.load(preset);
  } catch (error) {
    synth.fail(error);
    throw error;
  }
  return synth.handle;
}

class Synth {
  // Ends everything that listens.
  #end = new AbortController();
  #parts;
  #picture;
  #module;
  #wasm;
  #audio;
  #engine;
  #notes;
  #tempo;
  #keyboard = true;
  #density;
  #image;
  // The user has done what a browser demands before it lets a page sound. What is played before that is
  // forgotten, or all of it would sound at once.
  #allowed = false;
  #sent = "";
  // A tap or a click came before the synth, so the sound needs none, only the time that a device takes.
  #isStarting = Boolean(navigator.userActivation?.hasBeenActive);
  // What the caller of `start` gets.
  handle;

  constructor(host, tempo) {
    this.host = host;
    this.#tempo = tempo;
    const shadow = host.attachShadow({ mode: "open" });
    const style = document.createElement("link");
    style.rel = "stylesheet";
    style.href = STYLE;
    this.styled = new Promise((done) => (style.onload = style.onerror = done));
    const root = document.createElement("div");
    root.id = "root";
    // Keys are for the synth while it was clicked last, and else for the rest of the page.
    root.tabIndex = 0;
    root.innerHTML = PARTS;
    shadow.append(style, root);
    const ids = ["news", "stage", "sound", "screen", "typed", "more", "octave", "tempo", "midi", "window"];
    this.#parts = Object.fromEntries(ids.map((id) => [id, shadow.getElementById(id)]));
    this.#parts.root = root;
    this.#picture = this.#parts.screen.getContext("2d", { alpha: false });

    // On a phone that is set to silent, too, as for any player.
    if (navigator.audioSession) navigator.audioSession.type = "playback";
    // Before anything is waited for: some browsers let it sound only in the very tap that asked for the
    // synth.
    this.#audio = new AudioContext({ latencyHint: "interactive" });
    this.#resume();
  }

  async load(preset) {
    const isGone = () => !this.host.isConnected;
    const error = new DOMException("its element is not in the page", "AbortError");
    let looks;
    // No event tells of it, and what waits for the style sheet or the engine would wait forever.
    const gone = new Promise((_, failed) => {
      looks = setInterval(() => isGone() && failed(error), LOOK_MS);
    });
    try {
      await Promise.race([this.#load(preset), gone]);
    } finally {
      clearInterval(looks);
    }
    if (isGone()) throw error;
  }

  async #load(preset) {
    [this.#module] = await Promise.all([WebAssembly.compileStreaming(fetch(WASM)), this.styled]);
    if (this.#end.signal.aborted) return;
    const wasm = new WebAssembly.Instance(this.#module).exports;
    this.#wasm = wasm;
    wasm.page_new();
    if (preset !== undefined) this.openPreset(preset);
    this.#notes = new TypedNotes(wasm);
    this.#parts.octave.textContent = this.#notes.name;
    await useFont(wasm);
    if (this.#end.signal.aborted) return;
    this.#allowed = this.#audio.state === "running";
    this.#listen();
    this.#say("");
    this.#fit();
    this.#paint();
    this.#showSound();
    const { signal } = this.#end;
    setTimeout(() => {
      this.#isStarting = false;
      if (!signal.aborted) this.#showSound();
    }, PATIENCE_MS);
    await this.#startEngine();
    if (signal.aborted) return;
    this.#everyFrame();
    this.handle = {
      openPreset: (name) => this.openPreset(name),
      focus: () => this.#parts.root.focus({ preventScroll: true }),
      stop: () => this.stop(),
      // For the checks.
      inside: { audio: this.#audio, engine: this.#engine, wasm, ...this.#parts },
      readyAt: performance.now(),
    };
  }

  openPreset(name) {
    const isThere = this.#wasm.page_open_preset(this.#write(name));
    if (!isThere) console.warn(`asd.4op has no preset "${name}"`);
    return isThere;
  }

  // Ends the sound and takes the synth out of the page.
  stop() {
    this.#close();
    this.host.remove();
  }

  #close() {
    if (this.#end.signal.aborted) return;
    this.#end.abort();
    this.#audio.close();
  }

  // ---- What it says

  // Over the synth. Without a text it takes no room.
  #say(text) {
    this.#parts.news.textContent = text;
  }

  fail(error) {
    this.#close();
    this.#parts.sound.textContent = "";
    this.#parts.news.className = "failed";
    this.#say(`This did not work: ${error?.message ?? error}`);
  }

  // Only something to do is worth a word. It stands over the keys, so nothing moves when it goes.
  #showSound() {
    const isWell = this.#isStarting || ["running", "closed"].includes(this.#audio.state);
    const how = matchMedia("(hover: none)").matches ? "Tap once" : "Click or press a key";
    this.#parts.sound.textContent = isWell ? "" : `${how} to turn the sound on.`;
  }

  // ---- The engine

  #floats(place, length) {
    return new Float32Array(this.#wasm.memory.buffer, place, length);
  }

  // Sends the engine whatever is new since the last call.
  #tell() {
    const wasm = this.#wasm;
    // The length first: asking for it writes down what was played on the screen.
    const length = wasm.page_played_len();
    const played = this.#floats(wasm.page_played(), length).slice();
    if (!this.#engine) {
      if (!this.#allowed) wasm.page_forget_played();
      return;
    }
    wasm.page_forget_played();
    const message = { rules: wasm.page_collect_values(), waves: [], played: this.#allowed ? played : [] };
    const moved = [];
    const own = (numbers) => {
      moved.push(numbers.buffer);
      return numbers;
    };
    if (message.rules >= 0) {
      message.values = own(this.#floats(wasm.page_values(), wasm.page_values_len()).slice());
    }
    for (let operator; (operator = wasm.page_collect_tables()) >= 0;) {
      const tables = own(this.#floats(wasm.page_tables(), wasm.page_tables_len()).slice());
      message.waves.push({ operator, tables });
    }
    if (message.values || message.waves.length || message.played.length) {
      this.#engine.port.postMessage(message, moved);
    }
  }

  #newEngine(wasm) {
    return new AudioWorkletNode(this.#audio, "asd4op", {
      numberOfInputs: 0,
      outputChannelCount: [2],
      processorOptions: { wasm },
    });
  }

  async #startEngine() {
    const { signal } = this.#end;
    await this.#audio.audioWorklet.addModule(WORKLET);
    if (signal.aborted) return;
    let node;
    try {
      node = this.#newEngine(this.#module);
    } catch {
      // A browser that cannot pass on what it has compiled.
      const bytes = await (await fetch(WASM)).arrayBuffer();
      if (signal.aborted) return;
      node = this.#newEngine(bytes);
    }
    signal.addEventListener("abort", () => {
      // As long as it is set, browsers keep the node, and the whole synth with it.
      node.onprocessorerror = null;
      node.port.postMessage({ stop: true });
      node.disconnect();
    });
    await new Promise((ready, failed) => {
      node.port.onmessage = ready;
      node.onprocessorerror = () => failed(new Error("the engine cannot start"));
    });
    node.port.onmessage = null;
    if (signal.aborted) return;
    node.onprocessorerror = () => this.fail("the engine has stopped");
    node.connect(this.#audio.destination);
    this.#engine = node;
    node.port.postMessage({ tempo: this.#tempo });
    this.#tell();
  }

  #allowSound() {
    this.#allowed = true;
    if (this.#audio.state !== "running") this.#resume();
  }

  #resume() {
    // It waits until it may, and fails if the synth goes before that.
    this.#audio.resume().catch(() => {});
  }

  // Nobody sees the page any more, or it is there again.
  #comeOrGo() {
    if (document.hidden) {
      this.#loseFocus();
      // All sound off, or its end would be heard on the return.
      this.#wasm.page_midi(0xb0, 120, 0);
      this.#tell();
      this.#audio.suspend();
    } else {
      this.#resume();
    }
  }

  // ---- The screen

  // The largest that fits, in the plugin's own steps, so that a pixel of the picture is one of the
  // display.
  #fit() {
    const { root, screen, news, more, window: whole } = this.#parts;
    const density = devicePixelRatio;
    this.#density = density;
    const width = root.clientWidth;
    if (!width) return;
    // On a phone that lies there is no room to spare: the page can be moved to what stands below.
    const others = whole.offsetHeight < LOW ? [] : [news, more];
    const beside = others.reduce((sum, part) => sum + part.offsetHeight, 0);
    const room = Math.max(whole.offsetHeight - beside, 240);
    const isUpright = width < NARROW && whole.offsetHeight > width;
    const size = [0, 0];
    if (isUpright) {
      const shape = this.#wasm.page_upright_shape();
      size[0] = Math.floor(Math.min(width, whole.offsetHeight / shape) * density);
      size[1] = Math.round(size[0] * shape);
    } else {
      const rows = this.#keyboard ? 8 : 7;
      const fitting = Math.floor(Math.min((width * density) / 12, (room * density) / rows));
      const steps = Math.min(Math.max(fitting, 20), 320);
      size[0] = 12 * steps;
      size[1] = rows * steps;
    }
    if (screen.width !== size[0] || screen.height !== size[1]) {
      [screen.width, screen.height] = size;
      this.#wasm.page_resize(...size, isUpright, density);
      this.#image = undefined;
    }
    screen.style.width = `${size[0] / density}px`;
    screen.style.height = `${size[1] / density}px`;
  }

  #paint() {
    const wasm = this.#wasm;
    const count = wasm.page_update(performance.now());
    const asked = wasm.page_asked_keyboard();
    if (asked >= 0) {
      this.#keyboard = asked === 1;
      this.#fit();
      return this.#paint();
    }
    if (count === 0) return;
    const { buffer } = wasm.memory;
    if (this.#image?.data.buffer !== buffer) {
      const { width, height } = this.#parts.screen;
      const pixels = new Uint8ClampedArray(buffer, wasm.page_pixels(), 4 * width * height);
      this.#image = new ImageData(pixels, width, height);
    }
    const areas = new Uint32Array(buffer, wasm.page_areas(), 4 * count);
    for (let at = 0; at < areas.length; at += 4) {
      this.#picture.putImageData(this.#image, 0, 0, ...areas.subarray(at, at + 4));
    }
  }

  #everyFrame() {
    if (this.#end.signal.aborted) return;
    // The page has thrown the element away.
    if (!this.host.isConnected) return this.stop();
    // Zoomed, or on another display. Not every browser has an event for it.
    if (devicePixelRatio !== this.#density) this.#fit();
    this.#paint();
    this.#tell();
    requestAnimationFrame(() => this.#everyFrame());
  }

  // ---- What the user does

  #listen() {
    const { root, screen, typed, tempo, midi } = this.#parts;
    const { signal } = this.#end;
    const on = (target, names, act, options) => {
      for (const name of names.split(" ")) target.addEventListener(name, act, { ...options, signal });
    };
    // On a touch screen a press counts for browsers with its end only, and for some not before the last
    // event about it.
    on(root, "pointerdown pointerup touchend keydown", () => this.#allowSound(), { capture: true });
    on(this.#audio, "statechange", () => {
      if (this.#audio.state === "closed" || document.hidden) return;
      // A phone may take the sound away, for a call.
      this.#allowed = this.#audio.state === "running";
      this.#showSound();
    });

    on(screen, "pointerdown", (event) => this.#press(event));
    on(screen, "pointermove", (event) => this.#move(event));
    on(screen, "pointerup pointercancel", (event) => this.#release(event));
    on(screen, "pointerleave", ({ pointerType }) => {
      if (pointerType !== "touch") this.#wasm.page_pointer_left();
    });
    // While a finger plays or holds something, no finger moves or zooms the page. Else each may.
    on(screen, "touchstart touchmove", (event) => {
      if (this.#holds && event.cancelable) event.preventDefault();
    }, { passive: false });
    // Or a mouse press would follow, which takes the keys away from the field that is typed in.
    on(screen, "touchend", (event) => event.cancelable && event.preventDefault(), { passive: false });
    on(screen, "contextmenu", (event) => event.preventDefault());
    on(screen, "wheel", (event) => this.#scroll(event), { passive: false });

    on(root, "keydown", (event) => this.#pressKey(event));
    on(root, "keyup", ({ code }) => {
      this.#notes.release(code);
      this.#tell();
    });
    on(typed, "input", () => this.#takeTyped());
    on(root, "focusout", ({ relatedTarget }) => {
      if (!root.contains(relatedTarget)) this.#loseFocus();
    });
    on(window, "blur", () => this.#loseFocus());
    on(document, "visibilitychange", () => this.#comeOrGo());

    tempo.value = this.#tempo;
    on(tempo, "change", () => {
      this.#tempo = Math.min(Math.max(tempo.valueAsNumber || 120, 20), 400);
      tempo.value = this.#tempo;
      this.#engine?.port.postMessage({ tempo: this.#tempo });
    });
    if (navigator.requestMIDIAccess) {
      midi.hidden = false;
      on(midi, "click", () => this.#connectMidi());
    }

    const size = new ResizeObserver(() => this.#fit());
    size.observe(root);
    size.observe(this.#parts.window);
    // Nobody lets go of a key that is out of sight.
    const sight = new IntersectionObserver(([{ isIntersecting }]) => isIntersecting || this.#loseFocus());
    sight.observe(screen);
    signal.addEventListener("abort", () => [size, sight].forEach((observer) => observer.disconnect()));
  }

  #held(event) {
    const control = isMac ? event.metaKey : event.ctrlKey;
    return (event.shiftKey ? 1 : 0) | (event.altKey ? 2 : 0) | (control ? 4 : 0);
  }

  #place(event) {
    const { screen } = this.#parts;
    const { left, top } = screen.getBoundingClientRect();
    const scale = screen.width / screen.clientWidth;
    return [(event.clientX - left) * scale, (event.clientY - top) * scale];
  }

  #movePointer(event) {
    this.#wasm.page_pointer_moved(...this.#place(event), this.#held(event));
  }

  #holds = false;

  #press(event) {
    const { root, screen } = this.#parts;
    const now = performance.now();
    if (event.pointerType === "touch") {
      this.#holds = Boolean(this.#wasm.page_finger_down(event.pointerId, ...this.#place(event), now));
    } else if (event.isPrimary) {
      root.focus({ preventScroll: true });
      screen.setPointerCapture(event.pointerId);
      this.#movePointer(event);
      this.#wasm.page_button_pressed(event.button === 0, this.#held(event), now);
      this.#openAddress();
    }
    this.#tell();
  }

  #move(event) {
    if (event.pointerType === "touch") {
      this.#wasm.page_finger_moved(event.pointerId, ...this.#place(event));
    } else if (event.isPrimary) {
      this.#movePointer(event);
      // The left button goes up while another one is still down: that comes as a move.
      if (event.button === 0 && !(event.buttons & 1)) this.#wasm.page_button_released(true);
    }
    this.#tell();
  }

  #release(event) {
    if (event.pointerType === "touch") {
      const presses = event.type === "pointerup";
      this.#wasm.page_finger_up(event.pointerId, presses, performance.now());
      this.#holds = Boolean(this.#wasm.page_fingers_hold());
      if (presses) {
        this.#openAddress();
        this.#bringKeyboard(event);
      }
    } else if (event.isPrimary) {
      // It comes once, when no button is down any more, and names only the last of them.
      this.#wasm.page_button_released(true);
    }
    this.#tell();
  }

  #openAddress() {
    const length = this.#wasm.page_address_to_open();
    if (length > 0) {
      const address = new Uint8Array(this.#wasm.memory.buffer, this.#wasm.page_text(), length);
      open(new TextDecoder().decode(address), "_blank", "noopener");
    }
  }

  #scroll(event) {
    // Whoever scrolls past the synth without having clicked it does not turn its knobs.
    if (!this.host.shadowRoot.activeElement) return;
    // 120 is a notch in every browser. A Mac turns the wheel sideways while Shift is held.
    const way = event.wheelDeltaY || (event.shiftKey ? event.wheelDeltaX : 0);
    if (!way) return;
    this.#movePointer(event);
    // Over a knob it turns the knob, and elsewhere it moves the page.
    const isUsed = this.#wasm.page_scrolled(way / 120, this.#held(event), performance.now());
    if (isUsed) event.preventDefault();
    this.#tell();
  }

  // ---- Keys

  // Leaves a text for the module and returns its length there.
  #write(text) {
    const room = new Uint8Array(this.#wasm.memory.buffer, this.#wasm.page_text(), this.#wasm.page_text_room());
    return new TextEncoder().encodeInto(text, room).written;
  }

  // Returns whether the screen had a use for the key.
  #pressKeyOnScreen(event) {
    const held = this.#held(event);
    if ([...event.key].length === 1) return this.#wasm.page_key_pressed(0, this.#write(event.key), held);
    // One more than the last of them is any other key.
    const place = NAMED.indexOf(event.key);
    return this.#wasm.page_key_pressed(place < 0 ? 1 + NAMED.length : 1 + place, 0, held);
  }

  #pressKey(event) {
    // What a phone's keyboard writes comes later, as text. The tempo has a field of its own.
    if (event.isComposing || event.key === "Unidentified" || event.target === this.#parts.tempo) return;
    const isShortcut = event.ctrlKey || event.altKey || event.metaKey;
    // A Mac does not tell of keys that are let go of while Command is held.
    if (event.metaKey) this.#notes.releaseAll();
    const plays = () => !isShortcut && !this.#wasm.page_is_typing() && this.#notes.press(event);
    if (this.#pressKeyOnScreen(event) || plays()) {
      event.preventDefault();
      this.#parts.octave.textContent = this.#notes.name;
    }
    this.#endTyping();
    this.#tell();
  }

  // A phone's keyboard comes up for a field of the page only, so there is one that nobody sees, where
  // the finger was. The browser moves the page so that it is not covered.
  #bringKeyboard({ clientX, clientY }) {
    const { root, typed } = this.#parts;
    if (!this.#wasm.page_is_typing()) return this.#endTyping();
    const { left, top, width } = root.getBoundingClientRect();
    typed.style.left = `${Math.min(Math.max(clientX - left - 48, 0), width - 96)}px`;
    typed.style.top = `${clientY - top - 16}px`;
    this.#clearTyped();
    typed.focus();
  }

  #clearTyped() {
    this.#sent = NOTHING;
    this.#parts.typed.value = NOTHING;
  }

  // Passes on what the phone's keyboard has changed in the field: it may replace whole words.
  #takeTyped() {
    const { typed } = this.#parts;
    const [before, after] = [[...this.#sent], [...typed.value]];
    let same = 0;
    while (same < before.length && before[same] === after[same]) same += 1;
    for (let n = same; n < before.length; n += 1) this.#wasm.page_key_pressed(BACKSPACE, 0, 0);
    for (const letter of after.slice(same)) this.#wasm.page_key_pressed(0, this.#write(letter), 0);
    this.#sent = typed.value;
    if (!this.#sent) this.#clearTyped();
    this.#endTyping();
    this.#tell();
  }

  // The keyboard goes away when there is nothing more to type.
  #endTyping() {
    const { root, typed } = this.#parts;
    if (root.getRootNode().activeElement === typed && !this.#wasm.page_is_typing()) {
      root.focus({ preventScroll: true });
    }
  }

  #loseFocus() {
    this.#notes.releaseAll();
    this.#wasm.page_focus_lost();
    this.#holds = false;
    this.#tell();
  }

  async #connectMidi() {
    const { midi } = this.#parts;
    midi.disabled = true;
    const show = (names) => {
      midi.textContent = names.length ? `MIDI: ${names.join(", ")}` : "MIDI: no keyboard yet";
    };
    try {
      await connectMidi(this.#wasm, () => this.#tell(), show, this.#end.signal);
    } catch {
      midi.textContent = "MIDI is not allowed";
    }
  }
}

// As `page_key_pressed` counts them.
const NAMED = ["Enter", "Escape", "Tab", "Backspace", "Delete", "ArrowLeft", "ArrowRight"];
const BACKSPACE = 1 + NAMED.indexOf("Backspace");
// Stands in the field for the text on the screen, so that there is something for a phone to delete.
const NOTHING = "\u200b";
