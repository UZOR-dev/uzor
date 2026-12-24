# Uzor parity guest contract v1

The wire format is UTF-8 JSON. The version is the integer 1. See [the minimal divergent case](cases/dialog_value_diverges.json). The case file is the only scenario definition. The standalone runner and viewer load it unchanged. The sample must fail on step commit, field state.value, with A = 20, B = 25 and expected = 25.

## Host API

Use the development feature `uzor-framework/parity` and `uzor_framework::parity::{Lab, builtin}`. The viewer owns one Lab. No viewer dependency is required by the runner.

```rust
let mut lab = Lab::default();
let case = builtin("dialog_value_diverges").unwrap();
let start = lab.command(serde_json::json!({"version":1,"op":"load","case":case}));
let report = lab.command(serde_json::json!({"version":1,"op":"run"}));
let a = lab.rgba("a").unwrap();
```

`builtin(&str) -> Option<serde_json::Value>` returns a fresh case. `Lab::command(&mut self, request: Value) -> Value` returns the report. `Lab::rgba(&self, name: &str) -> Option<&[u8]>` returns tightly packed straight RGBA8 for a, b, hits or pixels. The width and height in physical pixels are report.width and report.height. The frame buffers are refreshed on host commands. Copy them before mutating the lab. A missing buffer is unavailable evidence.

The native executable `uzor-parity --stdio` accepts one request per line and returns one compact report per line. Use `"images":true` for base64 PNGs under images.a, images.b, images.hits and images.pixels. The file runner accepts `--case NAME_OR_PATH --out DIR --artifacts` and returns 0 for pass, 1 for fail, 2 for incomplete.

## Commands

Each request has version and op. Coordinates are logical guest points after the viewer reverses any preview scaling. The host enables its virtual cursor before input. Never inject system events.

| op | Additional request fields |
| --- | --- |
| load | case (object), also replaces an existing lab for live reload |
| reset | Recreate both sides at initial_ms |
| step | Execute one case step |
| run | Optional until (inclusive step ID). The viewer can pause between steps |
| pause | Keep current position |
| replay | Reset and run, optional until |
| inspect | Read current report |
| input | side = both, a or b. step = one step object, independent of the case timeline |
| probe | points = array of {x,y,kind}. kind is click, hover, wheel or drag. Read-only results in probes |
| capture | Refresh frames and both difference maps |

Step fields are id, dt_ms (relative integer milliseconds), mode (semantic or spatial), method, params and optionally expect. Methods include click, move, down, up, scroll, type, key, blur, focus, wait and reload. Semantic pointer params carry target. Spatial params carry x and y. Scroll adds dx and dy. The left button is the default. Type uses text, key uses key. Wait uses field, equals and timeout_ms. Reload carries fixture and optionally theme. Expectations map dotted observation paths to exact JSON values on both sides. Synthetic fixtures may expose the numeric draft. No other arbitrary input text belongs in a trace.

## Observations

Report keys include version, case_id, position (completed steps), total, status (pass, fail or incomplete), width, height, a, b, events, first, missing, hits and pixels. A partial timeline remains incomplete unless a difference has been found. Missing required evidence prevents acceptance. first is null or an object with step_id, seq, field, expected, a, b and input. For each event, events contains step_id, seq, t_ms, mode, input and both observations a and b. Each observation contains route, interaction, state and effects. route.target is the stable semantic name. route.widget is the local ID and may differ. route also carries layer, consumed, blocker and capture. interaction includes hover, press, focus, capture, cursor, overlays and scroll. effects contains ordered items and counts. hits and pixels are independent. Compare behavior even when the images match.

For the neutral guest the stable IDs are value, list, popup, option, drag, save and background. A drives the legacy event adapter. B drives a Framework headless host. Each owns its clock and state. A case may specify a deliberate defect. A host must reject identical implementation identities for migration comparisons. A missing or ambiguous semantic ID must never fall back to a nearby widget.

## Guest adapters

Use `Lab::with_factory` in a product-owned crate. The factory has the signature
`fn(&Value, &str) -> Result<Box<dyn Guest>, String>`. The arguments are the validated
case and side key. It is called twice on each load and reset. Reject unsupported
components, revisions, fonts and fixtures in the factory. Give each guest private
state, command sink, clipboard substitute, registry, focus, captures and time.
The framework has no dependency on the viewer or the product.

