# Oasis Art · Magic Sunset

The active example is the third illustration, `b`. This is a standalone 2D Framework panel rendered by URX. It contains no client services, UI controls or JavaScript. Keep the two earlier studies (`o`, `a`) frozen. Their old cuts have their own placement and pose rules. The current demo, clock job and preparation job only select `b`.

## Use the scene

Keep `scene.rs` and its `scene/` directory together. Only `art/b.png`, `art/b.cuts` and `art/b.plates` are needed in the host. The PNG is the approved isolated rider illustration. The master foreground was generated with ImageGen from the supplied references. The other artwork is made from separate ink planes. The drawing is articulated in Rust. No camera captures or completed scene frames are inputs.

```rust
use scene::{Civil, Oasis, Pose};

// At mount or a real change of panel size.
let art = Oasis::load("b", &cuts, &rider_png, &plates, (width, height), 1.0);
let mut retained = art.retain();

// Each tick. Use the calendar date and time in the host's local zone.
let civil = Civil::new(hour, ordinal, daylight_saving);
let pose = Pose::from_clock(elapsed_ms, civil, visibility, reduce_motion);
let scene = art.frame(&mut retained, panel_rect, pose);
backend.render(scene, &mut target)?;
```

The example owns no client-specific widget or shared defaults. The drawing path for an ordinary clipped panel is `art.draw(cx.render, cx.rect, pose)`. Use the entire surface underneath the controls. Safe areas and keyboard insets belong to the separate interactive overlay. The retained path uses a panel-sized target, in device pixels. Reuse its image leases throughout the animation. In this example `compositor.rs` splits a CPU pass into up to four overlapping bands. Each band preserves the global origin and copies only its interior rows.

`elapsed_ms` is monotonic. The 23 s gesture timeline covers a short foreleg adjustment, four wind cycles and a drink. The descent occupies phases 0.50 to 0.58. Sipping ends at 0.84 and the head is up at 0.93. A bending neck carries a rigid cheek ring and a constant-width bridle. The shadow, reflected muzzle, surface rings and falling droplets are driven by the pose. Use `visibility` in 0..1 for the host transition. Zero shows the desert alone. The reference entrance lasts 550 ms. Reduced motion freezes the gesture while leaving lighting and visibility under host control. Reuse one pose to freeze everything.

`Civil` takes fractional local hour, one-based day of year and a daylight-saving flag. On Windows `Civil::local()` samples all three. Other platforms can use the clock already supplied by their window host. The solar model uses the client's illustrative latitude of 55 degrees. The disc moves along the rider's back line across the full width. Use the clock path for normal playback. The older numeric `light` interface only mixes inks for still studies.

## Framing

The layout in `scene/poster.rs` uses the full window. Scene coordinates share the client's 1120 × 912 poster, including the horizon at y=438 and the water anchor at (992, 590). The print cutout is registered to these landmarks once for all viewports. Landscape keeps the 16% foreground strip. Portrait keeps the client's 1.26 zoom about the pool. The larger poster extends naturally beyond the sides of a phone. Narrow portraits receive the same view as the desktop window of the same size.

There is one deliberate fit exception. If the tablet hood shift would put the feet below the bottom edge, preserve the short portrait margins from the reviewed 320 × 390 night capture. A proof reports this as `actual.layout.compact`. The 390 × 844 phone, 844 × 390 rotation, 768 × 1024 tablet and 1280 × 800 wide preview all use the standard camera. Window controls and the mobile menu remain host-owned.

## Reproduce

The private executable accepts an art directory, a trusted jobs JSON file and a fresh output directory. From the Flint root, use the task-local materialized run copy. The demo captures twelve pairs, including the empty desert, gesture phases and night. The separate local-time job is Windows-only. No application window is launched.

```powershell
$view = (Get-Content './runtime\oasis-art\sunset\run.txt' -Raw).Trim()
$example = '././uzor-examples\examples\oasis_art'
& $view "$example\art" "$example\demo.json" "./runtime\oasis-art\sunset\review-$(Get-Date -Format yyyyMMddHHmmssfff)"
```

Each job has `id`, `style`, `w`, `h`, optional preparation density `scale`, optional CPU `bands` and `samples`. Each sample is `[elapsed_ms, light, visibility, static, also_capture_via_devcontrol]`. The last item is optional. The first frame always gets both paths. Use `{"hour":14,"ordinal":81,"dst":false}` or `"local"` for the light. The first Framework dispatcher command enables the virtual cursor. No physical input occurs. For throughput runs set `bench` to true to skip PNG output after the first frame. The timing and pose evidence is in `proof.json`. Boring/Inspect reads `report.json` in each job folder.

## Build and regenerate

Use the Flint root, task `oasis-art`, dev lane, four jobs and the shared lock. Preview the exact command, verify the source and target paths, then run that line without `--dry-run` through the same wrapper. Materialize the resulting binary in the task binstore before launching it. Never run from a target directory.

```powershell
python -B cicd/cargo.py --dry-run --task oasis-art uzor dev -- build -p uzor-examples --example oasis-art --features oasis-art --config profile.dev.package.uzor-urx-cpu.opt-level=3 --config profile.dev.package.uzor-render-urx.opt-level=3 --config profile.dev.package.uzor-urx-image.opt-level=3 --config profile.dev.package.uzor-examples.opt-level=2 --config profile.dev.package.miniz_oxide.opt-level=3 --config profile.dev.package.png.opt-level=3
```

The packaged backgrounds are small, lossless sets of transparent planes. For regeneration only, use the separate offline feature. The normal build does not use this rasterizer.

```powershell
python -B cicd/cargo.py --dry-run --task oasis-art uzor dev -- build -p uzor-examples --example oasis-art --features oasis-plates --config profile.dev.package.uzor-urx-cpu.opt-level=3 --config profile.dev.package.uzor-render-urx.opt-level=3 --config profile.dev.package.uzor-urx-image.opt-level=3 --config profile.dev.package.uzor-examples.opt-level=2 --config profile.dev.package.tiny-skia.opt-level=3 --config profile.dev.package.resvg.opt-level=2 --config profile.dev.package.miniz_oxide.opt-level=3 --config profile.dev.package.png.opt-level=3
```

Use the offline program with `art`, `prepare.json` and a new output directory. Copy the resulting `b/b.plates` alongside the cuts that generated them. A plate stream contains the header `UZOasis1` followed by little-endian u32 lengths and RGBA PNGs in cut order, day first. Brushes and all generated actor/shadow parts are excluded. A cut header specifies the name, space, motion, local box and pivot, followed by SVG fragments with palette tokens. Keep the order of the cuts and the matching packed stream synchronized. These are local trusted assets.
