# HUS replay and isolated application inspection

HUS runs a supplied recipe and presents an application inside the Human shell.
Boring owns editing and inspection workflows. A product adapter owns the
application, synthetic fixture, allowed operations, process and inert effects.
HUS never takes an executable or a connection address from a recipe.

## Run one v1 recipe

Use the materialized worker binaries. The following PowerShell commands start
in the Flint root. Use a fresh output directory for each command.

```powershell
$run = './bin'
$src = './uzor-examples\src\human'
$out = 'runtime\hus\inspection'
& "$run\uzor-hus-parity-dev.exe" --case dialog_equal --out "$out\control"
& "$run\uzor-hus-parity-dev.exe" --case dialog_shifted_hit --out "$out\shift"
python -B "$src\parity\examples\replay.py" gui "$out\python-gui"
python -B "$src\parity\examples\replay.py" terminal "$out\python-terminal"
```

The Boring call is `uzor-hus-parity --case FILE.json --out NEW_DIR`. Add
`--connect PORT` to use an operator-selected IPv4 loopback adapter. The
default guest is the Framework lab. The library entry with feature
`hus-parity` is `human_parity::replay(mount, Source::Embedded(case), dir)`.
The CLI returns 0 for equality within the observed scope, 1 for a measured
difference and 2 for incomplete data. Read `report.json` for every verdict.
An unreadable input cannot yield `case.json`. A filesystem or usage error can
prevent the export itself.

Use [Framework v1](../../../uzor-framework/parity/GUEST_V1.md) for all guest
commands, steps, assertions and selector mappings. Use either `steps` or
`recording` plus `selectors` in one JSON. The original case stays in
`case.json`. The v1 guest gets the content viewport in logical points. Add
these optional device settings to a case with a matching outer viewport.

```json
{
  "viewport": {"width":420,"height":520,"dpr":1.25},
  "device": {
    "kind":"phone","runtime":"simulation","orientation":"portrait",
    "safe_area":{"top":20,"right":8,"bottom":30,"left":12},
    "keyboard":{"visible":true,"height":180},
    "focused":true,"input_source":"uzor-dev"
  }
}
```

Desktop, browser, phone and tablet are simulated profiles. The keyboard covers
the bottom inset. Here `content_rect` is [12,20,400,320] and the physical
planes measure 500×400. Spatial steps are content-local. v1 starts focused.
Use a blur step at zero elapsed time for an immediate focus loss. Unsupported
runtime or input requests yield incomplete evidence. No physical device,
browser engine, IME or touch dispatch is claimed by this path.

### Evidence

The export adds `hus` and `frames` to a v1 report. `hus` includes host,
process, scoped window and session IDs, viewport, DPR, profile, focus, input
source, available planes and unsupported capabilities. A changed recipe or
reconnection creates a fresh session. The underlying Framework window
number alone is local to one runtime.

- `first` retains the v1 assertion or interaction. `hus.earliest` also
  considers the measured load and checkpoint differences. At load the
  step is `__load__` and sequence is zero.
- Each checkpoint holds `step_id`, `seq`, `t_ms`, focus, session, and guest
  identity when supplied. `a` and `b` refer to relative, original-resolution
  PNGs. Direct terminal rows use `cells_a` and `cells_b`.
- Nonzero `hits_changed` requires a corresponding `hits` PNG, the measured
  `hit_summary.changed`, `sampled` and first `examples[0]` for that exact
  checkpoint. A missing map remains unavailable. Terminal cells and GUI
  pixels never imply a hit plane.
- Load and step ends are captured. A click can deliver several events. The
  report can therefore contain more events than images. No intermediate
  frame is reconstructed. Direct live replay or seek only observes returned
  checkpoints. Use the directory export for a full step-by-step timeline.
- Input files are limited to 1 MiB, step and event counts to 512 per case,
  dimensions to 8192 per axis and 8,388,608 pixels per plane. The frame
  payload budget is 128 MiB. The v1 wire line limit is 64 MiB.

### Live pair and independent examples