Implement the six methods of `uzor_framework::parity::Guest`.

| Method | Contract |
| --- | --- |
| targets | Return stable names, current local IDs, layers and logical xywh rectangles before and after clipping. The center of a semantic target must resolve to that exact ID. |
| probe | Return the predicted route without dispatch. Include target, widget, layer, consumed, blocker, capture and result. Use unresolved for unsupported gestures. |
| advance | Move the injected clock forward by the specified number of milliseconds. No sleeping or wall-clock samples. |
| input | Dispatch one resolved event. Pointer phases are moved, down and up. Wheel delta uses pixels. Key events include key, typed and phase. A focused window event uses a boolean flag. Reload replaces fixture and optional theme. |
| observe | Supply the last route plus interaction, state and effects. Return only safe, stable fields and names. Report missing evidence in a nonempty missing array or set truncated to true. |
| paint | Draw the current scene in logical points. The lab owns the URX CPU target, physical size, DPR transform, conversion to straight alpha and PNG encoding. |

A Framework adapter can create its own HeadlessHost, enable AutoCmd::Cursor with
visible set to true, verify the reply, then use AutoCmd::Input through the automation
port. Serve each queued job with HeadlessHost::serve_automation. Use Runtime::record_routes
before dispatch and again after dispatch to drain the ordered batch. Flush registrations
when a command changes visible targets at the same timestamp. Runtime::content_hit
queries only the widget coordinator. Account for modal policy, clipping, owning
layers and Runtime::captured_widget separately. Inspector chains describe geometry
and may differ from actual delivery. The neutral adapter implements its popup as a
panel-owned shield with an option above it. Its legacy side uses the unhandled canvas
intent path. The Framework side registers widgets and consumes actual deliveries.
They share the drawing routine and synthetic actions.

A product can also serve its own Lab over the same line protocol. Read a JSON object,
call Lab::command and write one compact JSON line followed by a flush. Keep diagnostic
logs off stdout. To reconnect, launch the rebuilt guest, load the same case and replay
to the desired step. For a live app, delegate only approved lab operations from
App::automation_command and expose safe observations via App::automation_state or
App::dev_rpc. A web guest must return inner observations from its document.
External adapters are responsible for keeping raw text, secrets and private payloads
out of state, effects, expectation fields, identifiers and error messages.

## Spatial right button

A spatial `click`, `down` or `up` may set `params.button` to `"right"`.
Omission and `"left"` retain the original v1 payloads. Right-button semantic
selectors, moves, scrolling and other button names are unsupported. To move
during a press, use a plain move and specify the actual button again on up.
A right click expands to a move without a button, then right down and right up
at the same logical time. Separate edges may occur at different times.

```json
{"id":"shield","dt_ms":10,"mode":"spatial","method":"click",
 "params":{"x":320,"y":156,"button":"right"},
 "expect":{"route.blocker":"popup","route.button":"right","route.phase":"up","state.background":0}}
```

See [dialog_right_button.json](cases/dialog_right_button.json) for the complete
case. Run `uzor-parity --case dialog_right_button --out DIR --artifacts` or pass
the same JSON file to HUS with a v1 stdio guest. To reproduce a routing error on
the press, set `b.defect` to `"leak"` and split the shield click into a spatial
right down and a spatial right up with distinct IDs and matching expectations.
The first difference is the down event at `route.target` (shield vs background).
With a composite click the hover can already expose this fixture's defect.

* A guest supporting both edges advertises `parity::POINTER_RIGHT` in
  `Guest::capabilities()`. After load, `{"version":1,"op":"capabilities"}`
  lists `"pointer_right"` under each supporting side's `capabilities`. This is
  an input capability, independent of optional inspection and exploration.
* In `Guest::input`, decode the resolved event with `parity::pointer_input(event)?`.
  Dispatch that `PointerInput` on the virtual channel. An adapter with its own
  dispatcher must preserve the typed button at both boundaries. Only enable
  the capability once the adapter supports the real secondary action.
* For each right edge, expose the delivered `button` and `phase` on that
  observation's `route`. Read the receiver's typed event, or use
  `Runtime::record_routes().pointer_edge(index)` with the original zero-based
  delivery index. A right press gives `Some(("down", MouseButton::Right))`.
  The resolved request alone is insufficient evidence of delivery.
