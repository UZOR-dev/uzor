# Boring · Responsive Matrix and Performance Diff

Run one [parity v1](../../../../uzor-framework/parity/GUEST_V1.md) case with a Cartesian
product of display settings. Each variant gets its own trusted synthetic guest process.
Read the saved observations again to catch a regression shared by both implementations.

## Native worker

Use the approved Flint runner from the captain root. Check the printed checkout and C drive
target before running the build. The Rust binary is auto-discovered by Cargo.

~~~powershell
python -B cicd/cargo.py --dry-run --task inspect-matrix uzor dev -- build -p uzor-devtools --bin uzor-inspect-matrix
python -B cicd/cargo.py --task inspect-matrix uzor dev -- build -p uzor-devtools --bin uzor-inspect-matrix
~~~

After materialization in the worker binstore, use new output directories for each command.

~~~powershell
$mx = './bin\uzor-inspect-matrix-dev.exe'
$guest = './bin\uzor-parity.exe'
$cases = './uzor-framework\parity\cases'
$r = './runtime\inspect-matrix'
& $mx run --guest $guest --case "$cases\dialog_reload.json" --out "$r\base" --viewport 320x480,480x360 --dpr 1,1.25,2 --theme light,dark
& $mx run --guest $guest --case "$cases\dialog_reload.json" --out "$r\retest" --baseline "$r\base" --viewport 480x360,320x480 --dpi 192,120,96 --theme dark,light
& $mx diff --baseline "$r\base" --candidate "$r\retest" --out "$r\delta"
& $mx run --guest $guest --case "$cases\dialog_shifted_hit.json" --out "$r\shift"
& $mx run --guest $guest --case "$cases\dialog_equal.json" --out "$r\language" --locale en,fr
~~~

- `run` launches only the explicit executable with exactly one argument, `--stdio`.
  It uses pipes, a private working directory per variant, a cleared environment with local
  profile and scratch paths and CREATE_NO_WINDOW on Windows. The local guest must implement
  the v1 contract, including an enabled virtual cursor before input, isolated synthetic data,
  simulated effects and no desktop or network interaction. The CLI never injects pointer
  events itself. Only `load` and `step` are sent. An explicitly disabled cursor aborts
  the run. The older v1 protocol has no independent cursor-enable RPC or sandbox.
  Choose a trusted adapter. Files retain the supplied case verbatim except for requested
  settings and JSON formatting. Use synthetic text only.
- `diff` opens two saved matrix directories or two individual variant directories from this
  tool. It starts no executable and requires the recorded checkpoint evidence. Variants match
  by logical size, DPR, locale and theme, independent of list order. Keep the same scenario
  ID, fixture, seed, clock and steps when switching builds. The a/b implementation descriptors
  may change. Missing combinations and incompatible recipes are incomplete.
- List items are comma-separated. Viewport units are logical points. `--dpi` maps to DPR
  using a 96 DPI basis. Use either scale flag. Inherited axes keep the case values.
  Locale and theme tags allow letters, digits, hyphens and underscores. Duplicate combinations,
  including case-insensitive collisions, are rejected.
- The limit is 64 variants, 512 guest transitions, 4 MiB per case and 1 GiB of PNGs per
  matrix. v1 physical dimensions are at most 4096 on each axis and 8,388,608 pixels per plane.
  `--timeout-ms` defaults to 90000 per request, including the first load. Each variant starts
  at its own case clock. Limit oversized jobs by splitting the requested axes.

## Results and coverage

`summary.txt` and stdout show one line per variant. Use `--json` for JSON stdout.
`matrix.json` contains the overall status, counts, first finding, variant index and links
to details. Exit codes are 0 for equality in the measured scope, 1 for an observed
difference or an exceeded budget and 2 for incomplete required evidence or invalid input.
Missing required evidence takes precedence. A measured finding survives in `first` even
if the verdict is incomplete. Independent clocks across variants have no shared order.
The matrix selects the first variant with a finding in report order.

Each run directory contains the following files.

| File | Meaning |
| --- | --- |
| `<id>/case.json` | Exactly the v1 inputs sent to load |
| `<id>/report.json` | v1 report for Boring, preserving the pair verdict separately from a saved-reference comparison. Original guest status and first assertion are in `matrix.guest_status` and `matrix.guest_first` |
| `<id>/detail.json` | Conditions, clipped target examples, machine finding, checkpoint links, guest identity, timing and optional saved-run comparison |
| `<id>/{a,b,hits,pixels}.png` | Final straight RGBA8 guest planes. Earlier checkpoints use a zero-padded ordinal prefix such as `0000-a.png` |

A diff directory contains the index, summary and per-variant detail. The input archives
retain their original files. Read the candidate and baseline paths in the detail when resolving
frame names. The executable path, size and FNV-1a byte fingerprint identify the selected file
for review. The fingerprint is diagnostic. Guest variant declarations and renderer evidence
remain separate.

Read `report.frames` from load at sequence zero to the end of each step. Each checkpoint
has relative PNG names, observations, Boring's `hit_summary` and `render`, guest clocks and measured
request wall time. Every dispatched transition is in `events`. A click can deliver
move, down and up before a single paint. `detail.checkpoints` links the last earlier
frame and the first actual frame at or after the finding. There is no inferred image
between two paints. An initial hit mismatch precedes a later assertion on the same target.

The tool compares routes, interactions, semantic bounds, state and ordered effects.
Local widget handles are excluded. It validates all four PNGs and compares decoded RGBA
including alpha with zero tolerance. In a saved run comparison each plane is compared
against its own reference. Shared clipping is reported per named target in
`layout.a` and `layout.b` with the first observed bounds and clipped bounds.
These samples describe geometry. An intentional clip can be correct.

A requested physical raster and scale need matching dimensions, actual PNGs and the
guest renderer's DPR. This checks the offscreen raster only. Theme and locale require
independent values from both sides at load under `environment` or `state`.
An echoed case value does not verify application. Unconfirmed inherited settings remain
listed as unverified. Explicit unconfirmed settings and contradictory observations are
incomplete. The bundled neutral adapter echoes en and rejects other locales, so the
language example exits 2.

## Performance

`wall_ms` is host elapsed time for a variant including process startup and capture work.
`request_wall_ms` measures stdio round trips including image encoding and transfer.
`clocks` and `t_ms` are guest simulation timestamps. None of these populate guest
frame time, utilization or resource counters.

The collector reads numeric values under `metrics`, `performance` or `render_info`
on the report or either side. It also accepts side keys inside these objects. The
canonical names are `frame_ms`, `redraws`, `cpu_pct`, `gpu_pct`, `cpu_ms`,
`gpu_ms`, `texture_count` and `texture_bytes`. See [perf.rs](perf.rs) for accepted
unit-specific aliases. The raw source path is preserved. Scopes are paired separately.
Deltas are candidate minus baseline. A percentage load delta is in percentage points.
Relative change is null for zero baselines. Missing samples are unavailable.

Checkpoint measurements are diagnostic. Final measurements are also diagnostic unless
a saved comparison supplies `--max-increase frame_ms=2,redraws=1`. A larger increase
fails. Missing paired samples for a required metric give incomplete. The neutral v1
adapter exposes no such counters.
