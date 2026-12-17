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

Use **R** to switch between **Ripple** and **Overwrite**. The project saves
this preference as `desk.ripple`. A score without the setting opens in
Overwrite. Ripple closes the selected gap on cut and makes room on insert.
Overwrite keeps a gap on cut and replaces the destination on paste. Each
lane has its own end. The longest lane determines the programme duration.
To shorten the entire film and soundtrack together, enable **Link A/V**,
drag along the filmstrip, enable **Ripple** and press **Ctrl+X**. Choose
a point on the ruler and press **Ctrl+V** to reinsert the cut there.
**End** places the cursor just beyond the last sample for appending.

| Action | Result |
| --- | --- |
| T, W, G | Toggle Timeline, Wave or Gallery. |
| Space, Home, End | Play or pause, go to the start, go to the insertion boundary. |
| Left / Right | Step one frame, or one sample in Wave. |
| Drag inside or Move here | Move without overwriting the intervening material. |
| Ctrl+C | Copy the selected arrangement to the Studio clipboard. |
| Ctrl+X, Ctrl+V, Delete, D | Cut, paste, delete or repeat in the current mode. Delete keeps the clipboard intact. |
| Ctrl+Shift+X, Ctrl+Shift+V, Shift+Delete | Force ripple cut, insert or ripple delete regardless of mode. |
| L | Loop the selected interval. Solo isolates a part for listening. |
| Sample WAV | Save a 48 kHz stereo WAV of the audible channel before master processing or the master for a linked selection. |
| Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z | Undo or redo up to 32 arrangement, visibility and kit edits. |
| Esc | Clear the selection or leave the focused view. |

The Uzor Framework key bus accepts Ctrl or Cmd. The editor claims its media
clipboard shortcuts outside text fields. Holding a destructive shortcut does
not repeat the edit. The expression editor accepts text, Enter and Escape.
**Split** divides a clip at the playhead. **Join** restores adjoining slices
with the same source and animation clock.

## Sample editor

Use **Wave** or mount `desk/sample`. Select the channel and drag across the
large waveform. Click to set the cursor, press **Enter** to select a single
stereo sample frame and adjust either edge with **In −1**, **In +1**,
**Out −1** or **Out +1**. Use **Z** or the width readout to cycle through
48,000, 4,800, 480, 64 and 16 sample positions. Page Up and Page Down
move by the current window size. The ruler shows absolute sample indices.
One sample position spans 1/48000 s and addresses both channels together.
The small overview below retains its frame grid and channel trim handles.

## Uzor Dev

Read the `timeline` field of `state` or the `timeline` field of `studio-controls`. Both
include the lane and span of the selection, clipboard, current drag preview,
history counts, picture layers, audio mappings, visibility mask and loop state.
Widget rectangles are in the requested feed or window space. See the
[control guide](CONTROL.md) for transport setup. Each request below uses
`app-command` with a fresh `revision`. A stale revision or optional stale
`frame` fails before editing. The range commands are available even when
their toolbar is hidden.

The following three requests move one sample. Read the actual revision
after each accepted request.

~~~json
{"cmd":{"id":"studio/range/select","revision":0,"value":{"lane":"bass","samples":[1599,1600]}}}
{"cmd":{"id":"studio/range/ripple-cut","revision":1}}
{"cmd":{"id":"studio/range/insert","revision":2,"value":{"sample":120001}}}
~~~

Use the prefix `studio/range/`. All spans are zero-based, half-open.
The display shows the last included position. Explicit command IDs retain
their operation in both modes. The buttons and `studio-controls.hotkeys`
reflect the current mode.

| Command | Input |
| --- | --- |
| `select` | `{"lane":"all","span":[60,90]}` uses frames. Choose drums, bass, chords, lead, fx, v1 to v8, picture or all. Use `samples` instead of `span` on an individual audio lane. Omit the value to choose the current shot. |
| `move`, `insert`, `paste` | Absolute frame number, `{"sample":1599}` or the current cursor. Insert shifts the tail, paste overwrites. Picture placement requires complete frame boundaries. |
| `cut`, `delete`, `repeat` | Lift to clipboard, clear in place or overwrite the adjacent interval. |
| `ripple-cut`, `ripple-delete`, `duplicate` | Close the gap with or without a copy, or insert one adjacent copy. |
| `loop`, `link`, `ripple`, `hide/v1` through `hide/v8` | Boolean or toggle. |
| `seek`, `zoom` | Absolute sample position including the end, or zoom index from 0 to 4 respectively. |
| `left`, `right`, `prev`, `next`, `end`, `one` | Step a sample, page, seek the end or select one position. |
| `inless`, `inmore`, `outless`, `outmore` | Adjust the audio selection by a single sample. |
| `clear`, `copy`, `sample`, `undo`, `redo` | No value. Sample exports to the session library on native and downloads on the web. |

## What survives a save

Media stays in place. Picture edits change `film.clips`. A fragment keeps
its interpolation domain in `slice` so reverse playback, keyframes and
opacity survive a split. `hiddenLayers` is a bit mask with V1 in bit zero.
Each audio lane has at most one map. `audioEdits` uses frames and
`sampleEdits` uses samples. Both hold ordered triples
`[outputStart, outputEnd, sourceStart]`. Gaps are silent. An absent key plays
the original channel up to the available source length. An empty array keeps
the channel silent. Source references follow changes to the synthesized
part. Channel trim and fader automation, master processing and the animated
background stay on the project clock. Frame trims can apply tapers. Exact
sample cuts preserve individual adjacent samples without adding a seam fade.

The source score keeps its tempo and bar count. `durationSamples` and
`laneSamples` record the edited length and individual lane extents. A final
partial video frame rounds the picture length up. WAV export ends at the exact
sample boundary. A film retains at least one clip. Selections, clipboard,
preview loops and undo history belong to the session. A saved score refers to
the same reel and external stems and includes its embedded WAV bank.

## Current capacity

There is no fixed bar count or three-minute limit. The current renderer
uses a 32-bit sample clock and precomputes the dry channels and master.
It rejects allocations above an estimated 2 GiB on native and 768 MiB
on WASM. Total host memory use also includes assets and runtime state.
The assembly importer accepts up to 216,000 source frames. A project can
hold 256 picture clips and 4,096 audio spans per channel. Integer video
rates must divide 48,000 and fall between 1 and 60 fps. Actual capacity
depends on available memory, disk space and the host.
