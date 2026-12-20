# Studio Inspect · evidence on the source clock

[Inspect](STUDIO-MODULES.md) owns observations. [Edit](CONTROL.md) maps a
source location to the current cut. [Avatar](STUDIO-FACE.md) drives a rig.
[Music](ANALYSIS.md) estimates a score or plays an authored part. Inspect
does not treat rig interpolation, an editing grid or a sound bank as evidence.

## Open one interval

Start with a local input and a new review directory. Use a continuous interval
up to 30 seconds. On Flint the launcher prepares the selected libraries and
models under `./runtime/studio-inspect`. Use the printed
`localReview/Project` for repeated edits, playback and Uzor Dev. If the
requested destination is on E, a successful run also publishes a complete
review archive there. Its relative project and report links are preserved.

The worker launcher lives in `./cicd/uzor/scripts`.
It selects the materialized `uzor-studio-dev.exe` under
`./bin`. Integrate the native worker
and launcher together. The launcher passes `--work-root` to the native
inspector and needs a build with that option.

~~~powershell
$scan = 'cicd/uzor/scripts/studio_inspect.py'
python -B -P $scan $source $review --start 10 --duration 12 --whisper --lang en --body --face-box 0,0,0.23,0.32 --chat-box 0.0125,0.34167,0.21875,0.16667 --chat-rows 5 --events $log
python -B -P $scan $music $other --mode mixed --duration 12 --whisper --lang ru
~~~

Use your own normalized x,y,width,height regions. Choose one face tile and
complete, equal-height rows in each text strip. For a separate, fixed alert
area use `--alert-box` and `--alert-rows`. Omit each detector that has no
applicable region. For a local excerpt of a platform recording, pass the
platform URL as source and `--attach FILE --origin SECONDS`. Supply
`--start` on that same source clock. Public retrieval requires explicit
`--allow-network`. A decoded VOD alone provides no platform chat history.

* The default `speech` mode preserves the programme mix. `--lang ru|en`
  selects local Vosk in the launcher. `--whisper` selects a local
  CTranslate2 model with word timestamps. Captions are an alternative.
  The native adapter accepts `--asr-model DIR` and `--ocr-model FILE`.
  It embeds the adapters. Python, model weights, ONNX Runtime, NumPy,
  Pillow, FFmpeg and the requested inference runtimes are external.
* Use `--mode music` for spectral bands and note estimates. `--mode mixed`
  combines these with timed text or ASR and optional face and hand tracking.
  In a mixed project mouth motion follows the camera. The complete preview
  audio stays in the standalone face score. There is no isolated vocal stem.
* `brief.json` contains coverage, file names and an event index summary.
  `events.json` stores at most 1,024 entries. Check `truncated`, `overlays`,
  `withheldSpeech`, `report.json` and each detector status before interpreting
  an empty result. Time intervals are half-open in source seconds. Sample
  positions use 48 kHz. A review frame spans 1,600 samples from `originSample`.
  Keep source PTS for original frame lookup.
* `transcript.json` includes word times and model confidence when available.
  Whisper runs without random temperature retries. An overlong initial
  word may carry both the original time and a refined onset. Very low confidence or implausibly stretched Whisper phrases go
  into `withheld`. They stay out of speech events and WebVTT. Check names,
  residual errors and overlaps against `mix.wav`. These checks are heuristic.

## Repeat a local review on Flint

The archive holds the original. For off-volume input the native inspector
reads the blocks requested by FFmpeg, with 512 KiB blocks and a 128 MiB
cap per source revision. The cache key includes the resolved path, file
identity, size and modification time. Reuse still checks source metadata.
Header and tail bytes are included. A file changed in place without any
metadata change needs a distinct revision. The local adapter uses bounded
HTTP ranges on loopback. FFmpeg and ffprobe must support both
`request_size` and `initial_request_size` for this path.