Omit `--out` and supply `--dev --headless` for DevControl. Select an
instance with `uzor-dev --app uzor-hus-parity --pid PID`. Before any input
send `cursor visible=true` and check `enabled`. Read `hus-controls` and
`hus-report hus=true`. `images=true` adds supplied PNGs. A default read
preserves the original report. Use `app-command` with a `cmd` object.

```json
{"id":"hus-load","case":{"version":1,"id":"replace-with-a-complete-case"}}
```

Replace the inner object with the complete case. Other IDs include `step`,
`reset`, `replay`, `reload`, `align`, `first`, `step/0`, `link` and
`next-delta` with `dt_ms`. Reload stages a new connection and seeks the
last accepted step. Check for an error before treating retained evidence
as a live connection. Align applies the selected scale to both previews.
The initial external load waits for the first response before opening the
viewer, with progress on stderr and a 60 s read timeout. Later synchronous
v1 operations use 3 s socket timeouts. Adapters should warm up before
accepting a reload. HUS does not advance the case while waiting.

The [GUI case](parity/examples/gui.json) uses a withdrawn Python Tk window,
a Matplotlib Button and a TkAgg RGBA canvas. The [terminal case](parity/examples/terminal.json)
uses a key-driven screen buffer. Both run outside the HUS process. A
synthetic Start triggers exactly one in-memory receipt. Side B misses
Working at 20 ms, then both show Finished at 70 ms. Expect exit 1 and
`first.step_id=pulse`. Add `--clean` for an equal run with exit 0.
`example.json` carries the expected result, coverage and exact rerun line.
No OS input, terminal emulator, desktop capture or hit maps are involved.

## Batch verification on a live viewer PID

The same `uzor-hus-parity` Dev application supports the mutating
`app-command` ID `hus-run-case`. Use the already running viewer, its
launch-time `--case` list and the same optional `--connect` adapter.
The [Python client](parity/examples/batch.py) uses the normal Dev CLI.
Check the returned cursor state before any case. The client never invokes
a guest or reads saved results as a fallback.

```python
from batch import pid_client, run_case, verified_report

dev = pid_client(dev_exe, viewer.pid)
if not dev("cursor", "visible=true")["enabled"]:
    raise RuntimeError("Enable the Dev cursor first")
batch = run_case(dev, index, expected["case_id"], pid=viewer.pid, save=save_response)
report, planes, linked = verified_report(batch, expected, gpu_entries)
```

The response callback saves the batch before verification. Use
`compare_hus_case(dev, pid, index, pair, gpu_entries, compare, save_response)`
to reuse an existing v1 comparison function. A pair contains the expected
report and PNG dictionary. Pass `None` for GPU entries when unavailable.

A single ordinary case uses the following Dev payload.

```json
{"method":"app-command","params":{"cmd":{"id":"hus-run-case","index":0,"case_id":"dialog_reload","images":true}}}
```

- The zero-based index must match the source ID. Omit the index to select a
  unique ID. A changed input under the same ID requires a fresh mount.
  An unchanged active source reuses the live guest. Both execute a real reset.
  Unknown or ambiguous sources, active gestures and disallowed parameters
  are rejected before replacing the selected session.
- The response identifies the PID, viewer window and session. `checkpoints`
  starts at position zero and follows every step. Each point includes
  `case_id`, `position`, `step_id`, `seq`, `t_ms`, `frame_ids`, `backend`,
  `missing`, `first`, `hits_changed`, `pixels_changed` and v1 `status`.
  Compare both CPU IDs to the corresponding external evidence. Intermediate
  loopback requests omit PNGs. The guest still computes the report and IDs.
- `final` is the stepped v1 report with all four PNGs, using the same encoder
  as `hus-report images=true`. A separate `replay` runs on the live guest.
  The viewer compares the full reports and all four planes. Up to 16 MiB
  of raw image data are compared byte for byte before duplicate encoding.
  Larger frames are compared as encoded PNGs. The live viewer remains at
  the replay result. The original stepped report survives a replay mismatch.
