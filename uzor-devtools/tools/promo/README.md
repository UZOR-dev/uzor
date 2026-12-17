# Scoring a captured window

Use a prepared transparent movie, a score and a new output directory. Offline scoring and rendering use local media. Only an explicit live directing session can target a running host. The [12-second console](console.json) shows the controls as motion graphics. The [30-second preset](orbit.json) leaves the centre available for a captured window. The [16-second performance](session.json) includes a sequencer, instruments, animated controls, local conversation and device scenes.

The [native Uzor Studio](../../../uzor-examples/src/studio/README.md) runs on the same performance score format. It records actions, renders the workspace as a movie and generates storyboard receipts without a browser. This directory also contains the JS desk and the more extensive JS effects and object catalogue.

## Local setup

Use Node.js 20 or later, the Uzor source tree, and FFmpeg with ffprobe, libx264, AAC and ebur128. Only image production requires the canvas dependency. The HTML file runs locally in a modern browser with Web Audio, canvas and Web Workers. An optional alpha WebM needs browser support for transparent video. The editor embeds the preview, so handle the document with the same care as the original recording.

From the Uzor checkout in PowerShell, install rasterization into a separate local folder. On workspace use the ignored Flint runtime. The lockfile and package file travel together.

```powershell
$p = (Resolve-Path uzor-devtools/tools/promo).Path
$work = (New-Item -ItemType Directory -Force ../runtime/promo/work).FullName
$deps = (New-Item -ItemType Directory -Force "$work/deps").FullName
Copy-Item -LiteralPath "$p/package.json","$p/package-lock.json" -Destination $deps
npm ci --prefix $deps --cache "$work/npm-cache" --ignore-scripts --no-fund --no-audit
$env:NODE_PATH = "$deps/node_modules"
$env:UZOR_PROMO_TOOLS = $p
node --test "$p/test.cjs"
node "$p/desk.cjs" "$p/console.json" "$work/console.html"
node "$p/render.cjs" --score "$p/console.json" --out "$work/console"
```

A build containing the local dispatcher also accepts `uzor-dev promo desk`, `uzor-dev promo render` and `uzor-dev promo control` with the same arguments as the corresponding scripts. The dispatcher reads the explicit absolute tools directory. No app needs to be running. Do not select an untrusted script directory.

## Editing and export

For a prepared 1920 × 1080 transparent master of exactly 900 frames at 30 fps, with a matching WebM preview, set `$mov` and `$webm` to the input paths. Omit the preview argument to edit the backing alone.

```powershell
node "$p/desk.cjs" "$p/orbit.json" "$work/desk.html" $webm
node "$p/render.cjs" --score "$p/orbit.json" --out "$work/still" --still 220
node "$p/render.cjs" --score "$p/orbit.json" --capture $mov --stems --out "$work/film"
```

Open the HTML, start playback and select a scene under the waveform. The arrow buttons step by one frame. Loop a scene, hide the window, drag a fader or knob, or audition one part with S. The note tab shows a pitch roll and semitone controls for the selected scene. The layer tab switches instruments, moves and scales them, and binds the first input. The rhythm tab can seek to a beat, pin it to the current frame and write quarter-beat volume keys. The green trace shows the selected automation curve. The worker keeps the current mix during synthesis and coalesces rapid edits. Use the saved JSON as the next `--score` or pass it to the desk builder. Solo, loop, cursor and preview visibility are listening state only.

The browser is an audition surface. WebM seeking, drop shadows, fonts and rasterization can vary. The offline render owns frame placement. It accepts a straight-alpha ARGB QuickTime Animation MOV from the window recorder with matching size, count, rate and packet timestamps. It composites the window at original scale over a shadow and animated background. It retains chapters and replaces any source audio with the selected music. All output directories must be new, with an existing parent. A failed encoder can leave partial files. Require a completed report for a film.

| Output | Contents |
| --- | --- |
| `score.json` | Editable input, including any pins and automation |
| `frame.png` | Backing at the zero-based frame for `--still`, which skips encoding |
| `mix.wav` | 48 kHz stereo PCM24 master |
| `drums.wav`, `bass.wav`, `chords.wav`, `lead.wav`, `fx.wav` | Optional floating-point stereo stems before channel faders, automation and master compression |
| `backdrop.mp4` | H.264 and AAC, without the window |
| `promo.mp4` | Composite when `--capture` is supplied |
| `report.json` | Exact requested score, cues, lengths, normalized meters, sample peak, maximum decoded true peak in dB and output list. Synth reports also contain notes, stem meters and compression. |

