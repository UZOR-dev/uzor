# Listening to a Studio render

`listen.py` measures file audio on the project clock. It uses Python 3 and
NumPy, reads WAV files without playback or external services and writes a
compact console table, `report.json` and `bars.tsv`. An existing report and
table at the chosen destination are replaced. Run from a writable scratch
directory. On this workstation the checks used Python 3.12 and NumPy 1.26.

~~~powershell
python -B listen.py MIX.wav --bpm 160 --stems Sound --out Analyze --fps 30
python -B listen.py MIX.wav --bpm 160 --out MasterOnly
python -B test_listen.py -v
~~~

The master must be a stereo PCM16 RIFF/WAVE at 48,000 Hz. With `--stems`,
supply aligned dry stereo float32 WAVs of identical length at the same rate,
named `drums.wav`, `bass.wav`, `chords.wav`, `lead.wav` and `fx.wav`.
A longer dry source is accepted only when its adjacent `score.json`
declares the master `durationSamples` and the entire surplus is silent.
Sample zero must correspond to the same point in time as the master.
A dry part precedes gain, sends and master processing. Its measured level
may differ from the audible contribution. No summation or gain correction
is performed across files.

## Reading the report

Start at `tracks.master.summary`, then use `bars` to locate large changes.
Each track has its own `summary`, `bars` and chronological `attacks`.
The TSV lists one row per track and bar. A short last bar remains visible.
JSON null, a blank TSV field or a dash in the console represents an undefined
ratio or a level of negative infinity.

* All sample numbers are zero-based per channel. Intervals use an exclusive end.
  The supplied BPM sets a constant 4/4 grid anchored at sample 0, with sixteen
  steps per bar. Bars and steps are one-based. Every mark is independently
  rounded from its exact rational position to the nearest sample, ties to even.
  For a tempo map, pickup or pre-roll, supply aligned clips with the appropriate
  local tempo. The script does not infer beats or tempo from audio.
* `sample` and `seconds` locate an attack candidate. With optional `--fps`
  (for example `30000/1001`), `frame` is the containing zero-based constant-rate
  frame. `grid_bar`, `step` and `grid_sample` identify the nearest sixteenth.
  Positive `offset_samples` and `offset_ms` mean late. A candidate in the
  previous bar can be closest to the next downbeat. Median signed and absolute
  offsets describe the detected events, including any intentional swing.
* Attack detection uses positive changes in the combined channel magnitudes
  of 2,048-sample Hann spectra spaced 240 samples apart. Candidates must be
  local maxima above 0.0001 and the local median plus five median absolute
  deviations over 41 hops. Adjacent 8 ms windows locate the sharpest rise
  in an edge-weighted signal. Isolated clicks use a sample-edge refinement.
  Candidates closer than 30 ms are merged. This can merge flams, miss soft
  attacks or respond to a timbre change. Sample indices locate estimates,
  not certified onset precision for arbitrary music.
* `accents` lists up to four candidates per actual bar, strongest first by
  stereo RMS in the next 20 ms, truncated at the file end. Console and TSV
  use `bar.step@offset_ms`. A loud background can affect this ordering.
  Inspect the corresponding dry part and listen to a short excerpt before
  moving a cut. Compare the rendered result again on the same grid.
* PCM16 is divided by 32,768. Float samples retain their supplied gain.
  `rms_dbfs` uses mean squared amplitude across both channels with amplitude
  1 as the reference. `peak_dbfs` is the highest absolute **sample** across
  channels in dBFS. `crest_db` is peak minus RMS. `lr_rms_dbfs`,
  `lr_sample_peak_fs` and `lr_peak_sample` list left then right, with linear
  peak amplitudes and the first sample reaching each peak. These values
  do not measure LUFS, inter-sample peaks or perceived quality.
* `lr_corr` is the normalized channel dot product, including DC.
  `side_fraction` is the energy of L−R divided by the combined energy
  of L−R and L+R. Identical channels give 0, one active channel gives 0.5,
  and opposite polarities give 1. The console displays this as a percentage.
* `bands_dbfs` integrates stereo power in 0–20, 20–250, 250–4,000,
  4,000–8,000, 8,000–20,000 and 20,000–24,000 Hz bands. Bins are assigned
  by centre frequency. Upper edges are exclusive except for Nyquist.
  A 4,096-sample sine window with 50% overlap preserves total energy.
  Each bar is zero-padded independently. Short intervals and tones near
  a band edge can spread between bands. The summary uses the sum of bar
  energies weighted by actual duration.

The self-test writes a temporary two-bar signal combining seven precisely
timed clicks, centred bass, opposite-polarity midrange and left-only air.
It checks sample positions, drift, levels, energy conservation, silence,
truncated input and incompatible stems. No project media is required.
