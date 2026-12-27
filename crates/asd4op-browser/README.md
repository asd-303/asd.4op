# asd.4op in a web page

The plugin's own engine, screen and factory presets as WebAssembly, with a little JavaScript and no
dependencies. The engine runs in an audio worklet, the screen on a canvas.

```sh
rustup target add wasm32-unknown-unknown
crates/asd4op-browser/run.sh          # builds, and serves http://127.0.0.1:4303/ on this computer only
BUILD_ONLY=1 crates/asd4op-browser/run.sh          # builds, and prints the folder
```

Needs node 22 or newer.

## In another site

The folder holds plain files. Copy all of it anywhere; they find each other by relative addresses. Every
name but `index.html`, `files.json` and the two texts has a hash of the content in it, so those files can be
cached forever. `files.json` says under `entry` which one to import:

```js
import { start } from "./synth/asd4op.0123456789ab.js";

const synth = await start(element, { preset: "bass acid saw", tempo: 120 });
```

- `start(element, options)` puts the synth into the element, in place of what is there. Only now it loads the
  rest, so call it when someone asks for the synth. Both options may be left out. In a browser without SIMD
  or audio worklets it writes one sentence into the element and resolves to `null`. If anything goes wrong it
  writes that there, closes its sound and rejects. It also rejects, with an `AbortError`, if the element is
  emptied or taken out of the page before the synth is ready.
- `synth.openPreset(name)` goes to a factory preset, by the name on its screen, and returns whether there is
  one.
- `synth.focus()` gives it the computer's keys. It has them after a click on it, until a click elsewhere.
- `synth.stop()` ends the sound and takes it out of the page. It also stops by itself once its element is no
  longer in the page. In a hidden tab it is silent.

Call `start` in the click or tap that asks for the synth, and the sound is on without another one. Else, and
when a phone takes the sound away, a line over the keys asks for a tap. While all is well nothing is said.

It is as wide as the element and as high as it then has to be, but not higher than the window. In an element
narrower than 600 pixels, in a window that is higher than wide, it shows the upright screen.

The server has to send `.wasm` as `application/wasm`, over https (or from localhost), and this policy is
enough:

    default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self'; style-src 'self';
    img-src 'self'; font-src 'self'; media-src 'self'

asd.4op is under the GPL, so a page that shows it has to link to its source, and `LICENSE` and
`THIRD-PARTY.txt` go with it.

## Phones

Upright, the screen is cut into pieces that stand below each other at a size for thumbs
(`asd4op-ui/src/upright.rs`): the preset, the pages, one of them, and ten keys. Every page is there. Left
out are the wheels, the colours, and going back to a replaced sound. Lying, a phone shows the whole screen,
on which the keys and the text are small.

Several fingers play several keys, while one more holds a knob or a point. A finger on anything that can be
held keeps the page where it is; from everywhere else it moves the page. Two taps on a number bring the
phone's keyboard, and so does a tap on the search.

On a slow device there are fewer notes at once: the worklet measures what a note costs, and lets the oldest
ones go before the time runs out.

## Checks

```sh
page=$(BUILD_ONLY=1 crates/asd4op-browser/run.sh)
cd crates/asd4op-browser
node checks/use_page.mjs "$page"
node checks/use_phone.mjs "$page"
node checks/overload.mjs "$page"
node checks/measure.mjs "$page"
cargo run --release -p asd4op-browser --example play_presets -- FOLDER
node checks/compare_presets.mjs "$page"/asd4op.*.wasm FOLDER
```

`BROWSER_TO_CHECK=firefox` runs the first two and `measure.mjs` in firefox. The browsers run without a window
or a sound device, with a profile of their own. Firefox's sound does not always start without a device, so
one check is left out there unless `FIREFOX_SOUND=pulse` says that a PulseAudio with a null sink runs. `CHROMIUM` and `FIREFOX` name other programs than `chromium`
and `firefox`.