`--audio FILE` selects a finished local soundtrack in the renderer. It must decode to exactly the planned length after conversion to stereo at 48 kHz. This bypasses synthesis and mastering. Use spectral bindings and explicit tempo markers for imported music. Stem meters, compressor meters and `--stems` need a synthesized project. An imported file is kept separately from its score. The desk and control session currently audition synthesized music.

## Score format

Version 1 uses four beats per bar. Beats, frame indices, samples per channel, scenes and note indices start at zero. Choose even width and height from 64 to 3840 with at most 3840 × 2160 pixels, an integer frame rate between 1 and 60 dividing 48000, 1–64 bars and an integer tempo of 40–240 BPM. The film length is rounded once to the nearest whole frame with a maximum of 180 seconds. Set `seed` to a 32-bit unsigned integer and `transpose` to a semitone offset from −12 to +12.

- `anchors` is an optional ordered list of interior `{"beat":4,"frame":63}` pairs. Both coordinates are integers and strictly increase. Each segment has a constant tempo between 30 and 360 BPM. With pins the two end points are fixed to the film boundaries. Without pins the nominal BPM maps each beat directly to its absolute sample. Fractional note positions and echoes follow the same clock. A cue rounds to the nearest frame independently of the note's sample.
- `notes` overrides the generated lead. Each row is `[beat, MIDI, velocity, pan]` with MIDI 24–96, velocity 0–1 and optional pan −1 to +1. The other parts are generated from the arrangement. Use the tuning control for offsets in cents. The synth is oscillator and noise based.
- `mix` contains linear channel gains from 0 to 2. `rides` maps channel names to increasing arrays of `[beat, multiplier]` with values in 0–1. Levels interpolate linearly in samples between keys and hold outside. For example, `"rides":{"bass":[[0,1],[4,0.2],[6,1]]}` pulls bass down and restores it. A widget bound to `mix.bass` receives the automated gain divided by 2.
- `tone` controls FM, decay, drive, kick frequency in Hz, chord detune, echo, rhythmic ducking and fine tuning. `compressor` has threshold and makeup in dB, ratio, attack and release in milliseconds. One envelope links both channels before soft clipping. The `describe` response provides authoritative minimum, maximum and default values. These settings are shared between the editor and CLI.
- `cues` begins at beat 0. Each cue has an integer beat, four `#RRGGBB` colours for base, glow and two inks, up to 12 ordered layers, and optional `fade` in beats. A positive fade dissolves from the preceding scene. Zero cuts immediately.
- Each layer specifies `kind` from `coil`, `weave`, `lattice`, `meter`, `dial`, `fader`, `pads`. Centre coordinates `x,y` are fractions of the frame, `scale` multiplies its shorter dimension, `spin` is radians per second, `opacity` is 0–1, and `gain` multiplies signal inputs. Set `bind` to four names. The defaults are `low, mid, high, hit`. A `param` such as `compressor.threshold` replaces the first input with a normalized control. Pads default to sixteenth-note bar position.
- `signals` stores three filtered energy envelopes, positive energy change and full-band level in `low, mid, high, hit, level` order. `levels` stores five post-fader stereo RMS meters and reduction in `drums, bass, chords, lead, fx, reduction` order. These lanes are normalized for animation, with reduction at full scale at 12 dB. Use `reductionDb` for direct measurements. The meter graphic is a stylized interpolation of four controls.

## Agent control

`node control.cjs SCORE.json EXISTING_ROOT` reads one JSON request per line on stdin and returns one response per line on stdout. The caller chooses a fresh existing parent for the session. No request chooses a path or runs arbitrary code. Changes stay in memory until saved. Each successful mutation advances the revision once. A failed operation leaves the current score intact. Read the revision from each reply.

```jsonl
{"op":"describe"}
{"op":"get"}
{"op":"notes"}
{"op":"snap","beat":4}
{"op":"snap","frame":63}
{"op":"pin","revision":0,"beat":4,"frame":63}
{"op":"set","revision":1,"values":{"tone.fm":0.21,"compressor.ratio":3,"notes.0.1":71,"rides.bass":[[0,1],[4,0.4],[6,1]],"cues.1.layers.2.param":"mix.bass"}}
{"op":"inspect","frame":63}
{"op":"preview","frame":63,"frames":60,"solo":"bass"}
{"op":"save"}
```

