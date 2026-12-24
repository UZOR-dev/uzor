# Live editions

Each score generates its own source in Rust. Open the JSON with the
[native host](../../README.md), or pack it into a [standalone web page](../../CONTROL.md).
No sample library, camera, media files or network connection are required.

| Score | Source | BPM | Kit | Compressor |
| --- | --- | ---: | --- | --- |
| [PRISM-64](prism-64.json) | Volta hardtek | 160 | Hard | VCA |
| [DEEP-50](deep-50.json) | Rally house | 125 | Analog | Optical |
| [ION-54](ion-54.json) | Phase acid | 135 | FM | FET |

Run these commands from the workspace root with the installed development executable
and a fresh output directory for each export.

~~~powershell
$studio = Join-Path $env:UZOR_BIN 'uzor-studio-dev.exe'
$base = 'uzor/uzor-examples/src/studio/presets/live'
& $studio --score "$base/prism-64.json" --dev
& $studio --score "$base/prism-64.json" --feed stage --movie runtime/promo/prism-film 0 720
& $studio --score "$base/prism-64.json" --tracks runtime/promo/prism-tracks 0 720
~~~

## Play

Press **Space** and drag Drive vertically. Tap any pad to cycle rest,
hit and accent. Select a row by its name. Press **K** to edit that
pattern or **M** to try a different compressor. Press **B** for the
machine. The velocity keys and code are two edits of the same sequence.
The score uses the [Studio expression language](../../LIVE.md#write-music).

Press **J** to play the moving keys. The 64 targets keep their step and
voice identities through the four-bar transformation. Drag the side
rails to change orbit and energy. **F** draws a face from the signal.
**P** advances through four renderings of one projected instrument. Its
16 sectors edit the selected voice. The centre toggles play. Drag up
and down along the left and right margins to adjust orbit and energy.
The software renderer uses a depth buffer, projected triangles, material
lighting, a spectrum-driven skyline and water reflections. The camera
projects both the image and the targets.

Use `--feed stage` to connect the beat schedule to a separate output.
The monitor can then switch between instruments without changing the
export. Each feed can also be mounted in a nested stage. For rapid
play use an in-memory session. Add `--library EXISTING_DIR` when you
want a native capture and score on every commit. Writing those receipts
adds work on the editor thread.

## Play a gesture sequence

Start a fresh PRISM-64 on the machine, stopped at frame zero. In another
shell, set `$studioPid` to that editor's process ID. The [example](flyby.jsonl)
uses Framework keys, selectors and drags. It changes the session and leaves
the project on the machine with the analog kit and optical compressor.
Gesture timing depends on the host. Use the beat schedule for precise cuts.

~~~powershell
$dev = Join-Path $env:UZOR_BIN 'uzor-dev-dev.exe'
$bind = @('--app','uzor-studio','--pid',"$studioPid")
& $dev @bind replay uzor/uzor-examples/src/studio/presets/live/flyby.jsonl
& $dev @bind studio-live
~~~

## Signal path

The three kits use twelve original synthesized voices with two velocity
levels, deterministic noise and 2× oversampling. Analog uses a pitched
sine kick and metallic hats. Hard adds abrasion and FM uses modulated
partials. A sample assigned to a voice takes precedence over synthesis.
The fourth row triggers the bell while the printed lead plays separately.
Switch to Original to use the project's source drums. Turning a kit
knob on Original selects Analog. The legacy row ID for the snare is
`clap`. These are original patches inspired by familiar drum machines.

Tune spans ±12 semitones. Decay spans 0.5× to 2×. Colour and Drive run
from 0 to 100%. The linked stereo compressor follows EQ and tone.
FET follows peaks, Optical remembers sustained drive, and VCA uses a
short RMS detector. Threshold spans −40 to 0 dBFS, ratio 1 to 16,
attack 0.1 to 100 ms and release 20 to 2,000 ms. Bypass skips compression.

The mixer keeps a PCM preview. A pad invalidates source pages touched
by its old and new tails. Timbre changes invalidate the bank. Studio
prepares the pages under the playhead first, including source spans
after splices, and fills later blocks as the editor advances. It also
prepares the entrance of a selected loop. The stereo stream receives
replacement intervals and separate monitor hits. Windows queues up to
three blocks of 480 samples. The web host uses an AudioWorklet. The
audio counter drives the playhead while the sink is active. Device
latency, display refresh and CPU load determine actual response time.

A composer or rhythm edit made while playing or using a synthesized kit
retains a source recipe and the original grid in `live.base`. These
editions already include that snapshot. The composer tone and drive
controls now shape the printed mix relative to its original settings.
Seed varies the live colour and percussion. With Original selected,
changed drum steps on a pinned print are replaced in sixteenth-note
slices. Changed lead steps use an FM voice. Unchanged source audio
stays available. To regenerate all oscillators and their effect tails,
start with an [unpinned recipe](../acid/README.md) and edit it stopped.

Pause, save or export for a complete render from sample zero. The
preview uses recent dynamics state and a short preroll. Its transient
response can differ from a fresh full pass. Temporary audition hits
and the path of a drag are excluded from the final score. To reproduce
a gesture sequence, keep a replay alongside the score.
