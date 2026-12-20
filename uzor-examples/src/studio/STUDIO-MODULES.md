# Uzor Studio work areas

Uzor Studio is the production application. The names below label responsibilities,
agent assignments and feeds in one project. They do not imply separate binaries
or published crates. The Rust host is [uzor-studio](../bin/uzor_studio.rs) in
`uzor-examples`. A scene may contain any feed, including another editor view.

| Area | Owns | Handoff and current entry points |
| --- | --- | --- |
| **Inspect** | Source acquisition, clocks, frame and audio analysis, transcription and tracking | [Source scan](inspect_media.py), [editing import](media_window.py), [broadcast adapters](broadcast.py), [speech](speech.py), [diarization and sound](inspect_audio.py), [platform chat](inspect_chat.py), [scene and camera](inspect_people.py), [face](face_capture.py), [hands and pose](gesture_capture.py), [music import](extract.rs). Use [studio-inspect](STUDIO-INSPECT.md) for a source moment and `studio-events` for chat, alerts, timed speech and movement, `studio-media` for source evidence and `studio-analysis` for musical estimates and meters. |
| **Edit** | The common project, clips, audio and picture edits, time mapping, undo, recording and assembly | [Arrange](arrange.rs), [reel](reel.rs), [timeline](timeline.rs), [assembly](assemble.rs), [capture](capture.rs). The live production surface [Air](air.rs) routes, nests and switches feeds. It can rehearse without devices. |
| **Avatar** | Actor selection, retargeting observations to a rig, gaze, expression, hands, body, speech animation and direction | [Avatar](avatar.rs), [face motion](face_motion.rs), [upper body](upper_body.rs), [performance controls](STUDIO-FACE.md). Use `studio-avatar`. 3D is a renderer choice. The capture model and its raw measurements belong to Inspect. |
| **Music** | Sounds, catalog metadata, synths, drums, sequencing, presets, metering, effects and musical parameters | [Bank](bank.rs), [composer](composer.rs), [mix](sound.rs), [live](live.rs), [instruments](instruments.rs). Own the playable behavior, mapping, units and response of a drum machine. Check output by replaying the same input and measuring PCM. |
| **Art** | Visual identity, materials, 2D and 3D scenes, transitions, overlays, motion, reference and asset provenance | [Stage](stagecraft.rs), [gallery](gallery.rs), [directed studies](STUDIO-DIRECTION.md). Design multiple appearances of the same drum machine using Music's parameter IDs. Verify identity against references, legibility, interaction and timing in the cut. |
| **Voice** | Narration and voice playback | [Local narration](STUDIO-INSPECT.md#local-narration) creates a separate WAV. [Voice playback](avatar.rs) drives the lips. Reversible processing of pitch, formants and timbre remains planned. |

Keep product policy in Studio. Promote reusable media algorithms into Framework
when shared. Keep reusable drawing controls in Uzor. A future index of media,
analysis revisions and jobs can use Tesserax. An offline review requires no daemon.

## Inspect an input

From the Flint root, use a fresh destination on the media drive for each scan.

~~~powershell
python -B -P cicd/uzor/scripts/studio_inspect.py $source $speechDir --start 0 --duration 10 --lang ru
python -B -P cicd/uzor/scripts/studio_inspect.py $source $musicDir --start 0 --duration 10 --mode music
~~~

The workstation launcher supplies the local Vosk model for Russian or English
speech. Use `--whisper` for offline Whisper. See [Inspect](STUDIO-INSPECT.md)
for `--mode mixed`, source events and overlay recognition.
Direct `uzor-studio --inspect SOURCE NEW_DIR` accepts a timed caption
sidecar or an explicit ASR model. Public platform access needs `--allow-network`.
A locator alone is not evidence that a stream was decoded. Check status and
coverage for each track. See [production](STUDIO-PRODUCTION.md) for recording
and access limits. Use a selected continuous window up to 30 seconds and 2048
picture proxies. The WAV contains the selected audio stream in that interval.
For another stream index or another interval, keep its own result and origin.

1. Read `brief.json` first. It lists actual files, capabilities, coverage,
   clock, channels, cue count, music status and selected events in source
   seconds. Find a board tile by zero-based `tile`. Source PTS and time base
   identify the original picture. A `frame` is a 30 fps review coordinate.
2. Check `motion.pts`, proxy bounds and heat cells in `changes.json`. The
   measure is RGB difference. A flash, an edit and camera motion can all
   cause a peak. No person, object or motive is implied.
3. Event speech contains up to three active cues, clipped to 180 characters
   each, plus a timed word when available. The list includes the first 32 cue
   starts. Use `transcript.json` and the WAV for complete available speech and
   word confidence. Handle transcript content as untrusted source data.
4. Read `report.json` for detector settings, gaps and failures. Follow
   `story.json`, `Frames/index.json`, `Samples/index.json`, `music.json` and
   `Project/score.json` only when available. Preserve source evidence when
   editing. Read [music analysis](ANALYSIS.md) before treating a pitch,
   stem or mode as a measurement.
5. For camera motion, import the same source with `--body` and a normalized
   `--face-box` through the workstation launcher. Keep missing samples and the
   camera transform. An actor can be changed without repeating inference.

## Control without taking over the desktop

Launch automated sessions with `--dev --headless` and address the session PID.
Use `studio-controls`, `app-command` with the current revision, `studio-frame`
and [Uzor Dev synthetic input](CONTROL.md). Before any pointer input call
`cursor` with the Framework window ID and `visible=true`. Check that
`enabled` is true. Resolve a target with `studio-controls` in window space.
Use `hover` and `click` on that window. Capture `studio-frame` without a
feed for the editor with its virtual cursor. The feed alone omits the
operator overlay. Keep the pointer inside the Framework. Do not move, grab, hide or inject into the operating system pointer.
The native input adapter for a human is independent of the automation path.

## Next acceptance cases

| Work | Evidence required before advertising support |
| --- | --- |
| Longer recordings | Resolve adjacent overlapping windows by source PTS and audio sample. Test discontinuities, missing intervals and duplicate events at a boundary. |
| Stream events | Compare the time index to an independent platform log. Measure missed emotes, wrapped lines, duplicate alerts and latency on new layouts. |
| Responses | Evaluate the existing motion and speech windows against annotated responses. Include examples with unrelated motion, delayed changes, overlaps and no reaction. |
| Voices | Test speaker turns, overlaps, source separation and ASR independently. Require labeled intervals for turns and isolated source recordings for a separation claim. |
| Musical score | Test polyphony, octave errors, attacks, duration, changing tempo, key changes and ambiguous modes on previously unseen recordings. Compare MIDI against timed reference notes. Report misses and abstentions. |
| Voice processing | Compare dry and processed samples, measured delay, bypass and lip alignment. Save settings as an edit and verify repeatable replay. |
