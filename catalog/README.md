# Live workshop

Start with the [app and component index](catalog.json). Each application names the Rust parts it uses and its native and browser entry points. The existing native [example launcher](../uzor-examples/src/catalog.rs) can start the applications when their binaries are installed beside it.

Run these queries from the Uzor workspace with Python 3.11 or later. Each lookup checks component declarations, package features, application entry points and the matching gallery tabs.

```sh
python catalog/workshop.py --app calc
python catalog/workshop.py --part keypad --json
python catalog/workshop.py --part train
```

| Application | Native entry | Working example |
| --- | --- | --- |
| Northern line | `atelier line` | [Train, live table, calculation links and charts](../uzor-examples/src/line_show/README.md) |
| Pocket calculator | `atelier calc` | [Decimal arithmetic, tape and reusable keypad](../uzor-examples/src/pocket.rs) |
| Print studio | `atelier poster` | [Palette and layered illustration](../uzor-examples/src/atelier/poster.rs) |
| Edition planner | `atelier budget` | [Budget allocation and selectable ribbons](../uzor-examples/src/atelier/budget.rs) |
| Field journal | `live-spread` | [Worksheet and plot in a typographic spread](../uzor-examples/src/live_spread/README.md) |

## Use a single part

The [calculator model](../uzor-office/src/calculator.rs) requires only `uzor-office`. Add the `figures` feature for [keypad drawing and hit geometry](../uzor-office/src/calculator/keypad.rs). Allocate a 320 by 395 logical surface, transform it to the desired rectangle, paint it, and map pointer coordinates back to that surface. The host can register every `targets()` rectangle with its own input layer. Pass keyboard and pointer actions to the same `Calculator::press`. Commit through the destination's normal validation and undo path.

```rust
use uzor_office::calculator::{Calculator, Key};

let mut field = Calculator::seed(75);
for key in [Key::Add, Key::Digit(1), Key::Digit(0)] {
    assert!(field.press(key));
}
assert_eq!(field.result().unwrap().to_string(), "85");
```

Draw [Train](../uzor/src/ui/widgets/universal/train.rs) with a fixed anchor for print or direct manipulation. For a live journey use [Waypoints](../uzor/src/ui/animation/waypoints.rs) as the clock. The train consumes a position and a fraction. It has no dependency on the example, slides or a specific workbook.

Backend selection is independent. The Tesserax checkout provides `catalog/check.py --platform wasm --capability persistence` and `catalog/check.py --platform native --capability sqlite`. The examples here keep state in memory.

## Build and package

Use the workspace build runner where required. For a standalone checkout the native Cargo arguments are `build -p uzor-examples --features native,office --bin atelier --bin live-spread`. For browser builds use `build --release --target wasm32-unknown-unknown -p uzor-examples --features office-web --example atelier_web --example live_spread_web`.

Run the matching `wasm-bindgen` CLI for each module with `--target web --no-typescript --out-name garden` and a separate output directory. The packer expects the generated files `garden.js` and `garden_bg.wasm` in each directory. It includes the font files and their license in each HTML page.

```sh
python catalog/workshop.py --app calc --pack dist --atelier build/atelier
python catalog/workshop.py --pack dist --atelier build/atelier --garden build/garden
node uzor-examples/src/line_show/check.cjs dist review/line
node catalog/check.cjs dist review/gallery
```

The second command assembles the complete offline gallery. Open `dist/index.html` or any individual HTML file in a browser with WebAssembly and DecompressionStream. The shell switches between live instances, loading each one on first use. Reloading starts a new session. The checks use Playwright with Microsoft Edge and disable network access.
