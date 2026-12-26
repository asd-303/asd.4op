// Plays more than a slow device can: the worklet itself does all its work four times over. Says whether
// there are fewer notes in time, in chromium, whose pretended sound device keeps the pace of a real one.
//
//   node checks/overload.mjs FOLDER_OF_THE_PAGE [TIMES]

import { openPage } from "./chromium.mjs";
import { serve } from "../serve.mjs";

const [folder, times = "4"] = process.argv.slice(2);
const wait = (ms) => new Promise((later) => setTimeout(later, ms));

// Copies of the engine that hear and play the same, and a word to the page of what the work takes.
const slow = `
class Slow extends Synth {
  constructor(options) {
    super(options);
    const { synth } = this;
    this.copies = Array.from({ length: ${times} - 1 }, () => {
      const copy = Object.create(Synth.prototype);
      copy.synth = new WebAssembly.Instance(options.processorOptions.wasm).exports;
      copy.synth.player_new(sampleRate);
      copy.look(128);
      return copy;
    });
    const all = [synth, ...this.copies.map((copy) => copy.synth)];
    this.synth = {
      ...synth,
      player_render: (frames) => all.forEach((one) => one.player_render(frames)),
      player_took: (ms) => {
        all.forEach((one) => one.player_took(ms));
        this.work = (this.work ?? 0) + ms;
        this.blocks = (this.blocks ?? 0) + 1;
        if (this.blocks < 40) return;
        const share = this.work / ((this.blocks * 128000) / sampleRate);
        this.port.postMessage({ share, voices: synth.player_voices(), at: currentTime });
        this.work = this.blocks = 0;
      },
    };
  }
  take(message) {
    super.take(message);
    this.copies.forEach((copy) => copy.take(message));
  }
}
registerProcessor("asd4op", Slow);`;
const REGISTER = 'registerProcessor("asd4op", Synth);';
const address = await serve(folder, 0, (name, content) => {
  if (!name.startsWith("audio.")) return content;
  const text = content.toString();
  if (!text.includes(REGISTER)) throw new Error("the worklet registers itself in another way now");
  return text.replace(REGISTER, slow);
});

let failures = 0;
const page = await openPage(`${address}?preset=pad+dark+evolving`, {});
await page.evaluate(`
  window.heard = [];
  asd4op.inside.engine.port.onmessage = ({ data }) => heard.push(data);
  asd4op.focus();
`);
const keys = ["KeyZ", "KeyC", "KeyB", "KeyM", "KeyQ", "KeyE", "KeyT", "KeyU"];
await page.key("keyDown", "ShiftLeft", "Shift");
await page.key("keyUp", "ShiftLeft", "Shift");
await wait(500);
for (const code of keys) await page.key("keyDown", code, code.at(-1).toLowerCase());
await wait(4000);
const heard = await page.evaluate("heard.splice(0)");
const text = ({ share, voices }) => `${(100 * share).toFixed(0)} % for ${voices}`;
console.log(`eight notes at once, ${times} times as slow, every 0.1 s: ${heard.map(text).join(", ")}`);
const late = heard.slice(-20).filter(({ share }) => share > 0.9);
const played = heard.at(-1).voices;
if (late.length || played < 1) failures += 1;
console.log(`${failures ? "WRONG " : "ok    "} it goes on with ${played} notes, and none of the last 2 s is late`);
await page.close();
process.exit(failures);
