# Terranos

A polyphonic **wavetable synthesizer**, as a desktop app and a **CLAP, VST3 and AU plugin**.
Audio, plugin formats and the interface come from **Ichos**: the panel is drawn on
the GPU with Ichos's Vello renderer (wgpu), with the **crug** panel kept as a
fallback where Vello can't run.

![Synth page](docs/synth.png)

**New to Terranos? Read the [User Guide](docs/USER_GUIDE.md)**: every control, the arpeggiator, tempo sync, importing wavetables, the plugin, presets, MIDI and sound-design walkthroughs.

## Run

Terranos expects to sit next to its two libraries:

```
projects/
├── Ichos/
├── crug/
└── Terranos-Ichos/   ← this folder: engine, interface, app and plugin
```

```bash
cargo run --release                      # open the synth on the default output
cargo run --release -- --list-devices    # list audio outputs and MIDI inputs
cargo run --release -- --device 1 --midi 0
cargo run --release -- --preset "Arp Sequence" --page arp
cargo run --release -- --render demo.wav --preset "FM Tine Piano"   # offline, no hardware

cargo ichos bundle terranos --release --format clap,vst3,lv2,au   # plugin bundles in target/bundled
cargo ichos install terranos --release   # build and install them for your DAWs
```

Play with the on-screen keyboard, a MIDI controller, or the computer keyboard
(`A W S E D F T G Y H U J K O L P ;`, `Z`/`X` change octave). The gear icon opens
the settings: audio device, MIDI input and the colour theme (Graphite, Slate,
Midnight, Amber or Daylight). If no output can be opened, Terranos runs
in **preview mode**: everything works, including the meters and the live
modulation display, but the audio is discarded. The app remembers your audio
output, MIDI input, last preset, window size, MIDI-learn links and colour
theme in `~/.terranos/settings.json` (the plugin shares the theme), and the sound exactly as you left it,
unsaved edits included, in `~/.terranos/session.ichosstate`.

The window is resizable: drag its corner and the whole interface scales with it,
sharp at any size, down to half size. It opens at 75% the first time and at the
size you left it after that.

## Sound engine

