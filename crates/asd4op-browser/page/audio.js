// The engine in the audio worklet: a second copy of the module, with a memory of its own. It hears of
// the sound and of what is played in messages from the page. They are taken between two blocks.

class Synth extends AudioWorkletProcessor {
  constructor({ processorOptions: { wasm } }) {
    super();
    // Compiled already, or its bytes where a browser cannot pass that on.
    const module = wasm instanceof WebAssembly.Module ? wasm : new WebAssembly.Module(wasm);
    this.synth = new WebAssembly.Instance(module).exports;
    this.synth.player_new(sampleRate);
    this.look(128);
    this.port.onmessage = ({ data }) => this.take(data);
    this.port.postMessage("ready");
  }

  // Views of the module's memory, made once, so that the blocks make no garbage. They have to be made
  // again only if the memory grows, which it does not after `player_new`.
  look(frames) {
    const { synth } = this;
    const { buffer } = synth.memory;
    const floats = (place, length) => new Float32Array(buffer, place, length);
    this.buffer = buffer;
    this.frames = frames;
    this.left = floats(synth.player_left(), frames);
    this.right = floats(synth.player_right(), frames);
    this.values = floats(synth.player_values(), synth.player_values_len());
    this.tables = floats(synth.player_tables(), synth.player_tables_len());
  }

  take({ rules, values, waves, played }) {
    const { synth } = this;
    if (values) {
      this.values.set(values);
      synth.player_take_values(rules);
    }
    for (const { operator, tables } of waves) {
      this.tables.set(tables);
      synth.player_take_tables(operator);
    }
    for (let at = 0; at < played.length; at += 3) {
      synth.player_play(played[at], played[at + 1], played[at + 2]);
    }
  }

  process(_inputs, [[left, right]]) {
    if (left.length !== this.frames || this.synth.memory.buffer !== this.buffer) {
      this.look(left.length);
    }
    this.synth.player_render(left.length);
    left.set(this.left);
    right.set(this.right);
    return true;
  }
}

registerProcessor("asd4op", Synth);
