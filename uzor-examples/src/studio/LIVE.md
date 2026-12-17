# Live widgets in Uzor Studio

A view can be an editor, part of another editor, or a video output. Every
instance reads one playhead, one sample clock and the same project revision.
The [control guide](CONTROL.md) covers typed widget inspection, scoped commands,
recording, virtual pointer gestures and the standalone WebAssembly build.
An edit in a nested panel uses the same command as an edit at full size.
The [widget primitives](../../../uzor/src/ui/widgets/universal/performance.rs)
provide frame mapping, inline previews, signed envelopes, dials and uniform
mounts. The [view tree](deck.rs) gives them addresses and routes input.
The [panels](instruments.rs) supply layout, colours and musical roles.

## Production feeds

All seven use 1440 × 810 design coordinates. See [Short cuts](presets/cuts/README.md)
for playable scores and [Control](CONTROL.md#shot-lists-and-geometry) for writes.

| Feed | Live binding |
|---|---|
| `desk/director` | Programme monitor, shot list, common cut boundaries, effect selection, seek and transport |
| `desk/form` | Rendered sculpture, contour, lighting, finish, scale, global or shot scope, anchor editor and master seek |
| `desk/atelier/pads` | Sixteen steps on the active voice, four assignments, tuning, decay, drive and drum waveform |
| `desk/atelier/synth` | FM index, release and level, step and note selection, dynamics model, threshold, ratio and three EQ bands |
| `desk/story/signal` | Projected phone keypad, transport and motion controls over a planetary scene |
| `desk/story/echo` | Animated clap button, two live parameters, play and beat-timed character poses |
| `desk/story/tide` | Click the object to play, drag the left or right side vertically to change orbit or energy |

Stage names are persistent paths. A connected `--feed stage` continues to
export the programme after switching the monitor to Form. To record the
instrument itself, select `--feed desk/form` or mount it in a shot. The
[example score](presets/cuts/shape.json) does the latter.

## Start and operate

Use the development build described in [the main guide](README.md).
Click **Desk** in an existing session, or launch a specific output. A project
with a film uses its full-resolution reel. Without a reel the monitor shows
the master signal. The following examples assume a PowerShell session with
`$studio`, `$client`, `$root` and `@project` defined as in that guide.

```powershell
& $studio @project --feed desk --dev --library $root
& $studio @project --feed desk/cut/strip --frames "$root/filmstrip" 12 6
& $studio @project --feed desk/rack --movie "$root/instruments" 12 60
```

With `--feed`, the chosen output stays connected while the monitor changes.
Without that switch, opening Desk changes only the interactive view. Recording
receipts keep the full editor. The corner marks expand a panel. **Desk** and
Escape return to the parent desk after clearing a selection. Space toggles
playback. Arrows step one frame or one sample in Wave.

| Address | Logical size | Content |
| --- | --- | --- |
| `desk` | 1404 × 720 | Both groups |
| `desk/live/drums` | 1404 × 720 | **B** · four rows of 16 steps, tuning, decay, colour, distortion and kit |
| `desk/live/code` | 1404 × 720 | **K** · editable pattern expressions, velocities and waveform |
| `desk/live/dynamics` | 1404 × 720 | **M** · stereo compressor, reduction and peak meters |
| `desk/art/scan` | 1404 × 720 | **F** · procedural audio portrait, scope, orbit and energy |
| `desk/art/morph` | 1440 × 810 | **J** · interactive pads, code, waveform and helix |
| `desk/art/pixel` | 1440 × 810 | **P** · the step ring in a low-resolution palette |
| `desk/art/facets` | 1440 × 810 | **P** · flat surfaces and stepped shading |
| `desk/art/shaded` | 1440 × 810 | **P** · shaded metal, sky and reflections |
| `desk/art/chrome3d` | 1440 × 810 | **P** · specular highlights, glints and glow |
| `desk/composer` | 1404 × 720 | [Source controls](presets/acid/README.md), 64 pads, scope and peak meter |
| `desk/art/tach` | 810 × 810 | dBFS dial with six-frame needle smoothing and transport |
| `desk/art/road` | 1440 × 810 | Mountain pass with transport, spectrum EQ and seek bar |
| `desk/timeline` | 1404 × 720 | [Multitrack editor](EDITING.md), monitor, filmstrip and audio lanes |
| `desk/sample` | 1404 × 720 | Wave editor, kit and five channel overview |
| `desk/kit` | 522 × 248 | Four voice previews and sample selectors |
| `desk/gallery` | 1404 × 720 | Live art, steps, console and tone controls |
| `desk/gallery/field` | 788 × 408 | Signal ribbons, waveform and EQ |
| `desk/gallery/glyph` | 788 × 408 | Glyph animation, waveform and EQ |
| `desk/gallery/field/art` | 788 × 408 | Clean ribbon surface with three EQ regions |
| `desk/gallery/glyph/art` | 788 × 408 | Clean glyph surface with three EQ regions |
| `desk/gallery/steps` | 788 × 300 | Pattern editor, voice selection and step pads |
| `desk/gallery/mix` | 604 × 420 | Analogue meters, vertical faders, mutes and solos |
| `desk/gallery/tone` | 604 × 288 | FM and EQ dials, oscilloscope and bands |
| `desk/cut` | 864 × 720 | Picture and track editors |
| `desk/cut/monitor` | 544 × 306 | Programme monitor |
| `desk/cut/tools` | 308 × 306 | Selected clip, cuts and transport |
| `desk/cut/strip` | 864 × 138 | Seekable programme thumbnails and clip bars |
| `desk/cut/tracks` | 864 × 252 | Five editable audio lanes |
| `desk/rack` | 528 × 720 | Instruments |
| `desk/rack/synth` | 528 × 228 | FM controls, master EQ, scope and spectrum |
| `desk/rack/roll` | 528 × 214 | D major, one octave and 16 steps |
| `desk/rack/pads` | 528 × 254 | Four rhythm expressions and 64 steps |
| `desk/rack/bank` | 528 × 528 | Four-voice, 4 × 4 velocity pad bank |

The picture strip renders frames through the programme painter on a separate
reader. It caches up to 96 small images and resets them on picture edits. Cycle
the zoom control through the entire film, four seconds, one second and eight
consecutive frames. The strip and audio lanes share the same half-open interval.
Click a strip or waveform to seek. Drag across a row to select a range.
Drag inside it to move or pull its edges to resize. In the Timeline view,
drag the time ruler for continuous scrubbing. Click a clip to select the shot. Use **Slip** to
move the source range, **Move** to shift its timeline span and **Split** or
**Join** to edit the boundary. The Video view has the full track list.

The audio display retains signed extrema in 16 bins per frame for each channel.
It reflects trims and gain automation before mute, solo and master EQ. Mute
dims the lane. Click a name to select it, drag its gain vertically or use
**Set in** and **Set out** at the desired frames. The last visible frame is
included. Drag the two ends of the selected region for finer trimming. **Restore** restores the whole interval. A short ramp on either
cut edge prevents a discontinuity. A solo can be muted. Use `--tracks NEW_DIR START COUNT` to write five synchronized 48 kHz stereo PCM16 WAVs following region, automation, mute and solo. These files are pre-EQ and pre-limiter, with values saturated at full scale. The included `mix.wav` is the final master. These channel exports differ from the dry float inputs accepted by `--stems`. Global channel
switches, each channel's trim bounds and its independent audio edit list remain in the score.

## Write music

Select **Pads** in Pattern Code for a 4 × 4 bank. Select a voice and tap a pad to edit its step. While stopped, Windows and the web host audition new hits and notes unless the host is quiet. Web audio requires a user gesture. These one-shot previews do not enter the exported mix. Click to add, move or remove an FM note in one of 16 columns. Zero in
`sequence` is a rest. Supported MIDI values are 62, 64, 66, 67, 69, 71, 73
and 74. The voice joins the lead channel. Drag **Index**, **Tail** and
**Level** vertically. Their values at the note onset control harmonic
content, release and amplitude. Low, mid and high are master band gains
from −12 dB to +12 dB, centred at 0 dB. The [processor](../../../uzor-framework/src/production/instrument.rs)
uses complementary bands at 220 Hz and 3.2 kHz. The scope and 30 spectral
bins read final PCM. The stereo master is 48 kHz.

While playing, adjust a dial, change a step, type a pattern or switch
compressors. Studio patches the stream in place. Dragging previews values
and releasing commits a revision. The additional monitor hit heard when
a pad is turned on stays out of exports. Pause or save to complete the
full mix. A seek or selection change can start a new playback range.
See [live synthesis and source behaviour](presets/live/README.md).

Click a code line and type a replacement. Backspace edits the tail, Enter or
**Run** commits, Escape cancels. **Next** cycles examples. A pad cycles
rest, hit and accent. Changing pads materializes the current cycle as a
mask. Changing a program replaces its voice from the current sixteenth on a regular score. A composer score updates the current bar.

| Expression | Result |
| --- | --- |
| `mask(X...x...X...x...)` | Literal 16-step velocities |
| `every(4,1)` | Every fourth position starting at index 1 |
| `euclid(7,2) \| turn(1)` | Seven distributed hits, initially offset by two and advanced one step per bar |
| `every(4) \| accent(8) \| rev` | Accent occupied steps divisible by eight, then reverse |
| `euclid(5) \| rot(3)` | Rotate right by three positions |

This small grammar has no code execution or network access. The design draws
on [Strudel's visual feedback](https://strudel.cc/learn/visual-feedback/) and
[TidalCycles' cycle transformations](https://tidalcycles.org/docs/reference/conditions/).
Studio defines its own syntax and timing.

## Control from a bound native client

Read `state` before editing. The `deck` object lists all available feeds and
their pixel sizes, current window, channel, control values and notes.
`program` holds the rhythm expressions. Target IDs follow the usual
`studio/` prefix. Use the actual revision for each request.

```powershell
& $client @bind app-command 'cmd={"id":"studio/desk","value":"desk","revision":0}'
& $client @bind app-command 'cmd={"id":"studio/program/hat","value":"euclid(7,2)|turn(1)","revision":1}'
& $client @bind app-command 'cmd={"id":"studio/dial/low","value":0.65,"revision":2}'
& $client @bind app-command 'cmd={"id":"studio/note/74/2","revision":3}'
& $client @bind app-command 'cmd={"id":"studio/region/bass","value":[8,60],"revision":4}'
```

| Target suffix | Value |
| --- | --- |
| `desk` | Address to monitor, or `off` to return to the prior workspace |
| `zoom`, `scrub` | Page mode index 0–3, or horizontal fraction 0–1 within this page |
| `lane/lead`, `region/lead` | Seek fraction and select, or select with an optional [first,end) interval |
| `edge/lead/start`, `edge/lead/end` | Horizontal fraction within the visible page. Both positions denote interval boundaries. |
| `in`, `out`, `whole`, `mute/lead`, `solo/lead` | Edit or toggle without a payload |
| `shift/-1`, `shift/1` | Move the selected picture clip by one frame |
| `program/kick`, `scene/pad/kick/4` | Expression, or toggle a zero-based pad |
| `dial/index`, `dial/release`, `dial/level`, `dial/low`, `dial/mid`, `dial/high` | Normalized 0–1 |
| `voice/hat`, `page/1`, `page/-1` | Select the bank voice or navigate by one page |
| `note/69/4` | Toggle MIDI 69 in column 4 |

## Wave bank and performance views

The [bank tool](bank.py) indexes a local directory without storing its audio
in the index. It can also add specific sounds to a new project or generate
[eight original WAVs](voices.py). Run from the Studio source directory with
an existing score and unused output names.

```powershell
python -B bank.py originals score.json performance.json
python -B bank.py index MySounds index.json
python -B bank.py add performance.json custom.json --sample dry=MySounds/rim.wav --assign clap=dry
```

Only embed material suitable for the intended distribution. Embedded files go
into every score, packaged page and recorded take. Bank IDs name the sounds
in the project. Rust decodes mono and stereo WAV at 8–192 kHz, integer
PCM8/16/24/32 and float32/64, and resamples to 48 kHz. A bank fits 64 items,
eight seconds per item and 6 MiB of base64 combined. The project limit is
8 MiB for this tool. An index entry describes the file header. The decoder
validates the actual sound when loading a project.

Click a voice on the left of the kit to audition it. Click its sound on the
right to cycle through the bank and return to synthesized percussion.
`studio/kit/kick`, `studio/kit/clap`, `studio/kit/hat` and `studio/kit/bell`
accept the exact ID or `"synth"`. Omit the value to cycle. Changing a voice
updates the rendered part and can be undone. The mappings also work from
hidden feeds. A direct command never loads a path.

In the gallery drag a third of the image vertically to change the corresponding
master band. Each clean art feed retains these regions without a visible panel.
The faders, pads and dials use the same commands as their Desk counterparts.
The stage presets [Signal](presets/signal.json), [Director](presets/director.json)
and [Pulse](presets/pulse.json) illustrate a performance monitor, editors
within an editor, and a musical workstation. Use the JSON object as the
score's `stage` or the value of `studio/layout`. Open **Scene** to operate it.

## Perform a timed stage

An optional `beats` pair schedules a child or group from the first beat
up to the second, exclusive. Studio rounds each boundary through the
project clock. Invisible children contribute no hits. `state.deck.activeStage`
lists the live paths. With a beat window, `to` moves the normalized box
from its initial placement to the final one with smooth acceleration and
deceleration. The final visible frame reaches the second placement for
windows of two or more frames.

Use `paper` for a background in #RRGGBB and `fx` for a raster pass over
one child or group. `ascii` maps luminance to a terminal glyph ramp,
`glitch` offsets scan lines and colour channels, and `crush` reduces
resolution. All three keep the controls of the underlying layer. The
semantic and vector queries preserve the unfiltered geometry.

A leaf can also be a `card` with `title`, optional `top`, `bottom`, `ink`
and `style`. [Editions](presets/editions.json) cycles through studio,
office, classic, soft and club typography and finishes on a live dial.
The [music presets](presets/acid/README.md) compose these views.

| Feed | Action |
| --- | --- |
| `desk/analysis` | [Compare a recording with its performance](ANALYSIS.md) |
| `desk/live/drums` | 1404 × 720 | **B** · four rows of 16 steps, tuning, decay, colour, distortion and kit |
| `desk/live/code` | 1404 × 720 | **K** · editable pattern expressions, velocities and waveform |
| `desk/live/dynamics` | 1404 × 720 | **M** · stereo compressor, reduction and peak meters |
| `desk/art/scan` | 1404 × 720 | **F** · procedural audio portrait, scope, orbit and energy |
| `desk/art/morph` | 1440 × 810 | **J** · interactive pads, code, waveform and helix |
| `desk/art/pixel` | 1440 × 810 | **P** · the step ring in a low-resolution palette |
| `desk/art/facets` | 1440 × 810 | **P** · flat surfaces and stepped shading |
| `desk/art/shaded` | 1440 × 810 | **P** · shaded metal, sky and reflections |
| `desk/art/chrome3d` | 1440 × 810 | **P** · specular highlights, glints and glow |
| `desk/composer` | Press **C** to open. Change the recipe, play the grid, or jump to notes and the timeline |
| `desk/art/road` | Click the timer to play, drag on each third of the spectrum for low, mid and high EQ or click the progress bar to seek |
| `desk/art/tach` | Toggle transport at the centre of the meter. The readout shows the current frame peak |
| `desk/art/steps` | Trigger a voice, edit the 4 × 16 grid, seek and adjust the mid band |
| `desk/art/laser` | Adjust the three EQ bands through the spectrum tunnel |
| `desk/art/chrome` | Adjust the low band on a depth-tested trefoil |
| `desk/art/orbit` | Select one of 16 steps around the spectrum or play from its centre |
| `desk/art/terrain` | Adjust the EQ over a rolling 32-frame spectrum history |

## Nest and stream

Place an optional `stage` at the root of the score. A child has a unique sibling
ID and a normalized [left,top,width,height] box. Give it a built-in feed,
a card or another group. Repeated controls share musical state, with instance target suffixes `@1`, `@2` and so on. Groups use 1440 × 810. A fitted leaf retains its intrinsic
aspect ratio. The same transform places hit targets. Optional `pulse` follows a
channel's level and `depth` specifies normalized scale excursion up to 0.5.
The tree accepts 64 nodes down to depth eight. References to other groups
are excluded to keep the graph acyclic.

```json
{
  "stage":{"children":[
    {"id":"live","box":[0,0,1,1],"children":[
      {"id":"screen","box":[0.02,0.02,0.6,0.6],"feed":"desk/cut/monitor"},
      {"id":"audio","box":[0.02,0.64,0.6,0.34],"feed":"desk/cut/tracks"}
    ]},
    {"id":"instrument","box":[0.63,0.01,0.36,0.98],"feed":"desk/rack","pulse":"bass","depth":0.04}
  ]}
}
```

Use `--feed stage`, `--feed stage/live` or `--feed stage/live/audio` to select
one level. A scheduled `--feed desk/rack/pads --pipe 0 120` writes 120
consecutive raw RGBA frames to stdout. Connect a binary reader directly.
For a running application use `--live-feed desk/rack/pads --headless` and
drive that host by PID. The first frame and subsequent changed playhead
positions or revisions are sent as raw RGBA. One buffered frame separates
the UI from a slow reader. Live frames may be skipped. Use the scheduled
stream for lossless frame delivery. Both pipes carry picture only. Match
`--audio` to the same score and range or use `--movie` for multiplexed sound.
