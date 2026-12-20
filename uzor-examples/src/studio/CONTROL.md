# Control Studio without a screenshot

The native page and the WebAssembly page use the same Rust `Studio`, `PageApp`, widget registrations, score, clock, mixer and receiver for edits. An inspector can read the entire desk without requesting pixels. A mounted instrument stays bound to its original state and input vocabulary. For the individual panels and the stage grammar see [Live widgets](LIVE.md).

## Inspected media

For a project imported with `--inspect`, call [studio-events](STUDIO-INSPECT.md)
to find a chat line, alert or speech cue in source time. Pass its returned
`command` as `cmd` to `app-command`. Read `studio-media` for nearby frame
changes, `studio-avatar` for measured pose and `studio-analysis` for active
audio channels and estimates. Absent controls indicate missing evidence
in Inspect. Check coverage before interpreting an empty event list.

Use `studio-inspect kind=moment source_s=12.3 radius_s=1` for the aligned
frame, voice turns, objects, sound and timed events. `kind=turn` exposes
`tracks[].command` for the Listen buttons. All returned commands carry
the current revision. Query again after each edit or seek.

## Shot lists and geometry

Use `studio-director` for the project brief, active index, current form, anchor
selection, available values and each top-level child's bounds in beats, frames
and samples. Revisions and optional frame guards apply to these commands too.
A row beyond the seven visible rows still accepts its indexed command via
`desk/director`. Duplicate controls in mounted views retain their instance IDs.

| Feed | Command after `studio/` | Value |
|---|---|---|
| `desk/director` | `director/jump/1` | Seek to the start of the second shot |
| `desk/director` | `director/cut/1`, `director/later/1` | Absolute beat, or omit to roll by −0.25 or +0.25 beats |
| `desk/director` | `director/feed/1`, `director/fx/1` | Built-in leaf address or a named effect |
| `desk/director` | `director/form/1` | Enable with true, set a complete local override object or discard the override with false |
| `desk/form` | `form/shape`, `form/finish`, `form/light`, `form/size` | An option from `studio-director`, or omit to cycle |
| `desk/form` | `form/path` | 4–32 ordered [x,y,z,radius] anchors. Omit for the default curve |
| `desk/form` | `form/point/2` | Select the third point in Curve mode |
| `desk/form` | `form/axis/x`, `form/axis/y`, `form/axis/z`, `form/axis/radius` | Normalized 0–1, while the point editor is visible |

For example, send this envelope to `app-command` after reading revision 7.

~~~json
{"cmd":{"id":"studio/director/form/1","feed":"desk/director","revision":7,
        "value":{"shape":"curve","finish":"satin","light":"ice",
                 "path":[[0,-0.8,0,0.12],[0.9,0,0.25,0.15],[0,0.8,0,0.2],[-0.9,0,-0.25,0.15]]}}}
~~~

For a pointer gesture, request `studio-controls` without `feed` and use the
window rectangles. A query with `feed=desk/form` returns the 1440 × 810
design coordinates of that feed. Its mounted and scaled instance may have
different window rectangles. Scoped commands use IDs directly.

Global form fields are inherited per field. A shot with a `form` object receives
subsequent geometry edits while active. Other shots use the global form.
With overlapping top-level shots the last active child controls the shared
object. A local form follows its shot when the boundary moves. The two sides
of a roll must be contiguous and retain at least one visible frame each.
`studio/layout` replaces the stage, including any local forms. Read the current
stage before a round trip. A director mounted inside its own programme uses
the synth for its monitor to keep the graph finite.

Coordinates use −1 to +1 in object space. Radius uses 0.03 to 0.30. The
curve closes automatically. Supply the first anchor once. Path validation
rejects out-of-range values and overlapping adjacent anchors before editing.
Re-query the controls after changing shape, since Curve replaces the two
motion sliders with a point selector and four coordinate sliders.

## Inspect, edit and observe

Launch the installed native development build with `--dev` or `--headless` and an existing capture library. Use that session's PID for `$studioPid` and its output directory for `$root`. An in-page WASM connection uses the same method and parameter objects.

~~~powershell
$dev = './bin\uzor-dev-dev.exe'
$bind = @('--app','uzor-studio','--pid',"$studioPid")
& $dev @bind ping
& $dev @bind state
& $dev @bind dump-tree widgets=true
& $dev @bind studio-controls prefix=studio/dial/
& $dev @bind studio-controls feed=desk/rack/synth
& $dev @bind studio-analysis offset=0 limit=16
& $dev @bind watch id=studio/dial/low duration_ms=0
~~~

`dump-tree` exposes the accessible name, role, value, checked state and bounds. `watch` can observe selected IDs and scalar JSON pointers. `live` can keep one named window connected and move its virtual pointer. None of these needs an image comparison. For drag operations use the current widget rectangle and the cursor returned by the host.

