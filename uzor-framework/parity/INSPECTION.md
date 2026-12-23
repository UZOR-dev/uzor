# Inspection extension for parity v1

Enable `uzor-framework/parity` for development or `parity-gpu` for native hardware evidence. The executable is `uzor-parity`. Use `--case inspection.json --out demo --artifacts` for files or `--stdio` for newline-delimited v1 requests. Input is synthetic. The settings guest enables the Uzor Dev cursor before focus and records saves in memory. All case fields from [the paired protocol](GUEST_V1.md) retain their meaning.

## Negotiation

`{"version":1,"op":"capabilities"}` lists protocol support before load and the intersection of guest capabilities afterwards. Load the sample [inspection.json](inspection.json) as the `case` of a v1 load request. A load-level `inspection` overrides the case setting. An omitted or false setting preserves traditional v1 output. True selects defaults. An object sets `version:1`, optional `required` names, `frames` (default true), `max_frames` (1–128, default 64) and `gpu` (off, required or fallback-only). Unsupported required features and incomplete evidence return status `incomplete`. File exits are 0 for equality, 1 for a measured difference, 2 for incomplete, including interactive or partial replay.

```jsonl
{"version":1,"op":"inspect","images":true}
{"version":1,"op":"probe","points":[{"x":252.5,"y":265,"kind":"click"}]}
{"version":1,"op":"action","side":"both","selector":"save","method":"click","params":{}}
{"version":1,"op":"reset"}
{"version":1,"op":"run","images":true}
```

Explorers use only actions declared by every selected guest. Match selector, method and parameters exactly, including value class, current focus and visibility. Check `allowed`, `reason`, `synthetic` and `effect`. Only a recorded save is available as an explicit effect. Refused actions leave the session unchanged. The existing direct input and scripted steps remain trusted replay interfaces. They are separate from discovery permissions. A new guest opts into each extension using the defaultable `Guest` methods.

## Reading evidence

- `inspection` contains session and process identity, capabilities, logical time policy, idle criterion, truncation counters, findings, first differing delivery and hardware result. Load, reset and replay each start a new session. Within a stable session reads and probes preserve identity and capture.
- `a.nodes` and `b.nodes` use stable selectors and local IDs. The guest paints and registers from the same layout. Rectangles are logical [x, y, width, height]. The local rectangle plus transform gives the window rectangle. Follow layout_parent for composition, input_parent for actual registry ancestry and overlay_owner for popup ownership. Flat registrations have no input parent. Boundaries sample half a physical pixel on either side. Use the actual v1 spatial step to confirm delivery. Scroll rows use a list receiver and retain family and instance identity.
- `method=slot` steps take `{"selector":"value","operation":"isolate"}`, `{"selector":"value","operation":"bind","value":33}` or `{"selector":"value","operation":"reinsert"}`. Edits preserve a focused draft. Active gestures and modal edits are refused. `method=advance` subdivides dt_ms into ticks of params.tick_ms (default 16). Set fixture.motion to true to animate the synthetic save.
- `events` links raw phases to guest routing, transitions, ordered effects and frames. `framework_events` keeps separate kernel deliveries, including lifecycle cancellation. Candidate predictions may differ from actual threshold-crossing capture. `first` includes initial layout differences at seq 0. Read `inspection.first_delivery` for the first differing interaction even when a boundary already differed at load.
- `frames` starts with seq 0. A file bundle contains case.json, report.json and relative PNGs. Side hashes are FNV-1a of straight RGBA8. Each frame links the prior stable frame, first change, causing event and per-side clocks. A change at rest or missed transition can fail despite equal final pixels. A separate virtual cursor state accompanies each image. `images:true` still embeds only the current four v1 planes. Events are bounded at 512, probes at 4096 and stored PNGs at 96 MiB.
- Hardware mode submits the same URX scene to CPU and wgpu. `gpu_a`, `gpu_b`, `gpu_pair` and `cpu_gpu` separate hardware A/B differences from diagnostic cross-renderer deltas. Only within-renderer equality is required. Software or unknown adapters cannot satisfy hardware verification. `fallback-only` explicitly requests a fallback adapter to exercise the negative path. These captures are offscreen. Native presentation, browser execution and physical mobile devices need separate evidence.

## DevControl

The read-only RPC method `inspection` accepts params with optional version 1, window ID and op capabilities, inspect or probe. Probes take the same points array. The snapshot reports real dock leaves, chrome, edges, overlays, registrations, accessibility entries and ordered kernel history. A masked node has no exposed label. Text and IME contents are suppressed. A null consumed flag means that this layer cannot certify consumption. App-specific slots, semantic identity, paint order, exact clipping, effects and permissions require guest data. Missing fields are described in unavailable. No action is implied by a registration.
