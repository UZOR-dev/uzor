# Composer in Uzor Studio

All three scores use the Rust [composer](../../composer.rs) and [DSP](../../composer/dsp.rs)
on native and WebAssembly hosts. The instruments use oscillators, seeded noise,
filters, delays and a feedback delay network. No input recording is needed.

| ID | Session | Tempo | Key | Length |
| --- | --- | --- | --- | --- |
| `phase54` | PHASE 54 · acid techno | 135 BPM | F♯ minor | 54 beats |
| `volta16` | VOLTA 16 · hardtek | 160 BPM | G minor | 64 beats |
| `rally` | APEX 50 · rally house | 125 BPM | F minor | 50 beats |

## Print a project

Set `$studio` to the installed native development executable and `$root`
to an existing directory. Each print requires a new directory. The tempo,
harmonic progression, slide pattern and arrangement belong to the selected
song. The seed varies noise and performance details.

~~~powershell
& $studio --compose "$root/Phase" phase54
& $studio --compose "$root/Volta" volta16
& $studio --compose "$root/Apex" rally --seed 125050 --tone 1 --drive 1
& $studio --project "$root/Apex" --feed stage --library $root --dev
& $studio --score "$root/Phase/score.json" --feed desk/composer --dev
& $studio --project "$root/Volta" --feed stage --movie "$root/Film" 0 720
~~~

Each starter session runs for 24 seconds, or 1,152,000 stereo positions at
48 kHz and 720 frames at 30 fps. PHASE and APEX end on a half bar. Their
sources have silent padding to the next full bar. The score trims it at
the exact sample. The timeline can still extend or shorten a project.

- `score.json` contains the versioned recipe, grid, stage and analysis.
  Open this file alone to synthesize the parts. A saved revision from the
  capture library works in the same way. Keep any added film reel alongside it.
- `pattern.json` is the event log of the initial print. It includes note
  positions, velocities, timing cues and per-bar masks. `preview.wav` is its
  mixed 16-bit stereo output. Neither file changes while editing a revision.
- `Parts/` holds an independent score and five stereo float32 WAV files.
  Open it with `--project "$root/Apex/Parts"` to work from a fixed take.
  To print an edited mix and individual channel WAVs use `--score REVISION
  --tracks NEW_DIR START COUNT` in frames.

## Play and edit

Press **C** for Composer, **A** for the [notes](../../ANALYSIS.md), **T**
for the timeline and **Space** for transport. The console is a regular
[feed](../../LIVE.md) called `desk/composer`. Use `desk/art/tach` for the
peak meter and `desk/art/road` for the mountain pass. The stage in each
JSON file schedules the same feeds by beat. Changing the editor view
leaves an explicitly connected output in place.

On a stopped, unpinned recipe, **Tone** changes the acid filter cutoff or the colour of the
house voices. **Drive** controls saturation in the synthesis chain.
Both take multipliers from 0.5 to 1.6. Drag vertically and release to commit.
**Seed** advances a 32-bit unsigned integer. **Reset** restores all three
source settings and keeps pattern edits, automation and the arrangement.

A step cycles through rest, normal and accented. A pad or rhythm expression
changes the source pattern for the current bar, including steps before the
playhead. The fourth row uses the `bell` slot for the ACID or HOOK trigger.
Editing it plays the written pitch or fills a rest with the song's default
pitch for that position. The step display follows the written grid. The
audio preserves swing, shuffled hats and slides. A change to the grid
can also change the downstream random sequence, sidechain and effect tails.
With the original kit on a stopped, unpinned recipe Studio renders the
full source on a committed composer or pattern change. Use
`studio/composer/apply` to batch parameter changes into one render.

During playback or when using a synthesized kit, Studio can retain the
original print and edit a live layer. See [live editions](../live/README.md)
for the fourth row, tone and drive behaviour in that mode.

**FM notes** and **Drum kit** are separate playback overrides on the analysis
page. With a fixed take, pattern edits overdub the existing drums unless
kit replacement is enabled. The console offers master EQ in place of
source synthesis controls on those projects.

For portable playback, [pack the live score](../../CONTROL.md) without
`--stems`. The browser runs the same Rust engine from its WASM module.
To package a fixed take instead, pass `Parts/score.json` and `--stems Parts`.

## Comparing renders

A recipe is deterministic on a given build and host. The earlier Python
editions used different noise, humanization and reverb algorithms.
Compare their rhythms, pitches, slides, accent positions and levels.
For exact PCM interchange use the frozen channels or the mixed WAV.
The first drops land at sample 597333 in PHASE, 576000 in VOLTA and
368640 in APEX. The engine sweep in APEX begins at sample 218880.
