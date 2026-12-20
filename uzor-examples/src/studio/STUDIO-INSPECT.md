# Studio Inspect · evidence on the source clock

[Inspect](STUDIO-MODULES.md) owns observations. [Edit](CONTROL.md) maps a
source location to the current cut. [Avatar](STUDIO-FACE.md) drives a rig.
[Music](ANALYSIS.md) estimates a score or plays an authored part. Inspect
does not treat rig interpolation, an editing grid or a sound bank as evidence.

## Open one interval

Start with a local input and a new media directory. Use a continuous interval
up to 30 seconds. On the Flint workstation the launcher supplies prepared
models and libraries to its child process.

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
  automatic speaker attribution unknown. No speaker identification runs on voice.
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
& $dev @bind studio-events kind=chat start_s=11 end_s=14 limit=8
& $dev @bind studio-events source_s=12 radius_s=1
& $dev @bind studio-events kind=speech q=tree
& $dev @bind studio-events kind=donation origin=ocr
~~~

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

## Local narration

On Windows `uzor-studio --narrate SCRIPT.txt NEW.wav ru-RU` renders up to
2,200 characters of operator-authored UTF-8 text through an installed
System.Speech voice to stereo 48 kHz PCM16. It opens no playback device
and refuses an existing output. Keep script selection separate from source
text. This is a new narration track with no voice cloning or morphing.
