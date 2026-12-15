# uzor-devtools

The transport of uzor's dev control: another process drives a uzor app over a
loopback JSON RPC. Apps do not depend on this crate directly; they turn the
whole thing on with one framework feature:

```toml
uzor-framework = { version = "=1.5.27", features = ["native", "dev-control"] }
```

```rust
let mut native = NativeOptions::default();
// `--dev` or MYAPP_DEV=1; without the feature the option is ignored (one stderr line).
native.dev_control = DevControlConfig::from_args_env("my-app", "my-app", "MYAPP_DEV");
run_native(app, cfg, native)
```

A build without `dev-control` contains none of it.

`--headless` (implies `--dev`; or `MYAPP_DEV=headless`) runs the same app with
no window and no display server: the framework's headless host ticks it in
real time, screenshots are painted offscreen, and the RPC is the same. A
build without the feature refuses `--headless` with an error.

* `uzor_framework::dev_control::Dispatcher` (in the framework) is the RPC
  core: one JSON request in, one JSON response out, driving the app through
  the framework's automation port. It plugs into this crate through the `Rpc` trait.
* `server` — a std-only HTTP/1.1 server bound to `127.0.0.1` on a random
  port: `POST /rpc`, `GET /events`. A request needs the exact loopback
  `Host` (421 otherwise), must not carry an `Origin` (browsers are refused
  with 403), and needs `Authorization: Bearer <token>` (401 otherwise,
  compared in constant time). The 32-byte token is random per run.
* `discovery` — the port and token are published in a `0600` file
  `dev-<pid>.json` under `$XDG_RUNTIME_DIR/<app>/` (else
  `~/.config/<app>/`, directory `0700`), removed when the server stops.
* `events` — the bounded event log `GET /events` long-polls.
* `uzor-dev` — a CLI that finds that file and calls the RPC
  (`cargo install uzor-devtools`, then `uzor-dev --app my-app ping`).

This crate does not depend on the framework, so the framework can depend on
it.

## Methods

| method | params | result |
|---|---|---|
| `ping` | – | `{pong, app, pid, protocol, methods}` |
| `windows` | – | open windows |
| `dump-tree` | `window?`, `widgets?` | accessibility nodes (+ every registered widget) |
| `click` | `selector` or `x`,`y`; `button?`, `count?` | `{id?, x, y}` |
| `hover` | `selector` or `x`,`y` | `{id?, x, y}` |
| `focus` | `selector` (clicks it, waits until it holds the focus) | `{id, window, focused}` |
| `type` | `text`, `selector?` (focused first, like `focus`), `clear?` (replace what the field holds), `ime?` (one IME commit) | `{chars}` |
| `key` | `key` (e.g. `Enter`, `Ctrl+A`), `repeat?` | `{key}` |
| `scroll` | `selector` or `x`,`y`; `dx?`, `dy`, `unit?` (`px`/`lines`) | `{x, y}` |
| `drag` | `selector` or `x`,`y`, then `to` selector, `dx`,`dy` or `x2`,`y2`, optional `steps` (1–64) | `{id?, from, to, steps}` |
| `input` | `events` array of pointer, wheel, touch, IME, drop, paste or window events | `{sent}` |
| `screenshot` | `window?`, `source?` (`auto`/`window`/`offscreen`) | `{png_base64, width, height, source}` |
| `capture` | `out_dir` on native host, `frames?` (2–240), `interval_ms?` (16–2000) | `{frames, out_dir, diff_shares}` relative to frame zero |
| `state` | – | the app's whitelisted state report |
| `wait-for` | `target` (selector) + `state?` (`present`/`gone`/`focused`/`enabled`), `value?`; or `cond` (a JSON subset of `state`); `timeout_ms?` (5000), `window?` | `{id?, checks, frame, waited_ms}` |
| `settle` | `idle_ms?` (300), `timeout_ms?`, `window?` | `{frame, frames, checks, changes, waited_ms}` |
| `record` | `on` (`true`/`false`/`"on"`/`"off"`); none: status | off: `{recording, events, jsonl}` |
| `replay` | `events` (JSONL text or array), `speed?` (1; 0 = no pauses), `secrets?` | `{replayed, speed, ms}` |

`wait-for` and `settle` are checked once per painted frame (and every 250 ms
while nothing paints). `settle` waits until what the UI shows stopped
changing: the accessibility tree (names, values, bounds, states), the widget
rects, focus, hover and the state report. Pixel-only animation (a caret blink,
a sprite) does not keep it from settling. Both fail with `timeout`.

### Recording

`record on` taps the input the app receives (from the OS or the RPC) and
writes one JSON line per step, `{"t_ms", "method", "params"}`, with RPC
methods and params, so a recording can be replayed or edited by hand:

```jsonl
{"t_ms":0,"method":"click","params":{"selector":"#lh-code"}}
{"t_ms":420,"method":"type","params":{"clear":true,"into":"#lh-code","masked":true,"text":"<masked>"}}
{"t_ms":1730,"method":"key","params":{"key":"Enter"}}
```