This sequence uses `orbit.json`. The first partial note edit materializes the generated melody. Set `notes` to null to restore generation. A null pin frame removes a pin. Set a layer's `param` or a channel's ride to null to remove it. Replace a cue's layers array to add or remove instruments. A preview writes a stereo WAV excerpt, the project and up to six PNG backing frames with original indices. The range must fit and cannot exceed 12 seconds. The reply includes its sample boundaries and both meter streams. The output name includes the revision and the take. Reusing an existing directory fails closed.

## Perform inside the shot

Use the [catalogue](../../../uzor/js/performance.cjs), [action reducer](../../../uzor-framework/js/performance.cjs) and [object timeline](../../../uzor-framework/js/scenery.cjs) as the reference for supported names. The desk uses the same scene painters as the renderer. The score carries data only. Function patterns accept `every(n,offset)`, `euclid(hits,offset)` and `mask(...)` with sixteen silence, normal or accent symbols (`.`, `x`, `X`).

```powershell
node "$p/desk.cjs" "$p/session.json" "$work/performance.html"
node "$p/render.cjs" --score "$p/session.json" --stems --out "$work/performance"
node "$p/control.cjs" "$p/session.json" $work
```

In the line protocol, use `surface` to discover the current targets and their rectangles. Send `perform` to write a batch of beat keys, `arrange` to replace the object list, `press` to operate an exposed target, or `swipe` for gestures in a device scene. Use the revision in the latest successful reply. For example, start a fresh session with the preceding command and send these lines in order.

```jsonl
{"op":"arrange","revision":0,"objects":[{"id":"chat","kind":"chat","title":"Studio","pos":[0.24,0.5,0.8]},{"id":"strip","kind":"mixer","pos":[0.78,0.5,0.9]}]}
{"op":"perform","revision":1,"events":[{"beat":0,"action":"view","value":"empty"},{"beat":0,"action":"background","value":"tape"},{"beat":0.5,"action":"receive","key":"chat","value":"Ready?"},{"beat":2,"action":"pattern","key":"hat","value":"euclid(9,2)"}]}
{"op":"surface","frame":20}
{"op":"press","frame":20,"revision":2,"id":"object.chat.send","value":"On four.","cursor":true}
{"op":"preview","frame":0,"frames":60}
{"op":"save"}
```

An object has an ID, kind, optional active interval in beats and a centre and scale in `pos`. A `place` cue changes its transform. A panel's `crop` is a normalized source rectangle `[left,top,width,height]`. Multiple panels may sample the same frame. The performance renderer decodes a matching `--capture` before drawing the scene, so device chrome, panels and foreground objects can cover the video. This path produces a single `promo.mp4` when a capture is supplied. Interactive performance scores require synthesized audio. Use a standard score for the imported audio path.

The performance desk includes local posts, messages, playback displays, timers, mixer and timeline objects. `send`, `publish`, `heart` and `share` are timeline actions with no external delivery. A visible player or timeline can reposition the editor. A `pointer` key moves the presentation cursor. Keeping only the key means project playback never reissues a live click.

### Optional live direction

Use `uzor-dev promo control SCORE EXISTING_ROOT --live APP PID WINDOW` to bind a single authorized development host and window at launch. This path needs the native CLI, the trusted tools path and a performance score with `surface.window` visible. Request `{"op":"live","revision":0,"frame":0,"action":"observe"}` first. Choose a unique widget ID from the returned map. For a live `move`, `click` or `scroll`, supply that `id`, the observed layout revision in `layout` and the current score revision. Scrolling needs `dy`. Include `cursor:true` to keep a projected pointer key. A live click or scroll acts on the running host. Each request checks visibility and the layout again. Neither saving nor exporting grants a second live action.

## Native integration

The same [instruments](../../../uzor-anim-js/js/instruments.js) are available through `uzor_anim_js::INSTRUMENTS_JS`. Load once into a JS animation host and call the named animation at absolute seconds. The eight `AnimParams.args` values are the four normalized inputs, two packed 24-bit inks, opacity and angle in radians.

Use `uzor::ui::widgets::universal::frame_view::device::Simulator` on a native surface. Pass its clipped viewport to the content painter or use `Layout::draw_rgba` for a fixed frame. `Layout::pixel` maps a content hit back to source coordinates and rejects letterbox bars. The framework's `DeviceSlot` binds it to a kit paint slot. See [the native rendering test](../../../uzor-anim-js/tests/native_quickjs.rs) for phone and desktop instances. These shells are independent of the MOV compositor.