- Check `complete`, `missing`, `pending`, `replay.checked` and
  `replay.matched`. An observed A/B defect can be reproducible and complete.
  `first_failure` preserves a transient divergence even when the final
  comparison passes. Each mount retains its original load incident with
  `phase="load"`, `position=0`, `first` and both original `frame_ids`.
  Reusing the mount keeps that incident across input, reset and replay.
  Prior manual actions and earlier step failures cannot seed a new run.
  A fresh mount starts its own observation history. Checkpoint zero always
  describes the actual reset, which can have a clean `first` even after a
  failed load. Execution errors carry a phase and position. Save
  `replay.mismatch` before deciding whether to recollect evidence.
- The Framework host-call timeout is 10 seconds. Long runs yield at operation
  boundaries after 6 seconds on loopback or 7.6 seconds in the local lab.
  Set `slice_ms` to 1 through 6000 for a shorter interval. A yielded reply
  has `pending=true`, `complete=false` and a single-use continuation.
  Resume on the same PID with `{"id":"hus-run-case","case_id":NAME,"continuation":TOKEN}`.
  Add `cancel:true` to stop. Other app commands cannot mutate a pending run.
  Manual input interrupts it. `hus-run-status` returns the last summary,
  including a pending token, without copying final images. After a timeout,
  verify the session before acting. An individual slow operation can still
  exceed a deadline.
- The command limits compact checkpoints to 8 MiB and the compact response
  to 64 MiB. The CLI may pretty-print more bytes. A batch requires URX CPU
  IDs, all four final guest planes and complete observations. Ordinary
  `hus-report` and directory export still support cell-only and GUI-only guests.

On this revision build both the guest viewer and the Dev transport with
`serde_json/float_roundtrip` to preserve decimal values across the extra
JSON hops. For HUS use `--features hus-parity,serde_json/float_roundtrip`.
Keep each measured worker binary under its own revision-specific binstore
root. Record the full source ID and SHA-256 before sharing the path.

## Regular Human launcher

The Windows `isolated/Cargo.toml` assembly uses the Human page without any
product dependencies. `native.rs` uses the same native port before optional
HQ initialization. Run the synthetic proof from the Flint root.

```powershell
python -B "$src\isolated\neutral.py" --pin "$out\lab-pin.json" --out "$out\human-proof"
```

The example checks the SHA-256 of the fixed materialized Framework lab,
starts only its own synthetic process and bridges v1 stdio on loopback.
It exercises the regular launcher slot, using neutral settings as the actual
guest. The slot label does not identify a build. The host can also open a
slot directly with `uzor-human --dev --headless --app SLOT` in the isolated
assembly, or `UZOR_HUS_APP` in the optional HQ assembly.

The operator supplies `UZOR_HUS_PORT` and `UZOR_HUS_GUEST` separately.
The latter is an inline JSON object with the following shape. Replace
`case` with the complete synthetic v1 case and use verified identity values.

```json
{
  "slot":"mirage", "side":"b",
  "identity":{
    "kind":"native", "product":"neutral-settings", "renderer":"urx-cpu",
    "revision":"source revision", "dirty_fingerprint":"clean",
    "build_id":"materialized build digest"
  },
  "case":{"version":1,"viewport":{"width":400,"height":320,"dpr":1}}
}
```

1. The host sends `{"op":"hello","version":1,"images":false,"input_source":"uzor-dev","effects_mode":"record-only"}`.
   Every response must echo `version:1`, the exact `identity`, a positive
   `process_id`, `ready:true`, `synthetic:true`, `input_source:"uzor-dev"`
   and `effects_mode:"record-only"`. Report capabilities on hello.
2. The host waits on a worker thread for the handshake and first frame.
   It sends `load` with the actual Human client size and the selected DPR.
   Data operations request `images:true`. Return the v1 report, including
   clocks, window, events, frame IDs, renderer, bounds and the selected PNG.
   An absent or different process, renderer, build, size or required
   observation invalidates the mount. Idle heartbeats repeat hello every
   two seconds. Cold socket reads allow 60 s and later reads 3 s.
