# Recorded camera performances

A recording can supply one camera tile to two independently drawn 3D actors. The native inspector measures motion once. The Rust player evaluates the recorded clip, the user's edits and the voice envelope at the same 48 kHz sample. It can seek backwards or switch cameras without opening a decoder or running the model. There is no physical camera, screen capture, network broadcast or face texture in this path.

## Import

Use a local file or a bounded window accepted by Studio broadcast inspection. Example with an inset at the top left and a local measurement model:

```powershell
uzor-studio --inspect interview.mp4 review --start 10 --duration 10 --mode speech --face-model face_landmarker.task --face-box 0,0,0.23,0.32 --face-actor echo
uzor-studio --project review/Project --feed desk/avatar/tracking --dev --headless --take session
uzor-studio --project review/Project --feed desk/avatar/pair --movie pair 0 300
uzor-studio --score review/Face/score.json --feed desk/avatar/scene --movie portrait 0 300
```

All output directories must be new. For a service archive already recorded to a local window use `--inspect VOD_URL review --attach window.mov --origin ORIGINAL_SECONDS --start ABSOLUTE_SECONDS ...`. The start and origin use seconds on the same source clock. Online inspection requires explicit network permission. The optional Flint wrapper `cicd/uzor/scripts/studio_inspect.py` accepts `--face` to resolve the prepared model and scoped Python dependencies. Use `--lang en` or `--lang ru` with that wrapper for an optional local draft transcript. Recognition text does not drive phonemes.

