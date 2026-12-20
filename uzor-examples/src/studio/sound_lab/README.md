# Native Studio Sound desk

The native feed is `desk/sound`. One offline analysis produces immutable
48 kHz stereo stems and a score. The Rust host checks their integer sum
against a separate original, then renders edits to the ordinary Studio
source lane for playback and export. All ranges are half-open. The
analysis process does not run inside the audio callback.

## Make a project

Use the native Studio executable built with the native and studio features.
The analysis entry point ships the Python adapter in the executable. It
requires a Python environment with NumPy, SciPy, Parselmouth, ONNX Runtime
and the dependencies of inspect_audio. Optional ASR uses the local model
accepted by speech.py. Opening an existing project needs no Python process.

~~~powershell
& $studio --sound $mix $newProject --origin $firstSample `
    --audio-models $peopleModels --sound-models $soundModels `
    --detector $chimeJson --gestures $gesturesJson `
    --sound-bank $oneShotFolder --asr-model $model --lang en --open
~~~

Input is one decoded 3–30 second stereo PCM16 WAV at 48 kHz. Use an
unused output directory. Origin defaults to zero. A bank is optional.
Omit both ASR arguments to skip transcription. Omit --open to prepare
files only. Supply Studio's speaker and event model directory, the two
ONNX files pinned in isolation.py, an alerts.py detector and a learn.py
gesture bank. No network access is required at inference time.

The optional directory binds up to eight small WAVs in sorted order.
Use plain ASCII file stems of up to 16 characters, 512 KiB per item
and 2 MiB total. The score embeds their bytes, including in checkpoints.
Supply only assets suitable for this use. The operator chooses files at
launch. A Dev command can only choose an already bound item.

~~~powershell
& $studio --project $project --dev --library $existingOutputDirectory
& $studio --score $savedScore --stems $project --dev --library $existingOutputDirectory
~~~

Select a layer label to edit it. M and S toggle mute and solo. Use the
waveform to seek and a region or single-voice word button to select a
sample range. Loop auditions that range. The spectrum and source waveform
stay dry. F0 displays the measured source and the requested target. Yellow
dots are estimated nuclei after timing edits. Peaks on non-voice tracks show
the source or selected replacement. Bus peak and clipping precede any
further Studio processing.

Choose independent numbered profiles for pitch, accent and timing.
Raise their amounts above zero. Base sets the shared shape. A numbered
phrase starts with the base values and keeps its own copy on first edit.
Revert clears that phrase's override or restores neutral base values.
Reset all clears the mixer, event replacements and all voice settings.
Bypass auditions the original without erasing any of the edits. Save WAV
writes a take with the score. Keep the project directory for reopening.

Selecting the detected two-tone layer exposes the bank. A replacement
is peak-matched at each fitted event start, padded or tapered inside the
event, and never stretches the timeline. Original cancels it. This action
affects every matched event on this layer. The acoustic label establishes
no cause or transaction.

## Uzor Dev

Bind the client to the worker Studio PID. Use the synthetic cursor only.
Enable it before input and check the returned enabled flag. Read the
controls again after selection changes. IDs and group indices start at zero.

~~~powershell
$bind = @('--app','uzor-studio','--pid',"$studioPid")
& $dev @bind cursor visible=true
& $dev @bind studio-controls feed=desk/sound
& $dev @bind studio-sound kind=state
& $dev @bind studio-sound kind=curve layer=0
& $dev @bind studio-sound kind=spectrum layer=0
& $dev @bind studio-sound kind=catalog
& $dev @bind studio-frame feed=desk/sound format=png
$state = (& $dev @bind studio-sound kind=state | ConvertFrom-Json).result
$request = @{cmd=@{feed='desk/sound';revision=$state.revision;id='studio/sound/layer/0/rhythm';value=0.68}}
& $dev @bind app-command ($request | ConvertTo-Json -Compress)
~~~

Send a fresh revision on every mutation. Read state to reconcile a
timeout before considering another command. The sourceSample and endSample
fields use absolute sample PTS. Word spans, voice activity and curve nucleus
pairs also use the source clock. Region samples and eventWindows use project
offsets. Add sourceSample to obtain absolute PTS. Spectrum bytes are a
base64-encoded 24 by 192 grid in row order from low frequencies to high.

| ID under studio/sound | Input |
| --- | --- |
| layer/i/select, group/all, group/j, group/revert | press |
| layer/i/mute, layer/i/solo, bypass | boolean or toggle |
| layer/i/gain, layer/i/pan | 0–1 spanning −36 to +12 dB or hard left to hard right |
| layer/i/intonation, layer/i/accent, layer/i/rhythm | 0–1 strength on the selected voice |
| layer/i/pitch, layer/i/slope, layer/i/formant | 0–1 spanning ±4, ±6 and ±2 semitones |
| profile/intonation/j, profile/accent/j, profile/rhythm/j | press one of four profiles |
| point/j | 0–1 for ±4 semitones at nine phase knots |
| word/j, region/j, event/replace/j, event/original, reset | press |
| seek | normalized project position |

The final pitch shift is bounded to ±6 semitones. Formant is a within-grain
rate control. It does not infer a speaker identity. Each phrase has a
monotone timing map with pinned ends, at most 65 ms displacement and
no edits to intervening detected pauses. The estimated syllabic nuclei
are acoustic hypotheses. The edited WAV must be remeasured to assess
artifacts, word preservation and agreement with the requested curve.

## Reproduce the checks

Set PYTHONPATH to this folder, its parent Studio folder and local dependency
directories. Run test_isolation.py for the band recovery, repeat estimator
and turn boundary checks. It requires no weights. For a single native
replay, use --sound above, then --project with --audio for the entire
project. Compare the decoded stereo samples and the source clock.

The full research replay below additionally needs a staged Sound root
with Cycle01 references and sources. On Flint, check free space first.
Keep all repeated reads, weights, libraries, temporary data, PCM, take
directories and builds on C. Bring across just the inputs for the selected
check. Keep original collections, completed media and archives on E.
Leave earlier caches untouched. Use a new work folder for output.

~~~powershell
python -B -P recompose.py $soundRoot $newOutput
python -B -P verify.py $studio $dev "$newOutput\with" "$newOutput\Checks\with"
python -B -P verify.py $studio $dev "$newOutput\Speech" "$newOutput\Checks\Speech"
python -B -P measure.py $soundRoot "$newOutput\Checks\Speech" $russianWhisperModel
python -B -P manifest.py $soundRoot $newOutput
~~~

The overlap model estimates two waveforms in short ambiguous windows
with exclusive anchors. A soft mask based on the 6–7.5 kHz speech band
can return upper-band mixture energy to the two estimates. Ownership is
uncertain above the model's Nyquist frequency. Weak evidence and narrow
tones leave energy in the residual. With distinct anchors, the network
has 240 ms of guard on each side and a 100 ms fade back to the exclusive
tracks. Activity merges gaps of up to 80 ms before testing burst length.
Report this change separately from audio quality. The estimator can
miss voices, swap local labels or leak
speech. Background estimates are a periodic template when supported by
correlation, otherwise the non-vocal complement of a dual-domain model.
This complement can include effects, speech and noise. The residual
retains everything unassigned. Exact summation checks PCM integrity only.
The codebook evaluation chooses prototypes after hearing a phrase and
does not measure prediction of delivery from text.
