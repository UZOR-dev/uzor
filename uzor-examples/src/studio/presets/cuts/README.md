# Short cuts

Four ten-second projects for the native and WebAssembly Studio hosts.
Each stage and its editor read the same score. Open a cover in the generated
shelf, press **Space**, then press **I** to see where the cuts land.

| Project | Clock | Action and sound |
|---|---|---|
| B01 · Orbital Call | 168 BPM · 28 beats | A receiver loses its carrier, rings and locks onto an answer. Breaks, a call motif and a closer camera share the phrase boundaries. |
| B06 · Just One Clap | 144 BPM · 24 beats | A performer asks for one clap. The button copies the performer, the room fills and the beat stops under the reply. The hand, copy count and musical hits share a pulse grid. |
| B11 · Soft Hardware | 160 BPM · 10 seconds | A ten-point heart starts in its own point editor. A variation of the Volta 16 hardtek score carries the same contour through ink, pixels, facets, satin and pearl. |
| B15 · Low Water | 96 BPM · 16 beats | A continuous take gives the melody and its reflection room to move. The four named marks divide the phrase without requiring a camera cut. |

The three short composition IDs are `relay`, `stamp` and `tide`. Those JSON
files here contain stage definitions. [shape.json](shape.json) is a complete
score with a ten-second output range on the longer Volta 16 source clock.

## Render and edit

Use the installed development executable. In the examples below
`$root` is an existing, empty runtime session directory, `$app` is the path
to the executable and `$src` is the Studio source folder.

~~~powershell
$src = 'uzor/uzor-examples/src/studio'
$app = Join-Path $env:UZOR_BIN 'uzor-studio-dev.exe'
& $app --compose "$root/relay" relay
& $app --project "$root/relay" --feed stage --movie "$root/Film" 0 300
& $app --project "$root/relay" --tracks "$root/Channels" 0 300
& $app --score "$src/presets/cuts/shape.json" --feed desk/form --dev
~~~

Each composition writes the editable score, event pattern, a preview and
frozen parts. `--tracks` renders the five channels and current mix. Use new
directories for each export. A 300-frame range at 30 fps spans 480,000
stereo sample frames at 48 kHz. Compare the PCM feeding the encoder to the
live project print. Check duration, channel correlation and lag again on
decoded AAC.

In **Form**, choose Curve or Draw curve. Select a dot in the small outline,
then move X, Y, Z or R. **Global** enables a local override at the current
shot. **Shot** discards that local override. **Reset path** restores the
eight-point starter. Choosing Curve again recalls a previously edited path.
The [control reference](../../CONTROL.md#shot-lists-and-geometry) describes custom
paths, shot guards and the underlying commands.

Press **U** for the step pads or **Y** for FM Keys. Select the instrument
or voice before editing its steps. Use the FM source switch to compare an
edited lead against the original. The EQ and dynamics act on audio. The
wood and enamel treatments are drawn by Rust. No instrument artwork or
reference recordings are needed for the four scores.

## Map the local runbook

`atlas.py` opens the local search snapshot read-only. Source references stay
in the plan. [directions.txt](directions.txt) records one authored production
hypothesis per style with a song, shape, finish, palette, sequence and a
review question. An ID mismatch fails the plan so new styles cannot silently
fall through to a generic choice. A reference tempo and an authored tempo
are separate fields.

~~~powershell
$db = 'docs/plans/uzor-toolkit/studio-search/catalog.sqlite'
python -B "$src/atlas.py" "$db" search jungle
python -B "$src/atlas.py" "$db" brief B11
python -B "$src/atlas.py" "$db" plan "$root/Plan"
~~~

To build a shelf, generate all six masters in a new directory. The web
bindings are the output of the [web build](../../CONTROL.md). The optional
atlas pack uses the clean masters and the checked-in shape score. A local
`shape/score.json` in the masters folder takes precedence.

~~~powershell
$masters = "$root/Masters"
New-Item -ItemType Directory -Path $masters
foreach ($song in 'relay','stamp','tide','rally','volta16','phase54') {
    & $app --compose "$masters/$song" $song
}
python -B "$src/atlas.py" "$db" plan "$root/Atlas" --masters $masters
python -B "$src/atlas.py" "$db" study S047 $masters "$root/Study.json"
python -B "$src/screen.py" $app "$root/Atlas"
python -B "$src/pack.py" "$root/bindings" "$masters/relay/score.json" "$root/Studio.html" --feed stage --atlas $app $masters "$root/Atlas"
~~~

`screen.py` checks shot continuity, then requests one native RGBA frame per
study from `--pipe`. It prefers less represented feeds, records hashes and
encodes JPEG covers using FFmpeg. A different score requires a fresh proof.
A still establishes loadability and framing. Movement, sound, narrative
and fidelity to the source brief need separate review. The shelf stores a
single Rust WASM build and the editable scores. The host chooses the score
and supplies the canvas, file downloads and audio output. For example, append
`?study=shape&feed=desk/form&dev=1` or `?study=S047&feed=stage`.

## Connect the local drum library

~~~powershell
$media = Join-Path $env:ProgramData 'Akai\MPC\Content'
python -B "$src/mpc.py" index $media "$root/Drums.json"
python -B "$src/mpc.py" bind $media "DnB-Kit-Cr2 DnB Kit 1 174" "$root/relay/score.json" "$root/Local.json" --slots 1 2 3 11 --extra 4 5 6 7 8 12 --index "$root/Drums.json"
& $app --score "$root/Local.json" --feed desk/atelier/pads --dev
~~~

The four slots map to kick, clap, hat and bell. Use one-based instrument
numbers and specify `instrument:layer` when needed. The index includes
rejections. Binding rechecks the selected media. Extra sounds are selectable
in the bank. Compare the drum stem and require the other four channels to
remain identical for an unmodified score. A live assignment should increment
the stream update counter without restarting the device pass.

This path takes whole WAVs. MPC slice offsets, layered velocity switching,
inserts and proprietary plugins are outside this adapter. The bound JSON
embeds sample data and stays local. The index and `.mpc.json` sidecar hold
metadata. The public examples and the study shelf use only synthesis.