Use Python 3.11+ with NumPy and Pillow, FFmpeg and ffprobe. The optional face pass was exercised on Windows with Python 3.12 and MediaPipe 0.10.32, using the [float16 task bundle, version 1](https://storage.googleapis.com/mediapipe-models/face_landmarker/face_landmarker/float16/1/face_landmarker.task). The native binary embeds the Python scripts. The model and runtime libraries are external. Inference is CPU video mode, one face per tile. The loader records the task SHA-256. Keep video, model weights, voice, landmarks, labels, output and generated scores in the local media library, outside Git.

The box is normalized x, y, width, height in the displayed frame. Select a region with a single visible face and stable framing. The default is the entire frame. This version processes 1–900 frames of continuous speech-mode audio and video at 30 Hz. A recording without audio or a long recording needs a suitable review window. Music separation is off. A failed face pass reports an error, never a successful synthetic performance.

## Review and replay

* `report.json` contains the frame count, detection count, missing indices, source sample, box, schema and model hash. Check `face.status` before using the score.
* `Face/board.jpg` samples the tile with zero-based frame numbers and absolute source times. `board.jpg` and `changes.json` describe the full picture. Sampled boards may omit brief gaps. Consult the missing list.
* `Face/landmarks.npy` contains normalized 478 × 3 observations at each presentation time. Zero rows accompany missing observations. `Face/observations.json` contains expression coefficients and transforms, with null for a missed detection.
* `Project` contains the editable video and original stereo programme. A recorded performance uses that stereo mix once. `Face/score.json` is a portable alternative with a 24 kHz mono preview. It carries compressed contours, face controls and the voice preview, without source video or a music bed. The Rust player and renderer consume this data on native and web builds. Import is native only.
* Use `--project review/Project --score session/00004.score.json` to replay a particular saved project revision with its original reel and source audio. A score created with the standalone option already contains the mono preview.

The [Face Landmarker](https://developers.google.com/edge/mediapipe/solutions/vision/face_landmarker) estimates geometry, an alignment transform and 52 expression coefficients. These are visual measurements. Individual muscle activations and the screen point a person looks at cannot be read from them. The adapter combines the transform, iris displacement and classifier scores, eye-local axes, relative face size and mouth aperture. It partially recentres each clip using medians and a low percentile for eyelids, smooths noisy measurements and holds gaze through full blinks. A missing measurement keeps the previous pose for three frames, then decays toward neutral. The lock flag always describes that measurement, including during a hold.

## Directing through Uzor Dev

Read `studio-avatar` for current revision, sample, actor, mouth and evaluated transforms. List the interactive regions with `studio-controls` and the desired feed. `studio-frame` on any feed returns a native PNG or SVG. Use `app-command` with the last acknowledged revision and, for individual frame edits, the sample guard.

```json
{"cmd":{"feed":"desk/avatar/tracking","revision":0,"id":"studio/avatar/model/rook"}}
{"cmd":{"feed":"desk/avatar/tracking","revision":1,"id":"studio/avatar/track/eyes","value":0.83}}
{"cmd":{"feed":"desk/avatar/tracking","revision":2,"id":"studio/range/seek","value":406400}}
```

* `desk/avatar/tracking` shows the actor, measured contour, lock status, clock, motion meters and damped controls. `studio/avatar/track/{head,face,eyes,lips}` scales movement. `voice` blends captured mouth shape with the voice envelope. A value of one gives the audio estimate full weight. `damp` controls a symmetric smoothing kernel. `sync` maps [0,1] to −200 through +200 ms, positive values read a later camera frame. The audio clock stays fixed.
* `studio/avatar/track/neutral` sets the current head transform, relative translation and gaze as rest. `reset` restores the seven defaults and clears that neutral. They are timed events. Rewinding restores the earlier performance.
* `desk/avatar` exposes the [manual controls](STUDIO-AIR.md), gestures, lenses and actor switches. A hand gesture is a directed cue. This tracker measures the face only. `desk/avatar/scene` is the current actor without operator UI. `desk/avatar/pair` evaluates Echo and Rook against the same performance. The character models have separate geometry, eyes and mouths. The hair, ears and scarf respond to recent motion.
* To correct a single observation, copy `studio-avatar.tracking.observed`, change entries by name using `tracking.schema`, and send the whole array as `value` to `studio/avatar/track/frame` on the tracking feed. This is a data edit, separate from the panel sliders. A literal JSON null clears the override. `tracking.rawFrame` is the index edited, independent of sync. `tracking.corrected` contains the override or null. `tracking.frame` is the sampled index after sync. Keep the original lock flag when adjusting a pose. The edit is applied before interpolation and damping, leaving the measured row intact.

Rows store lock (0 or 1), yaw, pitch, roll, lookX, lookY, smile, brow, blinkL, blinkR, jaw, round, wide, browBias, smirk, squint, pan, rise and lean. Left is screen left. Smile through wide use [0,1]. Signed fields use [−1,1]. Each row spans 1,600 samples. The count of rows and order of fields are validated on load.

## Calibrating eyelids

Measure first, review the source pictures and mark desired closures of the two screen-side eyelids. Zero is open. One is closed. Assign entire groups of nearby frames to either fitting or checking. Supply at least six fit frames and an independent check group. Use a second recording to assess generalization. Example record in the labels array:

```json
[{"frame":46,"blink":[0.18,0.21],"split":"fit"},{"frame":205,"blink":[0.05,0.06],"split":"check"}]
```

```powershell
python -B eyelids.py review/Face labels.json profile.json
uzor-studio --inspect interview.mp4 calibrated --start 10 --duration 10 --face-model face_landmarker.task --face-box 0,0,0.23,0.32 --face-profile profile.json
python -B test_face_capture.py
```

The optional profile fits a six-coefficient ridge regression shared across both eyes. It uses measured aperture, eyelid estimates, head tilt and mirrored yaw. The loss is absolute deviation from animator-selected closures on unseen frames. The fit never updates the neural model. Keep the plain import for comparison, especially for strong blinks, occlusion and side views. Profiles do not become global settings.

A future live adapter can emit timestamped observations in the same schema with an explicit input delay and a causal filter. For richer rigs, useful independent controls include cheeks, lateral jaw, upper and lower lip, tongue, inner and outer brow, asymmetric lids, and per-expression arbitration between blink, look and speech. See [VRM expression mixing](https://github.com/vrm-c/vrm-specification/blob/master/specification/VRMC_vrm-1.0/expressions.md). Current actor controls remain discoverable through the native API.
