# Uzor Studio

The editor is a native Uzor Framework host. The [binary](../bin/uzor_studio.rs) selects local assets and destinations at launch. A single [page](mod.rs) owns playback, actions, capture and deterministic movie output. [Studio widgets](../../../uzor/src/ui/widgets/universal/performance.rs) take their colours and normalized values from the painter. The [transport](../../../uzor-framework/src/production.rs) relates samples, beats, sixteenths and frames. The studio never needs a browser, a script runtime, a screen grab or the source application.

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

## Use a captured application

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

A movie range is a first frame and a count. The native CPU painter writes the editor at 1440 × 810. FFmpeg reads its RGBA stream and the matching WAV to create `studio.mp4` with H.264 and AAC. A complete output also has `mix.wav` and `score.json`. This is a deterministic replay of project keys. The per-action images document transport clicks and revisions separately. A movie renders the selected score without reissuing commands.

The [reviewer](../../../../tesserax/tesserax-framework/examples/render_job/story.rs) accepts 1 to 256 ordered shots. Only `frame` is required. Add `view`, `background`, `messages`, `step`, `proxy`, `min_level` or `max_level` for editorial expectations. A level map uses channel names and normalized values. The `active`, `panels` and `targets` lists require subsets of the scheduled objects, drawn proxy crops and available controls. A reference can also include the 144 values from a reviewed shot's `luma` and an optional `max_luma_error` in 8-bit levels. To require exact pixels from two runs on the same machine, use `uzor-dev compare a.png b.png --tol 0 --max-changed 0 --json`.

The current native workspace has a single source clock. Chat and post text appear in the Story area. Panel, player, timer and title views are native. Rich social interactions, additional device gestures, detailed sound design and independent scene decoration are still prototyped in JS. Exact typography depends on the local fonts. A passing review covers the requested facts and image references only.
