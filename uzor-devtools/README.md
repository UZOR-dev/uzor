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

## Window recording on Windows

These local CLI commands use FFmpeg's `gfxcapture` input (Windows Graphics
Capture). They also work with normal builds without a dev server.

```text
uzor-dev --pid 1234 screenshot source=compositor hwnd=5678 -o window.png
uzor-dev --pid 1234 video hwnd=5678 duration_ms=20000 fps=30 -o master.mov
uzor-dev --pid 1234 video hwnd=5678 duration_ms=20000 -o web-preview.webm
uzor-dev --pid 1234 video duration_ms=90000 stop_file=finish.flag cursor=true -o preview.mp4
```

Specify the process ID explicitly. When several visible top-level windows match,
select the decimal OS handle reported by the command. This is separate from
the framework window ID. The source never falls back to a monitor or a window
title. Only surfaces composed into that window are included. Separate popup
windows have their own handles. Leave the window restored and at a fixed size.
If resized, WGC fits the content to the initial frame while keeping its aspect ratio.

PNG and QuickTime Animation MOV keep the compositor's straight RGBA pixels,
including the original frame and any partial transparency. No shape, radius,
chroma key or padding is added. VP9 WebM allows a browser that supports video
alpha to composite the recorded window on a background. Its color uses
chroma subsampling. The alpha plane bypasses color conversion and is
encoded losslessly. H.264 MP4 is an opaque viewing copy. Audio and
the system cursor are off by default. Existing files are refused. Create the
optional stop file to finalize early. Closing or minimizing the target also
ends the take. The command returns frame count, dimensions and start time in
Unix milliseconds. The encoder repeats idle frames on a monotonic clock.

## Scripted window takes

On Windows, start a disposable local scene with Dev Control enabled. Choose
the actual PID, its restored HWND and the framework window in that scene.
The host must accept live input. Use a fresh directory for each take.

```text
uzor-dev --app my-app --pid 1234 shoot hwnd=5678 window=1 plan=@plan.json -o take-a
```

In `plan.json`, use the target IDs and state fields exposed by that host.

```json
{
  "fps": 30, "frames": 150, "cursor": true,
  "events": [
    {"frame": 4, "op": "move", "id": "toolbar:menu", "move_ms": 400},
    {"frame": 22, "op": "click", "id": "toolbar:menu", "move_ms": 50, "after_ms": 150},
    {"frame": 96, "op": "mark", "expect": {"/menu/open": true}}
  ]
}
```

Frames are zero-based. The frame rate must divide 48,000 and be in 1–60.
Allow up to three minutes and 1,024 ordered events. A pointer event uses a
widget `id` or logical `x` and `y`. A `scroll` also needs `dy`. A `type`
event inserts single-line `text` into the focused field. These are real
application actions. A `mark` sends no input. Optional `expect` fields
compare JSON pointers against the state returned after the event.

