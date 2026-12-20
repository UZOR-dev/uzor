# Uzor Studio

See [Studio work areas](STUDIO-MODULES.md) for Inspect, Edit, Avatar,
Music, Art and the planned Voice processor. Start a source review with
`uzor-studio --inspect SOURCE NEW_DIR`. Read `brief.json` first. The default
keeps the original programme intact. Add `--mode music` for note estimates.

## Directed shorts and the object editor

Press **I** for the shot list, **O** for the shape editor, **U** for the
sample pad and **Y** for FM Keys. **H** changes the finish and **V** changes
the contour. Press **Space** to play. The controls work on stage, in a nested
monitor and through Uzor Dev. [Four ten-second projects](presets/cuts/README.md)
exercise the cameras, graphic animation, curve tools and music. The fourth
[score](presets/cuts/shape.json) opens directly with `--score`.

See the [production plan](STUDIO-DIRECTION.md) for the boundary between the
working examples, the generated style studies and the remaining work.

## Performance desk

For a playable demo open [PRISM-64](presets/live/prism-64.json) with
`--score`, press **Space**, then turn Drive or tap a pad. **B** opens the
drum machine, **K** the pattern editor and **M** the stereo compressor.
**J** turns the 64 pads into an animated score. **P** cycles the four
interactive 3D treatments. See the [live editions](presets/live/README.md)
for the other scores, Uzor Dev performance and export commands.

Use [source analysis](ANALYSIS.md) to import audio or video, inspect rhythm
and pitch, edit a part or replay a transcription through the FM synth and
drum kit. Press **A** to open that page. Press **C** for the
[Rust composer](presets/acid/README.md). Generate acid techno, hardtek
or rally house with `--compose`. Each session includes a 24-second stage,
an editable score, a stereo mix and five separate channels.

Open **Timeline** to insert, overwrite or ripple cut individual audio and
video tracks. Use **Wave** for sample-accurate editing, audition and kit
assignment. **Gallery** opens the console, step sequencer, FM instrument
and interactive art. The [editing guide](EDITING.md)
describes the mouse gestures, keyboard shortcuts and Uzor Dev commands.

Open **Desk** to edit real programme thumbnails, audio regions, FM notes,
master EQ and rhythm code. [Live widgets](LIVE.md) covers the desk,
individual instrument views, nested stages, channel WAVs and raw video feeds.
See [Studio control and capture](CONTROL.md) for native and WASM builds,
widget values, remote edits, cursor gestures, PNG and SVG output, and recordings.

The [native binary](../bin/uzor_studio.rs) selects local assets and destinations at launch. The [web host](web.rs) opens a self-contained session. A single [Rust page](mod.rs) owns playback, actions, capture and deterministic rendering. [Studio widgets](../../../uzor/src/ui/widgets/universal/performance.rs) take their colours and normalized values from the painter. The [transport](../../../uzor-framework/src/production.rs) relates samples, beats, sixteenths and frames. Native Studio can run without a browser, a screen grab or the source application.

## Run

Build the example with the `native,studio` features. Use Flint's lane runner on workspace. Materialize the development binaries through binstore before running them. The optional CLI and review example are separate programs.

```powershell
python cicd/cargo.py uzor dev -- build --locked -p uzor-examples --features native,studio --bin uzor-studio
python cicd/cargo.py uzor dev -- build --locked -p uzor-devtools --bin uzor-dev
python cicd/cargo.py tesserax dev -- build --locked -p tesserax-framework --example render_job

$studio = "./bin\uzor-studio-dev.exe"
$client = "./bin\uzor-dev-dev.exe"
$verify = "./bin\render_job-dev.exe"
$root = (New-Item -ItemType Directory -Force runtime/promo/native).FullName
& $studio --library $root
```