* For sides a and b, `events[n].input.a` and `events[n].input.b` carry the
  requested button and phase. Compare each against `events[n].a.route` and
  `events[n].b.route` on both down and up, including replay. A route can be
  blocked or unhandled and still attest which edge the dispatcher received.
  Clear the previous receipt on the next event.
* Lab checks all selected guests before advancing a right step. A missing
  capability, missing receipt, wrong phase or wrong button returns
  `status="incomplete"` with a reason in `missing`. The step remains unfinished.
  A recorded mismatched edge stays in the trace. Reset before retrying.
  A confirmed right edge that reaches a different target is a behavioral
  difference and can produce `fail` even with identical images.

## Replay and evidence

Use `focus` to restore window focus after `blur`. A click expands to moved, down
and up at the same logical time. A typed character or key produces down and up.
Each transition gets a sequence number. The first different observation wins even
when final states agree. Explicit step expectations apply at the last transition.
A matching expectation is included with an earlier divergence in that step.
A wait advances both selected clocks by at most 16 ms at a time until both match
or the time budget is exhausted. The maximum wait is 60,000 ms. The batch limit
is 512 transitions. Extra input marks a run interactive until reset. Use replay
for a clean verdict.

A case may replace steps with a dev-control recording in `recording` and an exact
selector map in `selectors`. The public `recorded_steps` helper accepts an array
or JSONL. It supports left clicks, spatial right clicks, hover, pixel scrolling, typing and keys. Include
the focus click before field input. Masked text, IME and unsupported verbs are
incomplete. The numeric draft in the synthetic settings fixture is public.
For example, the following recording reproduces the divergent commit with the
variant metadata in [dialog_value_diverges.json](cases/dialog_value_diverges.json).

```json
{
  "selectors": {"#ui.value": "value"},
  "recording": [
    {"t_ms":0,"method":"click","params":{"selector":"#ui.value"}},
    {"t_ms":10,"method":"type","params":{"into":"#ui.value","clear":true,"text":"25"}},
    {"t_ms":20,"method":"key","params":{"key":"Enter"}}
  ]
}
```

The hit map samples a grid, boundary offsets and intersections for each gesture.
A drag probe predicts the initial press. The sampled count is the number of point
and gesture combinations. Pixels are compared across all four channels. The native
file runner also uses uzor-devtools for region RGB counts, a composite and a thermal
map. Frame IDs identify rendered bytes. Sequence, clock, DPR and physical bounds
identify the requested observation. A final map or pixel difference also fails a
complete run when behavior has otherwise matched. Use a checkpoint before Escape
to inspect a popup with its shield still active. The report retains the event
evidence after the popup has closed.

## Neutral acceptance cases

| Case | Expected exit | First difference or assertion |
| --- | --- | --- |
| dialog_equal | 0 | All 11 steps and 26 ordered transitions agree through replay. |
| dialog_value_diverges | 1 | commit, state.value, 20 versus 25 with expected 25. |
| dialog_double_effect | 1 | save, effects.counts.save, one versus two. |
| dialog_overlay_shield | 1 | blocked_click, route.target, shield versus background. Set the second defect to none to verify the passing control. |
| dialog_shifted_hit | 1 | edge, route.target, save versus unhandled at logical (254, 260). |
| dialog_capture_reset | 0 | Drag outside, release, repeat with focus loss, reopen and save. |
| dialog_reload | 0 | The fixture and palette change in the same process. |
| dialog_right_button | 0 | Right click and split right edges leave Save inactive, the popup blocks a right click and the final left click saves once. |

A file run always writes report.json if its output directory is writable. With
artifacts enabled or a failed comparison it writes a.png, b.png, hits.png,
pixels.png, compare.png and thermal.png. Use the same case file for the viewer
and runner. Run the materialized executable with `--case dialog_equal --out DIR --artifacts`
for a control and `--case dialog_value_diverges --out OTHER_DIR --artifacts`
for the divergent example. Exit 2 indicates incomplete evidence or invalid input.
A stdio process returns the status of the last response when input closes.

The pilot covers a single logical viewport and a panel-owned popup. Touch,
middle clicks, IME, nested overlay stacks, docking, multiple windows,
per-component timings and GPU presentation remain outside these checks.