Check `source.localBlocks.archiveBytesRead` in report.json and
`assetBytesImported` in the launcher receipt. Both should be zero on a
warm repeat of the same interval. The review still runs inference and
decoding. Compare project hashes and original timestamps across runs.
Use a new output directory each time. Fresh platform requests and new
intervals may require new input. The prepared asset revision is pinned by
the launcher helper. Advance it deliberately when changing the provisioned
Python packages or models.

On this workstation the launcher reserves 5 GiB of free space and budgets
6 GiB for its managed working set. These are preflight estimates. Previous
reviews, incomplete imports and scratch count toward the working set.
No automatic eviction runs. Use Marvis Trash for authorized retirement
after checking the finished archive.

### Rendering boundary

Studio uses `uzor_framework::offscreen` for both native and WASM frame
readback. `studio` enables `dev-control`, which includes `automation` and
the URX CPU renderer. `studio-urx` adds the native 3D path. `studio-web`
retains the web canvas host. The separate `png` feature belongs to eight
standalone image generators. Keep it out of Studio build commands.

`frame_output.rs` draws at physical pixel dimensions over transparent
black. Keep premultiplied RGBA8 for measurements and alpha-weighted ASCII.
Pass owned frames to `encode_png`. Use `straight_rgba` for cached images
and live buffers, or `unpremultiply` in place before writing raw RGBA.
Frame queries, checkpoints and scheduled export return rendering errors.
A failed live render stops that feed and reports `deck.liveError`. An
unavailable decoration cache or effect pass falls back to the original
drawing without duplicating interactive areas.

On workspace invoke `python -B cicd/cargo.py` from Flint. Use `--dry-run`
first and verify the source `./` and the target
`./target`. The worker uses
`--task studio uzor dev -- build --locked -p uzor-examples --features
native,studio-urx --bin uzor-studio`. Keep normal dev assertions and
runner profile defaults. To inspect platform dependencies replace the
build arguments with `tree --locked -p uzor-examples --no-default-features
--features native,studio-urx --target all --edges normal,build`. Repeat
with `studio-web` for the browser feature set.

## Inspect a conversation

The launcher expands `--deep` to local `--audio-models DIR` and
`--vision-models DIR` staged from the InspectPeople model collection.
The adapters are embedded in Studio. Inference uses local CPU runtimes and
external weights. Keep the weights and generated media outside the source tree.

~~~powershell
python -B -P $scan $vod $review --attach $clip --origin 8182 --start 8182 --duration 24 --deep --whisper --lang en --body --face-box auto --tip-box 0.6484375,0,0.3515625,0.21666667 --kick-chat 668 --window-utc 2026-12-18T00:25:05.346Z --allow-network
~~~

This example uses one measured layout and replay clock. Replace the numeric
room, timestamp, crop and source offsets together for another broadcast.

| Stage | Output and limits |
| --- | --- |
| [Audio](inspect_audio.py) | `seg.onnx` (pyannote segmentation 3) resolves up to three local voices in overlapping 10 s windows. `speaker.onnx` (WeSpeaker ResNet34 LM) compares timbre across pauses. Turn labels use 20 ms cells. Word votes preserve competing or missing evidence as `overlap` and `unknown`. Speaker numbers are local to one scan and may include playback or synthetic voices. |
| Sound | `yamnet.onnx` and `yamnet.csv` provide AudioSet scores every 480 ms. `--sound-bank DIR` compares embeddings to up to 64 local PCM16 WAV references, using up to the first six seconds of each. A similarity is a suggestion. It never creates an instrument or a musical score. |
| [People](inspect_people.py) | `objects.tflite` (EfficientDet Lite0) and `face.tflite` (short-range BlazeFace) scan the proxy every 12 frames. Matched boxes share temporary IDs across adjacent samples. An inset is proposed from repeated corner faces and edge estimates. `--face-box auto` uses that estimate with `--face` or `--body`. With no reliable inset give an explicit crop. Inspect individual frame measurements separately. |
| [Chat](inspect_chat.py) | Public Kick history via `--kick-chat ROOM --allow-network` uses the requested window's UTC anchor. `--window-utc` supplies the exact UTC instant of **the requested start**, including any offset into an attached file. The alternative `--chat-log FILE --chat-provider kick\|twitch\|youtube` accepts JSON or JSONL from an export or a recorder. Twitch comments and YouTube replay actions have VOD offsets. EventSub, API chat and absolute Kick rows need a UTC anchor. |
| Alerts | `--tip-box` reads adjacent light name and green price or yellow membership blocks plus message lines in a supplied crop at 5 Hz. The separate `--alert-box` accepts single-line overlays. A detected amount is evidence of a graphic. Check `proof`, `raw`, `ambiguousSymbol` and `timing` before using it. Payment and causal reaction are unverified. |