| Section | What it does |
|---|---|
| **2 engines** | Each **WAVE**, **ANALOG**, **FM** or **SAMPLE**. WAVE: 12 factory tables × 32 frames plus up to 16 imported, smooth position morphing, warp modes Bend, Sync and Mirror. ANALOG: PolyBLEP triangle → saw → pulse morph with PWM. FM: wavetable carrier phase-modulated by a sine at 16 ratios. SAMPLE: a sampler (start, loop, root note) or a granular player (grain size, density, spray, scan/time-stretch, pitch jitter, stereo width; up to 24 Hann-windowed grains per voice) over 4 built-in recordings or your own `.wav`s in `~/.terranos/samples`. All: coarse/fine tune, level, pan, **unison** up to 7 voices with detune and stereo spread |
| **Wavetable editor** | Draw frames, edit the first 32 harmonics, morph key frames into a smooth table, or turn a recording into a table by spectral analysis (YIN pitch tracking, per-harmonic amplitude and phase over a 4-cycle Hann window, phases aligned to the fundamental, resynthesised by inverse FFT); saved as wavetable `.wav`s and band-limited like the factory tables |
| **Wavetable import** | `.wav` files (frame size from a `clm` chunk, 2048-sample frames, or single cycles), drag-and-drop or file dialog; kept in `~/.terranos/wavetables`; swapped into the running engine without locks |
| **Anti-aliasing** | Every frame is stored as per-octave band-limited mip levels built with the Ichos FFT; the oscillator picks the level whose top harmonic stays below 0.45 × sample rate (FM widens the choice to cover its sidebands). Warp modes and FM run **2× or 4× oversampled** (half-band FIR decimators, flat to 19 kHz, > 74 dB rejection), cutting their aliasing by 12–45 dB |
| **Smoothness** | Knob values glide (8 ms); every control value is ramped per sample between 32-frame modulation updates; stolen voices fade out over 4 ms; a 5 Hz DC blocker per voice |
| **Noise** | White noise layer |
| **2 filters** | State-variable (TPT) LP24 / LP12 / BP / HP / Notch, plus a zero-delay-feedback 4-pole **ladder** with saturating, self-oscillating resonance; drive and key tracking; serial, parallel or F1-only routing |
| **Amp** | Exponential ADSR with velocity sensitivity |
| **Modulation** | ENV 2, ENV 3, LFO 1 and LFO 2 (six shapes, retrigger, **tempo sync**), two drawable **MSEGs** (up to 16 points with curved segments, one-shot or looping, free or tempo-synced), velocity, key, mod wheel, aftertouch, slide, per-note random and **4 macros**, through a **16 × 18 matrix** (14 synth destinations plus FX A–D), the right-click menu on any knob, or by **dragging a source chip onto a knob** |
| **Arpeggiator** | Up, down, up/down, random, as-played and chord modes; 4 bars – 1/32 incl. dotted and triplet; 1–4 octaves; gate; swing; latch; a **16-step pattern** with rests, per-step velocity and transpose; tap tempo; follows the host's bars in the plugin; **scale** lock (11 scales, any root; transposes in scale degrees); **chord memory** with learn (works with the arp on or off); **randomise** the step pattern |
| **Voices** | 16-voice poly, mono or legato, glide, pitch-bend range, sustain pedal; **MPE** (per-note pitch bend, pressure and slide on channels 2–16, adjustable bend range), polyphonic aftertouch, and CLAP/VST3 per-note tuning, pressure and brightness |
| **Editing** | Undo/redo (⌘Z / Ctrl+Z, ⇧⌘Z / Ctrl+Y) for every parameter change, a drag or controller sweep counting as one step; **MIDI learn** on any knob (right-click), with logarithmic response for log knobs |
| **FX** | Eight effects in any order (drag to reorder): **Drive** with six types (soft, hard, tube, fold, bit-crush, rectify; 2× oversampled), **Filter** (the synth's six types), 3-band **EQ**, stereo-linked **Compressor** with gain-reduction meter, Chorus, Phaser, Ping-pong delay (tempo-syncable), Reverb. **FX A–D** modulation slots route any matrix source to any effect setting (drag a source onto an effect knob) without moving the knob |
| **Output** | Volume with a gentle safety soft-clip, spectrum analyser, vectorscope and meters |

## Pages

![MOD page](docs/mod.png)
![ARP page](docs/arp.png)
![FX page](docs/fx.png)

## Plugin (CLAP, VST3, AU)

`plugin/` wraps the same engine and interface as a CLAP instrument:

* all 608 parameters automatable, with stable IDs and readable names
  (*Engine 1 Position*, *Mod LFO 1 > F1 CUT*, *Arp Step 3 Velocity*);
* the full sound saved with the host project (preset JSON);
* host tempo and song position drive synced LFOs, the delay and the arp;
* the same Vello interface in the host's window, resizable from its corner
  (the crug panel opens instead where the host's graphics can't run Vello).

VST3 and AUv2 come from [clap-wrapper](https://github.com/free-audio/clap-wrapper)
in its "clap-first" mode (`plugin/wrapper/`): cargo builds the plugin as a
static library, and CMake links it into CLAP, VST3 and AU bundles with
clap-wrapper's translation layer. CMake fetches clap-wrapper and the CLAP, VST3
(MIT-licensed since 3.8) and AudioUnit SDKs. The VST3 passes Steinberg's
validator (47/47).

![Plugin editor](docs/plugin.png)

`cargo run -p terranos-clap --example host_check -- --gui shot.png` drives the
plugin through the CLAP ABI like a DAW would and screenshots its editor.

`tests/no_alloc.rs` installs a counting global allocator and drives the whole
engine (every engine type, oversampling, the matrix and MSEGs, all eight
effects reordered and modulated, the arpeggiator with scale and chord memory
on its own clock and a host's, MPE, note expressions, MIDI learn and a bank
swap) checking that the audio thread never allocates or frees memory. The
plugin's host check does the same around the CLAP `process` call, including a
block with 400 unsorted events. The top bar's **CPU** meter shows the audio
thread's load (average and recent peak, measured each block).

## Presets

Sixty-eight tagged factory presets ship in code: the originals and the drones
and ambient pads in `src/presets.rs`, and a 36-sound library of basses,
leads, keys, plucks, pads, brass, strings, sequences and FX in
`src/library.rs`, where every sound responds to velocity and the mod wheel and
levels are matched. The preset
bar's save button writes JSON (with optional tags) to `~/.terranos/presets/`;
those files load at start-up in both the app and the plugin. A preset stores
only values that differ from the defaults (plus imported table and sample
names), so presets keep working as parameters are added.

The browser (⌘F / Ctrl+F) searches names, categories and tags, filters by tag
chips and by **favourites** (starred presets, kept in
`~/.terranos/favourites.json` and shared with the plugin). The **die** in the
top bar makes a random but playable sound; Shift-click varies the current one.
Both are single undo steps and leave volume, tempo, the arpeggiator and MPE
alone.

## Code map

| File | Role |
|---|---|
| `src/lib.rs` | The library shared by the app and the plugin |
| `src/main.rs` | Desktop app entry point and command line |
| `src/samples.rs` | SAMPLE-engine recordings: built-in generators, loading, root-note detection |
| `src/wtedit.rs` | Wavetable drafts: drawing, harmonics, morphing, audio analysis, `.wav` writing (the window is `src/ui/wt_editor.rs`) |
| `src/wavetables.rs` | Factory table generators, FFT band-limiting, table reads, WAV import |
| `src/dsp/synth.rs` | Voices, oscillator types, unison, warp, FM, filters, mod matrix, voice allocation, clock |
| `src/dsp/arp.rs` | Arpeggiator and step pattern |
| `src/mseg.rs` | MSEG shapes: evaluation, point editing, ready-made shapes |
| `src/dsp/parts.rs` | Envelope, LFO shapes, SVF filter, PolyBLEP oscillator, RNG |
| `src/dsp/fx.rs` | The effects rack: ordering, FX modulation slots, EQ, compressor, distortion, filter |
| `src/dsp/delay.rs` | Ping-pong delay with tempo sync |
| `src/dsp/mod.rs` | Engine graph: synth → FX rack → master + UI tap |
| `src/dsp/shared.rs` | Lock-free audio ↔ UI telemetry and the wavetable-bank hand-off |
| `src/params.rs` | Every parameter (atomic `Parameter`s), matrix layout, tempo divisions |
| `src/core.rs` | The engine's buffer, processor, event and parameter types |
| `src/plugin.rs` | Terranos as an Ichos plugin: events, transport, saved state; CLAP/VST3/LV2 exports |
| `src/presets.rs` | Factory presets, JSON save/load, search, favourites, randomiser |
| `src/library.rs` | The preset library (36 sounds) |
| `src/ui/vello/` | The Vello interface: the header and pages (`pages.rs`), parameter-bound widgets and source chips (`widgets.rs`), menus (`menu.rs`), the MSEG editor (`mseg.rs`), and the settings, save, preset-browser and wavetable-editor windows (`dialogs.rs`) |
| `src/ui/` | The app state both panels share, and the crug fallback panel: pages, parameter-bound controls, analysis, undo history (`history.rs`); `standalone.rs` (the desktop window, playing through an Ichos `Session`) and `settings.rs` (its saved settings) |
| `src/ui/plugin_editor.rs` | The plugin editor: the Vello panel, reporting changes to the host |
| `src/ui/plugin_host.rs` | What the interface needs from a running instance |

**Real-time rules:** the audio callback never allocates, locks or does I/O. The
UI writes parameters, which are atomic; notes travel through bounded SPSC
queues; telemetry comes back through atomics; scope audio comes back through a
lock-free ring buffer; and new wavetable banks are handed over with `try_lock`
only, the old bank being freed on the UI thread.

## Tests

```bash
cargo test --release
```

The tests cover aliasing at 1×/2×/4× (measured by FFT), knob glides, click-free voice stealing, the ladder filter and decimators, undo/redo, MIDI learn, saved settings, the wavetable bank and WAV import, the envelope, filter and
analog oscillator, parameter IDs, preset round-trips, arpeggiator modes,
timing, swing and latch, synced LFOs, the three engine types, swapping banks
in a running engine, an offline render of **every factory preset**, and the
plugin rendered through Ichos with its state saved and restored. Check the
built plugin with `clap-validator validate Terranos.clap`.

## Notes

* The chorus, phaser and reverb are Ichos's effects (multi-voice chorus,
  2–12 stage phaser, FDN reverb with frequency-dependent decay); chorus voices,
  delay and feedback and the phaser's stage count are new settings.
* Install the bundler with `cargo install --path ../Ichos/crates/cargo-ichos`.