Clicks name the widget under the pointer (`selector`: `#id`, or `[id="row:42"]`
when the id has selector syntax in it), coordinates only when there is none. Typing into one field and scrolls of one target merge
into one line; a typing line holds what the field ended up with and
replays with `clear`, so a field that already holds something (a remembered
name) comes out as recorded. Text typed into a masked field is never recorded: it is
written as `"<masked>"`, and `replay` refuses such a line unless `secrets`
supplies it (`{"lh-code": "…"}` by field id, or an array in order). A
replayed step with a selector first waits (5 s) for its target. Recording
and replay report progress in the event log (`record`, `record-state`,
`replay` events).

## In the browser

With the feature on a wasm build, an app passes
`WebOptions::default().dev_control(WebDevControl::new("my-app"))` to
`run_web_with`. When the page URL has `?dev=1`, `window.__uzorDev` exposes the
same RPC to page JavaScript (`await __uzorDev.call({method:"dump-tree"})`,
`__uzorDev.events(since)`); an app can add aliases. Nothing listens on the
network: tests reach it through whatever already drives the page (CDP
`Runtime.evaluate`). Screenshots are offscreen. Ship production wasm without
the feature.

Selectors are `uzor::a11y::query` selectors: `#id`, `button[name="Save"]`,
`textinput[name~=nick]`, `[id^=room-]:nth(0)`. `#id` also finds widgets
without an accessibility role.

Errors are `{"ok":false,"error":{"code","message"}}` with stable English
codes: `bad_request`, `unknown_method`, `bad_selector`, `not_found`,
`ambiguous`, `not_focused`, `no_window`, `unsupported`, `timeout`, `host_closed`, `failed`.

`GET /events?since=<seq>&wait_ms=<ms>` returns the events after `seq`
(calls: `{seq, t_ms, type:"rpc", method, ok, error?}`; recording and replay
events too), waiting up to `wait_ms` (at most 30 s) for the first one.

The CLI takes the new methods as `uzor-dev wait-for '#id' [state=gone]`,
`uzor-dev settle 500`, `uzor-dev record on`, `uzor-dev record off --out
s.jsonl`, `uzor-dev replay s.jsonl secrets=@secrets.json` (a `@PATH` value is
read from the file, so secrets stay off the command line).

## Driving a grid

Use the application's discovery name via `--app` or `UZOR_DEV_APP`. Selectors
target registered widgets. Coordinates work on a custom canvas too.

```sh
uzor-dev dump-tree widgets=true
uzor-dev click x=130 y=104 count=2
uzor-dev type '=A2*$B$1'
uzor-dev key Enter
uzor-dev drag x=190 y=115 dx=0 dy=88 steps=12
uzor-dev settle 300
uzor-dev screenshot --out after.png
```

For a batch, `uzor-dev input events=@input.json` reads a JSON array, including
pretty-printed files. For example, a focus change and a simulated paste into
the focused field can be sent together.

```json
[
  {"kind":"window", "phase":"focused", "flag":true},
  {"kind":"paste", "text":"2\t3\n4\t5"}
]
```

Use `uzor-dev capture out_dir=frames frames=5 interval_ms=100` on a native
host to save a sequence of screenshots and thermal composites against the
first frame. Paths in this command belong to the application process.

## Offline pixel comparison

```sh
uzor-dev compare before.png after.png --json
uzor-dev compare before.png after.png --heatmap changes.png --tol 0 --max-changed 0 --json
uzor-dev compare before.png after.png review.png --map thermal --region grid:24,96,640,480
```

The CLI and `uzor_devtools::compare::compare_screenshots` run locally without a
window or RPC connection. Supply two static PNGs of equal size. Palette and
grayscale images expand to RGB, 16-bit samples are reduced to 8 bits, and
alpha is ignored. A pixel changes when its largest absolute RGB channel
difference exceeds `--tol` (0–255, default 8).

* Omit output paths for statistics only. `--heatmap FILE` saves a map at the
  original resolution. Unchanged pixels are black, changes run from blue
  through green to red by magnitude.
* A third path or `--out FILE` saves a `reference | port | diff` composite.
  Use `--map red` (default) or `--map thermal` over a dimmed reference.
  `--map abs` shows raw magnitudes in grayscale, including tolerated changes.
* Each `--region name:x,y,w,h` adds measurements for one named rectangle.
  Use unique names and positive sizes within the screenshot. Bounds and
  coordinates are in pixels from the top left of the original image.
* `--json` writes one object. `all` and `regions[name]` are fractions from 0
  through 1. Both the top level and `region_stats[name]` contain `pixels`,
  `changed`, `max`, `mean` and `bbox`. Magnitudes cover all sampled pixels.
  The bounding box `{x,y,w,h}` encloses only pixels over tolerance and is
  `null` if none changed.
* By default a successful comparison exits 0. `--max-changed N` returns 4
  and `ok:false` when more than N pixels changed in the whole image. The
  report and images are still produced. Exit 2 means invalid arguments,
  exit 1 means a processing error. With `--json`, these errors include
  `error.code` and `error.message`. A `size_mismatch` also reports
  `error.reference` and `error.port` as `[width,height]`.