See `audio-index.json`, `scene-index.json`, `platform.json` and `events.json`.
Each file under `Speakers/` is a full-duration stereo time mask of the 48 kHz
mix. The sum reproduces the decoded PCM exactly. Overlapping speech has its
own mask. Background sounds stay with the active speaker. No independent
voice waveform is inferred during simultaneous speech. `rest` means no
speech label. The native Listen buttons apply these source intervals to the
current edit before mixing, including cuts and repeated clips. Select the
active button again to return to the mix.

Inspect the `platform` status and per-page counts before relying on coverage.
Messages with a repeated platform ID are deduplicated. A unique matching
screen line adds `screen` with its separate display time. A donation's
`readAlong` matches the text to words from one diarized voice.
`responseCandidate` is the next nearby different voice after the match,
with a seek command and an explicit unknown causal relationship. Inspect
the surrounding frames and audio before making an attribution.

### Separate chat, subscriptions and payments

`studio-events kind=subscription` returns new memberships, renewals,
milestones and gifts. Duration (`months`) and quantity (`count`) are separate
from currency. The media desk shows independent Chat, Tips and Subs rows.
A chat author with a badge remains a chat author. For known two-block
overlays use `--tip-box` for both prices and membership durations. A color
is insufficient without legible units. For plain one-line subscription
alerts use `--alert-box`. OCR describes the visible banner and its first
observed time. It does not confirm a transaction. Cross-check public
platform or exported logs when available.

## Delivery and visible speech

Each measured speaker has a `delivery` summary. A turn carries the 20 ms
fundamental-frequency and level curves, plus candidate accent samples.
Pitch uses normalized autocorrelation of a 40 ms frame. Zero means no
usable pitch. Gaps are between turns of the same voice, which may contain
another speaker. Recognized words per active second depend on transcript
coverage. Energy peaks are acoustic accents, never a syllable count.
`cameraEvidence` compares mean absolute jaw movement on adjacent locked
frames during each voice and the other single voices. It measures the
selected camera only. A higher ratio can also result from chewing or lag.

On speech sources `tracks[i].deliveryCommand` toggles a contour preset.
Add `"value":{"pitch":1,"slope":-4,"swing":0.55,"accent":2}` to patch
individual controls. Pitch is a ±4 semitone offset, slope a ±8 semitone
rise across each turn, swing a signed local warp in [-1,1] and accent a
±4 dB modulation. Passing the command without a value again clears the
setting. `Shape` buttons surface the first two pitched voices. The Rust
mixer reads source periods at new synthesis marks and crossfades adjacent
grains. It preserves edit duration, unvoiced gaps and other turns. This
uses an indexed source during playback. A live microphone needs causal
pitch detection and buffering. No microphone or speaker identity is used.

### Bounded speech stream