The embedded [starter](../../../uzor-devtools/tools/promo/session.json) generates sound locally. Click a clip to jump to a cue, click the waveform to seek, or use the frame buttons. Play auditions the mix on Windows. Use `--quiet` to skip audio output. Change the view and background, drag a fader or toggle a cell. In an unobstructed amplifier or rhythm view the knobs and pads are input targets too. Drag a visible application crop to key its centre. Positions interpolate on the source clock.

A session with `--library EXISTING_DIR` creates a fresh take directory. Alternatively use `--take NEW_DIR` for one explicitly named session. Every accepted action increments the revision and writes the following files using a five-digit sequence number.

| File | Meaning |
| --- | --- |
| `00001.png` | Native editor frame including the accepted action's pointer |
| `00001.json` | State, sample, controls, painted image regions and luminance tiles |
| `00001.score.json` | Complete editable score at that revision |
| `00001.wav` | Full 48 kHz stereo PCM16 mix for an **Export take** action |

Select **Render MP4** in a recording session to render the full score in the background. The installed Studio executable receives the saved revision and the same media paths. Leave the external files in place. Editing can continue during export. One render at a time runs per editor. The result appears under `film-00003/studio.mp4` for revision 3. See `film-00003.log` if the encoder fails. The recording-only button is omitted from offline frames.

Without a recording directory the session is in memory. An I/O error is surfaced as a status message and a `captureError` on a command reply. A failed write can leave partial files. Reopen a complete score and supply the same external media. The editor stores the transport position in the receipt. Reopening the score begins at frame zero.

## Assemble a film

