# Oasis Art

Two independent 2D sets for an example Framework panel, with no product, window, network, JavaScript or 3D dependency. The normal executable uses Framework, URX, the existing PNG codec and Rust. It never renders an encoded frame of the whole composition as the background.

- **A, Copper Lantern** uses atmospheric amber ridges, a small settlement, a broad cool lagoon, a pen-and-ink dromedary, a pool of warm lamplight and cold contours at night.
- **B, Magic Print** uses characteristic ink outlines, paper grain, four strong bands of ground, a striped robe and saddlecloth, constellation lines and spot colors. The title on the supplied cover is intentionally excluded.
- Two transparent foreground illustrations were created with ImageGen from the original rider and the album-cover style reference, then selected by the owner. The surrounding artwork is authored as separate vector parts. No Mason or client files are loaded by this example.

## Invocation

Use the task-local materialized executable with three arguments in order. These are the art directory, a trusted jobs JSON file and a new output directory. The supplied `demo.json` uses four bands and renders ten frames with a second DevControl path for each. It produces no window or pointer input. The first command to the Framework dispatcher enables the virtual cursor.

```powershell
$view = (Get-Content './runtime\oasis-art\run.txt' -Raw).Trim()
$example = '././uzor-examples\examples\oasis_art'
& $view "$example\art" "$example\demo.json" "./runtime\oasis-art\review-$(Get-Date -Format yyyyMMddHHmmssfff)"
```

A job has an alphanumeric or hyphenated `id`, a `style` of `a` or `b`, integer `w`, `h`, optional preparation density `scale` (default 1), and an array of `samples`. Optional `bands` selects 1 through 4 CPU strips. The default is one. Four strips use extra reusable CPU surfaces at the same global origin and a two-pixel overlap. They were checked against the single-pass capture. Use the included `compositor.rs` with `Compositor::new(width, height, 4)` for that path. The output is a full panel surface which the compositor clears before rendering. Each sample is `[clock_ms, night, reveal, still, also_capture_via_devcontrol]`. The last entry is optional. The first frame always gets both paths. Use `bench: true` to skip PNGs for subsequent frames. The directory includes the raw clock and timing evidence in `proof.json` and an external Boring/Inspect frame-pair input in `report.json`. Pass the job directory or a directory of such jobs as the inspector input.

## Embedding

Copy the scene module and its two submodules into a panel, or import it locally. Keep `art/<style>.cuts`, `.png` and `.plates` together. The definitions and color table are only needed for editing and offline preparation. The example uses its existing workspace `uzor`, `uzor-framework`, `uzor-render-urx`, `uzor-urx-core`, `uzor-urx-cpu`, `serde_json` and `png` dependencies. Keep the optional preparation feature off. Prepare the plates once when entering the screen or changing size class.

```rust
let art = Oasis::load("a", &cuts, &rider_png, &plates, (width, height), 1.0);
let mut retained = art.retain();
// Reuse art and retained on subsequent frames.
let pose = Pose::new(clock_ms, night, reveal, reduce_motion);
let scene = art.frame(&mut retained, panel_rect, pose);
backend.render(scene, &mut target)?;
```

Pass a device-pixel rectangle for the retained path and clip it to a panel-sized target. The returned scene borrows pinned image leases until the next frame. The receiving URX scene can also append a clone if it needs to keep the commands. Use `art.draw(cx.render, cx.rect, pose)` for the regular panel route with a parent clip. This route lets the host manage its own image cache, whose capacity is backend-dependent. The measurements use the retained route. Rebuild only on an actual size or density change. No new image registrations are needed while playing the retained scene.

Pass `reveal = (elapsed_ms / 550.0).clamp(0.0, 1.0)` for the entrance. Leave it at 1 for the resting scene. Animate `night` continuously between 0 and 1, or set it once. In still mode the clock freezes at zero and the entrance is complete. A static host can omit the next frame request. The idle clock has a 6000 ms period. The delivered 12 s films play it twice with an independent sun-to-moon-to-sun lighting curve.

The integrated foreground is a jointed 2D cutout. Stationary legs overlap the seated torso, hood, camel head and tail under the ink shapes. Rotation uses two URX image triangles per moving part. The silhouette is projected onto the shelf once, with a broader penumbra away from each planted foot. Wind and sparkles are live paths. No full gait, skeletal 3D simulation or physics solver is present. The composition is anchored separately for the sun, palms, basin, shelf and figure. A portrait camera lifts the water and moves the feet up. Keep lower-right interactive content inside the clear area starting at approximately 78% width and 82% height. Client hit testing and navigation are outside this example.

## Build and regenerate

Use the Flint root, task `oasis-art`, dev lane, four jobs and the shared lock. Preview the exact command, verify the source and target paths, then run that line without `--dry-run` through the same wrapper. Materialize the resulting binary in the task binstore before launching it. Never run from a target directory.

```powershell
python -B cicd/cargo.py --dry-run --task oasis-art uzor dev -- build -p uzor-examples --example oasis-art --features oasis-art --config profile.dev.package.uzor-urx-cpu.opt-level=3 --config profile.dev.package.uzor-render-urx.opt-level=3 --config profile.dev.package.uzor-urx-image.opt-level=3 --config profile.dev.package.uzor-examples.opt-level=2 --config profile.dev.package.miniz_oxide.opt-level=3 --config profile.dev.package.png.opt-level=3
```

The packaged backgrounds are small, lossless sets of transparent planes. For regeneration only, use the separate offline feature. The normal build does not use this rasterizer.

```powershell
python -B cicd/cargo.py --dry-run --task oasis-art uzor dev -- build -p uzor-examples --example oasis-art --features oasis-plates --config profile.dev.package.uzor-urx-cpu.opt-level=3 --config profile.dev.package.uzor-render-urx.opt-level=3 --config profile.dev.package.uzor-urx-image.opt-level=3 --config profile.dev.package.uzor-examples.opt-level=2 --config profile.dev.package.tiny-skia.opt-level=3 --config profile.dev.package.resvg.opt-level=2 --config profile.dev.package.miniz_oxide.opt-level=3 --config profile.dev.package.png.opt-level=3
```

Use the offline program with `art`, `prepare.json` and a new output directory. Copy the resulting `a/a.plates` and `b/b.plates` alongside the cuts that generated them. A plate stream contains the header `UZOasis1` followed by little-endian u32 lengths and RGBA PNGs in cut order, day first. Brushes and all generated actor/shadow parts are excluded. A cut header specifies the name, space, motion, local box and pivot, followed by SVG fragments with palette tokens. Keep the order of the cuts and the matching packed stream synchronized. These are local trusted assets.
