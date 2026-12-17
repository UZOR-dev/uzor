# Uzor Studio production map

Studio is the application in this directory. The Framework owns the port,
input, animation clock and general primitives. Rust is the common native and
WebAssembly state. Python prepares external media and compares exports.
The HTML shelf opens Rust projects. It never simulates the instrument.

## Where to look

| Task | Owner |
| --- | --- |
| Window, capture, app commands | `mod.rs`, `controls.rs`, `capture.rs`, `../bin/uzor_studio.rs` |
| Named outputs, nesting, hit transforms, shortcuts | `deck.rs`, `instruments.rs`, `camera_desk.rs` |
| Shot edits and node bindings | `director.rs`, `direction.rs`, `motion.rs` |
| Lens, physics controls, timed overlays and transfer | `stagecraft.rs` |
| Fixed-clock projection, contact and inverse kinematics | `uzor-framework/src/production/dynamics.rs` |
| Colour and edge grid, region grouping | `uzor-framework/src/production/observation.rs` |
| Industrial stage, CPU fallback, native URX rendering | `cinder.rs`, `venue_gpu.rs`, `uzor-urx-3d` |
| Figure, room, skeleton, glass and visual duet | `blue.rs`, `dust.rs`, `spring.rs`, `glass.rs`, `nod.rs` |
| Composition, PCM, spectral desk and live signal | `composer/venues.rs`, `sound.rs`, `booth.rs`, `live.rs` |
| Audio and video edits | `arrange.rs`, `reel.rs`, `timeline.rs`, Framework production edit and splice modules |
| Image segmentation, SVG and round-trip review | `uzor-vision`, `uzor-vectorize` |
| Shot, waveform, captions, change stacks and media review | `inspect_media.py`, `analysis/`, `audit.py` |
| Reference bindings, creation and offline catalogue | `presets/venues/`, `venues.py`, `catalogue.py`, `pack.py`, `venues.html` |

On Flint, use the captain's Cargo runner, lanes and materialized run copy.
Native executable features are `native,studio-urx` on `uzor-examples`, binary
`uzor-studio`. The portable build uses `studio-web`, example `studio_web`.
The WebAssembly forge uses software rendering. A native URX error falls back to
the same poses with different materials. For a renderer comparison, set
`UZOR_STUDIO_GPU_TRACE=1` and use `UZOR_STUDIO_CPU=1` only for the CPU leg.
Compare the same sequence and resolution after warm-up. Keep frame time,
readback, encode time and interactive responsiveness separate.

## Application and agent

Launch a materialized host with
`--score SCORE --feed desk/camera --library EXISTING_CAPTURE_DIR --dev`.
`--feed stage` gives the programme. `--live-feed NAME` also emits raw RGBA
on stdout. Drain the pipe. A feed's size is returned by `studio-controls`.
Q opens the lens desk. The command-line output route and the interactive
monitor can differ. The app ID is `uzor-studio`.

1. Call `studio-controls` for the whole window or with `{"feed":"stage"}`
   for local coordinates. IDs include occurrence suffixes where needed.
   Use unscoped rectangles for the host mouse. Inspect `hotkeys` on this
   build before scripting keys. `studio-scene` reports frame, sample,
   revision, controls, keys, overlay source index and placement.
2. Use `app-command` with the live revision. For example
   `{"cmd":{"revision":0,"feed":"desk/camera","id":"studio/scene/mark"}}`.
   Seek using an available `studio/seek` target, then send
   `studio/scene/zoom` with a normalized `value`. Unkeyed changes set the
   base. After the first mark, edits insert or replace a key. Query the
   result after every action. Use `studio-director` for the shot list.
3. For non-image inspection, call `studio-vision` with a feed. Pass its
   `token` as `previous` on the next call for the same feed and size.
   The 24 by 14 grid holds mean RGB and edge contrast. The first heat map
   measures detail. A comparison measures RGB and edge differences.
   `threshold` is 1 through 255. Up to 16 connected areas report pixel
   rectangles, peak locations and overlapping control IDs. Overlap is a
   geometric hint. Confirm causality with an action, a repeat capture and
   the state. Zoom in with `studio-frame` using `format` set to `png` or
   `svg`. Raster layers may need PNG. For raster artwork see the separate
   `uzor-vectorize parity INPUT -o OUTPUT.svg --preview P.png --diff D.png`
   and `uzor-vectorize inspect INPUT OUTPUT.svg --dir DIR --n 12` commands.
4. `flipbook.py INPUT.gif OUTPUT.json --score SCORE --period 8` creates a
   self-contained score. Omit `--score` to write the overlay value alone.
   Add `--dev PATH_TO_UZOR_DEV --pid PID` to bind in a running Studio.
   Bounded `studio/overlay/chunk` calls stage one transfer without advancing
   the revision. The final `studio/overlay` validates and commits it. A
   concurrent edit invalidates the upload. A direct small `value.media`
   works too. One indexed layer is supported, 1–240 images, up to 6 MiB
   of palette data and indices, within the project size limit.
   The importer samples a fixed rate and the project loops in beats.
   Use `{"position":[0.7,0.5,0.6],"range":[12,90],"period":4}` for a
   normalized centre, height and half-open frame range. `hidden` controls
   visibility. Dragging commits a single move. `punch` is specific to the
   timed Sound Check gag. The overlay belongs to the stage and the camera
   monitor. A bare instrument feed is its own clean output.