The clock starts once capture is ready. Events run serially. Motion, holding,
dwell and host delays can make a later event start late. A complete take
contains `source.mov`, `pointer.jsonl` and `take.json`. Its marks record the
requested frame, actual start, completion and the sample at the beginning
of the completion frame. For a click onset use the pointer-down timestamp
relative to `media.started_ms`. A failed assertion, an overrun or an early
stop can leave partial files without a successful receipt.
Feed completed takes to [Studio](../uzor-examples/src/studio/README.md#assemble-a-film).
Editing the score and exporting an interval do not send input.

## Live agent connection

On Windows, `uzor-dev --app my-app --pid 1234 remember-window hwnd=5678`
saves the current restored window's physical origin and logical client size
to `capture-window.json` in the app's local discovery directory. Subsequent
native `--dev` starts restore the main window there. Headless runs and normal
launches are unaffected. A disconnected display falls back to the app default.
This placement never supplies capture coordinates.

Start a dev build with `--dev` and connect over the existing local RPC.

```text
uzor-dev --app my-app --pid 1234 live prefix=toolbar: paths='["/view"]' -o pointer.jsonl
{"op":"observe"}
{"op":"click","id":"toolbar:menu","revision":1,"move_ms":700,"hold_ms":250,"after_ms":350}
{"op":"move","x":260,"y":110,"move_ms":900}
{"op":"scroll","x":260,"y":110,"dy":-120}
```

Keep stdin open. Each line produces one flushed JSON reply. EOF disconnects.
When the app has several framework windows, select one with `window=N`.
The session is pinned to one process and one framework window. Each observation
uses the scoped `watch` primitive with no screenshot or full accessibility tree.
Map rows contain `[id,x,y,width,height,hovered,focused]` in logical points.
Use stable scalar state paths for guards. A revision tracks geometry, DPI
and selected fields. A changed map before the press cancels the action.
Use `observe` again after a rejection. If the action succeeded but the
follow-up observation failed (e.g. closing the window), the result contains
`sent: true` and `observation_error`. Do not repeat the action.
The prefix filters map IDs, not the
underlying coordinate space. Inputs stay inside Uzor, without moving the system
pointer. External child views need an application adapter to handle their own input.
An optional new trace file contains numeric pointer samples only
(`[unix_ms,x,y,click,dpr]`). It never contains widget labels or window contents.

## Virtual cursor

`uzor-dev --app my-app --pid 1234 cursor visible=true` enables a presentation
cursor for one framework window. Give `window=N` to target a specific window.
With no `visible` argument, `cursor` reports enabled state, logical coordinates,
the last host-resolved CSS cursor name and button state. Set `visible=false`
to clear it. The pointer appears on the next injected move, click, scroll or
drag. It stays out of widget registration and cannot intercept input.

For a recording, `live visible=true` enables it for the connection and restores
the preceding enabled flag at EOF. A line with `{"op":"cursor","visible":false}`
temporarily hides it. `{"op":"cursor"}` reads its status. The actual pointer
is not repositioned. Leave the separate OS capture option `cursor=false`
at its default to avoid recording a second pointer.

The runtime paints the cursor last, including on offscreen shots. It uses
the existing layout, widget and app cursor resolver. An independently
composited child WebView can mirror the pointer through
`App::automation_cursor`, the initialization script `web_cursor_script()`
and `web_cursor_update`. The latter projects the hotspot from host coordinates
and can use the child's CSS cursor. This visual mirroring does not send any
DOM mouse events or infer interaction inside an opaque canvas.

## Methods

| method | params | result |
|---|---|---|
| `ping` | – | `{pong, app, pid, protocol, methods}` |
| `windows` | – | open windows |
| `cursor` | `window?`, `visible?` | `{window,enabled,position,shape,pressed}` |
| `dump-tree` | `window?`, `widgets?` | accessibility nodes (+ every registered widget) |
| `click` | `id`, `selector` or `x`,`y`, optional `button` and `count` | `{id?, x, y}` |
| `hover` | `id`, `selector` or `x`,`y` | `{id?, x, y}` |
| `focus` | `selector` (clicks it, waits until it holds the focus) | `{id, window, focused}` |
| `type` | `text`, `selector?` (focused first, like `focus`), `clear?` (replace what the field holds), `ime?` (one IME commit) | `{chars}` |
| `key` | `key` (e.g. `Enter`, `Ctrl+A`), `repeat?` | `{key}` |
| `scroll` | `selector` or `x`,`y`; `dx?`, `dy`, `unit?` (`px`/`lines`) | `{x, y}` |
| `drag` | `selector` or `x`,`y`, then `to` selector, `dx`,`dy` or `x2`,`y2`, optional `steps` (1–64) | `{id?, from, to, steps}` |
| `input` | `events` array of pointer, wheel, touch, IME, drop, paste or window events | `{sent}` |
| `screenshot` | `window?`, `source?` (`auto`/`window`/`offscreen`) | `{png_base64, width, height, source}` |
| `capture` | `out_dir` on native host, `frames?` (2–240), `interval_ms?` (16–2000) | `{frames, out_dir, diff_shares}` relative to frame zero |
| `state` | – | the app's whitelisted state report |
| `watch` | `window?`, filters from `ids`, `region`, `paths`, optional `action`, `duration_ms`, `interval_ms`, `max_changes`, `screenshots` | `{window, baseline, changes, elapsed_ms, samples, frames, truncated, before?, after?}` |
| `wait-for` | `target` (selector) + `state?` (`present`/`gone`/`focused`/`enabled`), `value?`; or `cond` (a JSON subset of `state`); `timeout_ms?` (5000), `window?` | `{id?, checks, frame, waited_ms}` |
| `settle` | `idle_ms?` (300), `timeout_ms?`, `window?` | `{frame, frames, checks, changes, waited_ms}` |
| `record` | `on` (`true`/`false`/`"on"`/`"off"`); none: status | off: `{recording, events, jsonl}` |
| `replay` | `events` (JSONL text or array), `speed?` (1; 0 = no pauses), `secrets?` | `{replayed, speed, ms}` |

`wait-for` and `settle` are checked once per painted frame (and every 250 ms
while nothing paints). `settle` waits until what the UI shows stopped
changing: the accessibility tree (names, values, bounds, states), the widget
rects, focus, hover and the state report. Pixel-only animation (a caret blink,
a sprite) does not keep it from settling. Both fail with `timeout`.

### Watch widget and state changes

`watch` takes a baseline, runs one optional action and samples the selected
widgets and state fields in one RPC. Supply at least one filter. Use `ids`
for exact widget IDs, `region=[x,y,width,height]` for a rectangle in logical
window coordinates, or `paths` for JSON pointers into the app's state report.
The CLI accepts `id=apps:modes` as shorthand for `ids='["apps:modes"]'`.
`watch`, `click` and `hover` keep an `id=` argument as a string, even for
`id=123`. An exact ID can contain selector punctuation such as a colon.

```sh
uzor-dev watch id=apps:modes -o watch.json
uzor-dev watch ids='["apps:modes","apps:mono"]' paths='["/workspace/menu"]' \
  action='{"method":"click","params":{"id":"apps:modes"}}' \
  duration_ms=800 interval_ms=40 max_changes=64 screenshots=true -o menu.json
uzor-dev watch region='[20,40,320,160]' screenshots=false
```

An action can call `click`, `hover`, `focus`, `key`, `scroll`, `drag`, `input`
or `app-command`. Pass its arguments in `action.params`.

`baseline.items` contains rows of `[id,x,y,width,height,hovered,focused]`.
The baseline also includes `total` and the selected state `fields`.
Each entry in `changes` gives the elapsed `t_ms`. Apply its `set` rows by ID,
drop the IDs in `removed` and replace the reported `fields`. Any of these
three collections may be omitted when empty. Check `truncated` before
assuming the report includes every change.

`-o menu.json` writes the result object. With `screenshots=true` the CLI
writes `menu-before.png` and `menu-after.png` beside it. Each screenshot
keeps its metadata and a `path` relative to the report. Standard output
uses the usual RPC envelope and omits image bytes. Without `-o`, the CLI
keeps only the screenshot metadata and writes no files.

The frame signal drives sampling. A watch on unchanged widget geometry
or hover state can finish with just its baseline. State paths also trigger
a fallback read on a quiet host. The interval limits sample rate, so a change
that reverses between samples may be missed. The action runs once after the
baseline. Samples resume when it returns. A truncated result requires a
narrower scope or a larger change budget.

### Native tray inspection

With `native` and `dev-control`, pass a standalone `TrayDom` to
`TrayDomProbe::new`. Call `render(seconds, false)` to populate its input map,
`targets()` for local IDs and `click(id)` for a hit-tested pointer sequence.
Render again after input. Use `render(seconds, true)` to include PNG bytes.
The probe uses the production flyout layout and dispatch functions and does
not create system windows. Tray placement, focus and OS events still need
verification on a desktop.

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

## Record a resizing window and an owned placement preview

The optional [Windows stage helper](tools/capture-stage/stage.cpp) keeps
the original pixel scale when the window expands. The starting monitor
sets the transparent canvas dimensions. Windows Graphics Capture supplies
only the requested HWND and, if enabled, one matching popup directly owned
by that window in the same process. The system pointer stays out of the
recording. Use the existing `live` session for a visible app cursor.

Run these commands from `uzor-devtools/tools/capture-stage` in an x64
Visual Studio Developer Command Prompt with C++/WinRT and a recent
Windows SDK. The wrapper uses Python 3 and FFmpeg on PATH.

```bat
cl /EHsc /std:c++20 /O2 stage.cpp /Fe:uzor-dev-stage.exe /link windowsapp.lib d3d11.lib dwmapi.lib user32.lib
python record.py --pid 1234 --hwnd 5678 --preview-title "Workspace placement" --seconds 30 -o demo.mov
```

Replace both identifiers with those of the target dev window. Omit
`--preview-title` to capture only that window. Keep it visible on the
starting monitor throughout the take. The movie uses straight alpha and
lossless QuickTime Animation. This helper is independent of the regular
`uzor-dev video` command and the Rust build.

## Score and present a finished recording

The [local promo tools](tools/promo/README.md) generate a stereo score,
drive seekable Uzor instruments from the mix, and composite a matching
transparent recording without running the application. The same project
opens in an offline desk and in a line-oriented control session.
`uzor-dev promo --help` lists the local commands. Set `UZOR_PROMO_TOOLS`
to the absolute directory of the trusted companion scripts.

## Check hover feedback without clicking

`check-hover` is a CLI command built on the existing protocol 1 methods.
Use it with a native or headless dev-control endpoint.

```sh
uzor-dev --app hq-workspaces check-hover id=apps:modes hold_ms=500 leave_ms=300 -o layout.png
uzor-dev check-hover 'button[name=Layout]' window=2 hold_ms=3000
uzor-dev check-hover x=130 y=104 region=110,84,40,40 min_changed=10 max_residual=2
```

Use an exact widget ID, a selector as the first argument, or a point in
logical window coordinates. A point must hit a widget. The command pins
one window, sends a synthetic pointer leave, captures a baseline, hovers
the target, captures the held state, then leaves and captures the result.
Only the app receives input. The system cursor stays put. The command also
attempts to leave if a capture fails.

* `hold_ms` defaults to 500. The CLI checks the hovered widget on entry
  and polls it during the hold, sleeping at most 200 ms between checks.
  `leave_ms` defaults to 300 and applies after both leave events. Choose
  times that let the forward and reverse animations finish.
* `source=offscreen` paints Uzor content only. `source=window` and
  `source=auto` use the host's screenshot support. All three frames
  must have the same size and source.
* By default the CLI scales the widget bounds to screenshot pixels and
  clips them to the viewport. Override the comparison area with
  `region=x,y,w,h` in screenshot pixels, for example to check a tooltip.
  Only `-o FILE` writes an image, a strip of the three crops in time order.
  The path is relative to the CLI.
* The JSON report includes observed IDs, sample count, elapsed hold and
  `first_mismatch` (time and ID of the first unexpected hover, or `null`).
  `held_diff` and `residual` both compare against the baseline. Counts and
  bounding boxes use the same RGB rule as `compare`, with `tol=8` by default.
  Bounding boxes use the original screenshot coordinates.
* Exit 0 means the target stayed hovered at every check, both leave events
  cleared hover, at least `min_changed` pixels changed while held (default 1)
  and at most `max_residual` remained changed after leaving (default 0).
  Exit 4 reports failed assertions in `failures` and still produces the strip
  if requested. Use `min_changed=0` for a control with no hover feedback.
  Invalid options exit 2, RPC or image errors exit 1, missing endpoints exit 3.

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
