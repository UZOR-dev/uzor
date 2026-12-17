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
Escape return to the parent desk. Space toggles playback and arrows step a frame.

| Address | Logical size | Content |
| --- | --- | --- |
| `desk` | 1404 × 720 | Both groups |
| `desk/timeline` | 1404 × 720 | [Multitrack editor](EDITING.md), monitor, filmstrip and audio lanes |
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
bins read final PCM. The stereo master is 48 kHz. Editing rebuilds the
affected mix in memory and restarts audition from the playhead.

Click a code line and type a replacement. Backspace edits the tail, Enter or
**Run** commits, Escape cancels. **Next** cycles examples. A pad cycles
rest, hit and accent. Changing pads materializes the current cycle as a
mask. Changing a program replaces its voice from the current sixteenth.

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

## Nest and stream

Place an optional `stage` at the root of the score. A child has a unique sibling
ID and a normalized [left,top,width,height] box. Give it a built-in feed
or another group. Repeated controls share musical state, with instance target suffixes `@1`, `@2` and so on. Groups use 1440 × 810. A fitted leaf retains its intrinsic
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
