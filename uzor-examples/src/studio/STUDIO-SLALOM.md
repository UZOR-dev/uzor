# VOLT RUN · directed S084 study

The project is a playable Rust score. It uses the same `Studio` state, command
handler, hotkeys, DSP, hit regions and triangle projection on native and WASM.
It has its own shot list. The gallery's earlier S084 thumbnail remains a
separate rough study. The small JavaScript submissions from the casting test
are disposable concept tests. No browser code from them runs the score.

## Open, play and inspect

Use a fresh destination for each composition or export. Use the materialized
Studio and Dev launchers. For example, in the run directory:

```powershell
$piece = Join-Path $env:UZOR_MEDIA 'Depth\AnotherTake'
.\uzor-studio-dev.exe --compose $piece volt
.\uzor-studio-dev.exe --score "$piece\score.json" --feed stage --dev
```

The score reconstructs the music on load. `preview.wav` is the composed print.
`pattern.json` contains the authored onsets. `Parts` holds five dry stereo
sources at 48 kHz and a frozen score. To reproduce an edited mix, export
`--audio` or `--tracks` from the saved edit. A plain pipe carries video only.

| Input | Address | Effect |
| --- | --- | --- |
| Z, S, X, E | `studio/ride/left`, `centre`, `right`, `auto` under the same prefix | Latch a lane or return to assisted steering |
| Space or transport | `studio/play` | Toggle playback |
| ACID, pads 01–16 | Discover with `studio-controls` on `stage` | Mute the hook bus or change the current bar on the same sequencer used by the composer |
| Q | `desk/camera` | Edit zoom, truck, crane, gravity, bounce and finish |
| I | `desk/director` | Move, retime and rebind the nine cuts |

The sampler keeps its own Z shortcut. Steering is available even while an
independent video feed shows the ride. Dispatch a command with the current
revision, then inspect the resulting state. The first example assumes a new
project, no earlier edits and a host PID in `$studioPid`.

```powershell
.\uzor-dev-dev.exe --app uzor-studio --pid $studioPid studio-ride '{}'
.\uzor-dev-dev.exe --app uzor-studio --pid $studioPid app-command '{"cmd":{"feed":"stage","revision":0,"id":"studio/ride/right"}}'
.\uzor-dev-dev.exe --app uzor-studio --pid $studioPid studio-ride '{}'
```

`studio-ride` reports lateral position and target in metres, lateral velocity,
lean, camera position, events, gate offsets and outcomes, and stereo gains.
`studio-scene` adds lens and target. The `steering` array contains pairs of
frame-start sample and mode (left 0, centre 1, right 2, automatic 3).
Writing at an occupied sample replaces it. Edits preserve later events.
Inputs are keyed to the output transport and do not move with source trims.
The slalom lasts six bars. The integrator stops after 12 s on extended
timelines. Use a new cue for a new performance.

| Feed | Content |
| --- | --- |
| `stage` | The current editable stage tree with overlays |
| `desk/ride` | Fixed score choreography with interactive HUD |
| `desk/ride/clean` | Fixed choreography without HUD, useful as a nested background |
| `desk/ride/profile`, `chase`, `nose`, `print` under the same prefix | A single angle or screen print, each with its own addressable controls |

## Shot, contact and sound checks

At 174 BPM and 30 fps the clock rounds to 248 frames and 396800 samples per
channel. Gate centres are -1.42, +1.42 and 0 metres on beats 5, 13 and 21.
The authored snare onsets are 82759, 215172 and 347586 samples. The sensor
checks the distance to the centre, with 0.76 metres of clearance on either
side. This is a timing and steering game. It does not solve crashes against
the rail or collisions between arbitrary meshes.

Replay runs at 120 Hz, independent of presentation rate. Changes in lane
affect lead and FX pan, with per-sample interpolation. A miss ducks the gate
pass. A hit releases a short ballistic spray. This leaves the other three
stems untouched. The controls remain editable during playback.

* Inspect start, approach, impact and exit for each gate, both cuts to print
  and the final close-up. Check the hands, wheels, pack, clipped highlights,
  road contact, lens and sequencer together.
* Seek to frame 244 on auto for 3/3. Go back to 0, choose right, switch to
  centre at 55, then auto at 84. Frame 244 should read 2/3. Repeat a seek,
  verify the event list, and compare the isolated lead and drum WAVs.
