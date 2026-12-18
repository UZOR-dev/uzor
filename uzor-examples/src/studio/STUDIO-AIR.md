# PIT RADIO · a headless Studio performance

The control room and the programme share one Rust application. The operator
can drive it through Uzor Dev without showing a window, using the system
audio device or capturing any other application. Use the same score on
native and WASM. The feed is a fictional local stream with an original
animated presenter, local chat reactions and simulated audience counts.
There is no network publication, webcam or microphone. The base performance is instrumental.
The Echo variant adds an isolated voice track.

## Direct a take

Use the materialized Studio and Uzor Dev executables. In the directory
containing this document, with a new output directory on the media drive,
run the following command. The two executable paths are arguments. The
example assumes the Flint development run copies and FFmpeg on PATH.

```powershell
$bin = "./bin"
$out = "./media\NightShift\Rehearsal"
python -B .\air_take.py "$bin\uzor-studio-dev.exe" "$bin\uzor-dev-dev.exe" $out --movie
```

Omit `--movie` for the faster pass with native stills and sound. Keep the
parent directory available and choose a fresh name each time. The director
starts only its own `--headless --dev --feed stage --take` process. Dev
calls are scoped to that PID. The driver asks Studio to record the operator
through `studio/record`, steps the transport and presses actual controls
using revision-checked `app-command` calls. It compares the final state
with the recorded archive and reopens the score from that archive.

This is frame-accurate direction. The elapsed time between IPC calls does
not determine musical placement. The operator archive holds state changes.
The complete film comes from Studio replaying the recorded score on every
output frame. The master never needs a screen recording, RGBA proxy or
browser. Studio invokes FFmpeg for encoding and the script checks the
streams with FFprobe.

| File | Use |
| --- | --- |
| `input.json` | Blank pads, channel trims and release automation before direction |
| `actions.json`, `state.json` | Requests, accepted frames, samples, switcher and slalom results |
| `Operator/studio-*.zip` | Self-recorded editor PNGs, frame index, project and WAV |
| `score.json` | The authored project from the take, ready to reopen |
| `Dev/` | Paired inner window and programme PNGs from `studio-frame`, plus scoped controls |
| `Tracks/` | Five aligned stereo WAVs before the master bus, plus the mastered mix |
| `Board/proof.json` | Storyboard with frame, sample, targets and luma tiles for the accompanying PNGs |
| `Programme/studio.mp4` | Optional continuous programme and its sibling mix and score |

The five channels are drums, bass, chords, lead and FX. Lead includes the
performed electric keys and the written answer. The click belongs to drums.
WAVs use 48 kHz stereo. The source preview precedes all pad edits and mix
rides. Use `Tracks/mix.wav` for the actual performance.

## The screen inside the stream

`stage` mounts `desk/air`. On WALL that feed mounts `desk/air/window`,
which paints the real Studio toolbar with a bounded child
`desk/air/input`. The child shows the working keys and instrument rack
before beat 16 and the working VOLT RUN controls after it. This terminates
the tree even when the operator is looking at the stage. There is one
transport, one steering simulation and one mix. Mounting a screen does
not start another player or sum its audio twice.

Query `studio-controls` for the selected feed before editing. The same
action can have several rectangles. In the directed take
`studio/air/pad/2` at frame 76 points inside the mounted Studio and
`studio/air/pad/2@1` addresses the outer strip. The same pattern holds for
`studio/ride/centre` at frame 326. Re-query after cuts. Coordinates are
local to the requested feed. The pointer seen in the film is a projection
of command targets via the Framework cursor, not a second input event.

| Operation | Dev control | Local control |
| --- | --- | --- |
| Inspect transport, notes, gates and stream | `studio-air` | Counter, meter and gate indicators |
| Start or pause | `studio/play` | Space |
| Switch | `studio/air/take/{pads,ride,host,wall,call}` | F1 through F5 |
| Write a pitch | `studio/air/pad/0` through `7` | Eight large or small keys |
| Clear a column | `studio/air/erase/0` through `15` | Click the 16-step row |
| Steer | `studio/ride/{left,centre,right,auto}` | Z, S, X, E |
| Recall a frame | `studio/seek` on `desk/air/window` | Studio transport ruler |

