// Notes from the computer's keyboard and from MIDI keyboards.

// By the place of a key and not by its letter, so that the rows are the same on every layout.
const LOWER = ["KeyZ", "KeyS", "KeyX", "KeyD", "KeyC", "KeyV", "KeyG", "KeyB", "KeyH", "KeyN", "KeyJ",
  "KeyM", "Comma", "KeyL", "Period", "Semicolon", "Slash"];
const UPPER = ["KeyQ", "Digit2", "KeyW", "Digit3", "KeyE", "KeyR", "Digit5", "KeyT", "Digit6", "KeyY",
  "Digit7", "KeyU", "KeyI", "Digit9", "KeyO", "Digit0", "KeyP"];
const STEPS = new Map([...LOWER.map((code, n) => [code, n]), ...UPPER.map((code, n) => [code, n + 12])]);
const VELOCITY = 0.8;
const LOWEST = 0;
const HIGHEST = 96;

export class TypedNotes {
  // The note that each held key plays, which stays the same if the octave changes meanwhile.
  #held = new Map();
  #synth;
  // The note of Z. C3 is 48.
  first = 48;

  constructor(synth) {
    this.#synth = synth;
  }

  // The name of the note of Z.
  get name() {
    return `C${this.first / 12 - 1}`;
  }

  // Returns whether the key is one of these.
  press({ code, repeat }) {
    const turn = { ArrowUp: 12, ArrowDown: -12 }[code];
    if (turn) {
      this.first = Math.min(Math.max(this.first + turn, LOWEST), HIGHEST);
      return true;
    }
    if (!STEPS.has(code)) return false;
    const note = this.first + STEPS.get(code);
    if (!repeat && !this.#held.has(code) && note < 128) {
      this.#held.set(code, note);
      this.#synth.page_note_pressed(note, VELOCITY);
    }
    return true;
  }

  release(code) {
    const note = this.#held.get(code);
    if (!this.#held.delete(code)) return;
    // The key an octave away may have played the same note.
    if (![...this.#held.values()].includes(note)) this.#synth.page_note_released(note);
  }

  releaseAll() {
    for (const code of [...this.#held.keys()]) this.release(code);
  }
}

// Listens to every MIDI keyboard there is and any that is plugged in later. `played` is called after
// each message, and `show` with the names of the keyboards whenever they change. Ends with `signal`.
export async function connectMidi(synth, played, show, signal) {
  const access = await navigator.requestMIDIAccess();
  const listen = () => {
    for (const input of access.inputs.values()) {
      input.onmidimessage = ({ data: [status, first = 0, second = 0] }) => {
        // The others are for the whole system, such as its clock.
        if (status >= 0xf0) return;
        synth.page_midi(status, first, second);
        played();
      };
    }
    const connected = [...access.inputs.values()].filter((input) => input.state === "connected");
    show(connected.map((input) => input.name));
  };
  signal.addEventListener("abort", () => {
    access.onstatechange = null;
    for (const input of access.inputs.values()) input.onmidimessage = null;
  });
  access.onstatechange = ({ port }) => {
    if (port.type !== "input") return;
    if (port.state === "disconnected") {
      synth.page_midi_unplugged();
      played();
    }
    listen();
  };
  listen();
}
