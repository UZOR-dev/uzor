# UZOR

> Geometry, interaction, and multi-backend rendering for Rust.

[![Crates.io](https://img.shields.io/crates/v/uzor.svg)](https://crates.io/crates/uzor)
[![docs.rs](https://docs.rs/uzor/badge.svg)](https://docs.rs/uzor)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg)](https://github.com/UZOR-dev/uzor#license)

Start an application with [uzor-framework](uzor-framework/src/lib.rs). Its App, runtime and hosts own window state, input, layout, overlays and scheduling across native, web and headless applications. The [examples](uzor-examples/src/lib.rs) show the host in use. Use the [workshop catalog](catalog/README.md) to find a component, run a small application or package an interactive page.

Choose parts from [uzor](uzor/src/lib.rs) for visual primitives, widgets, DOM, textures, animation, geometry, registration and drawing. Add [office](uzor-office/src/lib.rs) for editable sheets and linked series or [typography](uzor-typography/src/hybrid/mod.rs) for layered pages. Business data, branding and finished product panels belong to the consumer.

The [workspace manifest](Cargo.toml) sets the shared version. Private prototypes and examples stay local. The [historical implementations](uzor/_legacy/README.md) are excluded from the active workspace and the core package.

## Crate map

**Core**

| Crate | Role |
|-------|------|
| `uzor-framework` | Application runtime, hosts and widget bindings |
| `uzor` | Reusable controls, assets, geometry, input primitives, animation and `RenderContext` |
| `uzor-office` | Editable sheets, formulas, linked views, ink and presentation models, private |
| `uzor-fonts` | Bundled fonts |
| `uzor-icon` | SVG → PNG/ICO helpers |
| `uzor-vision` | GPU-first CV (denoise + SLIC); CPU fallback |
| `uzor-vectorize` | PNG/JPEG → SVG tracer (flat-color) |
| `uzor-framework-macros` | `view!` DSL |
| `uzor-anim-js` | Canvas-style JS animations as `AnimScript`s: page engine on web, QuickJS (feature `quickjs`) on native |
| `uzor-agent-api` | _(archived in [`uzor/_legacy/`](uzor/_legacy/README.md) as of C1)_ |

**Windows**

| Crate | Role |
|-------|------|
| `uzor-window-desktop` | winit desktop |
| `uzor-window-web` | WASM / browser |
| `uzor-window-mobile` | iOS / Android |
| `uzor-desktop` | _(archived in [`uzor/_legacy/`](uzor/_legacy/README.md) as of C1; use `uzor-framework`) |
| `uzor-tui` | Cell-buffer TUI (crossterm). Feature `ascii` pulls `uzor-text` |

**Render backends** (`RenderContext` implementations)

| Crate | Role |
|-------|------|
| `uzor-render-vello-gpu` | vello + wgpu |
| `uzor-render-vello-cpu` | software vello |
| `uzor-render-vello-hybrid` | hybrid vello |
| `uzor-render-tiny-skia` | tiny-skia CPU |
| `uzor-render-wgpu-instanced` | instanced wgpu quads/lines/text |
| `uzor-render-canvas2d` | browser Canvas2D |
| `uzor-render-svg` | serialize draws to standalone SVG |
| `uzor-render-hub` | pick a backend, submit frames |
| `uzor-render-urx` | `RenderContext` → URX `Scene` adapter |

**URX** (scene and raster family)

| Crate | Role |
|-------|------|
| `uzor-urx-core` | Scene, dirty state, metrics |
| `uzor-urx-glyph` | Glyph atlas / raster |
| `uzor-urx-image` | Shared `ImageId` → RGBA8 store |
| `uzor-urx-cpu` | CPU scanline raster |
| `uzor-urx-wgpu` | Instanced wgpu consumer |
| `uzor-urx-hybrid` | CPU tiles + GPU composite |
| `uzor-urx-wgpu-full` | Full-GPU compute pipeline |
| `uzor-urx-engine` | Dirty regions, cadence, dispatch |
| `uzor-urx-region-mixer` | Per-region CPU/GPU split |
| `uzor-urx-3d` | Native 3D (camera, depth, glTF) |
| `uzor-urx-physics` | AABB/sphere + simple dynamics |

**Content engines**

| Crate | Role |
|-------|------|
| `uzor-text` | Paragraph layout, hyphenation, ASCII cell shaders |
| `uzor-figures` | Charts: scales, marks, bar/curve/heatmap/dag/… |
| `uzor-figures-registry` | `.figure.json` → typed spec → render |
| `uzor-typeset` | Pages / slides / frames over text + figures |
| `uzor-export` | Headless PNG / SVG / PDF |
| `uzor-graph` | Force-directed graphs (2D + 3D) |
| `uzor-proof-harness` | Same draw closure through every rasterizer; pixel-diff |

**Demos:** `uzor-examples`.

## Quick start

For a desktop application in this workspace, select the URX 2D host.

```toml
[dependencies]
uzor = { workspace = true }
uzor-framework = { workspace = true, features = ["native-urx"] }
```

Use `native` to include 3D, `uzor-window-mobile` for Android or iOS, and
`web` for a browser canvas. The `native-lean` feature selects the same
URX 2D host as `native-urx`. Use `uzor_framework::offscreen` with a native
host or `automation` for CPU frames and PNGs. For standalone export,
enable `offscreen` on `uzor-render-urx` or use `uzor-export`.

On Linux, use the workspace `winit` selection for direct dependencies too.
Its built-in Wayland frame provides window controls. With client-side
decorations it sends the title to the compositor but leaves the frame
untitled. Server decorations and Uzor chrome keep their own titles.
The `all-backends` compatibility feature restores the Adwaita frame.
Enabling `winit` defaults elsewhere in the graph also pulls in Adwaita
and tiny-skia.

Core feature flags: `serde`, `animation`, `shaper` (cosmic-text).

Technical notes for the kernel live in [`uzor/docs/`](uzor/docs/).

## Support

| Currency | Network | Address |
|----------|---------|---------|
| USDT | TRC20 | `TNxMKsvVLYViQ5X5sgCYmkzH4qjhhh5U7X` |
| USDC | Arbitrum | `0xEF3B94Fe845E21371b4C4C5F2032E1f23A13Aa6e` |
| ETH | Ethereum | `0xEF3B94Fe845E21371b4C4C5F2032E1f23A13Aa6e` |
| BTC | Bitcoin | `bc1qjgzthxja8umt5tvrp5tfcf9zeepmhn0f6mnt40` |
| SOL | Solana | `DZJjmH8Cs5wEafz5Ua86wBBkurSA4xdWXa3LWnBUR94c` |

## License

MIT OR Apache-2.0. See [LICENSE-APACHE](LICENSE-APACHE) and [LICENSE-MIT](LICENSE-MIT).

---

<p align="center">
  <img src="assets/author.svg" alt="zengeld" />
</p>
