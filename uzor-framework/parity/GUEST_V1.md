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

Step fields are id, dt_ms (relative integer milliseconds), mode (semantic or spatial), method, params and optionally expect. Methods include click, move, down, up, scroll, type, key, blur, wait and reload. Semantic pointer params carry target. Spatial params carry x and y. Scroll adds dx and dy. The left button is the default. Type uses text, key uses key. Wait uses field, equals and timeout_ms. Reload carries fixture and optionally theme. Expectations map dotted observation paths to exact JSON values on both sides. Synthetic fixtures may expose the numeric draft. No other arbitrary input text belongs in a trace.

## Observations

Report keys include version, case_id, position (completed steps), total, status (pass, fail or incomplete), width, height, a, b, events, first, missing, hits and pixels. A partial timeline remains incomplete unless a difference has been found. Missing required evidence prevents acceptance. first is null or an object with step_id, seq, field, expected, a, b and input. For each event, events contains step_id, seq, t_ms, mode, input and both observations a and b. Each observation contains route, interaction, state and effects. route.target is the stable semantic name. route.widget is the local ID and may differ. route also carries layer, consumed, blocker and capture. interaction includes hover, press, focus, capture, cursor, overlays and scroll. effects contains ordered items and counts. hits and pixels are independent. Compare behavior even when the images match.

For the neutral guest the stable IDs are value, list, popup, option, drag, save and background. A drives the legacy event adapter. B drives a Framework headless host. Each owns its clock and state. A case may specify a deliberate defect. A host must reject identical implementation identities for migration comparisons. A missing or ambiguous semantic ID must never fall back to a nearby widget.