* The software path adds lofted shells, toroidal tyres, view-dependent strip
  reflections, screen-space wet pavement, threshold bloom and poster ink to
  the CPU rasterizer. It uses one cached raster per project. The HUD is drawn
  and picked separately. The current path has no GPU acceleration. Wet
  reflections only use visible pixels. Faster preview uses lower resolution.
  Full-size pipe output is 1440 × 810. Measure export and playback separately.

The rendering and motion design drew on the
[Godot physics interpolation introduction](https://docs.godotengine.org/en/latest/tutorials/physics/interpolation/physics_interpolation_introduction.html),
[Unreal camera lag](https://dev.epicgames.com/documentation/unreal-engine/API/Runtime/Engine/GameFramework/USpringArmComponent/CameraLagSpeed?application_version=5.5)
and [Filament materials](https://google.github.io/filament/Materials.html).
The implementation is first-party and uses an artistic shading approximation.

## Recorded validation

The native and web hosts each returned 22 targets on the programme. The
automatic and steered replays both reproduced the expected hit counts. An
additional browser run pressed the lane control and a step while playing,
and reported one audio start and two live updates. The recomposed stereo
print matched the saved WAV byte for byte. The steered take used events at
0, 88000 and 134400 samples. The RMS difference between the two stereo
prints was 0.0215 on a full-scale range of ±1.

The delivered MP4 was also inspected as a foreign source. Studio extracted
a board, a frame-change stack and 21 WAV slices plus their JSON index.
The tempo estimate was 87 BPM, the half-time interpretation of this 174 BPM
score. Preserve the authored grid when it exists. In a blind ingest compare
the double-time hypothesis with the snare and sixteenth positions before
accepting automatic beat markers. This analysis does not recover the dry
stems, which are supplied separately by the composer.

## Casting test 01

Nine independent first submissions followed a fixed brief. The prototype
limit was 24000 UTF-8 bytes for Canvas 2D and procedural mono PCM. Each
submission got 4 seconds, 960 × 540 at 20 fps, 24 kHz, 120 BPM. Steering was
tested at ±0.85. Candidates had no browser previews or revisions after
submission. The judge (Astra 6.3 max) saw anonymous renders and heard the
audio before model identities were disclosed.

The automatic 25 points cover size (3), repeated frame and PCM (4),
endpoint checks (4), visible steering (5), audible steering (4), and finite
non-silent output with a safe sample peak (5). A submission that cannot load
scores zero. Endpoint equality alone does not establish a seamless final
motion. The remaining 75 cover light and materials (15), spatial readability
(10), framing (10), choreography (20), music (20).

| Arm | Model | Effort | Art /35 | Motion /20 | Music /20 | Checks /25 | Total | Median frame ms |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| I | 6.2 Sol | max | 31 | 19 | 19 | 25 | 94 | 55.75 |
| B | 6.2 Sol | high | 32 | 18 | 18 | 25 | 93 | 39.10 |
| H | 6.1 Sol | high | 25 | 10 | 16 | 25 | 76 | 15.50 |
| F | 6.2 Sol | low | 26 | 8 | 11 | 25 | 70 | 13.80 |
| G | 6 Sol | high | 19 | 7 | 15 | 25 | 66 | 12.30 |
| A | 6.1 Terra | high | 16 | 5 | 9 | 25 | 55 | 9.50 |
| C | 6 Luna | high | 11 | 4 | 12 | 25 | 52 | 12.70 |
| E | 6.1 Terra | low | 15 | 3 | 7 | 25 | 50 | 9.90 |
| D | 6 Luna | low | — | — | — | — | 0 | syntax error |

The median includes browser rendering and pixel readback for 80 frames.
Agent generation times were not measured. One submission per configuration
and one judge make these routing hypotheses for this brief. Do not rank
models universally or infer an effort effect from cross-generation pairs.
Use high Sol 6.2 for material and camera passes, max for choreography and
arrangement, 6.1 Sol for a motif or silhouette, Terra for control layout and
Luna for a small sound cue with syntax and playback tests. Keep the final
Rust pass under one integrator. Require a moving proof, a sound check and a
steered replay before expanding a style. Repeat on independent briefs and
record generation latency and rework before drawing throughput conclusions.

Keep the validation output in a separate review directory.
The table, JSON, original
brief, source text, harness, strips and playable comparisons stay together.
The harness reads `<arm>/candidate.js` relative to the script. Restore each
arm's archived `source.txt` under that name for a rerun in a separate sandbox.