3. Enable the synthetic cursor on the PID-scoped `uzor-human` Dev endpoint.
   Read `hs-guest` until `peer.ready` with `pending=0`. Stop on `failed`.
   Use `items[].rect` for the Human pointer and `guest_rect` for clipped
   guest coordinates. Send moved, down and up separately. Inspect
   `peer.frame.observation` for delivery, focus, capture and recorded effects.
   The native keyboard bridge supports digits, Enter, Escape, Tab and
   Backspace. A press begun before readiness is ignored until release.
4. Send `app-command` with
   `{"id":"hs/guest-control","revision":N,"action":"advance","dt_ms":37}`.
   Get the revision from `state`. Other actions are `blur`, `focus`, `step`,
   `replay`, `reset` and `reconnect`. On an active native desktop use
   `{"id":"hs/guest-control","revision":N,"action":"resize","width":640,"height":440}`
   to change the virtual window. Resize and reconnect start fresh mounts.
   Await the published frame before the next control. No wall-time advancement
   is inferred. A full input queue invalidates the session.
5. The badge shows shortened identifiers. `hs-guest` and `hs-vision` expose
   the full identity. F9 starts or stops a take. F10 saves a snapshot.
   A native F9 or F10 PNG with a guest receives a sibling `*.guest.json`.
   `hs-take` exposes the exact per-image attachment and any write error.
   The underlying Boring `take.json` is unchanged. Set `UZOR_BORING_OUT`
   to an isolated results directory before recording.

Pin checks depend on truthful local adapter metadata. They do not attest a
third-party process or infer a new source revision from the filesystem.
Never attach a live product, real profile, credential store or effect sink.
Without an adapter there is no generic native app control, live layout,
recipient, precise input delivery or deterministic replay. Existing v1
recordings can drive a compatible adapter. Previously captured report/PNG
or cell bundles remain valid offline inspection inputs only.

### Prototype and retention boundaries

`UZOR_HUS_PROTOTYPE=mirage` explicitly selects the offline prototype beside
the executable. It cannot coexist with a native selection. A native failure
never resolves to HTML. Browser prototype selection uses `?prototype=oasis`
for this slot. A document surface cannot prove native inner target IDs.
Use only trusted synthetic fixtures.

The native offline preview allows one outstanding CapturePreview, one
published frame and a single waiting capture. It releases temporary decode
handles and draws independent 96×96 tiles. Changed tile bytes count against
a 96 MiB lifetime budget per process across mounts. Exhaustion stops new
presentation. `peer` reports retained frames, tile count, pending work and
presented bytes. Parking drops the local surfaces. The renderer owns the
global image registry, so these limits cannot bound overall private bytes,
driver allocations or browser subprocess memory.

## Rebuild on the Flint worker

The stable task is `hus`. Run each line through the Flint runner from the
captain root with `--dry-run` before using it. Keep the two narrow test
configurations separate. The parity feature enables the Framework inspector,
which intercepts F12 in a combined build. Each worker build uses four jobs
and zero debug info. Materialize the chosen binaries in the worker binstore
and verify their hashes before execution.

```powershell
python -B cicd/cargo.py --checkout ./ uzor test -- test --offline -p uzor-examples --lib --features human -- human::tests --test-threads=1
python -B cicd/cargo.py --checkout ./ uzor test -- test --offline -p uzor-examples --lib --features hus-parity -- human_parity::tests --test-threads=1
python -B cicd/cargo.py --task hus uzor dev -- build --offline -p uzor-examples --features hus-parity --bin uzor-hus-parity
python -B cicd/cargo.py --task hus uzor dev -- build --offline --manifest-path uzor-examples/src/human/isolated/Cargo.toml --bin uzor-human
```

The neutral demo also uses the materialized `uzor-dev` and `uzor-parity`
tools. Match the host adapter's pin to the independently verified lab build
before launch. The worker delivery index and verification logs live under
`runtime/hus/inspection` outside Git.
