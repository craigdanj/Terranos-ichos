# Terranos User Guide

Terranos is a polyphonic synthesizer. Two oscillator engines (wavetable,
virtual-analog or FM) feed two filters and an amplifier. Envelopes, LFOs,
macros and a modulation matrix animate almost every control. An arpeggiator
with a step pattern plays chords for you, and an effects chain finishes the
sound. LFOs, the delay and the arpeggiator can follow the tempo.

Terranos runs as a desktop app or as a **CLAP, VST3 or Audio Unit plugin**
inside a DAW, with the same interface in all of them.

---

## Contents

1. [Getting started](#1-getting-started)
2. [How sound flows through Terranos](#2-how-sound-flows-through-terranos)
3. [Working with controls](#3-working-with-controls)
4. [The top bar](#4-the-top-bar)
5. [SYNTH page](#5-synth-page)
   - [Engines 1 and 2](#51-engines-1-and-2)
   - [Importing and making wavetables](#52-importing-and-making-wavetables)
   - [Filters](#53-filters)
   - [Amp](#54-amp)
   - [Modulators](#55-modulators)
   - [Macros](#56-macros)
   - [Voice](#57-voice)
   - [Keyboard, wheels and output scope](#58-keyboard-wheels-and-output-scope)
6. [Modulation in depth](#6-modulation-in-depth)
7. [MOD page](#7-mod-page)
8. [ARP page](#8-arp-page)
9. [FX page](#9-fx-page)
10. [Tempo and sync](#10-tempo-and-sync)
11. [Presets](#11-presets)
12. [Playing Terranos](#12-playing-terranos)
13. [Audio and MIDI settings](#13-audio-and-midi-settings)
14. [Using Terranos as a plugin](#14-using-terranos-as-a-plugin)
15. [Sound design walkthroughs](#15-sound-design-walkthroughs)
16. [Command-line options](#16-command-line-options)
17. [Troubleshooting](#17-troubleshooting)
18. [Reference tables](#18-reference-tables)

---

## 1. Getting started

### Requirements

* Rust 1.85 or newer.
* The `Ichos` and `crug` folders next to this one:

```
projects/
├── Ichos/
├── crug/
└── Terranos-Ichos/
    ├── src/        the engine, interface, desktop app and plugin
```

### Launch the desktop app

```bash
cd Terranos
cargo run --release
```

Always use `--release`: an unoptimised build can't keep up with real-time
audio. The first build takes a few minutes.

Terranos opens on the **SYNTH** page with the **Init** preset, playing
through your system's default audio output. To hear something straight away:

1. click a few keys on the on-screen keyboard at the bottom of the window, or
2. press **A S D F G H J K** on your computer keyboard (white keys from C4), or
3. play a connected MIDI keyboard (see [Audio and MIDI settings](#13-audio-and-midi-settings)).

Use the **‹ ›** arrows next to the preset name to step through the factory
sounds. Try **Arp Sequence**: hold a chord and the arpeggiator plays it.

To use Terranos in a DAW instead, see [Using Terranos as a plugin](#14-using-terranos-as-a-plugin).

> **Preview mode.** If Terranos can't open an audio output, it says so in the
> settings window and runs in *preview mode*. Everything works, including
> the meters, scopes and live modulation, but no sound reaches your speakers.
> Pick a working output in the settings window to fix it.

---

## 2. How sound flows through Terranos

```
 keys / MIDI ─► ARPEGGIATOR (optional) ─► voices
                                            │
 ENGINE 1 ─┐                                ▼   one chain per voice, up to 16 voices
 ENGINE 2 ─┼─► FILTER 1 ─► FILTER 2 ─► AMP ─► PAN ─┐
 NOISE    ─┘   (serial, parallel or F1 only)       │
                                                   ▼
        8 EFFECTS in your order (default DRIVE ─► FILTER ─► EQ ─► COMP ─►
        CHORUS ─► PHASER ─► DELAY ─► REVERB) ─► VOLUME ─► output
```

* Every note gets its own **voice**: its own oscillators, filters and
  envelopes. Terranos plays up to 16 voices at once.
* When the **arpeggiator** is on, the keys you hold go to it, and it plays
  the notes in time.
* **Modulators** (envelopes, LFOs, velocity, mod wheel, macros…) change voice
  settings while a note plays. They're connected through the **modulation
  matrix**.
* The **effects** process the mix of all voices, in the order you set on the
  FX page. Modulation can reach them too, through the FX A–D slots.

---

## 3. Working with controls

### Knobs

| Action | Result |
|---|---|
| Drag up / down | Change the value |
| **Shift** + drag | Fine adjustment (10× finer) |
| Mouse wheel | Change the value |
| **Double-click** or **⌘/Ctrl-click** | Reset to the default |
| Click, then **arrow keys** | Step the value (Shift for fine steps) |
| Turn it | The value appears in place of the label while you turn |
| **Right-click** | Menu with **MIDI learn** ([section 12](#midi-learn)) and, for knobs that can be modulated, the modulation sliders ([section 6](#6-modulation-in-depth)) |

Knobs that can be modulated show a **coloured ring** around the cap when
something modulates them. The ring spans the range the modulation can
reach. While notes play, a **dot** rides the ring at the live position.

### Undo and redo

Every change you make can be undone: knob turns, switches, envelope edits,
matrix routes, arpeggiator steps, preset loads and moves from a MIDI
controller.

| Action | Result |
|---|---|
| **⌘Z** (macOS) / **Ctrl+Z** | Undo |
| **⇧⌘Z** / **Ctrl+Shift+Z** or **Ctrl+Y** | Redo |
| **⌘F** / **Ctrl+F** | Open the preset browser with the cursor in its search box |
| The **↶ ↷** buttons next to the preset bar | Undo / redo (greyed out when there's nothing to undo or redo) |

A whole knob drag is one step, and so is a sweep on a hardware controller:
a change becomes a step once you let go and things have been still for a
moment. Up to 200 steps are kept. The mod wheel isn't recorded (it's a
performance gesture), and undo doesn't change imported wavetables. While you
type in a text box, these keys edit the text instead. In a plugin your host
may keep these shortcuts for its own undo; use the buttons.

### Number boxes

The **TEMPO** box in the top bar and the **TRANSPOSE** boxes on the ARP page
are number boxes: drag right or up to increase, left or down to decrease
(Shift for fine steps), or **double-click** to type a value and press Enter.

### Segmented switches

Rows of words such as `LP24 | LP12 | BP | HP | NOTCH`. Click a word to select
it, or click the switch and use the arrow keys.

### Displays you can drag

| Display | How to use it |
|---|---|
| **Wavetable view** | Drag up/down or scroll to change the position. Right-click to modulate the position |
| **Filter response** | Drag a node left/right to set its filter's cutoff. Scroll over a node to change resonance |
| **Envelope editors** | Drag the points ([section 5.4](#54-amp)) |
| **Modulation matrix** | Drag a cell up/down ([section 7](#7-mod-page)) |
| **Table and ratio selectors** | Click the left or right half to step through the list |
| **Arp velocity bars** | Drag across the bars to draw velocities ([section 8](#8-arp-page)) |

---

## 4. The top bar

![Top bar](guide/top-bar.png)

| Element | Function |
|---|---|
| **TERRANOS** | Wordmark |
| **SYNTH · MOD · ARP · FX** | Switches between the four pages |
| **Preset bar** | Current preset name and category. See [Presets](#11-presets) |
| **‹ ›** next to the preset bar | Previous / next preset |
| **↶ ↷** | Undo / redo ([section 3](#undo-and-redo)) |
| **☆ Star** | Add the current preset to your favourites, or remove it |
| **Die** | A new random sound. **Shift-click** varies the current sound a little instead. See [Random sounds](#random-sounds) |
| **CPU** | How hard the audio thread is working (see below) |
| **Voice count** (`4 / 16`) and LED | Voices currently sounding |
| **BPM** box | Tempo for synced LFOs, the delay and the arpeggiator. In a plugin it shows the host's tempo, labelled **HOST** |
| **Volume knob** | Master output volume |
| **Meters** | Left and right output levels with peak hold |
| **⚙ Gear** | Settings: audio and MIDI (desktop app), the [colour theme](#colour-themes), and panic |

Status messages, such as "Loaded Prism Pad" or "Imported …", appear in small
text at the bottom-left of the window.

### The CPU meter

The number is the **average share of real time** the sound engine needs:
each audio block of, say, 5 ms that takes 1 ms to compute reads **20%**. The
bar shows the same, and the white mark is the **recent peak**, which matters
more: if a single block takes longer than it lasts, you hear a click or
dropout. The meter turns orange above 50% peak and red above 75%. Hover over
it for both numbers.

The biggest costs, roughly in order:

* **Voices × unison**: 16 voices with 7-voice unison on both engines is 224
  oscillators.
* **Oversampling** (the 1× / 2× / 4× switch in VOICE) when a warp mode or
  FM is in use: 4× costs about twice as much as 2×.
* **GRANULAR** at high density with long grains, and the **reverb**.

To bring it down: play fewer notes at once, lower UNISON, choose 1× or 2×,
turn off unused effects, or (desktop app) choose a different audio device. In
a plugin, the host's buffer size also matters: very small buffers leave
less room for the peak.

### Colour themes

The settings window (⚙) shows five colour themes as swatches; click one and
the whole panel changes at once:

| Theme | Look |
|---|---|
| **Graphite** | Neutral dark grey, the original look |
| **Slate** | Cool blue-grey |
| **Midnight** | Deep navy in cooler colours |
| **Amber** | Warm brown-black lit in amber, brass, rust and patina |
| **Daylight** | Light grey, with deeper colours that read on it |

Each part of the synth keeps its own colour in every theme (the engines, the
filters, modulation, effects …), tuned to the theme. The choice is
remembered in `~/.terranos/settings.json` and shared by the desktop app and
the plugin: whichever you set it in last, both open in it.

---

## 5. SYNTH page

![Synth page](synth.png)

### 5.1 Engines 1 and 2

![Engine](guide/engine.png)

Each engine is a sound source with four possible types, chosen with the
**WAVE · ANALOG · FM · SAMPLE** switch in its header.

* **WAVE** plays a **wavetable**: a stack of single-cycle waveforms called
  **frames**. The **POSITION** control scans through the stack, morphing
  from one frame to the next. That movement is what gives wavetable sounds
  their life.
* **ANALOG** is a classic virtual-analog oscillator whose **SHAPE** morphs
  from triangle to saw to pulse.
* **FM** reads the wavetable like WAVE, but its phase is bent by a hidden
  sine-wave *modulator*. This is frequency modulation, which makes bells,
  electric pianos, metallic tones and growls.
* **SAMPLE** plays a recording, either straight like a sampler or as a
  cloud of tiny overlapping **grains** that can freeze, stretch and scatter
  it ([SAMPLE mode](#sample-mode)).

![Analog and FM engines](guide/engine-types.png)

**Controls in every mode**

| Control | Range | What it does |
|---|---|---|
| **⏻ Power** (header) | on/off | Turns the engine on. Engine 2 is off in the Init preset |
| **COARSE** | ±24 semitones | Pitch in semitone steps. +12 is one octave up |
| **FINE** | ±100 cents | Fine tuning; small offsets between engines thicken the sound |
| **LEVEL** | 0–100 % | Engine volume |
| **PAN** | left – right | Stereo position of the engine |
| **UNISON** | 1–7 voices | Stacks detuned copies of the oscillator for a thick, wide sound |
| **DETUNE** | 0–100 % | How far apart the unison copies are tuned (up to ±0.6 semitone) |
| **SPREAD** | 0–100 % | How widely the unison copies are spread across the stereo field |
| **NOISE** (Engine 2 panel only) | 0–100 % | White-noise level. It sounds even when Engine 2 is off |

**WAVE mode**

| Control | Range | What it does |
|---|---|---|
| **Wavetable view** | — | All frames of the table in 3-D. The bright line is the frame at the current position; a paler line shows the live modulated position while notes play |
| **TABLE** selector | factory + imported | Click the left/right half to choose a table (see [the table list](#wavetables)). Right-click it to import, create, edit or remove tables |
| **⤓ Import** (header) | — | Import a `.wav` wavetable ([section 5.2](#52-importing-and-making-wavetables)) |
| **EDIT** (header) | — | Open the [wavetable editor](#the-wavetable-editor) with a copy of this table |
| **WARP MODE** | OFF · BEND · SYNC · MIRR | Reshapes the waveform. The amount is set with **WARP** |
| **POSITION** | 0–100 % | Where in the table to read. 0 % is the first frame, 100 % the last |
| **WARP** | 0–100 % | Warp amount (no effect when WARP MODE is OFF) |

| Warp mode | Effect |
|---|---|
| **OFF** | The waveform plays as stored |
| **BEND** | Bends the cycle's timing, squeezing the waveform towards its end: brighter, with a vocal edge |
| **SYNC** | Hard sync. The waveform restarts 1 to 8 times per cycle, giving the classic tearing sync sweep when WARP is modulated |
| **MIRR** | Folds the second half of the cycle back on the first: hollow, symmetrical tones |

> Warp modes add harmonics that aren't anti-aliased, so very high notes with a
> lot of warp can sound slightly harsh.

**ANALOG mode**

The display shows the current waveform. The table selector and warp modes are
hidden because they don't apply.

| Control | Range | What it does |
|---|---|---|
| **SHAPE** (the POSITION knob) | 0–100 % | 0 % triangle → 50 % saw → 100 % pulse, morphing smoothly in between |
| **PWM** (the WARP knob) | 0–100 % | Pulse width, from a square wave (0 %) to a thin pulse (100 %). Only audible when SHAPE is above 50 % |

The saw and pulse edges are band-limited, so they stay clean on high notes.
Modulating SHAPE with an LFO or envelope gives classic sweeps; an LFO on PWM
gives the chorus-like pulse-width-modulation sound.

**FM mode**

| Control | Range | What it does |
|---|---|---|
| **TABLE** and **POSITION** | as WAVE | The *carrier* waveform. Basic Shapes at 0 % (a sine) gives classic two-operator FM |
| **FM RATIO** | 1/4 … 13 | The modulator's frequency as a multiple of the note. Whole numbers (1, 2, 3…) sound harmonic; 1.5, 2.5 and 3.5 sound bell-like or clangorous |
| **FM AMT** (the WARP knob) | 0–100 % | How hard the modulator bends the carrier. More amount means brighter, more complex tones |

FM sounds come alive when FM AMT follows an envelope: route **ENV 2** to
**E1 WARP** so each note starts bright and mellows, like an electric piano.

<a id="sample-mode"></a>
**SAMPLE mode**

![SAMPLE engine in GRANULAR mode](guide/sample-engine.png)

The display shows the whole recording. Click or drag in it to set the
position. Four built-in samples are always there: **Vox Choir** (a sung "ah"
opening to "eh", C3), **Glass Bell** (C4), **Plucked String** (A2) and
**Breath** (unpitched noise). Load your own with **⤓** in the header, by
right-clicking the **SAMPLE** selector, or by dropping a `.wav` on an engine
that's in SAMPLE mode.

| Control | Range | What it does |
|---|---|---|
| **SAMPLE** selector | built-in + yours | Which recording. Choosing one also sets ROOT to its detected note |
| **MODE** | SAMPLER · GRANULAR | How it's played (below) |
| **START** / **POSITION** | 0–100 % | SAMPLER: where playback starts. GRANULAR: where in the recording the grains come from. Modulatable as E1/E2 POS, so an LFO or MSEG can move through the sound |
| **COARSE, FINE, LEVEL, PAN** | as other modes | |
| **ROOT** | C-1 – G9 | The note at which the sample plays at its own speed. Detected when you load a pitched sample; set it by hand if the detected note is wrong |

UNISON and DETUNE don't apply in SAMPLE mode.

*SAMPLER* plays the recording from START at the speed of the key you play
(an octave up is twice as fast and half as long), like a classic sampler.

| Control | What it does |
|---|---|
| **LOOP** | Off: the note goes silent when the recording ends. On: it jumps back to START and repeats while you hold the key |

*GRANULAR* plays many short, overlapping, faded slices ("grains") of the
recording. The pitch comes from the key you play, but the place in the
recording is set separately, so you can stretch time, freeze a single
moment into a pad, or scatter it into a shimmering texture.

| Control | Range | What it does |
|---|---|---|
| **SIZE** (the WARP knob) | 10–500 ms | Length of each grain. Short grains sound buzzy and granular; long ones smooth and recognisable. Modulatable as E1/E2 WARP |
| **DENSITY** | 2–200 grains/s | How often a new grain starts. Up to 24 grains overlap per note; levels are balanced automatically |
| **SPRAY** | 0–100 % | Random spread of each grain's position around POSITION (shown as the shaded band) |
| **SCAN** | −2× – +2× | How fast POSITION moves through the recording while a note plays. 1× is the original speed, 0.25× stretches it four times, 0 freezes it, negative plays backwards. The scan wraps round at the end |
| **JITTER** | 0–100 % | Random pitch of each grain, up to ±1 semitone: a chorus-like shimmer |
| **WIDTH** (the SPREAD knob) | 0–100 % | Random stereo position of each grain |

Try it: load **Granular Choir**, hold a chord and turn SCAN to 0 to freeze
the vowel, then sweep POSITION.

**Your samples** are copied to **`~/.terranos/samples/`** and load
automatically at start-up (the plugin too), up to **16** of them. Any WAV bit
depth; stereo is mixed to mono; files longer than 20 seconds are cut to 20
seconds; each is normalised. Remove one by right-clicking the SAMPLE selector
and choosing **Remove "name"**. Presets remember your samples by name.
Pitching a sample far up can sound a little gritty, as in vintage samplers.

<a id="wavetables"></a>
**Factory wavetables**

| # | Table | Position 0 % → 100 % |
|---|---|---|
| 1 | Basic Shapes | sine → triangle → saw → square |
| 2 | Harmonic Sweep | one harmonic → 64 harmonics (pure → bright) |
| 3 | Pulse Width | square → thin pulse |
| 4 | Vowels | sung vowels A → E → I → O → U |
| 5 | FM Bells | clean sine → metallic FM bell |
| 6 | Hard Sync | sync sweep, ratio 1 → 8 |
| 7 | Wavefold | soft sine → heavily folded |
| 8 | Phase Distortion | rounded → sharp resonant peak |
| 9 | Digital | smooth → crushed, stepped, low-bit |
| 10 | Drawbars | organ registrations, mellow → full → percussive |
| 11 | Spectral Comb | comb-filtered harmonics with a moving notch pattern |
| 12 | Chaos | randomly evolving harmonic spectra |

Imported tables follow the factory ones in the TABLE list. Every table,
factory or imported, is band-limited, so high notes stay clean instead of
aliasing.

### 5.2 Importing and making wavetables

You can load your own wavetables from `.wav` files, such as tables made for
other wavetable synths, single-cycle waveforms, or slices of any sound.

**Three ways to import**

* Click **⤓** in an engine's header (WAVE or FM mode) and choose one or more
  files.
* Right-click the **TABLE** selector and choose **Import wavetable…**.
* Drag `.wav` files from your file manager and drop them on an engine (desktop
  app). Files dropped on Engine 2 go to Engine 2; anywhere else goes to
  Engine 1.

The new table is selected on that engine straight away, and its caption reads
**TABLE · IMPORTED**.

**How a file becomes a table**

| The file | Terranos reads it as |
|---|---|
| Has a frame-size marker (a `clm` chunk, as written by many wavetable editors) | Frames of that size |
| Length is a multiple of 2048 samples (the common wavetable layout) | 2048-sample frames |
| 4096 samples or shorter | One single-cycle waveform |
| Anything else | Consecutive 2048-sample slices |

* Any PCM bit depth up to 32-bit, or 32-bit float. Stereo files are mixed to
  mono.
* Each frame is resampled to Terranos's internal size and normalised, so quiet
  files play at full level and morphing keeps a steady loudness.
* Up to 256 frames are kept. Longer files are thinned evenly across their
  length.
* Up to **16** imported tables at once.

**Where imported tables live**

Importing copies the file to **`~/.terranos/wavetables/`**. Every `.wav` in
that folder loads automatically, in name order, each time Terranos starts
(the plugin too). The table takes the file's name, so importing a file with
the same name replaces the old table.

To remove an imported table, select it, right-click the **TABLE** selector and
choose **Remove "name"**. This also deletes its file from the folder. You can
also delete files from the folder yourself while Terranos is closed.

Presets remember imported tables **by name**. A preset that uses a table you
no longer have falls back to Basic Shapes.

#### The wavetable editor

Make your own tables by drawing them, or by analysing a recording.

![Wavetable editor](guide/wavetable-editor.png)

**Opening it** (WAVE or FM mode):

* **EDIT** in the engine header: edit a copy of the table that's selected.
* Right-click the **TABLE** selector: **Edit a copy of "name"…**, **New
  wavetable…** (starts from one sine frame) or **Wavetable from audio…**
  (asks for a `.wav` straight away).

Editing never changes a factory table or the sound that's playing until you
save.

**Frames**

A table is a stack of frames, each one cycle of a waveform. The engine's
POSITION knob sweeps through them.

| Control | What it does |
|---|---|
| **FRAME ‹ ›** | Step through the frames. You can also drag the 3-D view on the right |
| **Duplicate** | Copy this frame and insert it after (up to 256 frames) |
| **Delete** | Remove this frame |
| **Undo** | Step back through edits made in this window |

**Drawing a frame**

* Draw on the large display with the mouse. Fast strokes are joined up, so
  you can sketch freely. The frames either side are shown faintly to help
  you keep a morph smooth.
* **SINE, TRI, SAW, SQUARE, NOISE, CLEAR** replace the frame with a basic
  shape.
* **SMOOTH** halves the number of harmonics, which rounds off hard edges.
  Press it again for a softer result.
* **NORMALISE** removes any DC offset and scales the frame to full level.
  (Frames are normalised when the table is saved anyway.)

**Harmonics**

The bars under the drawing show the strength of the first 32 harmonics of
the frame, on a decibel scale (top = full level, bottom = −60 dB). Drag a bar
up or down to change that harmonic; its phase is kept. Dragging across the
bars draws a spectrum.

**Morphing key frames**

Draw a few key frames (for example a sine, then a saw, then a square), set
the number box under **WHOLE TABLE** (2–256, default 32) and press **MORPH TO
FRAMES**. Terranos crossfades between neighbouring key frames to make that
many frames, so POSITION sweeps smoothly from one to the next.

**From audio (spectral analysis)**

Turn a recording of a pitched sound, such as a sung vowel, a bowed note, a
synth or a sampled instrument, into a table:

1. Set how many frames to take across the recording (the **fr** box, default
   64).
2. Leave the **Hz** box at 0 to detect the pitch automatically, or type the
   pitch if detection picks the wrong octave.
3. Press **ANALYSE AUDIO FILE…** and choose a `.wav`.

Terranos skips quiet lead-in and tail, then takes evenly spaced moments
across the sound. At each it measures the strength and phase of every
harmonic (over a window four cycles long, following small pitch changes such
as vibrato) and rebuilds one clean cycle from them. Phases are lined up with
the fundamental, so neighbouring frames morph without cancelling out. The
result keeps the recording's tone and how it changes over time, with no
clicks or pitch wobble. Noisy or chord-like sounds don't analyse well.

The status line shows the detected pitch. You can then draw on, smooth or
morph the frames like any others.

**Saving**

**SAVE & USE ON ENGINE n** builds the table, with the same band-limiting as
the factory tables, writes it to `~/.terranos/wavetables/<name>.wav` and
selects it on that engine. Saving with the name of one of your tables
replaces it; factory names can't be used. The same limit of **16** of your
own tables applies. The file is an ordinary wavetable `.wav` (with a `clm`
frame-size chunk), so other wavetable synths can open it too.

### 5.3 Filters

![Filters](guide/filters.png)

Two filters shape the engines' combined output.

| Control | Range | What it does |
|---|---|---|
| **Routing** (header) | SERIAL · PARALLEL · F1 ONLY | **Serial**: filter 1 feeds filter 2. **Parallel**: both filter the signal side by side and are mixed. **F1 only**: filter 2 is bypassed (the default) |
| **Response display** | — | The combined frequency response. Violet node = filter 1, pink = filter 2. Drag a node sideways to set cutoff; scroll over it to change resonance |
| **Type** | LP24 · LP12 · BP · HP · NOTCH · LADDER | Low-pass 24 dB/oct (steep, clean), low-pass 12 dB/oct (gentle), band-pass, high-pass, notch, and **ladder** (see below) |
| **CUTOFF** | 20 Hz – 20 kHz | Where the filter starts acting |
| **RESO** | 0–100 % | Resonance: a peak at the cutoff. High values whistle |
| **DRIVE** | 0–100 % | Saturates the signal going into the filter |
| **KEYTRACK** | 0–100 % | How much the cutoff follows the note played. At 100 % the cutoff moves one octave for each octave you play, so timbre stays even across the keyboard |

The filter-2 type selector defaults to **HP** (high-pass), which is handy in
serial mode for cleaning up low end.

**LADDER** is a 4-pole (24 dB/oct) low-pass modelled on the classic transistor
ladder found in vintage analog synths. Compared with LP24 it sounds fatter and
rounder:

* its resonance saturates instead of just getting louder, so high **RESO**
  growls and squelches rather than whistling;
* near full **RESO** (above about 97 %) it **self-oscillates**: once a note
  excites it, it keeps ringing as a sine at the cutoff frequency, which you
  can play in tune by setting **KEYTRACK** to 100 %;
* like the original, resonance thins the bass a little (Terranos gives some
  back), and **DRIVE** pushes it into warm saturation.

It's the natural choice for basses, acid lines and classic leads; try it in
**Synced Wobble** or **Analog Brass**.

### 5.4 Amp

![Modulation row](guide/modulation-row.png)

The **AMP** panel sets how each note's volume evolves over time.

The envelope editor shows four stages:

* **A – Attack:** time to rise from silence to full level when a key goes down.
* **D – Decay:** time to fall from full level to the sustain level.
* **S – Sustain:** the level held while the key stays down.
* **R – Release:** time to fade to silence after the key is released.

Drag the points to edit the envelope:

| Point | Drag to change |
|---|---|
| Peak (top) | Attack time (left/right) |
| End of decay | Decay time (left/right) and sustain level (up/down) |
| Start of release | Sustain level (up/down) |
| End (bottom right) | Release time (left/right) |

Times run from 1 ms to 8 s, and the current values are printed at the top of
the editor. The time axis is stretched so that short, snappy settings are
easy to adjust.

| Control | What it does |
|---|---|
| **VELOCITY** | How much key velocity affects volume. 0 %: every note plays at full volume. 100 %: soft notes are much quieter than hard ones |
| **LED** (header) | Glows with the envelope level of the most recent note |

### 5.5 Modulators

The **MODULATORS** panel edits the six time-based modulation sources. Pick
one with the tabs at the top.

**ENV 2 and ENV 3** are extra envelopes with the same controls as the amp
envelope. They don't affect volume themselves; they do whatever you route
them to, such as a filter sweep, a wavetable scan, a pitch blip or an FM
amount. The thin meter to the right of the editor shows the envelope's live
level.

**LFO 1 and LFO 2** are low-frequency oscillators: repeating movement for
vibrato, wobbles and slow evolving motion.

| Control | Range | What it does |
|---|---|---|
| Display | — | One shape cycle, with a dot showing the motion |
| **RATE** | 0.02–20 Hz, or a note length when synced | Speed |
| **RETRIG** | on/off | On: every new note starts the LFO from the beginning of its cycle. Off: the LFO runs freely, so notes catch it wherever it is |
| **SYNC** | on/off | Lock the rate to the tempo. The RATE knob then picks a note length, from 4 bars to 1/32 ([section 10](#10-tempo-and-sync)) |
| Shape | SIN · TRI · SAW · RMP · SQR · S&H | Sine, triangle, saw (falling), ramp (rising), square, sample-and-hold (a new random value each cycle) |

Each voice has its own LFOs, so held chords can move independently when RETRIG
is off.

**MSEG 1 and MSEG 2** are shapes you draw yourself (see
[MSEG panel](#mseg-panel) on the MOD page for the full editor). The SYNTH page
shows a compact version of the same editor with its **TIME** knob, the
ENV/LOOP mode, **SYNC** and the **SHAPES** menu.

The envelopes, LFOs and MSEGs do nothing until they're routed somewhere. See
[Modulation in depth](#6-modulation-in-depth).

### 5.6 Macros

Four big knobs, **TONE, MORPH, WARP and WIDTH**, are modulation sources you
turn by hand (M1–M4). Each can control many destinations at once. Drag the
**M1–M4** chips under them onto knobs to assign them.

In every factory preset except **Init** they're pre-wired:

| Macro | Routed to |
|---|---|
| **TONE** (M1) | Filter 1 cutoff (opens it by up to 3 octaves) |
| **MORPH** (M2) | Engine 1 and Engine 2 position (SHAPE on an Analog engine) |
| **WARP** (M3) | Engine 1 warp amount (PWM on Analog, FM AMT on FM) |
| **WIDTH** (M4) | Unison detune |

Change or add routes in the matrix rows **M1–M4** on the MOD page.

### 5.7 Voice

| Control | Range | What it does |
|---|---|---|
| **POLY / MONO / LEGATO** | — | **Poly**: up to 16 notes at once. **Mono**: one note at a time, retriggering the envelopes on each key. **Legato**: one note; overlapping notes slide without retriggering envelopes (good for leads and basses) |
| **GLIDE** | Off – 2 s | Portamento: pitch slides between notes. Works in all modes; most natural in Mono/Legato |
| **BEND** | 0–24 semitones | Pitch-bend wheel range (default ±2) |
| **MPE** | on/off | Per-note pitch, pressure and slide from an MPE controller ([MPE](#mpe)) |
| **MPE BEND** (shown when MPE is on) | ±1–96 semitones | Each note's own pitch-bend range (default ±48) |
| **1× · 2× · 4×** (header) | — | Oscillator **oversampling** (default 2×); see below |

**Oversampling.** Warp modes and FM create harmonics above what the
sample rate can hold. Played high, those fold back down as harsh, inharmonic
tones (*aliasing*). With **2×** or **4×**, Terranos computes the oscillators at
two or four times the sample rate and filters the result back down, removing
most of it. It only does this when an engine uses a warp mode (BEND, SYNC,
MIRR) or the FM type; plain wavetable and ANALOG engines are already
alias-free and cost nothing extra.

| Setting | Effect on a high note (C7) | CPU |
|---|---|---|
| **1×** | Off: aliasing from warp and FM is clearly audible on high notes | Lowest |
| **2×** (default) | Removes 12–40 dB of it (FM is almost completely clean) | About 1.5–1.8× the oscillator cost |
| **4×** | Removes another 3–8 dB | About 3× the oscillator cost |

Use 4× for exposed, high leads; drop to 1× if you're short of CPU with big
unison stacks.

In Mono and Legato, Terranos remembers the keys you hold: release the top note
and it returns to the previous one. Voice modes also apply to the
arpeggiator's notes; an arp in Legato with a little glide slides between
steps.

When all 16 poly voices are busy, a new note takes over the oldest voice,
preferring voices that are already releasing. The old note fades out over
4 ms before the new one starts, so voice stealing doesn't click.

**Smooth controls.** Turning a knob, moving a macro or a MIDI controller,
and loading a preset all glide over a few milliseconds instead of jumping, and
modulation (envelopes, LFOs) moves the sound sample by sample. Fast filter
sweeps stay smooth, without the stepped "zipper" sound.

### 5.8 Keyboard, wheels and output scope

![Keyboard](guide/keyboard.png)

* **Keyboard** (C2–C7): click to play, drag across keys for a glissando. The
  lower on a key you click, the louder the note. Keys held by any source
  (mouse, computer keys, MIDI or the arpeggiator) light up.
* **PITCH wheel:** drag up/down to bend pitch; it springs back to the centre
  when released.
* **MOD wheel:** drag to set a value; it stays put. It's the **WHEEL**
  modulation source and follows a MIDI controller's mod wheel (CC 1).
* **Source chips** (VELO, KEY, WHEEL, AFTER, SLIDE, RAND): drag one onto a knob to
  modulate it ([section 6](#three-ways-to-make-a-connection)).
* **OUTPUT** scope: the waveform currently leaving Terranos.

The keyboard, wheels and scope appear at the bottom of every page.

---

## 6. Modulation in depth

Modulation connects a **source** (something that moves) to a
**destination** (a control it moves), with an **amount** from −100 % to
+100 %.

### Three ways to make a connection

**1. Right-click a knob.** Right-click any knob that can be modulated
(POSITION/SHAPE, WARP/PWM/FM AMT, COARSE, LEVEL, DETUNE, filter 1 CUTOFF and
RESO, filter 2 CUTOFF) or the wavetable display. A menu lists every source
with a slider:

* drag a slider right for positive modulation, left for negative;
* **Clear all** removes every route to that destination.

**2. Use the matrix** on the MOD page ([section 7](#7-mod-page)).

**3. Drag a source onto a knob.** Every source has a small chip with a grip
(⠿) you can drag:

![Dragging a source onto a knob](guide/drag-to-modulate.png)

| Where | Chips |
|---|---|
| **MODULATORS** and **MSEG** panel headers | The source on the selected tab (ENV 2, LFO 1, MSEG 2…) |
| **MACROS** panel | M1–M4 |
| Next to the keyboard (every page) | VELO, KEY, WHEEL, AFTER, SLIDE, RAND |
| **SOURCES** panel on the MOD page | All 16 |

While you drag, every knob that can be modulated gets an outline, and the
one under the pointer shows the route it will make (for example
`LFO 1 > F1 CUT`). Release to connect at **+50 %**; hold **Shift** as you
release for **−50 %**. If that route already exists, dropping on it keeps
your amount. Fine-tune the amount from the knob's right-click menu or in the
matrix.

On the MOD page you can also drop a chip on a **matrix column**: the column
and the cell it will set are outlined.

Each drop is one undo step.

### Sources

| Source | Output | Notes |
|---|---|---|
| **ENV 2, ENV 3** | 0 → 1 | Restart with each note |
| **LFO 1, LFO 2** | −1 ↔ +1 | Swing both ways around the knob's setting |
| **VELO** | 0 → 1 | How hard the key was struck (for arp notes: after the step's velocity) |
| **KEY** | −1 ↔ +1 | Note position: 0 at middle C, ±1 four octaves away |
| **WHEEL** | 0 → 1 | Mod wheel (on screen or MIDI CC 1) |
| **AFTER** | 0 → 1 | Aftertouch: channel pressure, polyphonic aftertouch for that key, or the note's own pressure with MPE |
| **SLIDE** | 0 → 1 | CC 74: the note's own slide with MPE (finger moving up and down the key), otherwise CC 74 on any channel. Also a host's per-note brightness |
| **RAND** | −1 ↔ +1 | A new random value for every note |
| **M1–M4** | 0 → 1 | The four macro knobs |
| **MSEG1, MSEG2** | 0 → 1 | The drawn shapes; restart with each note |

### Destinations and how far +100 % goes

| Destination | What it moves | Full-scale amount |
|---|---|---|
| **E1 POS / E2 POS** | Position (WAVE, FM) or SHAPE (ANALOG) | the whole range |
| **E1 PITCH / E2 PITCH** | Pitch | ±24 semitones (2 octaves) |
| **E1 LEVEL / E2 LEVEL** | Engine level | full level range |
| **E1 WARP / E2 WARP** | Warp (WAVE), PWM (ANALOG) or FM AMT (FM) | the whole range |
| **DETUNE** | Unison detune of both engines | the whole range |
| **F1 CUT / F2 CUT** | Filter cutoff | ±6 octaves |
| **F1 RES** | Filter 1 resonance | the whole range |
| **AMP** | Voice volume | ±100 % (up to double, down to silent) |
| **PAN** | Voice pan | hard left ↔ hard right |

Small amounts go a long way for pitch: +1 % of E1 PITCH is about a quarter of
a semitone, which is the right size for vibrato.

### Reading the knob rings

* The **coloured arc** is the range modulation can push the knob through.
  Sources that only go up (envelopes, velocity, macros) extend it one way;
  LFOs, KEY and RAND extend it both ways.
* The **dot** on the arc is the live position for the most recent note.
* The knob itself still sets the **base value** that modulation starts from.

When several sources hit the same destination, their amounts add up.

---

## 7. MOD page

![Modulation matrix](guide/mod-matrix.png)

### Modulation matrix

Rows are sources and columns are destinations. Each cell is one route.

| Action | Result |
|---|---|
| Drag a cell **up/down** | Set the amount (a drag of about 100 pixels covers −100 % to +100 %) |
| **Shift** + drag | Fine adjustment |
| **Double-click** | Clear the route |
| Hover | Shows the amount as a number |

Bars grow to the right in the main colour for positive amounts and to the left
in orange for negative amounts.

### Sources panel

Draggable chips and live meters for all 16 sources, showing what each is doing for the most
recently played note. It's useful for checking that an LFO is moving, or
how velocity and aftertouch arrive from your keyboard. Bipolar sources rest
in the middle.

### MSEG panel

An MSEG (multi-segment envelope generator) is a modulation shape you draw.
Use it as an envelope with as many stages as you like, or as an LFO with any
shape: a rhythmic gate, a stepped sequence, a bounce, a slow swell.

![MSEG editor](guide/mseg.png)

Choose **MSEG 1** or **MSEG 2** with the tabs in the panel header.

| Action | What it does |
|---|---|
| Click empty space | Add a point (up to 16) |
| Drag a point | Move it. The first and last points stay at the start and end and only move up and down. Points can't pass their neighbours |
| Drag a small diamond ◆ | Bend the segment it sits on: up for a curve that bulges up, down for one that sags. Double-click a diamond to straighten it |
| Double-click or right-click a point | Delete it |
| Hold **Shift** while dragging | Snap to a 1/16 grid in time and level |

Two points at the same time make a vertical jump, which is how the **Square**
and **Steps** shapes are built.

| Control | What it does |
|---|---|
| **ENV / LOOP** | **ENV** plays the shape once per note and then holds its last point. **LOOP** repeats it for as long as the note lasts, like an LFO |
| **TIME** | How long one pass takes, 20 ms to 30 s |
| **SYNC** | Lock the length to the tempo. TIME then picks a note length, from 4 bars to 1/32 |
| **SHAPES** | Start from a ready-made shape: Envelope, Triangle, Ramp up, Ramp down, Pluck, Swell, Square, Steps, Bounce or Flat |

Every note starts its MSEGs from the beginning (legato notes in LEGATO mode
carry on). While a note sounds, a white line shows where the last-played
note is in the shape. Edits are ordinary parameter changes, so **undo**
works on them and they are saved in presets and plugin projects.

The MSEGs output 0 → 1. Route them in the matrix (rows **MSEG1** and
**MSEG2**) or from any knob's right-click menu.

### Envelope and LFO panel

The **MODULATORS** panel next to the MSEG has the same ENV 2, ENV 3, LFO 1,
LFO 2 and MSEG tabs as on the SYNTH page.

---

## 8. ARP page

![ARP page](arp.png)

The arpeggiator turns the keys you hold into a rhythmic sequence of notes.
The pattern underneath decides which steps play, how loud, and at what
transposition.

### Arpeggiator

![Arpeggiator controls](guide/arp-controls.png)

| Control | Range | What it does |
|---|---|---|
| **⏻ Power** (header) | on/off | Turns the arpeggiator on. Switching it on or off releases any sounding notes |
| **MODE** | UP · DOWN · UP/DN · RAND · ORDER · CHORD | The order of the notes (see below) |
| **RATE** | 4 bars … 1/32 | Length of each step, as a note value at the current tempo (default 1/16) |
| **OCTAVES** | 1–4 | How many octaves the pattern climbs through before it starts again |
| **GATE** | 5–100 % | How long each note sounds, as a share of its step. **Tie** (100 %) runs each note into the next |
| **SWING** | 50–75 % | Delays every second step. 50 % is straight, about 66 % is a triplet shuffle, 75 % is the heaviest swing |
| **STEPS** | 1–16 | Pattern length: how many of the 16 steps are used before it repeats |
| **LATCH** | on/off | Keeps the arpeggio playing after you let go. Playing a new chord replaces the latched one |

**Modes**

| Mode | Plays |
|---|---|
| **UP** | Lowest to highest, then up through each extra octave |
| **DOWN** | Highest to lowest |
| **UP/DN** | Up then down, without repeating the top and bottom notes |
| **RAND** | A random held note (and octave) each step |
| **ORDER** | The notes in the order you pressed them |
| **CHORD** | All held notes together on every step, moving up an octave each step when OCTAVES is above 1 |

### Pattern

![Pattern](guide/arp-pattern.png)

Each of the 16 columns is one step. The highlighted column is the step
playing now. Steps beyond the **STEPS** length are dimmed and skipped.

| Row | How to use it |
|---|---|
| **STEP** | Click a pad to turn the step into a **rest** (its light goes out) or back on. The arp still waits for a rest, but doesn't move to the next note |
| **VELOCITY** | Drag up/down across the bars to draw velocities. A step's velocity scales the velocity you played: accents at 100 %, ghost notes at 30–50 % |
| **TRANSPOSE** | Drag or double-click to shift a step by up to ±12 semitones, for octave jumps, fifths and melodic patterns. With a **SCALE** set, the numbers are scale degrees instead (shown as "deg"): +2 is a third in key, +7 an octave in a seven-note scale |

**RANDOMISE** (header) makes a new random pattern: some rests (step 1 always
plays), accents that favour the beat, and occasional transposes (octaves,
fifths and fourths, or scale degrees when a scale is set). Press it until you
like what you hear; **undo** brings back the previous pattern.

**RESET** (header) turns every step on at full velocity with no transpose.

Velocity changes sound strongest when something responds to velocity: the
**VELOCITY** knob in the AMP panel, or a **VELO** route to a filter cutoff.

### Key & chord

![Key and chord memory](guide/arp-key-chord.png)

**SCALE** and **ROOT** keep the arpeggio in key. Any note outside the scale
(from the keys you hold, or after a step's transpose) moves to the nearest
note of the scale; when two are equally near, the lower one wins. Step
transposes count scale degrees. Scales: MAJOR, MINOR, DORIAN, PHRYGIAN,
LYDIAN, MIXOLYDIAN, HARM MINOR, MAJ PENTA, MIN PENTA, BLUES, WHOLE TONE (OFF
leaves notes alone). Octave steps from OCTAVES stay exact.

**CHORD MEMORY** turns each key you press into a stored chord built on that
key, so one finger plays full chords. It works with the arpeggiator on (the
chord's notes become the notes it arpeggiates) and off (the chord plays
directly).

To store a chord, click **LEARN** (it reads PLAY A CHORD…), play the chord
and let go of all its keys. Its shape, relative to its lowest note and up to
two octaves wide, is saved and chord memory switches on. The line underneath
shows the stored chord built on C. The default is a major triad. The chord
is saved in presets.

### Clock

Shows the tempo the arpeggiator follows. In the desktop app you can set it
with the **TEMPO** knob, or click **TAP** in time (four taps or more) to set
it by feel. In the plugin it shows the host's tempo.

### How the arpeggiator keeps time

* **Desktop app:** the first note plays the moment you press a key, and the
  clock runs from there at the tempo.
* **Plugin, with the host playing:** steps line up with the host's beats and
  bars. The first note waits for the next step on the grid, so patterns stay
  in time with your track.
* **Plugin, with the host stopped:** works like the desktop app, at the host's
  tempo.

---

## 9. FX page

![FX slots](guide/fx-slots.png)

Eight effects in an order you choose. Each has a **⏻ power** button in its
header; switched-off effects grey out and use no processing. Turning an
effect back on starts it from silence, so you won't hear an old tail.

**The signal chain**

The row of chips at the top of the page shows the order the sound goes
through, left to right, and the panels below are laid out in the same order.

* **Drag a chip** onto another position to move that effect there.
* **‹ ›** in an effect's header move it one place earlier or later.
* **Click a chip** to switch that effect on or off.

The default order is DRIVE → FILTER → EQ → COMP → CHORUS → PHASER → DELAY →
REVERB. Order matters: drive before the filter gives a classic squelchy
filtered distortion; the filter before drive gives a rawer, buzzier tone;
compressing after the delay pumps the echoes, before it keeps them even.
The order is saved in presets and can be undone like any other change.

| Effect | Controls |
|---|---|
| **DRIVE** | **Type:** SOFT (smooth saturation) · HARD (clipping) · TUBE (warm, uneven, adds even harmonics) · FOLD (wave folding, metallic) · CRUSH (fewer bits and a lower sample rate as DRIVE rises) · RECT (rectifier: adds an octave and grit). **DRIVE** amount · **TONE** (dark ↔ open) · **MIX** (dry/driven blend). The shaping runs 2× oversampled |
| **FILTER** | **Type** LP24 · LP12 · BP · HP · NOTCH · LADDER (the same filters as the synth) · **CUTOFF** · **RESO** · **DRIVE** · **MIX**. It filters the whole mix, so one cutoff sweep moves every note together, unlike the per-voice filters |
| **EQ** | A curve display, then **LOW** shelf gain and **LOW FREQ**, a **MID** bell with **MID FREQ** and **MID Q** (width), and **HIGH** shelf gain and **HIGH FREQ**. Gains ±18 dB |
| **COMP** | **THRESH** −48–0 dB · **RATIO** 1:1–20:1 · **ATTACK** 0.1–100 ms · **RELEASE** 10–1000 ms · **MAKEUP** gain · **MIX** (below 100 % for parallel compression). Stereo-linked with a soft knee; the **GR** meter shows gain reduction |
| **CHORUS** | **RATE** 0.01–10 Hz · **DEPTH** 0–12 ms · **MIX** |
| **PHASER** | **RATE** 0.05–5 Hz · **DEPTH** · **FEEDBACK** (negative and positive give different colours) · **MIX** |
| **DELAY** | **SYNC** switch (header) · **TIME** 10–2000 ms, or a note length when synced · **FEEDBACK** 0–95 % (number of repeats) · **TONE** (darker ↔ brighter repeats) · **PING-PONG** (how strongly echoes bounce left/right) · **MIX** |
| **REVERB** | **DECAY** 0.1–15 s · **DAMPING** (high-frequency absorption) · **PREDELAY** 0–200 ms · **DIFFUSION** (grainy ↔ smooth) · **MOD** (subtle movement in the tail) · **MIX** |

With the delay's **SYNC** on, TIME picks a note value (for example 1/8 D,
the dotted eighth that suits many arpeggios) and follows the tempo. Synced
times longer than 4 seconds are capped at 4 seconds.

### Modulating effects

Any effect knob (except the type switches) can be modulated, through four
**FX modulation slots, FX A–D**. They're the last four columns of the
modulation matrix.

* **Drag a source chip onto an effect knob.** Terranos gives the knob a free
  slot and routes the source to it at +50 % (Shift: −50 %). The knob then
  shows a modulation ring like the synth's knobs.
* **Right-click an effect knob** → **Modulate this…** to give it a slot, then
  set amounts with the sliders in the same menu. **Stop modulating** frees
  the slot.
* On the MOD page, the **FX A–D** menus under the matrix show and change
  which setting each slot moves.

An amount of +100 % moves the setting across its whole range (on a
logarithmic scale for frequencies and times). The knob itself doesn't move,
so your setting stays as you left it. Because the effects work on the
mixed sound, the modulation follows the **most recently played note**'s
sources (its envelopes, LFOs and MSEGs), plus the wheel, aftertouch and
macros. When nothing is playing it eases back to the knob's setting.

Ideas: MSEG 1 in LOOP mode on **FILTER CUTOFF** for a rhythmic filter; a
macro on **REVERB MIX** and **DELAY FEEDBACK** together; the mod wheel on
**DRIVE DRIVE** for a lead that growls when you push it.

### Output section

* **Spectrum analyser** (20 Hz – 20 kHz): frequency content of the output. It
  is tilted by +3 dB per octave so that a natural, balanced sound looks
  roughly flat.
* **Vectorscope:** stereo image. A vertical line is mono; a wide cloud is
  wide stereo; a horizontal spread means out-of-phase content.
* **L / R meters** with peak-hold markers.
* **VOLUME:** the same master volume as in the top bar.

The output has a gentle safety limiter that rounds off peaks above roughly
−3 dBFS, so stacked chords never clip harshly. If you hear it squashing, lower
the volume or the engine levels.

---

## 10. Tempo and sync

Three things can follow the tempo: **LFO 1 and LFO 2** (their SYNC switches),
the **delay** (its SYNC switch) and the **arpeggiator** (always).

* **Desktop app:** set the tempo in the top bar's **TEMPO** box (40–240 BPM),
  with the TEMPO knob on the ARP page, or with **TAP**. The tempo is saved in
  presets.
* **Plugin:** the tempo always comes from the host. Changing the host's tempo
  changes synced LFOs, the delay and the arpeggiator immediately.

**Note values**

| Setting | Length | At 120 BPM |
|---|---|---|
| 4 BARS | 16 beats | 8 s |
| 2 BARS | 8 beats | 4 s |
| 1/1 | 4 beats (one bar) | 2 s |
| 1/2 · 1/2 D · 1/2 T | 2 · 3 · 1⅓ beats | 1 s · 1.5 s · 667 ms |
| 1/4 · 1/4 D · 1/4 T | 1 · 1½ · ⅔ beat | 500 · 750 · 333 ms |
| 1/8 · 1/8 D · 1/8 T | ½ · ¾ · ⅓ beat | 250 · 375 · 167 ms |
| 1/16 · 1/16 D · 1/16 T | ¼ · ⅜ · ⅙ beat | 125 · 188 · 83 ms |
| 1/32 | ⅛ beat | 63 ms |

**D** is dotted (1½ × the note), **T** is triplet (⅔ × the note). A synced
LFO set to 1/4 completes one cycle per beat.

---

## 11. Presets

### Browsing and searching

* **‹ / ›** next to the preset bar step through all presets.
* **Click the preset name**, the **download (⤓) icon** or press **⌘F /
  Ctrl+F** to open the **Presets** browser. Click a name to load it.
* Loading a preset releases any held notes.

![Preset browser](guide/preset-browser.png)

| In the browser | What it does |
|---|---|
| **Search box** | Shows presets whose name, category or tags contain every word you type, in any order and any case: `fm keys`, `dark bass`, `vocal`. Press **Enter** to load the first match |
| **Tag buttons** | Click tags to show only presets that have **all** of them (for example *warm* + *vintage*). **clear tags** turns them all off |
| **Favourites only** | Shows just your starred presets |
| **☆ next to a name** | Adds that preset to your favourites (☆ turns solid), or removes it |

The count above the list ("3 of 68 presets") shows how much the filters let
through. Results stay grouped by category.

**Favourites** are also set with the star next to the undo/redo buttons, for
the preset that's loaded. They're kept in `~/.terranos/favourites.json`, so
the desktop app and the plugin share them, and they survive updates.

**Tags** describe a sound (*warm*, *evolving*, *fm*, *granular*,
*tempo sync*…). Every factory preset has a few. Give your own presets tags
when you save them (below).

### Random sounds

The **die** in the top bar builds a brand-new sound: random engine types,
tables or samples, warp, unison, a low-pass or ladder filter with an envelope
on it, plucky or pad-like envelopes, a few modulation routes, and some
effects. It's random within limits chosen to keep the result playable, so
it's a good way to find a starting point. The four macros are routed as in the
factory presets.

**Shift-click** the die to **vary** the current sound instead: every
continuous setting (levels, positions, cutoffs, envelope times, effect
amounts…) moves a little, while engine types, tables, filter types, switches
and routings stay as they are. Press it a few times to wander away from a
preset gradually.

Either way:

* Your **volume**, **tempo**, **arpeggiator** pattern and settings, **MPE**,
  oversampling, voice mode and bend range are left alone.
* The preset bar shows *Random 1234* (or *Name (varied)*) until you load or
  save a preset.
* Each press is **one undo step**, so ⌘Z takes you straight back.
* **Save** it like any other preset to keep it.

### Factory presets

| Preset | Category | Character |
|---|---|---|
| Init | Init | A plain starting point: one sine wavetable engine, nothing routed |
| Prism Pad | Pad | Slow, wide pad; envelope- and LFO-driven wavetable motion, chorus and long reverb |
| Hyper Lead | Lead | Seven-voice supersaw lead, legato with glide, vibrato and delay |
| Vox Morph | Pad | Vowel table swept by a slow LFO; the mod wheel adds more vowel movement |
| FM Glass Keys | Keys | Velocity-sensitive bell piano built from the FM Bells wavetable |
| Sync Growl | Bass | Mono sync bass with filter and warp envelopes and drive |
| Digital Pluck | Pluck | Short crushed pluck with a snappy filter envelope and ping-pong delay |
| Drawbar Drift | Keys | Organ with vibrato and chorus; the mod wheel changes the registration |
| Fold Bass | Bass | Mono wavefold bass; velocity and envelope add bite |
| Chaos Atmos | Atmos | Evolving random-spectrum texture with sample-and-hold motion and a huge reverb |
| Comb Strings | Pad | Comb-filtered string ensemble with gentle movement |
| Pulse Arp Bass | Bass | Pulse-width bass, short and punchy, ideal for sequenced lines |
| Analog Brass | Lead | Two ANALOG engines (detuned saws and a sub pulse) with a brassy filter envelope |
| FM Tine Piano | Keys | Two FM engines: an electric piano whose brightness follows the envelope and your velocity |
| Synced Wobble | Bass | ANALOG bass with an LFO synced to 1/8 opening the filter; drive |
| Granular Choir | Pad | GRANULAR engine on Vox Choir, slowly scanning and scattered, over a vowel wavetable; chorus and reverb |
| Bell Sampler | Keys | Two SAMPLER engines: the glass bell with a plucked string an octave below, velocity-sensitive |
| Arp Sequence | Sequence | Arpeggiator in UP/DN over two octaves with rests, accents, octave and fifth steps, and a synced dotted-eighth delay |

**Drones** are made to be held: press one or two keys (a root and its fifth
or octave works well) and let the sound unfold. They fade in over a few
seconds, sustain fully and take many seconds to die away. Tagged *drone*.

| Preset | Category | Character |
|---|---|---|
| Deep Earth | Drone | Dark, slowly breathing sub drone: harmonic wavetable over an ANALOG sub an octave down, a resonant ladder filter drifting on a 25-second LFO, long dark reverb |
| Tidal Drone | Drone | FM drone that swells and recedes like a tide: MSEG 2 loops a 16-second rise and fall through the FM depth, filter and a vowel layer a fifth up |
| Monolith | Drone | Heavy, gritty drone: comb table with mirror warp swaying slowly, a fold layer an octave down, tube drive and a tempo-synced feedback delay |
| Singing Bowls | Drone | Two GRANULAR layers frozen on the Glass Bell's ring, an octave apart and slightly detuned so they beat, in a 12-second reverb |
| Choir of Ghosts | Drone | Frozen, scattered grains of the Vox Choir with pitch jitter, over a soft vowel pad, both drifting on slow LFOs |
| Solar Hum | Drone | Warm ANALOG hum: seven nearly-unison voices beating slowly, a fifth above, a resonant ladder filter and a slow phaser |

**Ambient pads** move slowly on their own, so long notes and chords keep
changing. Tagged *ambient*.

| Preset | Category | Character |
|---|---|---|
| Aurora | Pad | Bright, shimmering curtain: vowel and harmonic tables an octave apart, drifting against each other on a 12-second MSEG loop; chorus, delay and reverb |
| Glass Cathedral | Pad | Glassy FM pad with a soft swell into the FM depth, a high harmonic layer, wide ping-pong echoes and a 13-second reverb |
| Slow Bloom | Pad | Starts dark and blooms over about six seconds as ENV 3 opens the filter and moves the table; play softly for a gentler bloom |
| Frozen Lake | Pad | Cold, crystalline texture: dense, scattered, jittered grains of the Glass Bell over a comb layer; long echoes |
| Velvet Dusk | Pad | Classic warm analog strings-pad: detuned ANALOG saws, a gentle filter swell, slow vibrato and a deep chorus |
| Night Sky | Pad | Dark and twinkling: random steps move the chaos table and filter, each note sits at a random place in the stereo field, long dark echoes |
| Windswept | Texture | Wind and breath: granular Breath noise through a band-pass filter swept by two slow LFOs, with a soft vowel tone underneath |
| Underwater | Texture | Murky, wobbling drift: a resonant ladder filter, slow pitch wobble, deep chorus and phaser |

Search for *drone* or *ambient* in the preset browser, or click those tags,
to see them together.

### The preset library

Thirty-six more sounds cover the everyday jobs in a track. They all follow
the same rules, so they feel consistent under your hands:

* **Velocity** always does something: level, brightness or both.
* The **mod wheel** always adds a useful change for that sound (brightness,
  growl, movement, detune, a second layer), so it's worth reaching for.
* **Aftertouch** swells or brightens the sustained sounds.
* The four **macros** keep their usual jobs (TONE, MORPH, WARP, WIDTH).
* Levels are matched, so switching presets doesn't make you reach for the
  volume.

| Preset | Category | Character · *mod wheel* |
|---|---|---|
| Sub Foundation | Bass | Clean, solid sub with a quiet octave layer; legato glide · *brings in the octave* |
| Reese Rumble | Bass | Detuned saw bass whose beating drifts slowly; ladder filter and soft drive · *opens the filter* |
| Acid Squelch | Bass | Resonant ladder bass with a snappy filter envelope, slides between held notes · *more resonance* |
| Growl Machine | Bass | Talking, sync-warped bass on a 1/4-triplet LFO, fold layer and drive · *more fold* |
| FM Punch Bass | Bass | Tight FM attack over a sine sub, made for funk and house · *more FM bite* |
| Rubber Bass | Bass | Bouncy pulse bass with a quick pitch blip at the start of each note · *pulse width* |
| Silk Lead | Lead | Smooth, singing legato lead with delayed echoes · *brighter tone*; aftertouch opens the filter |
| Neon Saw Lead | Lead | Bright, wide supersaw lead for trance and pop · *more detune* |
| Vintage Mono Lead | Lead | Fat saw-and-square monosynth lead with glide · *opens the filter* |
| Whistler | Lead | Pure, airy sine whistle with breath noise and vibrato · *sine to triangle*; aftertouch swells |
| Screamer | Lead | Distorted, wave-folded rock lead · *more warp*; aftertouch moves the table |
| Dream Electric | Keys | FM electric piano with auto-pan, chorus and phaser · *more bark* |
| Felt Keys | Keys | Soft, intimate, piano-like keys that brighten with velocity · *brighter* |
| Funk Clav | Keys | Percussive pulse clav, compressed and snappy · *thinner pulse* |
| Music Box | Keys | Delicate FM bell with echoes · *more shimmer* |
| Gospel Drawbars | Keys | Drawbar organ with a rotary-style wobble, chorus and a touch of drive · *more drawbars* |
| Crystal Pluck | Pluck | Bright, glassy pop pluck with echoes · *table sweep* |
| Kalimba | Pluck | Warm FM thumb-piano · *more metallic* |
| Harp Glimmer | Pluck | The plucked-string sample with a shimmering harmonic layer · *brings in the shimmer* |
| Marimba Wood | Pluck | Wooden mallet with a bright strike · *softer mallet* |
| Dew Drops | Pluck | Water-drop sine blips with a pitch drop and echoes · *darker* |
| Hollow Strings | Pad | Airy comb-filtered string pad · *second layer moves* |
| Warm Blanket | Pad | Lush, soft analog pad · *opens the filter* |
| Vocal Ensemble | Pad | Wide vowel choir pad · *changes the vowel*; aftertouch swells |
| Pulse Motion Pad | Pad | Pad gated by a tempo-synced rhythm drawn in MSEG 1 · *opens the filter* |
| Synth Brass Stab | Brass | 80s analog brass with a punchy filter swell · *brighter* |
| String Section | Strings | Ensemble of detuned saws with gentle vibrato · *wider ensemble* |
| Legato Cello | Strings | Expressive solo string line with slow glide and vibrato · *brighter*; aftertouch too |
| Berlin School | Sequence | Classic 1/16 sequencer bass-line with a slowly sweeping resonant filter (arp on) · *more resonance* |
| Trance Gate | Sequence | Supersaw chords chopped into a 1/16 gate rhythm (arp CHORD mode) · *brighter* |
| Pentatonic Rain | Sequence | Random notes in A minor pentatonic from chord memory, over three octaves · *bell layer* |
| Synthwave Arp | Sequence | 80s up/down pulse arpeggio with chorus and echoes · *brighter* |
| Riser | FX | Eight-second noise-and-supersaw build-up: pitch, brightness and width rise together · *more resonance* |
| Impact Drop | FX | Downlifter: a falling boom with noise and a long tail · *darker* |
| Laser Zap | FX | Retro sync-warp laser · *more warp* |
| Radio Static | FX | Crushed, crackling lo-fi noise texture · *opens the filter* |

The sequence presets switch the **arpeggiator** on: hold a note or chord.
They follow the tempo (the host's in a plugin).

### Saving

1. Click the **upload (⤒) icon** at the left of the preset bar.
2. Type a name (it starts with the current preset's name).
3. Optionally type **tags** in the second box, separated by commas (`warm,
   pad, evolving`). They start as the current preset's tags.
4. Press **Enter** or click **Save**.

Presets are saved to **`~/.terranos/presets/`** as `<name>.json` and appear in
the **User** category of both the app and the plugin. Saving with an existing
name replaces that file. Saved presets load every time Terranos starts.

Preset files are plain JSON and store only the settings that differ from the
defaults, so they're small and easy to share or edit by hand:

```json
{
  "name": "My Pad",
  "category": "User",
  "values": {
    "amp.a": 0.9,
    "eng1.table": 12.0,
    "eng1.unison": 5.0,
    "mod.2.0": 0.35
  },
  "tables": {
    "eng1": "My Wavetable"
  },
  "tags": ["warm", "pad"]
}
```

* Matrix routes are stored as `mod.<source>.<destination>`, numbered in the
  order of the tables in [section 6](#6-modulation-in-depth), starting from 0.
  For example, `mod.2.0` is LFO 1 → E1 POS.
* `tables` appears only when an engine uses an imported table; Terranos uses
  the name to find the table again.

---

## 12. Playing Terranos

### Computer keyboard

The keys are laid out like a piano, starting at C:

```
  W   E       T   Y   U       O   P
A   S   D   F   G   H   J   K   L   ;
C   D   E   F   G   A   B   C   D   E   (white keys)
 C♯  D♯      F♯  G♯  A♯      C♯  D♯     (black keys)
```

* The **A** key plays the C of the current octave (C4, middle C, at start-up).
* **Z** = octave down, **X** = octave up (C0 to C8).
* Computer-key notes use velocity 100.
* Keys don't play while you're typing in a text box (for example the preset
  name).
* In a plugin, some hosts keep these keys for their own shortcuts.

### MIDI

Connect a controller in the settings window (⚙), or play through your host
when Terranos is a plugin. Terranos responds on **all MIDI channels** to:

| Message | Effect |
|---|---|
| Note on / off | Play notes with velocity (through the arpeggiator when it's on) |
| Pitch bend | Bends by the **BEND** range (with MPE on, channels 2–16 bend only their own notes) |
| CC 1 (mod wheel) | Sets the on-screen MOD wheel and the WHEEL source |
| CC 64 (sustain pedal) | Holds released notes until the pedal comes up |
| Channel aftertouch | The AFTER source |
| Polyphonic aftertouch | The AFTER source, for that key only |
| CC 74 | The SLIDE source |
| CC 123 (all notes off) | Releases everything and stops the arpeggiator |

### MPE

MPE (MIDI Polyphonic Expression) controllers, such as a ROLI Seaboard,
LinnStrument, Sensel Morph, Osmose or an MPE-capable app, give every note
its own pitch bend, pressure and slide, so you can bend one note of a
chord, swell another and brighten a third.

Turn on **MPE** in the **VOICE** panel and set your controller to MPE (lower
zone: master channel 1, notes on channels 2–16).

| Per note | Comes from | Does |
|---|---|---|
| Pitch | Pitch bend on the note's channel | Bends just that note by up to **MPE BEND** (±1–96 semitones, default ±48, the MPE standard; match it to your controller) |
| Pressure | Channel pressure on the note's channel | The note's **AFTER** source |
| Slide | CC 74 on the note's channel | The note's **SLIDE** source |

Messages on channel 1 still act on everything: its pitch bend uses the normal
**BEND** range, and its pressure, CC 74, mod wheel and sustain are global.

Pressure and slide do nothing until you route them. Good starting points:
**AFTER → AMP** or **AFTER → F1 CUT** for swells, **SLIDE → E1 POS** to
scan the wavetable, **SLIDE → F1 CUT** for brightness. Drag the AFTER and
SLIDE chips next to the keyboard onto any knob.

Notes:

* The arpeggiator plays notes on one channel, so per-note expression doesn't
  carry through it.
* In MONO and LEGATO modes the single voice follows the channel of the note
  that's sounding.
* As a plugin, Terranos accepts MPE MIDI and also the host's own per-note
  expressions: CLAP and VST3 note expressions for tuning (pitch), pressure
  (AFTER) and brightness (SLIDE) work with MPE switched off.

<a id="midi-learn"></a>
### MIDI learn

Link any knob to a knob, fader or pedal on your MIDI controller:

![MIDI learn menu and a knob waiting for a controller](guide/midi-learn.png)

1. **Right-click** the knob in Terranos and choose **MIDI learn…**. The knob
   gets a pulsing outline and the words **MOVE A CONTROL**.
2. Move a control on your MIDI device. Terranos links the first controller it
   sees, and the status line says which one (for example *MIDI CC 74 now
   controls Cutoff*).

From then on, that controller moves the knob across its whole range. Knobs
with a logarithmic feel (cutoff, LFO rate, envelope times) follow the
controller the same way, so the middle of the controller's travel is the
middle of the knob's. A controller drives one knob, and a knob listens to one
controller; learning again replaces the old link.

* **Cancel** a learn with **Esc** or right-click → **Cancel MIDI learn**.
* **Remove** a link with right-click → **Forget CC n**.
* Hover over a linked knob to see its controller number.
* Learned controllers no longer do their usual job: if you learn CC 1 (the
  mod wheel) or CC 64 (sustain) to a knob, they drive that knob instead.
  Controllers 120–127 (MIDI's channel-mode messages) can't be learned.
* Links work on every MIDI channel.

The desktop app remembers links between launches; the plugin saves them with
your project.

---

## 13. Audio and MIDI settings

In the desktop app, click **⚙** in the top-right corner.

| Setting | What it does |
|---|---|
| Status line | The active device and sample rate, or why audio isn't running |
| **Output** | Choose an audio output. *System default* follows your OS setting. Changing it restarts audio immediately |
| **MIDI input** | Choose a MIDI port, or *None* |
| **Restart audio** | Reopen the current output (for example after waking from sleep) |
| **Refresh devices** | Re-scan for newly connected audio or MIDI devices |
| **Panic (all notes off)** | Silence stuck notes |

### Window size

The window is resizable: drag its corner and the whole interface scales with
it, staying sharp at any size (it is drawn as vector graphics on the GPU), down
to half its standard size (724 × 470). It opens at 75% the first time and at
the size you left it after that. If the window's shape differs from the
interface's, the interface is centred with a border on two sides.

### Remembered between launches

The desktop app remembers:

| What | Notes |
|---|---|
| **Audio output** and **MIDI input** | By name, so they're found again even if their numbers change. If one isn't connected, Terranos uses the system default (or no MIDI) and keeps your choice for next time it's plugged in |
| **Favourites** | In `~/.terranos/favourites.json`, shared with the plugin |
| **The sound** | Exactly as you left it, edits you didn't save to a preset included, under the name of the preset you last loaded or saved. A preset named on the command line (`--preset`) starts from that preset instead |
| **Window size** | The window reopens at the size you left it |
| **MIDI-learn links** | |

Settings are saved to **`~/.terranos/settings.json`** a moment after you change
something, and when you quit; the sound goes to
**`~/.terranos/session.ichosstate`** every 10 seconds and when you quit.
Options on the command line ([section 16](#16-command-line-options)) win over
saved settings for that launch. To start fresh, quit Terranos and delete
both files.

---

## 14. Using Terranos as a plugin

![Terranos in a plugin host](plugin.png)

Terranos runs inside a DAW as a **CLAP**, **VST3** or **Audio Unit** (AU)
instrument, with the full interface. Which one to use depends on your host:

| Format | Hosts (examples) | Systems |
|---|---|---|
| **CLAP** | Bitwig Studio, REAPER, FL Studio, Studio One | macOS, Linux, Windows |
| **VST3** | Ableton Live, Cubase, FL Studio, Studio One, REAPER, Bitwig Studio | macOS, Linux, Windows |
| **AU** | Logic Pro, GarageBand, Ableton Live, MainStage | macOS only |

The three are the same plugin, built by Ichos (the AU wraps the CLAP version
with the open-source **clap-wrapper** project), so sounds, presets and
behaviour are identical. Pro Tools (AAX) isn't supported.

### Build and install

Install the Ichos bundler once, from this folder:

```bash
cargo install --path ../Ichos/crates/cargo-ichos
```

Then:

```bash
cargo ichos install terranos --release
```

builds CLAP and VST3 (plus LV2 on Linux, and AU on macOS; AU needs CMake
and the Xcode command-line tools) and installs them:

| System | Installed to |
|---|---|
| macOS | `~/Library/Audio/Plug-Ins/CLAP/Terranos.clap`, `…/VST3/Terranos.vst3`, `…/Components/Terranos.component` |
| Linux | `~/.clap/Terranos.clap`, `~/.vst3/Terranos.vst3`, `~/.lv2/Terranos.lv2` |
| Windows | `%COMMONPROGRAMFILES%\CLAP`, `%COMMONPROGRAMFILES%\VST3` |

`cargo ichos bundle terranos --release` builds without installing (the bundles
are in `target/bundled/`). On macOS, check the AU with `auval -v aumu Trns Trrn`.

Then rescan plugins in your host and add **Terranos** (vendor Terranos) to an
instrument track.

### What's different in the plugin

* **Tempo** comes from the host. The top bar shows it, labelled **HOST**,
  and the arpeggiator lines up with the host's beats while it plays.
* **⚙** opens plugin settings: **Panic**. Resize the plugin window from its
  corner; the interface scales with it.
  There are no audio-device settings; the host handles audio and MIDI.
* **Notes** come from the host's MIDI or note track. The on-screen keyboard
  and computer keys also play.
* **MIDI learn** works the same way and the links are saved with your
  project. **Undo/redo** buttons work too; the keyboard shortcuts may go to
  your host instead.

### Automation

All of Terranos's parameters (608) can be automated. They're grouped by
section and named so they're easy to find in a host's list, for example
*Engine 1 Position*, *Filter 1 Cutoff*, *Mod LFO 1 > F1 CUT*,
*Arpeggiator On* and *Arp Step 3 Velocity*. Changes you make in Terranos's
window are reported to the host, so it can record them and knows the project
has changed.

### Saving with your project

The host saves the complete sound with the project, including the preset
name and any imported tables by name. To open the project on another
computer, copy your imported `.wav` files into `~/.terranos/wavetables/` there
too.

> The plugin builds are new. The CLAP has been tested in a CLAP test host and
> the VST3 passes Steinberg's VST3 validator (47 of 47 tests), with its editor
> opening in Steinberg's sample host, on Linux. The AU builds only on macOS
> and hasn't been tested yet. If something misbehaves in your DAW, the
> troubleshooting table below covers the common cases.

---

## 15. Sound design walkthroughs

Start each walkthrough from **Init**, using the preset browser.

### A. A classic filter-sweep bass

1. **ANALOG** engine type, **SHAPE** 50 % (saw). **COARSE** −12.
2. **VOICE**: MONO, **GLIDE** ≈ 40 ms.
3. **Filter 1**: LP24, **CUTOFF** ≈ 300 Hz, **RESO** ≈ 40 %.
4. **MODULATORS → ENV 2**: attack at minimum, decay ≈ 250 ms, sustain ≈ 10 %.
5. Right-click filter 1 **CUTOFF** and set **ENV 2** to about +50 %. Every note
   now opens with a "wow".
6. **AMP**: sustain 100 %, release ≈ 80 ms.
7. Optional: turn on **DRIVE** on the FX page.

### B. An evolving wavetable pad

1. **TABLE**: Harmonic Sweep, **UNISON** 5, **DETUNE** ≈ 30 %, **SPREAD** ≈ 80 %.
2. **AMP**: attack ≈ 1 s, release ≈ 2 s.
3. **MODULATORS → LFO 1**: SIN, **RATE** ≈ 0.15 Hz, **RETRIG** off.
4. Right-click **POSITION** and set **LFO 1** to about +40 %. Watch the
   wavetable view scan back and forth.
5. Turn on **Engine 2**: **TABLE** Vowels, **COARSE** +12, **LEVEL** ≈ 50 %.
6. Route **LFO 2** (SIN, 0.3 Hz) to **PAN** at about +30 % for stereo drift.
7. FX: **CHORUS** on, **REVERB** on with **DECAY** ≈ 5 s and **MIX** ≈ 40 %.

### C. A velocity-sensitive pluck

1. **TABLE**: Digital, **POSITION** ≈ 35 %.
2. **AMP**: attack minimum, decay ≈ 450 ms, sustain 0 %, release ≈ 300 ms,
   **VELOCITY** ≈ 80 %.
3. **Filter 1**: LP24, **CUTOFF** ≈ 500 Hz, **RESO** ≈ 50 %.
4. **ENV 2**: decay ≈ 250 ms, sustain 0 %; route it to **F1 CUT** at about +60 %.
5. On the MOD page, route **VELO → F1 CUT** at about +30 % so harder hits
   sound brighter.
6. FX: **DELAY** on with **SYNC** on, **TIME** 1/8 D, **FEEDBACK** ≈ 45 %.

### D. Expressive control with macros

1. Load any factory preset except Init; the macros are already wired.
2. Turn **TONE** for brightness, **MORPH** to scan both engines, **WARP** to
   add warp character and **WIDTH** for a fatter stack.
3. On the MOD page, add more routes in rows **M1–M4**. For example, also send
   **M1 (TONE)** to **F1 RES** at about +20 % so opening the filter adds bite.

### E. Hard-sync lead

1. **TABLE**: Basic Shapes at the saw position (≈ 67 %).
2. **WARP MODE**: SYNC, **WARP** ≈ 10 %.
3. **ENV 2**: decay ≈ 600 ms, sustain ≈ 20 %; route to **E1 WARP** at about +60 %.
4. **VOICE**: LEGATO, **GLIDE** ≈ 60 ms.
5. Route **WHEEL → E1 WARP** at about +40 % so the mod wheel pushes the sync
   further.
6. Route **LFO 1** (SIN, ≈ 5.5 Hz, RETRIG off) to **E1 PITCH** at about +1 %
   for vibrato.

### F. An FM electric piano

1. **FM** engine type, **TABLE** Basic Shapes, **POSITION** 0 % (sine),
   **FM RATIO** 1, **FM AMT** ≈ 10 %.
2. **ENV 2**: attack minimum, decay ≈ 900 ms, sustain ≈ 5 %. Route **ENV 2 →
   E1 WARP** at about +35 %: each note starts bright and mellows.
3. Route **VELO → E1 WARP** at about +25 % so harder playing sounds brighter.
4. **AMP**: attack minimum, decay ≈ 2.5 s, sustain ≈ 25 %, **VELOCITY** ≈ 75 %.
5. For the "tine", turn on **Engine 2** as FM with **FM RATIO** 13, a low
   **LEVEL**, and route **ENV 2 → E2 LEVEL** so it only sounds at the attack.
6. FX: **CHORUS** on for movement.

### G. A tempo-synced arpeggio

1. Start from **Digital Pluck** (or walkthrough C).
2. On the ARP page, switch the arpeggiator on: **MODE** UP/DN, **RATE** 1/16,
   **OCTAVES** 2, **GATE** ≈ 45 %.
3. In the pattern, click steps 3, 7, 11 and 14 to make rests. Draw lower
   velocities on the even steps for accents on the beat.
4. Set step 13's **TRANSPOSE** to +12 for an octave jump.
5. Add a little **SWING** (≈ 55–60 %).
6. FX: **DELAY** with **SYNC** on and **TIME** 1/8 D.
7. Hold a chord. Turn **LATCH** on to keep it playing while you tweak the
   filter.

---

## 16. Command-line options

These apply to the desktop app. Pass options after `--`, for example
`cargo run --release -- --preset "Prism Pad"`.

| Option | Effect |
|---|---|
| `--list-devices` | Print audio outputs and MIDI inputs with their numbers, then exit |
| `--device N` | Start on audio output number N |
| `--midi N` | Connect MIDI input number N |
| `--preset "NAME"` | Start with this preset (factory or saved) |
| `--page synth\|mod\|arp\|fx` | Start on this page |
| `--no-audio` | Don't open an audio device (preview mode) |
| `--render FILE.wav` | Render a 9-second demo phrase to a WAV file without opening the window; combine with `--preset` |
| `--demo` | Hold a chord at start-up (handy for checking visuals) |

`--device`, `--midi` and `--preset` override the saved settings for that launch
([section 13](#13-audio-and-midi-settings)). Runs with `--screenshot` don't
read or change saved settings.

---

## 17. Troubleshooting

| Problem | Things to check |
|---|---|
| **No sound** | Open ⚙: does the status say *preview mode*? Choose a different **Output** or click **Restart audio**. Check **VOLUME**, that at least one engine's **⏻** is on with **LEVEL** above 0, and that the **AMP** sustain isn't 0 for held notes |
| **A filter makes everything silent** | Filter 1 **CUTOFF** may be very low with LP24, or filter 2 may be a low-pass at a low cutoff in SERIAL. Try **F1 ONLY** routing |
| **Arp is on but nothing plays** | Hold at least one key (or turn on **LATCH** and play a chord). Check that some steps within the **STEPS** length are lit. In a plugin with the host playing, the first note waits for the next step |
| **Arp notes are cut very short** | Raise **GATE**, or lengthen the **AMP** decay/sustain |
| **Synced LFO or delay doesn't follow the tempo** | Check its **SYNC** switch. In the plugin, check the host's tempo |
| **Import says the file can't be read** | Terranos reads uncompressed `.wav` only (PCM up to 32-bit, or 32-bit float). Convert MP3, AIFF or compressed WAV files first. Files over 64 MB of audio are refused |
| **"only 16 imported tables fit"** | Remove a table (right-click TABLE → Remove) or delete files from `~/.terranos/wavetables/` |
| **A preset plays Basic Shapes instead of my table** | The imported table it used is no longer in `~/.terranos/wavetables/` (or was renamed). Copy the file back |
| **Plugin doesn't appear in the host** | Rescan plugins. Check the bundle is in the folder in [section 14](#14-using-terranos-as-a-plugin) and that the host supports that format (Logic needs the AU, Ableton Live and Cubase the VST3). On macOS, if you copied a bundle from elsewhere, run `xattr -dr com.apple.quarantine` on it |
| **Audio Unit missing in Logic** | Run `auval -v aumu Trns Trrn` in Terminal and look for *AU VALIDATION SUCCEEDED*. Then in Logic open **Settings → Plug-in Manager** and click **Reset & Rescan Selection** for Terranos |
| **`build-formats.sh` fails at the cmake step** | Install CMake 3.21+ and a C++ compiler (`xcode-select --install` on macOS). The first run needs internet access to download the SDKs |
| **Plugin window is blank or tiny** | Drag the window's corner to resize it. If the host's graphics can't run the GPU interface, the simpler crug interface opens instead (it needs OpenGL) |
| **Computer keys don't play** | Click on an empty part of the window so no text box has focus. Check the octave with **Z/X**. In a plugin, your host may be using those keys |
| **MIDI keyboard doesn't play** | Select it under **MIDI input** in ⚙; click **Refresh devices** if you plugged it in after launching |
| **MIDI learn doesn't respond** | Check the MIDI input is selected (⚙) and that the keyboard plays notes. Move the control a little after choosing **MIDI learn…**; some controllers only send when moved. Controllers 120–127 can't be learned |
| **A pedal or the mod wheel stopped working** | It was learned to a knob. Right-click that knob (hover shows the CC) → **Forget CC n** |
| **Terranos opens with odd devices or size** | Quit, delete `~/.terranos/settings.json`, and start again |
| **Terranos opens with a sound you don't want** | Load any preset, or quit and delete `~/.terranos/session.ichosstate` |
| **Stuck notes** | ⚙ → **Panic**, or load a preset |
| **Crackles or dropouts** | Use a `--release` build. Set oversampling (VOICE panel) to **2×** or **1×**. Lower **UNISON** on both engines or play fewer notes; seven-voice unison on both engines across 16 notes, with warp or FM at 4×, is the heaviest case |
| **Clicks on the 17th note** | All 16 voices are in use, so the oldest is being stolen; shorten the release or play fewer notes |
| **Harsh high notes with warp or FM** | Set oversampling (VOICE panel) to **2×** or **4×**. Hard **SYNC** stays a little gritty on the very top notes even at 4× (its sharp edges are hard to tame); reduce **WARP** there |
| **Sound is squashed** | The output safety limiter is working; lower **VOLUME** or the engine levels |
| **Saved presets missing** | They're in `~/.terranos/presets/` as `.json` files; check that the file is there and is valid JSON |

---

## 18. Reference tables

### Default values (Init)

| Section | Default |
|---|---|
| Engine 1 | on, WAVE, Basic Shapes, position 0 %, level 80 %, unison 1, detune 20 %, spread 60 %, FM ratio 1 |
| Engine 2 | off, WAVE, Harmonic Sweep, otherwise as Engine 1 |
| Filter 1 | LP24, 2.4 kHz, resonance 20 % |
| Filter 2 | HP, 40 Hz, resonance 20 % |
| Routing | F1 ONLY |
| Amp envelope | A 5 ms · D 400 ms · S 80 % · R 350 ms · velocity 50 % |
| ENV 2 | A 10 ms · D 600 ms · S 20 % · R 500 ms |
| ENV 3 | A 800 ms · D 1.5 s · S 50 % · R 1.2 s |
| LFO 1 | sine, 0.8 Hz, retrigger on, sync off (1/4 when synced) |
| LFO 2 | triangle, 5 Hz, retrigger on, sync off (1/4 when synced) |
| Voice | poly, glide off, bend ±2 semitones, oversampling 2× |
| Tempo | 120 BPM |
| Arpeggiator | off · UP · 1/16 · 1 octave · gate 60 % · no swing · 16 steps, all on, full velocity · latch off |
| FX | Delay and Reverb on; the rest off; default order Drive → Filter → EQ → Comp → Chorus → Phaser → Delay → Reverb; delay sync off (1/8 D when synced); FX A–D unassigned |
| Volume | 80 % |

### Limits

| Item | Value |
|---|---|
| Polyphony | 16 voices |
| Unison | 7 oscillators per engine |
| Factory wavetables | 12 tables × 32 frames |
| Imported or drawn wavetables | 16 tables × up to 256 frames |
| Modulation | 16 sources × 18 destinations (14 synth + FX A–D) |
| MSEG | 2 shapes, 2–16 points each, 20 ms – 30 s or 4 bars – 1/32 synced |
| Envelope times | 1 ms – 8 s |
| LFO rate | 0.02 – 20 Hz, or 4 bars – 1/32 synced |
| Delay time | 10 ms – 2 s, or up to 4 s synced |
| Tempo (desktop) | 40 – 240 BPM |
| Arpeggiator | 16 steps, 1–4 octaves, up to 32 held keys |
| Plugin formats | CLAP, VST3, AU (macOS) |
| Plugin parameters | 608 |
| Effects | 8, any order; 4 FX modulation slots |
| Samples | 4 built-in + 16 of yours, up to 20 s each; 24 grains per note |
| Keyboard range | C2 – C7 on screen; full MIDI range via MIDI or Z/X |