~~~powershell
& $dev @bind cursor visible=true
& $dev @bind hover id=studio/dial/low
& $dev @bind cursor
& $dev @bind drag id=studio/dial/low dx=0 dy=-14 steps=6
& $dev @bind cursor visible=false
~~~

`studio-controls` returns the ordered control list, accepted input types, live values, rectangles, cursor names, output paths and current stage declaration. The default space is the current host window in logical units. An explicit `feed` returns a local coordinate system that can be inspected with the real window on a different view. The optional prefix applies before pagination. Advance `offset` by the returned list length until reaching `total`. Use the IDs exactly as returned, including instance suffixes.

Call `app-command` with a `cmd` object and the current project revision. A frame guard is optional. Playback can advance the frame independently of an edit. A rejected stale command needs a fresh observation. The following example changes a low band with the monitor on any page.

~~~powershell
$state = (& $dev @bind state | ConvertFrom-Json).result
$edit = @{id='studio/dial/low'; feed='desk/rack/synth'; value=0.75; revision=$state.revision}
$file = Join-Path $root 'low.json'
[IO.File]::WriteAllText($file, ($edit | ConvertTo-Json -Compress))
& $dev @bind app-command "cmd=@$file"
~~~

In addition to the controls in [the widget table](LIVE.md), an explicit boolean sets play, record, a note, mute or solo. A pad takes velocity 0, 1 or 2. Omitting the value uses the normal button gesture. The leaf command changes the underlying project without changing either the observed page or the connected output. A `feed` selects a space for a direct command. Native pointer operations always target the current window.

`studio/layout` accepts a complete stage declaration as `value`. It validates the replacement tree and rebinds open views and streams by their paths. It rejects missing connected paths or a change to the live byte dimensions. A scene can reuse one panel more than once. The two visible copies have separate hit rectangles and shared values.

## Live transport and instruments

Query `studio-live` during playback. `state.live` contains the same report.
Use the revision in the response for the next command. The sample and frame
move independently of edits. Read the current geometry again before pointing
at a moving pad. Use its ID for a direct edit.

~~~powershell
& $dev @bind studio-live
& $dev @bind studio-controls feed=desk/live/drums prefix=studio/live/
& $dev @bind studio-controls feed=desk/art/morph prefix=studio/scene/pad/
~~~

Example `app-command` request for a running session at revision 7.

~~~json
{"cmd":{"id":"studio/live/threshold","feed":"desk/live/dynamics","value":0.63,"revision":7}}
~~~

| Feed | ID under `studio/` | Value |
| --- | --- | --- |
| `desk/live/drums` | `live/kit/{analog,hard,fm,original}` | Select by ID |
| `desk/live/drums` | `live/{tune,decay,color,drive}` | 0…1 |
| `desk/live/dynamics` | `live/comp/{bypass,fet,optical,vca}` | Select by ID |
| `desk/live/dynamics` | `live/{threshold,ratio,attack,release}` | 0…1 |
| `desk/live/code` | `program/{kick,clap,hat,bell}` | Expression such as `euclid(9,1)\|accent(4)` |
| `desk/live/drums`, `desk/live/code`, `desk/art/morph` | `scene/pad/{kick,clap,hat,bell}/0` … `/15` | 0, 1 or 2 |
| `desk/art/scan`, `desk/art/morph` and the four 3D views | `live/orbit`, `live/energy` | 0…1 |

`kit`, `comp`, `params` and `reductionDb` describe the rack. `step` is
zero-based. `cells` and `pattern` follow the row order in `tracks`.
`loopSamples` is an optional half-open interval. A pinned composition
keeps the original source transcription available in `studio-analysis`.

The `stream` object distinguishes playback starts, incremental updates,
full passes and monitor hits. `played` counts stereo frames consumed since
start including loop wraps. On Windows `submitted` includes queued data.
A silent host can report null counters and still advance the editor clock.
`lastEditSamples` is the primary preview range. `firstBlockDrumSamples`
counts source samples prepared for that edit, including the loop entrance.
`synthesizedHits` counts new cached voices. Native `editMicros` measures
processing of the latest audio edit through buffer submission. Input,
presentation, monitor strikes and physical output latency are outside it.
`pending` tracks later preview blocks. `dirty` clears on a complete pass.

See the [three scores and a replay](presets/live/README.md) for a
working session and a native pointer performance.

## Composer

Open a [live score](presets/acid/README.md) and press **C**. Use
`studio-controls` with `feed=desk/composer` to address the console while
monitoring a different view. The current recipe is in `state.composer`.
The value is null on fixed takes. All actions require the current revision.

| ID | Input |
| --- | --- |
| `studio/composer/tone`, `studio/composer/drive` | Multiplier between 0.5 and 1.6 inclusive |
| `studio/composer/seed` | Unsigned 32-bit seed, omit for the next seed |
| `studio/composer/apply` | Nonempty subset of seed, tone and drive, omit to restore defaults |
| `studio/scene/pad/{kick,clap,hat,bell}/0` … `/15` | 0, 1 or 2 for rest, hit or accent. The original composer uses the last row for the written lead. The three live kits use it for the bell |

