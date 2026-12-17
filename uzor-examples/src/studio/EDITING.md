# Timeline editing

Open **Timeline** in either Studio host. The address `desk/timeline` exposes
the same editor as a 1404 × 720 widget. It can also occupy a stage slot.
Set `"start": "desk/timeline"` in the score's `desk` object to open here on
native launch and keep the normal film output. Explicit `--feed desk/timeline`
selects the editor itself as the output. **Rec** captures the live editor,
including pointer events and the range preview.

## Mouse and keys

Click a waveform, a frame in the filmstrip or a clip to seek. Drag on the
time ruler to scrub. The zoom button cycles through the whole project,
four seconds, one second and eight individual frames. The side arrows page
through the project. In the small desk, the outer audio trim handles still
control the whole channel's in and out points.

Drag on a row to select. Drag either edge to resize. Drag inside the band
to move it. **Select clip** covers the selected shot's entire span.
A **V** row targets one layer, including titles. The filmstrip targets all
picture layers. **Link A/V** adds all five sound tracks to a filmstrip
selection. Each waveform addresses its own channel. **Hide** removes a
layer from the monitor, thumbnails and film without deleting the clips.

| Action | Result |
| --- | --- |
| Move here or drag inside | Place the range at its new start. Intervening material slides into the old space. |
| Copy (Ctrl+C) | Keep a snapshot of the selected arrangement in Studio. |
| Cut (Ctrl+X) | Copy and leave silence or a gap on the affected layers. |
| Delete | Leave a gap and keep the existing clipboard. |
| Paste here (Ctrl+V) | Replace the destination interval on the original lanes, starting at the playhead. |
| Repeat | Write one adjacent copy, replacing the following interval. The copy becomes the new selection. |
| Loop (L) | Audition the mix and picture within the selection until stopped. Solo isolates a part for listening. |
| Sample WAV | Save a 48 kHz stereo WAV of the selected audible channel before the master bus, or the master for a linked selection. |
| Undo / Redo (Ctrl+Z / Ctrl+Y) | Navigate up to 32 picture, visibility and audio arrangement edits. |
| Esc | Clear the selection or leave the focused view. |

For a precise placement click the ruler after selecting, then choose
**Move here** or **Paste here**. **Split** divides a clip at the playhead.
**Join** restores adjoining slices with the same source and animation clock.
Unrelated shots can play consecutively as separate clips.

## Uzor Dev

Read the `timeline` field of `state` or the `timeline` field of `studio-controls`. Both
include the lane and span of the selection, clipboard, current drag preview,
history counts, picture layers, audio mappings, visibility mask and loop state.
Widget rectangles are in the requested feed or window space. See the
[control guide](CONTROL.md) for transport setup. Each request below uses
`app-command` with a fresh `revision`. A stale revision or optional stale
`frame` fails before editing. The range commands are available even when
their toolbar is hidden.

~~~json
{"cmd":{"id":"studio/range/select","revision":0,"value":{"lane":"bass","span":[90,150]}}}
~~~

~~~json
{"cmd":{"id":"studio/range/move","revision":1,"value":240}}
~~~

~~~json
{"cmd":{"id":"studio/range/loop","revision":2,"value":true}}
~~~

The prefix is `studio/range/`. Use one of `drums`, `bass`, `chords`,
`lead`, `fx`, `v1` through `v8`, `picture` or `all` as the lane.
Spans are half-open display frame intervals. The readout shows the last
included frame. `select` without a value chooses the current clip.
`move` and `paste` accept an absolute destination frame or use the playhead.
`loop`, `link` and `hide/v1` through `hide/v8` accept booleans or toggle.
`clear`, `cut`, `copy`, `delete`, `repeat`, `sample`, `undo` and
`redo` take no value. `sample` uses the session library on native and
a download in WebAssembly.

## What survives a save

Media stays in place. Picture edits change `film.clips`. A fragment keeps
its interpolation domain in `slice` so reverse playback, keyframes and
opacity survive a split. `hiddenLayers` is a bit mask with V1 in bit zero.
An `audioEdits` entry for a channel is an ordered array of
`[outputStart, outputEnd, sourceStart]` triples. Missing keys play the
original channel, gaps are silent and an empty array mutes the whole
arrangement of that channel. Source references follow changes to the
synthesized part. Channel in/out, fader automation, master processing and
the animated background stay on the project clock. A short taper softens
audio seams.

The duration is fixed. Edits use a frame grid and reject overflows.
Zoom in before precise edits on narrow mounts where one pixel spans multiple frames.
For exact boundaries at any zoom, supply absolute frame numbers via `select`.
The project accepts up to 256 picture clips and 1024 audio spans per channel.
A film keeps at least one clip. Selections, clipboard, preview loops and
undo history belong to the session. Saved scores reference the same reel
and any external stems. They can be reloaded for editing or passed directly
to the existing native frame, track, board and movie commands.
