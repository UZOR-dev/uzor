# Live spread

`live-spread` is a second client of the portable office views. The sample contains six synthetic observations, a formula column, a linked series, editable selection and vector artwork. A single membership predicate drives both the painter and `frames_with`. Replacing a group removes its fallback subtree from navigation. Each click routes to a typed [Target](host.rs). The worksheet, chart and editor run in Rust on the ordinary Framework host. The gallery starts in May. Pick June and press + to change 12 to 13. The formula result and highlighted point both change from 24 to 26. Undo, redo and reset use workbook commands. A reset is undoable. Reloading the example starts a fresh document.

## Reuse

- [The page model and live painter](../live_spread.rs) use a named group per projection. Returning false from `FrameResolver` preserves the group's static descendants. Live content inherits the group's place in the paint order. The library's mask and shadow tests exercise multiple passes through the resolver. Paint from one snapshot and avoid writes during a pass.
- [The host](host.rs) keeps two layouts, one sheet and a cached chart. A resize changes the page composition. The source and history survive. Geometry is precomputed for this fixed six-row example. Recompute the zones after a frame, binding, sample count or plot domain change.
- [FrameSlot](../../../uzor-typography/src/hybrid/frame_map.rs) maps a subgroup through the transforms of its ancestors. [Zone](../../../uzor-typography/src/hybrid/frame_map/zone.rs) clips widget rectangles to the frame and sheet. Its axis-aligned bounds are a candidate for input registration. For rotated objects, check the exact release with `Zone::hit` in sheet space before dispatch. The returned point is local to the frame. Masks and occlusion need their own policy. The two interactive groups here have axis-aligned, unobstructed hit regions.
- [Portable geometry](../../../uzor-office/src/surface.rs) and [paint helpers](../../../uzor-office/src/presenter.rs) contain no page copy or data-provider logic. `Garden::activate` handles typed actions, `Garden::hits` lists the last frame's rectangles and targets. There is no remote agent service in a packaged page.

## Build from the Uzor workspace

Use the repository's build runner where available. On a standalone checkout run the equivalent Cargo arguments after the runner separator `--`. The examples are outside the published packages.

```powershell
python ../cicd/cargo.py uzor test -- test -p uzor-examples --lib --features office
python ../cicd/cargo.py uzor dev -- build -p uzor-examples --bin live-spread --features native,office
python ../cicd/cargo.py uzor release -- build --release --target wasm32-unknown-unknown -p uzor-examples --example live_spread_web --features office-web
```

Set `$wasm` to the example's `wasm32-unknown-unknown/release/examples/live_spread_web.wasm` in the release lane. Choose a separate output directory `$out`. Use the wasm-bindgen CLI matching this workspace's lockfile. The [packer](pack.py) needs Python 3 and the two unmodified fonts in this checkout. Only bindings, font loading and startup use JavaScript. The browser needs WebAssembly and gzip DecompressionStream.

```powershell
wasm-bindgen $wasm --target web --no-typescript --out-dir "$out/bind" --out-name garden
python uzor-examples/src/live_spread/pack.py "$out/bind" "$out/garden.html"
node uzor-examples/src/live_spread/check.cjs "$out/garden.html" "$out/proof"
```

[Browser regression](check.cjs) requires Node with Playwright available and Edge on Windows or Chromium elsewhere. It runs offline at three viewport sizes without modifying the page or enabling a control bridge. The headless Rust test also compares two rendered images after workbook serialization and reload. Set `UZOR_OFFICE_PROOF_DIR` for the test process to save the reference pair.