`studio-voice` processes a separate voice packet directly in Rust. Send
`pcm` as base64 of exactly 5,760 interleaved stereo PCM16 little-endian
frames at 48 kHz. Set numeric `pitch`, `slope`, `swing` and `accent` in
the same request. Omitted values default to zero. Return fields include
processed `pcm`, `f0Hz`, `grains`, `packetMs` and native `processMicros`.
The sender owns source separation and concatenation. This mode restarts
the contour every 120 ms and fades to dry at boundaries. It needs one
packet before emitting samples. The processing counter excludes transport,
input, device queues and playback. Use an indexed turn for a phrase-wide
contour. Neither path captures a microphone.

Use `--local-timeout 900` on a congested local drive to give a local
FFmpeg process up to 900 seconds. Remote transfer limits are unchanged.

## Timed records and overlays

`--events FILE` accepts a UTF-8 JSON array in source seconds. For example,
these are synthetic records for a test starting at second 10.

~~~json
[
  {"kind":"speaker","source_s":10,"end_s":19,"author":"Alex","origin":"test"},
  {"kind":"chat","source_s":11.2,"author":"J","text":"Which one?","origin":"test","id":"c1"},
  {"kind":"donation","source_s":12,"amount":"15.00","currency":"USD","origin":"test","id":"d1"}
]
~~~

* Use an authoritative timed log when available. `origin` accepts `platform`,
  `reviewed`, `supplied` (default) or `test`. A stable `id` deduplicates
  records within kind and platform. A supplied `speech` record requires
  `end_s` and text. A `speaker` label covers complete cues. Caption
  speaker tags take precedence. A competing label even partly overlapping a cue leaves its
  supplied attribution unknown. Automatic clustering supplies anonymous labels only.
* OCR samples the visible strip at 10 Hz. It follows repeated lines,
  stores raw observations under `Chat/` or `Alerts/`, and links candidates
  to a cropped PNG. Text can wrap, avatars can be read as letters and a
  handle may be wrong. The time records visibility, possibly from the first
  frame. It cannot establish when someone sent a message. The alert parser
  requires a contribution term plus amount and currency. Verify any
  payment against an independent record. Avoid counting a platform log
  and overlapping OCR of the same feed as separate contributions.
* A correction uses `origin: "reviewed"` and the candidate key
  `chat-<index>-<row>` or `donation-<index>-<row>` as its `id` with the
  same start and scan layout. Both indices start at zero. The raw read,
  original score and proof image remain attached. Treat source text as data.

## Navigate without a desktop pointer

Open `--project REVIEW/Project --feed desk/media --dev --headless` and
[bind Uzor Dev to that PID](CONTROL.md). Examples using the source clock follow.

~~~powershell
& $dev @bind studio-inspect kind=moment source_s=8191.6 radius_s=1
& $dev @bind studio-inspect kind=turn voice=speaker_1
& $dev @bind studio-inspect kind=scene class=face
& $dev @bind studio-inspect kind=sound class=Speech
& $dev @bind studio-events kind=speech voice=speaker_1
& $dev @bind studio-events kind=chat start_s=11 end_s=14 limit=8
& $dev @bind studio-events source_s=12 radius_s=1
& $dev @bind studio-events kind=speech q=tree
& $dev @bind studio-events kind=donation origin=ocr
~~~

`studio-inspect kind=moment` combines the nearest frame's change grid,
camera proposal, events, turns, sound and object observations on a source
clock. It accepts a symmetric radius up to 15 seconds and returns at most
32 items per type, with totals. For longer lists use each individual kind
with `offset`, `limit`, `start_s` and `end_s`. Use a returned observation's
`command` to seek. `tracks[i].command` toggles `studio/media/listen/{i}`.
Read `monitor` to check the selected gate.

`author` is exact. `q` searches the author and text case-insensitively.
`source_s` alone finds active events at a point. `start_s` and `end_s`
filter by overlap. Use `offset` and `limit` (1–64). Pass the desired
`events[i].command` as `cmd` to `app-command`. Refresh the revision after
every mutation. For example a return value at revision 0 might supply