Send this payload to `app-command` to change three controls in one render.

~~~json
{"cmd":{"id":"studio/composer/apply","revision":0,"feed":"desk/composer","value":{"tone":1.16,"drive":0.9,"seed":83}}}
~~~

The same controls are available inside a visible stage instance, for
example `stage/machine` at frame 124 of APEX. Use `studio-analysis` before
and after a command to compare the step data and the live waveform.

## Timeline

The [editing guide](EDITING.md) covers `studio/range/*` commands, clip and
audio span inspection, linked moves, history, audition loops and sample
export. Query `studio-controls` with `feed=desk/timeline` for the geometry
of each layer. A pointer drag commits once on release. The `hotkeys` list
contains the current Framework shortcuts, action IDs and repeat policy.
It follows the active keyboard context even when inspecting another feed.
Inspect `timeline.durationSamples`, `timeline.windowSamples` and the top-level
`sample` in state for placement below picture resolution. Use
`feed=desk/sample` to operate the detailed waveform. The `sampler` property
exposes the voice map and bank IDs without the WAV payloads.

## Capture

`studio-frame` accepts the same optional `feed`. Without it the result is the full logical editor at 1440 × 810 including the enabled presentation cursor. With it the result is the clean local panel. Use `format=svg` for SVG paths and text, or `format=png` for a base64-encoded lossless image. The result includes frame, sample and revision. An SVG containing film images embeds them as PNG. The API reports the editor content area without OS chrome. Read values and widget bounds through `studio-controls` for an entirely non-raster workflow.

The **Scene** button opens the composite declared in `stage`. The **Desk** button returns to the editor. **Frame** captures the editor. In a native session with a library the PNG is part of the normal revision receipt. In a browser it downloads as a PNG. **Rec** starts and stops a bounded sequence of changes. `studio/frame` and `studio/record` use the same controls. Captures contain up to 120 changed images or stop on crossing 48 MiB of PNG data. They are driven by observed changes to the playhead, edits, drag state and virtual pointer. Very fast gestures or playback can skip intermediate states.

The resulting ZIP contains the PNGs, a `frames.json` index with elapsed milliseconds and project positions, the final editable score and its stereo master. The master follows the project timeline. The index preserves timing during the edit, including pauses. The archive only carries the final mix. Keep the original media alongside that score. For an exact sequence at project frame rate use `--frames` or `--pipe`. Native `--movie` performs full video and audio export.

## Build a standalone web page

Build from Flint in the Studio worker dev lane. Check the dry run for the Studio checkout and its target on C before building. Use the wasm-bindgen version matching the workspace lockfile. The page packer expects the generated bindings and the same raw reel used by the native score. A film-free project can omit `--reel`.

~~~powershell
python -B cicd/cargo.py --dry-run --task studio uzor dev -- build --locked -p uzor-examples --target wasm32-unknown-unknown --features studio-web --example studio_web
python -B cicd/cargo.py --task studio uzor dev -- build --locked -p uzor-examples --target wasm32-unknown-unknown --features studio-web --example studio_web
$wasm = './target\wasm32-unknown-unknown\debug\examples\studio_web.wasm'
& $bindgen $wasm --target web --no-typescript --out-name studio --out-dir "$root/bindings"
python -B ./uzor-examples/src/studio/pack.py "$root/bindings" "$root/score.json" "$root/Studio.html" --reel "$root/Reel" --feed desk
~~~

The file includes the font and license, project, compressed frames, WebAssembly module and its bindings. It needs a browser supporting WebAssembly, Canvas2D, Web Audio with AudioWorklet and gzip DecompressionStream. Click the page or press a key to unlock audio before driving playback through the web bridge. The current packer allows 160 MiB of compressed takes. It deduplicates repeated frames within each source.

For a live composer score, omit `--stems`. The WebAssembly host generates
the five sources from the score. For an [analyzed](ANALYSIS.md) or frozen
session, add
`--stems DIR` to the packer. It embeds five dry WAVs up to 184 MiB
combined, plus the original source rhythm from the adjacent score. Use
the original directory even when packing a revised score. Keep `--reel`
for a project with video. Omitting `--stems` selects internal synthesis.

Browser audio starts after a user gesture. **Export take** downloads the current score and WAV in a ZIP. Repack a saved score with the same media to start a new page.

Use `?feed=stage` on a page with a stage. Add `dev=1` to the query to install the page-local development bridge. No RPC listener is opened by the browser.

~~~js
const rpc = async (method, params = {}) => {
    const reply = await window.__uzorDev.call({id: 1, method, params})
    if (!reply.ok) throw new Error(reply.error.message)
    return reply.result
}
const map = await rpc("studio-controls", {feed: "desk/rack/bank"})
await rpc("app-command", {cmd: {
    feed: map.feed, id: "studio/voice/hat", revision: map.revision
}})
~~~
