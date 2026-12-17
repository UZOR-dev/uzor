# Two editable acid sessions

The generators synthesize every voice from oscillators, seeded noise and
filters. They do not sample external media. The generators run offline in
Python. Playback, editing, effects, note replacement and stage rendering
run in Studio. The verified environment used Python 3.13, NumPy 2.3.5,
SciPy 1.17.0 and Numba 0.63.1.

Use an empty output directory per version. The synthesis scripts replace
their five stereo float32 WAV files, pattern log and preview if present.
The score writer refuses to overwrite an existing edit. Run the following
from this directory with an existing scratch directory in `$root` and the
native development executable in `$studio`.

~~~powershell
python -B phase54.py --out "$root/Phase"
python -B make_score.py "$root/Phase"
python -B compose.py --out "$root/Volta"
python -B make_score.py "$root/Volta"
& $studio --project "$root/Phase" --feed stage --library $root --dev
& $studio --project "$root/Volta" --feed stage --movie "$root/Film" 0 720
python -B ../../analysis/listen.py "$root/Film/mix.wav" --bpm 160 --stems "$root/Volta" --fps 30 --out "$root/Meter"
~~~

Both outputs last 24 seconds, 1,152,000 stereo positions at 48 kHz or
720 frames at 30 fps. PHASE 54 plays 54 beats in F-sharp minor at 135 BPM.
Its 14-bar source covers 747 frames. The score trims the silent tail.
VOLTA 16 plays 16 bars at 160 BPM in G minor. Both use a slide and accent
sequence, a resonant filter and a break before the return of the kick.
The first drop lands at sample 597333 in PHASE and 576000 in VOLTA.

`pattern.json` retains authored events, their exact sample positions and
the patterns by bar. `make_score.py` projects these to source sixteenths,
per-channel levels and timed stage layers. The fourth rhythm row is the
acid trigger pattern mapped to the kit's bell slot. The original timbre
is in the dry lead stem. **FM notes** renders the line with the Studio
instrument. **Drum kit** replays the rhythm on the current kit. Toggling
either off restores the corresponding source. Use **A** to compare and
**Space** to play. The stage can remain the programme output while the
editor is focused. See [source analysis](../../ANALYSIS.md).

For a blind comparison, import the generated `preview.wav` into a separate
directory with `--analyze` and compare against the original step log.
Floating-point libraries may differ slightly. Use sample deltas and
beat alignment when comparing independent renders.