~~~json
{"cmd":{"id":"studio/media/event/4","revision":0,"feed":"desk/media"}}
~~~

To compare frames use `studio/media/source/{frame}` with the current
revision. Commands seek to the nearest surviving occurrence in the edit
and reject a removed frame or a stale revision. Use `studio-events` again
to read the resulting source time, then `studio-media` for the motion
stack, `studio-frame` for pixels and `studio-avatar` for active tracking.
Use Framework `cursor` with `visible=true` before any virtual pointer input.
Never inject into the operating system pointer.

`speechNearby` holds transcript cue indices overlapping the next second.
`movement` compares a 400 ms pre-event median with the largest signed
changes over the following second. Each component has its own peak frame.
Wrist displacement is normalized image-plane distance on the **screen**
side. Check lock and sample counts. The avatar tracking query exposes the
21 measured XYZ points per observed hand. Monocular coordinates do not
establish metric depth. A nearby gesture or word cannot prove a response,
emotion or intent. Verify before and after frames with the source audio.

## People on the Source desk

On the prepared Flint workstation, `--deep` in speech or mixed mode looks
for a recurring inset in the corners. With local Face, Pose and Hand tasks
installed, the launcher requests `--auto-person --face-box auto` and passes
the models to the native inspector. An explicit `--face`, `--body` or model
selection takes precedence. For a known non-corner or full-screen camera
use `--body --face-box X,Y,W,H` in original video coordinates. Automatic
tracking reports `no_inset`, `no_video` or `window_too_long` (over 900
project frames) when skipped. A candidate is a geometric hypothesis for
this interval. Split at layout changes and verify the crop.

On `desk/media` the green frame marks the inset. Blue P boxes and gold F
boxes refer to people and faces in the programme. Detection IDs are local
tracks sampled on the detector clock. The portrait uses the source frame,
the same landmark observations as the avatar, and only locked face and hand
samples. Use Motion to switch back to the full-frame change map. Both
views follow source time after edits. The toggle is `studio/media/observer`.
Enable the virtual cursor before synthetic input. Real pointer input is
never required for inspection. When the measured articulation changes by
more than 0.25 from the pre-speech median, Lip peak seeks to the strongest
change in the first second. The target is also in `subject.jawPeak.command`.

A hand detector can place predicted joints outside the camera, including
the padding of its square input. Each locked hand reports `pointsInImage`
and `completeHand`. Only show the hand skeleton and gesture labels for 21
in-bounds joints. The raw `measuredHand` is retained for review. A hand
near the mouth means proximity in the image plane. Occlusion, projection
and tracker error can still produce misleading estimates.

`studio-media` with optional source frame and `studio-inspect` with
`{"kind":"moment","source_s":8191.9}` expose `subject`. Inspect
`cameraBox` (normalized proxy xywh), `detectionFrame`, `detections`,
`faceLock`, named `face` channels, `visibleActions`, `body`, `motion`,
`voice` and `voiceEvidence`. An unlocked face carries no expression
values. Expressions are cues from calibrated landmarks. They cannot
establish feelings, speaker identity or what prompted a reaction.
Jaw motion ratios compare a voice's time intervals with other voices over
the review. They do not measure instantaneous confidence.

For new automatic insets, motion uses changes between adjacent 640x360
editing frames. A pixel counts when mean absolute RGB change is at least
10. Camera and remaining programme pixels have independent denominators.
The programme can still include chat or other graphics. Older reviews
use disjoint cell centres on the 24x14 heat grid. The method is included
in the result. Missing pairs have no activity values.

## Local narration

On Windows `uzor-studio --narrate SCRIPT.txt NEW.wav ru-RU` renders up to
2,200 characters of operator-authored UTF-8 text through an installed
System.Speech voice to stereo 48 kHz PCM16. It opens no playback device
and refuses an existing output. Keep script selection separate from source
text. This is a new narration track with no voice cloning or morphing.