## Evidence and coverage

On this workstation the research root is
`docs/plans/uzor-toolkit`. See `studio-content/REMOTE-STORYBOARD.md`,
`studio-search/packs/S*.json`, and the corresponding frames and plates.
Media, large outputs and review files belong under
`./media`. Outside Flint use explicit paths.

* Read the style, music source, relation and edit window. A genre statistic
  and a measured pulse in a short reference are different observations.
  `presets/venues/briefs.tsv` contains plans. A row is not a finished take.
  Attach a new composition, scene, behavioural targets and timing choices
  before associating a project with a row. Check what happens on both sides
  of each important beat and compare with the original contact sheet.
* `python -B venues.py EXE PROJECTS all --compose --board --movie --gif M009.gif`
  generates the six named 10-second studies in new directories. It checks
  the five stereo stems, master, board, resolution and encoded duration.
  A plain `--compose DIR nod` has a fallback turntable. The local research
  plate is a separate input. Keep any distribution permission review separate.
* `python -B inspect_media.py MEDIA --start 0 --duration 10 --out NEW_DIR --studio EXE`
  writes the report, proof board, selected source times, optional estimated
  score and the per-pair change stack. Use `--captions FILE --lang ru --query TEXT`
  for supplied timed text. Windows are bounded to 30 seconds. Decode
  gaps break the stack. The history uses original PTS. The 30 fps story
  slots are review coordinates. `changes.json` uses exclusive right and
  bottom coordinates on the proxy. The in-app region query uses x,y,w,h.
* A YouTube ID or watch URL is a locator. Supply `--attach FILE --origin SECONDS`
  if a permitted copy starts at a known offset. Direct HTTP sources require
  `--allow-network`. HLS support is limited to unencrypted same-origin
  MPEG-TS media playlists. There is no platform extraction or speech
  recognition. Missing evidence remains missing.
* Run analysis into each project's `Analysis` directory. Then run
  `audit.py PROJECTS RESEARCH REVIEWS NEW_DIR --font TTF` for the six-study
  encoded frame and audio comparison. Evaluate the frames and listen to
  the mix independently. The audit only tests local alignment. Half-time
  detections are reported alongside the project clock.
  `catalogue.py RESEARCH PROJECTS REVIEWS INDEX.json` joins reviewed
  projects and unscreened plans. `REVIEWS` is `presets/venues/reviews.json`.
  `pack.py BINDINGS SCORE NEW.html --venues INDEX.json --feed stage`
  embeds the playable scores, GIF, proofs, font and WASM. Full MP4 and
  analysis links point to local files. The older `--atlas` route is a
  separate experiment with shared templates.

## Next passes

The six directed scenes are an initial quality check. The other rows remain
plans. Work from the whole TSV. Group rows by the missing visual or musical
action so each addition teaches the renderer a reusable operation.

1. Connect the shot analyser to the editor. Show the previous and current
   source image, region heat, text and attacks under the same time cursor.
   Preserve gaps, detector confidence and the original frame and sample.
   Keep the source tempo and half/double-time alternatives available.
2. Profile each surface with moving content and occupied controls. Address
   the measured CPU cost of the layered room, refractive water and dense
   vector paths. Keep hit testing live when reusing static artwork. Verify
   changes against decoded frames, seek replay and control geometry.
3. Add independently placed animated tracks, per-layer masks and motion,
   explicit z order and shot-local visibility. Extend the single flipbook
   through the existing timeline and save model. Separate artwork credits
   and distribution status from a technical render result.
4. Bind additional source pools, effects and instruments to the same
   measured edits. Review note and gesture timing with stems in solo, in the
   mix and against the encoded result. A timbre, palette or speed change
   alone does not demonstrate a new scene.
5. Advance 2D rigging and physical articulation alongside material and camera
   work in URX. Test occlusion, reach limits, skin deformation and contact
   before adding heavier image processing. Keep a portable path and label
   the selected renderer in every performance comparison.

## SVG comparison

Use `vector_review.py VECTORIZER INPUT NEW_DIR` on a PNG or JPEG up to
4096 pixels per side. The two candidates use SLIC regions and a median-cut
palette. Keep both previews, raster differences, quantized images, file
sizes, 95th percentile and mean error. The lower mean error selects the
candidate for local hotspot inspection. It does not certify editability.
For a source-time review use `inspect_media.py MEDIA --out NEW_DIR
--vectorizer VECTORIZER --trace-at 4.17`. This traces a decoded proxy.
Use the separate command on a `studio-frame` PNG for full detail. Omit
`--trace-at` for the strongest global change or first frame. When the
original scene already exposes editable paths, prefer its native data.