Record one or more [window takes](../../../uzor-devtools/README.md#scripted-window-takes).
Supply the take directories in playback order. FFprobe and FFmpeg must be on PATH.
The importer reads the movie beside each receipt and leaves all input files intact.
It writes a named source per input, followed by `score.json` in a new directory.

```powershell
& $studio --assemble "$root/edit" "$root/take-a" "$root/take-b"
$project = @('--score', "$root/edit/score.json", '--reel', "$root/edit")
& $studio @project --library $root
& $studio @project --frames "$root/frames" 12 6
& $studio @project --audio "$root/audio" 12 6
& $studio @project --movie "$root/film" 12 6
& $studio @project --workspace --movie "$root/workspace" 12 6
```

Each take must have the same rate. Local movie files can also be supplied directly.
Their first video stream is converted to the take rate, or to 30 fps for a files-only
edit. The importer uses coded orientation and ignores embedded audio. Normalize
rotation and variable image sizes before import. The default score generates music.
The first cut fits each complete take into 1920 × 1080 in input order. A separate
hold extends the last image to a full bar. Imported projects start at 120 BPM or
80 BPM for pieces over 128 seconds. Insert and ripple edits change the output
length independently of this score. See [current capacity](EDITING.md#current-capacity)
for the offline renderer and importer budgets.

Allow disk space for `width × height × 4 × frames` bytes per video.
Each file is tightly packed straight-alpha RGBA, named `<source>.rgba`.
Keep completed movies and scripts for recutting. The film score only stores IDs.
Existing raw media may be supplied directly with `--reel` and a matching score.

The following is a complete short score for two 30 fps sources.

```json
{
  "version":1, "fps":30, "bpm":120, "bars":2, "music":"Glass",
  "performance":{"objects":[],"events":[]},
  "sounds":[{"frame":60,"kind":"lock","gain":0.2}],
  "film":{
    "paper":"#0a0c12",
    "sources":{"a":{"width":1280,"height":720,"frames":60},
               "b":{"width":1280,"height":720,"frames":100}},
    "clips":[
      {"id":"opening","track":0,"span":[0,60],"source":"a","range":[0,59],
       "keys":[[0,960,540,1920,1]]},
      {"id":"answer","track":0,"span":[60,120],"source":"b","range":[20,79],
       "keys":[[0,960,540,1920,1],[59,960,540,1660,1]]},
      {"id":"caption","track":1,"span":[48,92],"text":"Together","bold":true,
       "keys":[[0,960,900,60,0],[12,960,860,60,1],[43,960,840,60,0]]}
    ]
  }
}
```

The [edit model](../../../uzor-framework/src/production/edit.rs) supports up to 32 sources,
256 clips and eight tracks. All frame numbers are zero-based. A `span` includes the
first frame and excludes the end. A `range` includes both source endpoints. Reverse
the endpoints for reverse playback or repeat one point for a hold. Choose different
lengths to retime a shot. The optional `crop` is a source pixel rectangle [x,y,w,h].
Use two clip IDs for a full shot and an independent detail of the same take.

Each key specifies local frame, x, y, width and opacity. Motion eases between keys.
The position anchors a picture at its centre. For a title, width becomes font size
and `align` can be `left`, `center` or `right`. Track 0 is at the back. File order
breaks ties. Choose `glow` and `lines` for moving backgrounds and `ink` for a title
or picture outline. Colours use six hexadecimal digits after `#`.

The Video workspace has a clip inspector, trim faders, waveform and track view.
Click inside a clip to select and seek. **Split** preserves the original source
mapping and ease across the cut using a shared clock stored as `slice`. Select the
left side and use **Join** to remove an unchanged boundary. A slip moves the
source by one frame. **Hold frame** takes the source frame at the playhead.
Use **Mixer** for the step editor. The arrangement button cycles **Glass** (FM bells),
**Felt** (electric keys) and **Pulse** (syncopated bass). It replaces the base rhythm
and voices while retaining automation and cues. A `sounds` entry accepts `tap`,
`lock` or `sweep` and a gain from zero to one. Each onset is at frame × 48000 / fps.

## Use a single application proxy

Supply a version 1 score with a `performance` object. See [the performance desk](../../../uzor-devtools/tools/promo/README.md) for object and cue authoring. Set `$source` to the prepared movie and `$parts` to its matching render directory. The source must have one frame per score frame at the project rate. Convert it once to tightly packed straight-alpha RGBA. The size is 921,600 bytes per frame. The raw file has no timestamp or colour metadata.

```powershell
ffmpeg -v error -n -nostdin -i $source -map 0:v:0 -vf "scale=640:360:flags=lanczos" -fps_mode passthrough -pix_fmt rgba -f rawvideo "$root/window.rgba"
$project = @('--score', "$parts/score.json", '--stems', $parts, '--proxy', "$root/window.rgba")
& $studio @project --library $root
```

Both media options are independent. The five dry stereo 48 kHz float32 WAVs are `drums`, `bass`, `chords`, `lead` and `fx` in the format written by the promo renderer. Keep its original score beside them. A rhythm change rebuilds the drum part with the Rust synthesizer. Fader-only changes keep the original parts. The native mixer applies channel gains, rides, performance trims, soft clipping and an end fade. Its output differs from the JS amplifier, compressor and master. Reopening a native take with its original parts is the reproducible path.

## Direct through Uzor Dev

Start the GUI with `--dev`, or choose `--headless` for an offscreen, quiet host. Keep discovery in a local runtime directory. Use the same environment for the client and host. Bind the actual host PID. The example uses PowerShell 7.3 or later and its standard native argument passing.

```powershell
$env:XDG_RUNTIME_DIR = $root
& $studio @project --headless --library $root
```

From another shell with the same variables, set `$studioPid` to the host PID, then run

```powershell
$bind = @('--app', 'uzor-studio', '--pid', "$studioPid")
& $client @bind state
& $client @bind app-command 'cmd={"id":"studio/seek","value":255,"revision":0}'
& $client @bind app-command 'cmd={"id":"studio/fader/bass","value":0.42,"revision":1}'
& $client @bind app-command 'cmd={"id":"studio/save","revision":2}'
& $client @bind screenshot source=offscreen -o "$root/window.png"
```

Use a project with at least 256 frames for that sequence. Inspect `state` before editing. A stale revision, an absent target or an invalid value fails. A recording action should return `captured: true`. Resolve targets again after changing the scene.

| Target | Value and effect |
| --- | --- |
| `studio/seek`, `studio/cut/2`, `studio/prev`, `studio/next` | Zero-based frame for seek. A cut number is a zero-based cue index. |
| `studio/play`, `studio/save` | Toggle playback or commit a frame with its full mix. |
| `studio/clip/answer` | Select a clip by ID and seek to its start. Supply an object such as `{"range":[40,99]}` to patch the clip in place. Allowed fields are `range`, `span`, `keys`, `track`, `source`, `crop`, `radius`, `ink`, `text`, `align` and `bold`. |
| `studio/insert`, `studio/remove` | Supply a complete video or title clip to insert and select it. With no value, **Copy** duplicates the selected clip on a free upper track. **Remove** drops the selection from the score and keeps its media. |
| `studio/split`, `studio/join`, `studio/earlier`, `studio/later`, `studio/freeze` | Edit the selected clip. Read `selected` and `clips` from state to check the result. |
| `studio/workspace`, `studio/music` | Switch Video and Mixer workspaces or change the synthesized arrangement. Imported stems keep their voices. |
| `studio/movie` | Start an MP4 export in a recording session. Check `movie.status` and `movie.revision` in the state for completion. |
| `studio/view/amp`, `studio/wall` | Set a view or cycle the background. The view named `art` displays the application proxy when present. |
| `studio/cell/hat/3`, `studio/scene/pad/hat/3` | Toggle the fourth hi-hat cell from the current sixteenth. |
| `studio/fader/bass`, `studio/scene/knob/bass` | Set a trim in the range 0 to 2. A guard key preserves the preceding frame. |
| `studio/panel/graph` | Set `[x,y,scale]` on a visible panel named `graph`. Centre coordinates are relative to the stage interior and range from −1 to 2. Scale ranges from 0.1 to 4. |

## Shoot and review

The following example works with the embedded starter. Supply `@project` before `--board` and `--movie` to use an external score. Every output directory must be new.

```powershell
'{"shots":[{"frame":0,"targets":["studio/play"]},{"frame":60,"sample":96000}]}' | Set-Content -Encoding utf8NoBOM "$root/story.json"
& $studio --board "$root/story.json" "$root/board"
& $verify --review "$root/story.json" "$root/board/proof.json"
& $studio --movie "$root/film" 0 360
```

A range is a first frame and a count. Film projects render the programme at 1920 × 1080. Use `--workspace` for the 1440 × 810 editor, the default without a film. FFmpeg encodes the RGBA stream and matching WAV as H.264 and AAC in `studio.mp4`. Every range also produces `mix.wav` and `score.json`. Use `--audio` for those two files alone or `--frames` to add one PNG and JSON receipt per absolute frame. Rendering evaluates score keys without reissuing actions.

The [reviewer](../../../../tesserax/tesserax-framework/examples/render_job/story.rs) accepts 1 to 256 ordered shots. Only `frame` is required. Add `view`, `background`, `messages`, `step`, `proxy`, `min_level` or `max_level` for editorial expectations. A level map uses channel names and normalized values. The `active`, `panels` and `targets` lists require subsets of the scheduled objects, drawn proxy crops and available controls. A reference can also include the 144 values from a reviewed shot's `luma` and an optional `max_luma_error` in 8-bit levels. To require exact pixels from two runs on the same machine, use `uzor-dev compare a.png b.png --tol 0 --max-changed 0 --json`.

For a film, require `size`, `music` or a subset of visible clips, for example `{"frame":60,"sample":96000,"panels":["answer"],"clips":{"answer":{"source":"b","frame":20,"track":0}}}`. Position and opacity may be checked as well. A clip scheduled with nonzero opacity can still lie outside the picture. Use `panels` to require a painted video region. The Story area and rich social and simulator interactions remain separate from the film track list. Exact typography depends on local fonts. A passing review covers the requested facts and image references only.