Pad presses use the next available sixteenth and recur once per bar.
Clearing a step leaves earlier audio and delay tails intact. The score
stores ordered sample offsets. The 120 Hz steering replay resolves gates
at beats 21, 29 and 37. The camera, channel pan, presenter and chat read
that state. The studio clock runs at 30 fps. This composition lasts 11
bars at 174 BPM, rounded to 455 frames or 728000 samples per channel.

## Echo in three dimensions

Run this script with a local mono PCM16LE WAV at 24 kHz. A short dialogue
fits the same 455-frame performance. The helper arms the track before the
first frame. Every pose, switch, note and lane change runs through the
revision-checked Uzor Dev interface. The script rolls short operator archives
and compares the last archive with the master. The printed movie, aligned
WAVs, per-edit receipts, board and reusable score share the same timeline.

```powershell
$bin = "./bin"
$root = "./media\Echolink"
python -B .\echo_take.py "$bin\uzor-studio-dev.exe" "$bin\uzor-dev-dev.exe" "$root\Repeat" "$root\Voice2\echo.wav" --movie
```

Mount `desk/avatar` as a panel, `desk/call` as a picture or open the
`call` scene in `desk/air`. The avatar desk includes a seek ruler, camera
and hand banks, playback and twelve draggable controls. The call shows
the ride as a second native feed. A call has direct camera and hand
buttons and four programme returns. No screen readback or camera input
is used. Existing onair scores keep their original presenter until the
first avatar cue or a new avatar track is added.

Get a revision with `studio-avatar`, which also reports the evaluated
pose, sample, frame, mouth and ordered keyframes. Query `studio-controls`
with `feed: desk/avatar` to enumerate controls. Each example below
assumes the preceding operation succeeded and no concurrent edit occurred.

```json
{"cmd":{"feed":"desk/avatar","revision":0,"id":"studio/avatar/look-x","value":0.8}}
{"cmd":{"feed":"desk/avatar","revision":1,"id":"studio/avatar/smile","value":0.93}}
{"cmd":{"feed":"desk/avatar","revision":2,"id":"studio/avatar/gesture/wave"}}
{"cmd":{"feed":"desk/avatar","revision":3,"id":"studio/avatar/camera/side"}}
```

Values use the interval [0,1]. Head yaw, pitch and roll, horizontal and
vertical gaze and brow position centre on 0.5. Blink left, blink right,
jaw, lip rounding and breathing use zero for off. Smile widens and curves
the lip mesh. Keys start a short easing interval at the playhead. Seek a
few frames forward to see the settled pose. Wave, peace and point return
to neutral after the accent. Rest cancels the gesture. Front, portrait,
side and wide change perspective, camera position and framing.

The score stores `avatar.events` as [sample, key index, value] tuples at
48 kHz. Indices follow the append-only KEYS table in avatar.rs. The
optional `avatar.pcm24` is base64 mono PCM16LE, limited to 100 s per
embedded clip. Its 10 ms amplitude and band features animate opening,
rounding and stretch independently of the beat. Manual jaw and round
set lower bounds. The stereo bed ducks ahead of speech. The voice WAV
is the dry source at project rate. This envelope method does not identify
linguistic phonemes.

The procedural rig uses a depth-tested portrait mesh, local head and wrist
spaces, layered hair and facial surfaces. It is not a VRM importer. A future
tracker can calibrate neutral head transform and gaze, map expression
coefficients to the same axes, timestamp samples against the transport and
release tracking to neutral on loss. Camera switching stays independent of
the actor. Reference conventions include [VRM expressions](https://github.com/vrm-c/vrm-specification/blob/master/specification/VRMC_vrm-1.0/expressions.md)
and [landmarks, expression weights and transforms](https://ai.google.dev/edge/mediapipe/solutions/vision/face_landmarker).
