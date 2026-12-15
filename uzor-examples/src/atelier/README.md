# Two interactive workshops

Both pages use the same Rust page host, input coordinator, logical target map and undo history. The scenes are synthetic. No network, journal data or development transport is required. Reload starts fresh. This example keeps edits in memory and has no publishing action.

* **Эстамп** draws a procedural five-layer northern print. Select the title, lighthouse, rocks, sun or birds on the print or in the inspector. Use the eye to hide a layer. Move the selected layer horizontally and switch palettes. The artwork uses coarse rectangular targets. The drawn shape outside a target may be decorative. Inspector targets remain available for hidden layers.
* **Тираж** splits an integer print budget into five rows by largest remainder. Select the start strip, a ribbon or an output row. Change the budget or the selected weight. Changing between amounts and percentages only affects the display. The source interval encodes quantity. Row-side thickness is capped to leave separation between labels. Values are synthetic and fractions displayed to one decimal place might not sum to exactly 100%.

## Integration

[Atelier](mod.rs) has one typed action path for host controls and automation. `hits` supplies rectangles for buttons. `ribbon_point` maps a stable row to a point on a strip. [Framework](../../../uzor-framework/src/handle/app.rs) supplies the completed click location via `click_position`. The chart tests the release against the last painted geometry even if a move was queued before the next frame. Keyboard activation does not invent a pointer position.

The [allocation](../../../uzor-office/src/allocation.rs) and [flow](../../../uzor-office/src/flow.rs) modules have no application copy or input policy. The portable calculation and picking functions require no graphics dependency. The `figures` feature adds a band painter. Translation belongs to the host. Normalized horizontal positions are screen fractions. Using the Bézier parameter in their place gives incorrect hits. The [public contract tests](../../../uzor-office/tests/workshop_contract.rs) also exercise seam, minimum signed value, zero, overlap and pitch handling.

## Build and verification

From the workspace, run one build at a time. On a standalone checkout use the equivalent Cargo arguments after the runner separator. The native binary accepts `poster` or `budget`. Use the wasm-bindgen version matching the workspace lockfile. Set `$wasm` to the release example `atelier_web.wasm` and `$out` to a local staging directory. The shared packer still uses the binding name `garden`. Its page argument selects the Rust entry point. The browser only needs WebAssembly and gzip DecompressionStream.

```powershell
python ../cicd/cargo.py uzor test -- test --offline -p uzor-office --features figures
python ../cicd/cargo.py uzor test -- test --offline -p uzor-framework --lib
python ../cicd/cargo.py uzor test -- test --offline -p uzor-examples --lib --features office
python ../cicd/cargo.py uzor dev -- build --offline -p uzor-examples --bin atelier --features native,office
python ../cicd/cargo.py uzor release -- build --offline --release --target wasm32-unknown-unknown -p uzor-examples --example atelier_web --features office-web
wasm-bindgen $wasm --target web --no-typescript --out-dir "$out/bind" --out-name garden
python uzor-examples/src/live_spread/pack.py "$out/bind" "$out/poster.html" --page poster
python uzor-examples/src/live_spread/pack.py "$out/bind" "$out/budget.html" --page budget
node uzor-examples/src/atelier/check.cjs "$out" "$out/proof"
```

The offline browser check needs Playwright and Edge. It checks click selection across a curved strip, gaps, equivalent row selection, palette history, edits and reset. It switches a running page to a 400 by 820 touch viewport and compares images below the history bar. Window caption controls and real hardware selection require a separate native check.
