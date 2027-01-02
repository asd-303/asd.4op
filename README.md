<div align="center">

<a href="https://asd303.dev"><img src="docs/images/asd303.svg" width="120" alt="The logo of ASD.303"></a>

# asd.4op

**A free synth with four operators, for Windows, macOS and Linux.**<br>
CLAP, VST3 and AU. Written in Rust. Open source.

**[asd303.dev](https://asd303.dev)** · [Download](https://github.com/asd-303/asd.4op/releases/latest) · [Features](docs/features.md) · [Report a problem](https://github.com/asd-303/asd.4op/issues) · [Donate](https://checkout.revolut.com/pay/3174c567-e576-4064-98be-2cdc5361af6d)

<a href="https://asd303.dev"><img src="docs/images/screen.png" width="880" alt="The screen of asd.4op with the preset pad glass: four connected operators on the left, their envelopes and knobs on the right"></a>

</div>

You build a sound by letting the operators shape each other (FM), by drawing their harmonics, or both.
The screen always shows you how they are connected and what is sounding.
It comes with 87 presets, from basses and leads to drums and keys.

> You may find bugs. Please [tell us](https://github.com/asd-303/asd.4op/issues) when you do.

## What it does

| | |
|:---:|:---:|
| <img src="docs/images/harmonics.png" alt="The harmonics of an operator in the preset keys full organ, as bars, and the curve they add up to"><br>**Draw the harmonics**<br>Sine, saw, square, triangle, noise, or up to 64 harmonics of your own | <img src="docs/images/algorithms.png" alt="The twelve ways to connect the operators, with the one of the preset lead hopping fm riff chosen"><br>**Connect the operators**<br>Twelve algorithms, and feedback on every operator |
| <img src="docs/images/sync.png" alt="The wave of operator B in the preset fm sharp sync: a triangle, with sync set to C and fm set to up"><br>**Drive one operator with another**<br>Hard sync, and two kinds of FM: one moves the phase, the other raises the frequency | <img src="docs/images/loop.png" alt="The envelope of operator C in the preset fm vowel growl, which loops in time with the song"><br>**Shape every note**<br>An envelope for each operator, with curves you drag and loops in time with the song |
| <img src="docs/images/filter.png" alt="The ladder filter of the preset chord dark dub stab, with four poles and warm saturation"><br>**Filter each voice**<br>Low-pass, high-pass, band-pass and notch with 12 or 24 dB, or a ladder with 6, 12, 18 or 24 dB, all with drive and saturation | <img src="docs/images/lfo.png" alt="The sixteen drawn steps of the preset lead two vowels, which move the pitch of A and of B"><br>**Make it move**<br>An LFO with two targets, in time with the song: a wave, random levels, or up to 16 steps you draw |
| <img src="docs/images/pitch.png" alt="The pitch envelope of the preset pluck liquid zap, which starts high and falls fast"><br>**Bend the pitch**<br>A pitch envelope for kicks, zaps and plucks | <img src="docs/images/matrix.png" alt="The matrix of the preset fm hypnotic blips, with targets for velocity, key, bend and mod wheel"><br>**Play with expression**<br>Velocity, key, aftertouch, bend and mod wheel, two targets each |
| <img src="docs/images/global.png" alt="The global page of the preset clap three hands, with the curve of the shaper and the knobs of the unison"><br>**Make it wide or rough**<br>Unison with up to eight copies, a shaper with three curves, and pan | <img src="docs/images/main.png" alt="Two cycles of the wave of the preset pluck glassy pulse"><br>**See the whole sound**<br>The wave of all operators together, played by the real engine |
| <img src="docs/images/keyboard.png" alt="The preset keys electric piano with the keyboard along the bottom and five keys held"><br>**Play it on the screen**<br>A keyboard with bend, mod wheel and octaves, hidden until you want it | <img src="docs/images/presets.png" alt="The presets by kind, from bass to wind, with a search"><br>**Start from a sound**<br>87 presets come with it, sorted by kind. Your own are small files that you can share |

Every picture shows a preset that comes with asd.4op. And there is more:

- **See the modulation.** A knob shows how far its sources move it, and you can change the amount right there.
- **Type any value.** Double-click a value and type it. Double-click a knob to put it back.
- **Your colour.** Click the logo on the screen and pick one of ten.
- **It also runs in a web page.** The [browser version](crates/asd4op-browser/README.md) has the same
  engine, screen and presets. It cannot save sounds.
- **Band-limited waves.** Saw, square and drawn waves stay clean at every note, also while the pitch moves.

[docs/features.md](docs/features.md) lists everything, and what is still missing.

## Install

| System | Download |
|---|---|
| **Windows** 10 or later | [CLAP](https://github.com/asd-303/asd.4op/releases/latest/download/asd.4op-Windows-CLAP.zip) · [VST3](https://github.com/asd-303/asd.4op/releases/latest/download/asd.4op-Windows-VST3.zip) |
| **macOS** 14 or later | [CLAP](https://github.com/asd-303/asd.4op/releases/latest/download/asd.4op-macOS-CLAP.zip) · [VST3](https://github.com/asd-303/asd.4op/releases/latest/download/asd.4op-macOS-VST3.zip) · [AU](https://github.com/asd-303/asd.4op/releases/latest/download/asd.4op-macOS-AU.zip) |
| **Linux** with glibc 2.35 or later | [CLAP](https://github.com/asd-303/asd.4op/releases/latest/download/asd.4op-Linux-CLAP.zip) · [VST3](https://github.com/asd-303/asd.4op/releases/latest/download/asd.4op-Linux-VST3.zip) |

You need only one format, the one your DAW uses. The steps to install are in each zip, in
`INSTALL.txt`, and the checksums are in
[SHA256SUMS.txt](https://github.com/asd-303/asd.4op/releases/latest/download/SHA256SUMS.txt).

We don't use Windows in this house, so the Windows version is untested. If something breaks, please tell
us on GitHub: [open an issue](https://github.com/asd-303/asd.4op/issues).

### What you need

- A 64-bit DAW that takes CLAP, VST3 or AU plugins.
- Windows and Linux: an Intel or AMD processor. macOS: Apple or Intel.
- Linux: Ubuntu 22.04 or anything as new, with X11 or, on Wayland, XWayland.

No special graphics card is needed, and nothing else has to be installed. asd.4op never goes online.

### Presets

87 presets are built in. Each preset of your own is one file that ends in `.4op`. To share a sound,
send its file. To add one, put it in the presets folder and open the preset page again.

| System | Presets folder |
|---|---|
| Linux | `~/.local/share/asd.4op/presets` |
| macOS | `~/Library/Application Support/asd.4op/presets` |
| Windows | `%APPDATA%\asd.4op\presets` |

## How it is made

asd.4op is written in Rust from the sound engine to the screen. It uses no plugin framework: no JUCE
and no nih-plug.

- **The sound engine** is our own and depends on no other library.
- **The screen** is our own too. Every knob and curve is drawn by our code into a plain picture,
  without a web view and without the graphics card. Two libraries below it open the window
  ([baseview](https://github.com/RustAudio/baseview)) and put the picture in it
  ([softbuffer](https://github.com/rust-windowing/softbuffer)). Lines, curves and letters are ours.
- **The plugin** is a CLAP, made with [clack](https://github.com/prokopyl/clack).
- **VST3 and AU** are the same CLAP inside
  [clap-wrapper](https://github.com/free-audio/clap-wrapper). That part, with the VST3 SDK, is C++,
  and it is the only C++ in the plugin.
- **No `unsafe` of our own.** The compiler refuses it in all our code. The exceptions are the line that
  makes the plugin visible to the DAW, which comes from clack, and the marks on the names that the web
  page calls.
- **Few dependencies.** We write things ourselves unless a library is clearly worth it.

| Folder | What is in it |
|---|---|
| `crates/asd4op-engine` | the sound and the list of parameters |
| `crates/asd4op-ui` | the screen and its controls |
| `crates/asd4op-instrument` | the values, presets, settings and the live screen, for the plugin and the page |
| `crates/asd4op-clap` | the CLAP plugin and its window |
| `crates/asd4op-browser` | the same synth in a web page, see its [README](crates/asd4op-browser/README.md) |
| `crates/asd4op-vst3`, `crates/asd4op-au` | the same plugin as VST3 and AU |
| `crates/asd4op-lab` | tools for developers: render a sound to a file and measure it |
| `crates/plug-core` | what any plugin needs and nothing of this synth: parameters, edits, the saved format, presets, settings and the folders they are in |
| `crates/plug-clap` | puts any plugin into a CLAP host: events, automation, song position, saved state |
| `crates/plug-draw` | drawing of shapes and text, for the screen of any plugin |

### Why no JUCE, nih-plug or nice-plug?

- **[JUCE](https://github.com/juce-framework/JUCE)** is C++. We wanted Rust from the sound to the screen.
- **[nih-plug](https://github.com/robbert-vdh/nih-plug)** is Rust, but it is in maintenance mode. It
  makes CLAP and VST3, and we also need AU.
- **[nice-plug](https://codeberg.org/RustAudio/nice-plug)** carries nih-plug on, but it was looking for
  a new maintainer in December 2026. It makes CLAP and VST3 too.

So we build on smaller parts, clack and clap-wrapper, and write the rest ourselves.

### Where this is going

We want to turn that rest into one open Rust engine for any kind of plugin: synths, audio effects and
MIDI effects, under the same GPL licence. We build asd.4op as the first consumer of that engine.

The first pieces of it are `crates/plug-core`, `crates/plug-clap` and `crates/plug-draw`. The rest is still
tied to asd.4op, so there is nothing separate to use yet.

The story behind asd.4op is on the blog: [And now for something completely different](https://discoinferno.dev/p/and-now-for-something-completely).

## Build it yourself

You need [Rust](https://rustup.rs), and a C++ compiler for VST3 and AU. On Linux the window also needs the
development files of X11. On Ubuntu and Debian:

```sh
sudo apt-get install libx11-dev libx11-xcb-dev
```

Then:

```sh
cargo test --workspace
cargo build --release -p asd4op-clap   # Linux: copy target/release/libasd4op_clap.so to ~/.clap/asd.4op.clap
scripts/bundle-vst3.sh                 # Linux: makes the folder asd.4op.vst3
scripts/bundle-macos.sh                # macOS: makes all three
```

## Support the work

asd.4op costs nothing and has no paid version. If you want to support the work, you can
**[donate](https://checkout.revolut.com/pay/3174c567-e576-4064-98be-2cdc5361af6d)**. There are no
perks, only thanks.

## Licence

Copyright (c) 2026 Kyriakos Toulgaridis

asd.4op is free software. You may use it, change it and share it under the GNU General Public License,
version 3 or, at your option, any later version. See [LICENSE](LICENSE).

- **Your music is yours**, also when you use the sounds that come with asd.4op. So are the presets you
  make.
- **The name asd.4op and the logos** are not covered by that licence.
- **Libraries made by others** are part of asd.4op too. They keep their own licences, which are in the
  file `THIRD-PARTY.txt` of each download.

<div align="center">

**[asd303.dev](https://asd303.dev)**

</div>
