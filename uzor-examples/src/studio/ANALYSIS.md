# From recorded sound to an editable sequence

Use a native Studio development build and local FFmpeg and ffprobe executables.
Provide a new destination. The input file stays outside the session. In
PowerShell, `$inputFile` is a local audio or video path and `$root` is an
existing output directory.

~~~powershell
$studio = Join-Path $env:UZOR_BIN 'uzor-studio-dev.exe'
$session = Join-Path $root 'Analysis'
& $studio --analyze $session $inputFile
& $studio --project $session --feed desk/analysis --library $root --dev --headless
~~~

Supply an optional final integer argument to `--analyze` to lock the tempo
in the range 40 to 240 BPM. Automatic detection tests 60 to 200 BPM by
comparing attack recurrence over one, two and four beats. With no periodic
evidence the editor uses a 120 BPM storage grid. The analysis returns
`bpm: null`, `gridBpm: 120` and `tempoSource: "unresolved"` in that case.
Weak recurrence below 0.5 also leaves tempo unresolved. The storage grid
may retain a candidate tempo for editing. A user-specified
tempo is `fixed`. Read `confidence` as a recurrence score. It does not measure
note accuracy. In a speech scan, `tempoSource` is `not_requested`, and the
only channel is `source`. A film without audio has no channels and reports
`unavailable`. The top-level project BPM remains the editing clock.

## Key and mode

New musical scans include a [key estimate](tonality.rs) under
`transcription.key`, exposed as `key` in `studio-analysis` and `music.json`.
It counts the original dominant pitches by class from C, weighting by time
on the sixteenth grid. It ranks twelve major and twelve natural minor scales
using diatonic coverage, tonic, third, fifth and phrase boundaries. The two
best fits and the margin are heuristic scores. They are not probabilities.

Fewer than twelve pitched steps or five distinct classes gives
`insufficient`. Low scale coverage, weak tonic or third, or two close
candidates give `ambiguous`. Only `estimated` returns a tonic and mode.
A short loop, a bass pedal, absent chord tones or a modulation can mislead
the estimate. An old score without this field needs a fresh scan. Pitch
edits never rewrite the source key or the original MIDI snapshot.

## What is in the session

* `score.json` retains source attack positions, one estimated dominant MIDI
  pitch or a rest per sixteenth, RMS on five channels, and a four-row
  sequencer. Sample numbers count stereo positions from zero at 48 kHz.
  The original attack times are independent of quantization. The grid
  assumes 4/4 at a fixed tempo starting at the first sample.
* `drums.wav`, `bass.wav`, `chords.wav`, `lead.wav` and `fx.wav` are
  stereo float32 sources. They cover complete source bars with a silent tail.
  `durationSamples` defines the edited end, including any longer video.
  The default linear master recombines the estimates at unity. A PCM16
  export clips samples outside ±1 and quantizes the result.
* A new scan writes `sequence.mid` only when it finds a pitch or retains
  percussion. The snapshot uses 480 ticks per quarter. MIDI channel 1
  carries the dominant line. Channel 10 carries the retained kick, clap
  and hat estimates. The fourth sequencer row marks tonal attacks and
  stays out of channel 10. Later overrides live in the saved score.
* A video adds `source.rgba` and an editable film clip. Studio decodes
  the first audio stream and the first video stream excluding cover art.
  The preview preserves framing at 30 fps, letterboxed to 768 × 432
  or 384 × 216 for audio longer than 90 seconds. Audio-only sessions
  show a signal monitor. The import needs a decodable audio stream.
  This offline decoder bounds both tracks at 500 seconds. The limit
  concerns a single import. Editing uses the normal project memory budget.

The Rust [analyzer](../../../uzor-framework/src/production/transcribe.rs)
uses a sliding 4096-point transform, medians in time and frequency and
harmonic scoring. The fifth channel carries the residual, including diffuse
stereo information. A low reconstruction error says the sum is faithful.
The names describe the intended grouping. There can be leakage, wrong
octaves, false onsets and missed notes, especially with voice, chords,
slides, off-grid pickups and tempo changes.

## Evidence for controls

Read `studio-analysis.evidence` and `channels` before selecting controls.
The five files remain available for additive reconstruction. The current
Inspect view lists estimated bands above the energy floor and 2% of the
total summed squared step levels. Percussion also requires at least three
steps with a percussive onset, a power share of at least 5% and recurrence
of at least 0.5. The kit control requires a hit in the current bar. A quiet
or irregular part can be missed. These thresholds do not identify specific
instruments or isolate dialogue. The stable channel IDs map to drums, low
band, harmonics, pitch and residual in the UI. The source and analysis
queries use the same order. Authored projects keep their instruments.

See [Inspect](STUDIO-INSPECT.md) for speech, mixed audio and source events.

## Play, compare and correct

Press **A** to open the analysis page. Click a sixteenth, use **Space**
to play and **S** on a channel strip to solo it. **FM notes** replaces
the lead with a performance of the pitch row using the Studio FM controls.
**Drum kit** plays the editable pattern through the kit in place of the
imported drum track. Turning both off returns to the dry sources and
the usual project edits. A pattern edit in dry mode can add a hit but
cannot erase a hit baked into a recording. Use kit mode for full replacement.

Use **−** and **+** for single semitones. Click the pitch label for a
rest or a note. **Reset** clears the current step override. A pitch edit
enables FM playback. The original measurements are immutable. The
transcription grid addresses source steps. After cutting or moving
a lane, check its source coordinate with the API. Apply waveform edits
on **W** and arrangement edits on **T**.

## Uzor Dev

Use the binding in [CONTROL.md](CONTROL.md). Inspect a page without changing
the active view or the output being recorded.

~~~powershell
& $dev @bind studio-analysis offset=0 limit=16
& $dev @bind studio-controls feed=desk/analysis
~~~

`offset` is a zero-based source sixteenth. `limit` defaults to 64 and
accepts 1 through 512. The result includes `total`, `steps`, `attacks`,
effective `pitches`, `rescore`, `redrum`, `sourceSamplesByLane` (null in
gaps), current levels, a 30-band spectrum and a 144-point oscilloscope.
`method` distinguishes authored, estimated and absent source data.

Send an `app-command` with the current revision for each action. Supply
`frame` or `sample` to guard an edit during playback. The following
example changes the current step to C4 through an off-screen feed.

~~~json
{"cmd":{"id":"studio/pitch","revision":0,"feed":"desk/analysis","value":60}}
~~~

| ID | Input |
| --- | --- |
| `studio/step/0` … `studio/step/15` | Select a step in the current bar |
| `studio/pitch` | MIDI 1 to 127, 0 for rest, omit for toggle |
| `studio/pitch/-1`, `studio/pitch/1` | Lower or raise by one semitone |
| `studio/pitch/reset` | Remove the current override when present |
| `studio/rescore`, `studio/redrum` | Boolean or toggle |
| `studio/solo/lead`, `studio/mute/drums` | Boolean or toggle, works with each channel name |

To render channel WAVs use `--project DIR --tracks NEW_DIR START COUNT` in
video frames. To replay a saved revision keep the original input directory
and launch with `--project DIR --score REVISION.score.json`. To pack an
existing session for WASM use `pack.py` with `--stems DIR` and, for video,
`--reel DIR`. The browser does not need the decoder or a filesystem path.
See [measurement notes](analysis/README.md) for per-bar levels, bands and attacks.
