# Changelog

Library releases share one version. The bundled font assets keep their own version.

## 1.5.60

- Reuse the published `uzor-fonts` 1.5.59 assets. Source builds use the matching Git files.

- Add the `uzor-simulation` crate with fixed-step worlds, procedural geometry and terrain.
- Include HUS replay, Boring, Studio, 3D assembly examples and the two inspection tools.
  The Oasis Art example reads its optional artwork from an external directory.
- Let hosts opt into continuous key events for simulations with `Spec::continuous_key`.
- Embed Framework overlays into an existing input coordinator with `EmbeddedOverlays`.
  Interactive toasts can capture input, dismiss on Escape and report validated clicks.
  Ordinary notifications remain transparent to input.
- Preserve the pressed widget across relayout, release and capture. Use
  `InputCoordinator::with_clip` for nested scroll viewports while retaining full layout bounds.
  Complete `PointerState` literals now need `pressed_at` and `released_at` or a default tail.
- Use URX for native presentation, offscreen PNGs and CPU fallback. The render hub exposes
  its own surface and wgpu types. Legacy comparison backends require explicit features.
  Screenshot consumers should check the outcome before saving a failed request.
- Enable `web-urx` and select `WebOptions::urx_cpu()` for browser rendering. CPU frame
  timing supports WebAssembly and an idle host reacts to device scale changes.
- Add paired v1 replay, inspection and delivery evidence under the optional `parity`
  feature. Guests can opt into spatial right-button clicks and separate down and up events.

## 1.5.59

- Finish the hybrid layout in `uzor_typography::hybrid`, the engine for a document of freely placed objects:
  - `text`: text flows around what is in its way — a cut-out by its own alpha, a shape by its path, anything else
    by its frame (`TextContent::wrap`, `exclude` and `contour`), with a clearance all round — and goes on from one
    frame into another (`next`) without losing a line. A paragraph leaves no orphan at the foot of a frame nor
    widow at the top of the next where it can, and hyphenation follows the text's language. `{style}` at the start
    of a line and `<style>` around a stretch lay a named style (`Project::styles`) over the frame's own.
  - `masters`: what pages and spreads start from, under their own objects.
  - `adjust`: temperature, tint, saturation, contrast, levels and a curve over an image's pixels, and the blend
    modes a texture is laid in. `texture`: the grain of paper, a halftone screen or an image of the project over an
    object or a page.
  - `segment`: the subject cut out by a colour, a wand, a mask of the project or a model that runs outside the
    crate (`External`: an image reaches it only as a PNG on its standard input), then shrunk, feathered, thresholded
    and defringed.
  - `patch`: changes in JSON (`Change`), each with the change that takes it back (`Edit`), an undo and redo
    (`History`) and the difference between two states of a document (`diff`). `versions`: every state a document
    is kept in. `presets`: `collage`, `book-spread`, `poster` and `photo-card`, and a project's own.
  - `analyse`, `plan` and `review`: what a reference picture holds (its palette, where it is busy, where the eye is
    drawn, where the light comes from), a plan made from it that can be written and changed by hand before anything
    is built, and a review of a proof against the reference that says what is far off and, where it is a matter of
    where things stand, gives the changes.
  - `sheet_jpeg`, and `pdf_x`: a PDF/X-4 file with its output intent in the catalogue (sRGB, or the ICC file given).
  - The command line: `preset`, `import`, `cut`, `crop`, `segment`, `patch`, `diff`, `analyse`, `plan`, `review`
    and `version`.
- `uzor-export`: `render_to_rgba`, `render_to_jpeg`, and `PdfX` with `OutputIntent` on the PDF builder.
- `uzor-text`: `hyphenation_points` is public, for a caller that flows text itself.
- Fix `hybrid::MM`: it was the inverse, so a length made with `mm` was eight times too small (an A4 page of the
  presets came out 74 × 105 pt).
- Fix the hybrid command line: `version <project-dir> --save --note "<text>"` was refused with `--save needs a
  value`. `--save "<text>"` works there too, as in a render.

## 1.5.58

- Add `uzor_typography::hybrid`: an editable document of freely placed objects — images, text frames,
  vector shapes and groups — kept as JSON. Pages and spreads, transforms, opacity, masks on images and a
  reference layer; assets with SHA-256 checksums, derived cut-outs and crops, and a policy on each
  original saying what may be made of it (the original's file is never rewritten). One painter draws a
  sheet onto any `RenderContext`, so `sheet_png` and `pdf` show the same thing. `preflight::check`
  reports text that does not fit, missing assets, images below the target resolution and a full-page
  image on a page without bleed. `uzor-typography hybrid <project-dir> --out <dir>` renders it.
- Sort the engine era's widgets by what they belong to. The universal ones (bubble, shimmer_text, dialog,
  select, terminal, frame_view, image_viewer, mobile) live under `ui::widgets::universal/`; the hatchery skins
  (dash, tray, critter, ring_mark, session_pill, chat_thread, composer) under `ui::widgets::domains/hatchery/`,
  with `mlch` and `mirage` empty until a skin of theirs is found. Every old path still resolves.
- Move rich inline text (`Span`, `inline_spans`, `linkify`, `span_link`, `Link`) and the rounded-rect path into
  the DOM core as `ui::dom::spans` and `ui::dom::shapes`; the old names are re-exported.
- Give `uzor-anim-js` a neutral example (`orbit.js`, `ORBIT_JS`); `hexstar.js` stays published as `HEXSTAR_JS`
  from `js/domains/hatchery/`. The hatchery demos, the observe monitor and the texture strips moved into
  `uzor-examples/src/domains/hatchery/`; `uzor-framework` lost the `monitor` feature that gated that example.
- Read a multi-colour SVG as a tree in `draw_svg_multicolor`: paint is inherited down the tree, a transform on any
  element moves that element, gradients are read in units of the shape's box or of the user space (linear and radial,
  with `stop-opacity`, `gradientTransform` and a `href` to take from), `fill-rule`, opacity and style sheets are
  honoured, and the basic shapes keep their own paint. `draw_svg_multicolor_reported` returns what could not be drawn
  as authored instead of drawing it wrong in silence.
- Clip a lone whole circle (`begin_path` + `arc` + `clip`) as the circle it is on the URX backend. It was clipped
  to the square around it, and whatever was drawn under it — a round plate, an avatar, a coin — came out square.
- Size native tray flyouts, CPU snapshots and Windows thumbnails from the current tray model, and keep
  the combined card compact when a section is empty instead of reserving a fixed blank area.

## 1.5.57

- Add separate standard close and `FloatingControls::tray` control bundles. The tray button emits
  `WindowIntent::HideToTrayRequested`; the standard button honours `ClosePolicy::AskApp` instead of
  bypassing it and destroying the last native window.
- Add `ProviderUsage` to tray/dashboard models: a provider glyph and its 5h/week rings share one
  compact row. An unknown window stays a dash rather than becoming a zero reading. Existing
  individual `Meter` rows remain supported.

## 1.5.56

- Tray hover and context-menu overlays explicitly drop Windows caption/min/max/close styles and
  taskbar entry; winit's Aero-Snap style bits no longer surface as non-functional window controls.

## 1.5.55

- Replace the tray-action prototype with `NativeOptions::tray_menu`: applications declare
  `TrayMenuSpec` / `TrayMenuEntry` rows and stable ids, while the native host draws and hit-tests
  the existing styled context-menu composite and returns picks through `HostEvent::Tray`.
- Open/Close labels can follow actual window visibility. Activation requires a left-button release;
  hover and taskbar widgets stay independent and contain no menu actions.

## 1.5.54

- Add a compact actions-only `TrayWidget::Menu` and `TrayWidgetHandle::show_context()`, so
  right-click actions no longer alter the hover/task widget.
- Window icons still arrive before first show; Hatchery keeps its own window chrome.

## 1.5.53

- Native tray flyouts can carry styled action buttons. A click returns the action id through the
  existing tray event path, and an opt-in right-click flyout lets shells replace the OS menu.
- `WindowSpec.icon` applies the application icon before the first show, including the Windows
  taskbar button.

## 1.5.52

- Release the whole workspace as one wave and require internal `1.5.52` packages, so Cargo cannot
  mix a newer core with older framework/render packages. No API change in this release-engineering
  commit.

## 1.5.41

### Plot math (`uzor-plot`)

- New crate: nice-step ticks, label precision and culling; a value axis
  (linear, log, percent, indexed) with auto-range, zoom and pan; a slot
  viewport with kinetic panning; a calendar-aware time scale; and a
  crosshair model with magnet snapping. No rendering, no DOM; optional
  `serde`. Not in `default-members`; nothing in the workspace depends on
  it yet, so HQ is unchanged.
- Degenerate input (zero or sub-pixel lengths, `NaN`, infinite or swapped
  limits, a zero step, huge spans, extreme calendar values) does not panic.
  Tick grids that would need more than 10 000 steps return no ticks
  (`MAX_TICKS`). Overscan is dropped on an axis shorter than 1 px
  (`MIN_AXIS_PX`). `format_fixed` caps decimals at 64. Calendar conversion
  is closed-form and saturates to a documented year window; `generate_ticks`
  bounds walked ranges and viewport size.
- Tests, including a public-API sweep over extreme inputs; examples
  `axis_ticks`, `value_axis`, `time_axis`. Builds for `wasm32-unknown-unknown`.

## 1.5.40

### DOM toolbar (`uzor`, `uzor-framework`)

- `domkit::toolbar(id, items, vertical)` builds a row or a column of `ToolItem`s:
  icon/label buttons (`.on`, `.dis`), split buttons with a flyout chevron,
  separators, and a fill that pins an end group to the far edge. Hits are
  `{id}:{key}` and `{id}:{key}:menu`, read back by `picked_tool`; `flyout_at`
  places a menu beside the tool.
- The look is the opt-in `TOOLBAR_CSS`, appended with `sheet_with(TOOLBAR_CSS)`.
  It is not part of `KIT_CSS`, so apps without a toolbar do not carry it.
- Tests in `uzor` and `uzor-framework`; example `dom_toolbar`.

### Chart and trading-tool icons (`uzor`)

- `icons::chart`: bar types, drawing tools, harmonic / Elliott / SMC / order-flow
  patterns, scanners, tool families and order-flow panel slots, with `ALL` for
  galleries. 15 app/panel icons land in `icons::ui` (bot, gauge, history, mail,
  pin, screener, settings variants, video states), plus `ICON_SETTINGS_FILLED`,
  `ICON_SETTINGS_FEATHER` and `ICON_AGENT_CHAT`.
- 27 drawing-tool marks that already lived in `icons::ui` (Fibonacci, Gann,
  channels, curves, patterns, the info line and the long/short position marks)
  move to `icons::chart` with the mylittlechart SVG and are re-exported from
  `icons::ui`, so existing paths keep compiling. Generic UI marks (settings
  outline, zoom, stars, collapse/expand, arrows, diamond, line-width, magnet)
  stay as they were.
- Thin-pen guard tests, a DOM gallery test in `uzor-framework`, the
  `dom_chart_icons` example, and a tiny-skia render test (`icon_merge`) of every
  replaced or added icon at 24 and 48 px.

## 1.5.39

### Raster images in the DOM (`uzor`)

- `El::image(ImageRef)` (feature `dom-image`, off by default): a raster image drawn into the element's content box.
  `ImageRef::Rgba` (decoded pixels, shared) or `ImageRef::Id` (an image the backend
  caches by id, with its intrinsic size when known). CSS `object-fit` (`fill`,
  `contain`, `cover`, `none`, `scale-down`; centred) places it, and it is clipped to
  the content box and the rounded padding edge (`border-radius: 999px` makes a round
  avatar). Until the backend has the image, the element's background shows. Sized by
  CSS like any box; role `img`. `dom::object_fit_rect` is the placement on its own.
- Example `dom-images-frames` (`uzor-examples`, feature `png`) and CPU reference
  renders in `uzor-examples/tests/dom_images_frames.rs`.

### Paint slots by registered painters (`uzor`, `uzor-framework`)

- `uzor::ui::dom::SlotPainter`: what paints a paint slot (`paint`), handles its
  input (`event` -> `Option<SlotAction>`) and names it for accessibility (`role`,
  `name`, `focusable`). `SlotRegistry` holds painters by slot key (exact keys, or a
  prefix for a list of slots; exact wins, then the longest prefix), lives in the
  app's state across frames, paints a tree (`paint`), turns a host's per-frame
  `SlotInput` into slot-local `SlotEvent`s (enter, move, leave, down, drag, up,
  click, wheel, pan, pinch, long press, double tap, key, focus) and overrides the
  slot's role and name in `Dom::a11y` (`SlotRegistry::a11y`). `SlotPaint` carries
  the slot element's resolved style, so painters take their colours from the sheet
  (`SlotPaint::color`, `SlotPaint::var`).
- `kit::DomBuilder::slot_registry`: a slot with a painter is painted by it in paint
  order, gets its pointer, mouse drag, wheel, click, captured gestures and (when
  focused) `DomBuilder::key`; a focusable painter makes the slot a Tab stop with
  keyboard sense; the painter's name and role (`slider`, `checkbox`, `switch`,
  `link`, else button) reach the platform accessibility tree. Painter actions come
  back in `DomResponse::slot_actions`. Slots without a painter still go to
  `DomBuilder::paint_slots`. Nothing changes for trees that do not use it.
- Example `dom-slots-frames` (`uzor-examples`, feature `png`): a sparkline that
  tracks the pointer and a dial on wheel, drag and arrow keys, dark and light, RU and
  EN; CPU reference renders in `uzor-examples/tests/dom_slots_frames.rs`.

## 1.5.38

### DOM `scrollbar-width: none` (`uzor`, `uzor-framework`)

- `Style::scrollbar_width` (`scrollbar-width`, not inherited). On a framework-owned
  scroll container (`DomBuilder::dom_scroll`), `none` skips painting and registering
  the host's thumb and track, so an app can draw its own bar; the wheel, touch and
  keys still scroll it. Unset / `auto` / `thin` keep the host's bar, the old path.
  Regular (non-DOM) scroll views are unchanged. Example: `dom_scroll`.

### `dom_scroll_to` before the first frame (`uzor-framework`)

- `ScrollView::scroll_to` (and any other jump through `moved`) before the extent is
  known no longer treats every offset as "at the end" of an empty view. The asked
  offset is kept and clamped once `set_extent` runs, so an app that restores a
  saved position with `dom_scroll_to` before the container's first frame lands
  there instead of jumping to the end.

## 1.5.37

### Paint slots take the mouse drag and the wheel (`uzor-framework`)

- A paint slot (`El::paint_slot`, `kit::paint_slot`) is registered with
  `CLICK_AND_DRAG` and `SCROLL` as well as its captured fingers. `SlotFrame` and
  `SlotResponse` gain `pressed` (the held mouse pointer; fingers never set it) and
  `wheel` (mouse-wheel / trackpad over the slot; a finger's scroll is not reported).
- `SlotFrame` implements `Default` (`SlotFrame<'static>`), so struct update syntax
  stays valid when fields are added. `SlotResponse` already derived `Default`.

### DOM scroll containers (`uzor-framework`)

- Opt in with `kit::DomBuilder::dom_scroll` (off by default). An element with an
  id and `overflow: auto | scroll` in that tree is then a framework-owned scroll
  container, as in a browser: wheel, touchpad with fling, finger, keyboard steps,
  a draggable thumb and nested chaining, all through the existing `ScrollView`
  and scroll chain (`begin_parts` / `end_parts`, shared with the panel). The
  offset lives in the widget state store; the tree is laid out at the new
  `scrollTop` the same frame. `DomResponse::scrolls` reports the offsets (empty
  when the flag is off), `dom_scroll_to` and `dom_scroll_top` move and read them.
  An element given a non-zero `scroll_top` by the app, and `overflow: hidden`,
  stay the app's. HQ already scrolls its own `overflow: auto` boxes (`@body` and
  the like), so the default leaves them alone.
- `ContentCx` gains defaulted `frame_now_ms`, `request_frame` and `is_overlay`.
  Example: `dom_scroll`.
- `DomBuilder::build` runs the number pass and the scroll walks in one
  non-generic function, so they are not copied for each content type. The number
  pass is skipped when there are no number fields; the scroll walks run only
  when `dom_scroll` is on.

### DOM number fields (`uzor`, `uzor-framework`)

- `domkit::NumberSpec` (range, step, decimals; `accepts` / `sanitize` / `parse` /
  `clamp` / `format` / `stepped` / `normalized`; a decimal comma reads as a point)
  and `domkit::number_input`: the existing kit text input (`input(id, edit)`) with
  up / down steppers (`{id}:inc`, `{id}:dec`), styled in `KIT_CSS`, plus `icons::UP`.
- `kit::dom(..).number(id, spec)` makes that DOM text input a number field: its
  text-store field takes only what the spec accepts, the steppers, ArrowUp /
  ArrowDown (with `DomBuilder::key`) and the wheel over the focused field step it
  on the spec's grid, a paste keeps only the number, and blur clamps and formats
  it. Changes come back in `DomResponse::edited`; `DomResponse::key_used` tells the
  key was taken. Example: `dom_number`.

### tiny-skia: skip glyphs at a far-off pen (`uzor-render-tiny-skia`)

- A glyph whose pen is huge or non-finite no longer overflows the pixel cast (a
  panic in debug builds). The row / column adds saturate, and a non-finite pen
  draws nothing.

### App-side window commands (`uzor-framework`)

- `WindowCmd::SetCursor { win, icon }`: the app's cursor over content; it holds
  over every pointer move no layout zone claims until `None` hands it back to the
  widget under the pointer.
- `WindowCmd::SetCursorVisible { win, visible }`.
- `WindowCmd::DragMove(win)` / `WindowCmd::DragResize { win, dir }`: start an OS
  move or resize from the app's own chrome (the host commands `DragWindow` /
  `DragResizeWindow` already existed).
- `WindowCmd::UnhandledPointer { win, all }`: opt-in, off by default. Only presses
  no widget takes reach the app as `UnhandledInput::Pointer`; `all: true` adds
  moves, releases and leaves.
- `NativeClipboard::read_text()`: a synchronous text read on desktop (the web
  has no synchronous read; paste arrives as `UnhandledInput::Paste`). Off until
  the app calls it. Example: `app_chrome`.

### DOM box-shadow x offset (`uzor`)

- The DOM painter honours the x offset of `box-shadow` (`shadow_dx`, the first of
  three lengths) in both the uniform and the per-side frame paths. `dialog::Shadow`
  is unchanged (no new public field); the card widgets still ignore x. Nothing is
  added unless a box has a shadow. Example: `dom_shadow_offset`.

### DOM background-clip (`uzor`)

- `Style::background_clip` (`background-clip` / `-webkit-background-clip`, not
  inherited) and `Style::background_inset`. `padding-box` / `content-box` fill the
  inset rect with CSS's inner radii (the same `inner_radii` `overflow: hidden`
  clips to). Unset = `border-box`, the old path; nothing runs unless a sheet uses
  the property. Example: `dom_background_clip`.

### Mobile kit (`uzor`)

- `action_modal` is opaque (`div.m-sheet.m-solid`, theme `--m-solid`) instead of
  glass, so a bottom sheet under it does not show through. The bottom sheet,
  drawer and toast stay glass.

## 1.5.36

### Custom-paint slots (`uzor`, `uzor-framework`)

- `El::paint_slot(key)`: a DOM element that is an embed slot (id and key `key`) and a
  touch capture (`touch-action: none` unless the style sets `touch-action`). Size it
  with CSS like any box.
- `kit::DomBuilder::paint_slots(&mut |render, &SlotFrame|)`: the tree's slots are painted
  in paint order, right after their box and clipped to it and to its scroll containers,
  so popovers and sheets declared later stay on top. `SlotFrame` has the key, the
  content rect, the slot's captured gestures, the z-order-safe pointer, `clicked` and
  `local(x, y)`. `DomResponse::captured` lists the gestures of the tree's touch targets.
- `kit::paint_slot(id, rect).paint(cx, |render, &SlotFrame|) -> SlotResponse`: the same
  outside a DOM tree (registered with `Sense::touch`, clipped).

### Touch capture and gestures (`uzor`, `uzor-framework`)

- Touch capture: a widget registered with `Sense::touch` (`Sense::CLICK.with_touch()`)
  takes every finger of a touch sequence that starts on it. Its one-finger pan, two-finger
  pinch, long-press and taps go to `VisualView::captured_gestures(id)` (and
  `VisualView::touch_capture()`), not to `gestures()`. Nothing under it scrolls or
  flings, and a long-press is not a context click. A tap still clicks it. Two fingers turn
  into wheel steps only outside a captured widget; everything else works as before.
- `InputCoordinator::touch_capture_at(x, y)`: the topmost widget there when it has
  `Sense::touch`. A button registered over it keeps its ordinary tap.
- DOM: CSS `touch-action: none` (`Style::touch_action`, `Placed::captures_touch`,
  `Dom::touch_targets`). `widgets::kit::dom` registers such elements with `Sense::touch`.
- New gestures: `DoubleTap` (`GestureConfig::double_tap` 0.3 s,
  `double_tap_slop` 24 px), `LongPressDrag` / `LongPressEnd` (the held finger drags,
  for a crosshair) and `PinchPan` (two-finger pan, the midpoint's step and total, sent
  with `Pinch`).

### Long lists and search on a phone (`uzor`)

- `uzor::ui::mobile::VirtualList`: a list of fixed-height rows that builds and lays
  out only the rows in sight plus `overscan` (4) either side, so 500 rows cost what a
  screenful does. `el(id, n, scroll, viewport_h, empty, row)` is a `div.m-vlist`
  that fills its column and scrolls by `scroll` (`scrollTop`); spacers keep its
  `scroll_height` the whole list, so a framework `ScrollView` scrolls it like any
  other. `content_height`, `max_scroll`, `clamp`, `visible`, `range` for the host;
  `reveal(n, i, scroll, viewport_h)` scrolls a row into view moving as little as it
  can. Each row is held to `row_h` (`div.m-vrow`; a `m-row` or `m-swipe` inside
  stretches or shrinks to it). With no rows, an optional `div.m-empty` line.
- `uzor::ui::mobile::search_bar(id, edit, name, cancel)`: the magnifier, the DOM
  text input `id` (caret, selection, IME from the DOM host), a clear button
  `{id}:clear` once something is typed and an optional `{id}:cancel` text button.
- `search_rank` / `search_filter(labels, query)`: case-insensitive in every script,
  `_ / - . ,` as spaces, every query word must match; the label starting with the
  query first, then every word a word prefix, then anywhere; ties keep list order.
- Monochrome like the rest of `MOBILE_CSS` (greys and the theme variables only).
- `uzor-examples` mobile gallery: screens `11a-search-virtual-list` (498
  instruments, scrolled to row 200) and `11b-search-typed`.

## 1.5.35

### Media environment per thread (`uzor`)

- `uzor::ui::media::current` / `set_current`: the environment a thread set is the one it
  reads (a host and the sheets it parses live on one thread), so two hosts on two threads
  never read each other's safe-area insets. A thread that never set one reads the last one
  any thread set, as before. Fixes the parallel race behind the flaky
  `floating_controls_are_a_top_safe_area_inset`.

### DOM: the own text of a flex container follows its main axis (`uzor`)

- An element's own text (a label) in `display: flex | inline-flex` without `text-align`
  sits where its anonymous flex item goes: `justify-content` on a row, `align-items` on a
  column (`center`, `space-around` / `space-evenly` centre it; `flex-end` / `end` put it at
  the right). A `display: flex; justify-content: center` button centres its label as in a
  browser. `text-align` still wins.

### Tray widgets: a panic while drawing never takes the app down (`uzor`, `uzor-framework`)

- The app's critter painter (`set_critter_painter`) panicking: logged once, the painter is
  dropped and uzor's critter draws from then on.
- The Windows taskbar thumbnail and peek preview (a DWM window procedure), the tray flyout,
  the tray badge, the macOS dock icon and the Linux tray's GTK callbacks draw under
  `catch_unwind`: a panic is logged once per place and a static image stands in (the plain
  card with the status dot, the icon without the dot, or the system's own thumbnail).

## 1.5.34

### Tray widgets: the app's own creatures (`uzor`)

- `uzor::ui::tray::set_critter_painter`: an app draws the agents' creatures in the
  tray widgets (flyout, taskbar thumbnail, frames) with its own painter, so they
  look like its sidebar ones (shapes, eyes, expressions by state). Per thread;
  `None` keeps uzor's critter. The painter gets the `TrayAgent` (its `key` is the
  creature's identity), the slot rect, the clock and reduced motion.

## 1.5.33

### Tray widgets (`uzor`, `uzor-framework`, `uzor-examples`)

- New `uzor::ui::tray`: compact cards for the tray / taskbar hover instead of a
  logo. `TrayWidget::{Tasks, Limits, Agents, Combined}` render a `TrayModel`
  (task states, limit rings from `dash::Meter`, live agents as critters with a
  status dot) through `tray_widget` / `render`, with `TrayLabels` (ru default,
  en) and `TrayLook` (frosted glass for the flyout, solid for thumbnails;
  monochrome, only status dots carry colour). `ring_icon` and `badge` make
  icon-size variants and a status dot on any RGBA icon.
- `uzor-framework` native host: `NativeOptions::tray_widget` takes a
  `TrayWidgetHandle` (`TrayWidgetConfig`: widget, model, labels, theme, glass
  overrides, hover or click trigger). The host opens a borderless glass flyout
  anchored at the tray icon (hover on Windows and macOS; a host-added menu entry
  via `menu_label` on Linux, where StatusNotifier items report no hover), keeps
  it while the pointer is over it, hides it after a short delay, and a click on
  it brings the main window up. The tray icon gets the model's status dot. On
  Windows the main window's taskbar thumbnail and live preview are the widget
  (DWM iconic bitmaps); on macOS the dock tile carries the dot.
- Linux tray: the StatusNotifier item now runs its own GTK loop on a thread,
  so `TraySpec` works without the app driving GTK. `TrayEvent` gains `Enter` /
  `Leave`; `TrayHandle::icon_rect`; `TrayBuilder::item`.
- `uzor-examples`: `tray-widgets` (live, with a real tray icon) and
  `tray-widgets-frames` (PNG of every widget), both in the launcher index.

## 1.5.32

### Renderer prewarm before the first window (`uzor-framework`, `uzor-render-hub`, `uzor-urx-wgpu`)

- `run_native` now builds the GPU device and the selected backend's renderer
  (URX-wgpu with all its pipelines, or vello) on a thread before the first
  window exists, through a persistent wgpu pipeline cache in
  `<cache dir>/uzor/<app>` (Vulkan), and draws a small off-screen warm-up
  scene so first-use shader compiles happen there. The first window binds the
  result to its surface. Later windows and Android surfaces on resume prewarm
  on the spot.
- On by default: `NativeOptions::prewarm` (`PrewarmConfig`); opt out with
  `PrewarmConfig::off()` or `UZOR_PREWARM=0`. `PrewarmConfig::app` names the
  cache directory (default: the executable name).
- `hold_until_first_frame` (default on Windows) keeps a window hidden until
  its first frame is presented (capped at 2 s). Elsewhere the window is shown
  right before its first frame, as before.
- `UZOR_TRACE_STARTUP=1` prints startup stages with timings.
- New in `uzor-render-hub`: `prewarm`, `Prewarmed`, `PrewarmOptions`,
  `PipelineCacheStore`, `app_pipeline_cache_dir`, `build_renderer_with_cache`.
  New in `uzor-urx-wgpu`: `NativeUrxRenderer::with_pipeline_cache`, `warm_up`.
- wasm is unaffected.

## 1.5.31

### Desktop window controls as a safe-area inset (`uzor-framework`)

- On a native host, an undecorated window's floating min / max / close band is
  reported as a top safe-area inset (`FloatingControls::reserved_top`, folded into
  `VisualView::safe_area().top` and `env(safe-area-inset-top)`). Phone layouts
  that pad the top safe area no longer sit their title actions under the close
  button. A taller host inset (a notch or a status bar) is kept. The web host
  still has no window controls and reports no band.

## 1.5.30

### Mobile shell kit (`uzor::ui::mobile`)

- New DOM kit for phone layouts with one stylesheet, `MOBILE_CSS` (monochrome; only the small
  status dots are coloured; only overlays use glass). `sheet_with(app_css)` stacks it on the
  kit and touch sheets.
- Builders: `tab_bar` (badges and dots), `large_title`, `top_bar` (back, title, subtitle,
  actions), `drawer` (edge-swipe, with progress), `side_rail`, `fab` and `action_modal`,
  `bottom_sheet` (peek, half and full detents), `swipe_row` (left and right actions),
  `toast`, `segmented`, `composer`, `hero`, `quick_actions` and `kv_group` for agent cards.
- Motion state with no clock of its own: `SheetState` (drag, fling and snap to a detent),
  `DrawerState`, `SwipeState`, and `approach` for frame-rate independent easing.
- `composer_bottom` and `reveal_above` place a composer over the soft keyboard and lift a
  focused field above it.

### CSS units (`uzor`)

- `vh`, `vw`, `vmin`, `vmax` and `rem` lengths resolve against the media environment.

### DOM paint order (`uzor`)

- A positioned box with a `z-index` is a stacking context: its positioned descendants paint
  inside it, ordered by their own `z-index`, instead of among the page's layers. Before this,
  a `position: relative` child of an overlay was painted under the overlay (the drawer's
  avatar was hidden). Mobile avatars also centre their letters.

### Mobile drivers (`uzor-framework::widgets::mobile`)

- `DragTracker` turns touch pans and mouse drags into one `Drag` stream for a target rect or a
  screen edge, and swallows the click after a mouse drag. `drive_sheet`, `drive_drawer` and
  `drive_swipe` feed it into the kit states; `composer_rect` and `reveal_field` follow the
  keyboard inset.
- A touch drag that starts on a text field scrolls the view instead of selecting text.
- Web host: keyboard height comes from `visualViewport`, and safe-area insets from `env()`;
  both reach the app as `Insets` on resize and viewport scroll.

### Touch and mobile platform (`uzor`, `uzor-framework`)

- Suspend and resume survive on Android and iOS.
- Touch gesture recogniser with release velocity and fling; one-finger scroll, fling,
  long-press and gestures on touch.
- CSS `@media` and `env()` evaluated against a media environment; safe-area and soft-keyboard
  insets and coarse pointer in the view; touch-sized kit targets under `pointer: coarse`.
- `native-lean` feature with only the backends a phone needs.

### New crates

- `uzor-window-mobile`: the thin mobile layer over `uzor-framework`.
- `uzor-secure`: platform secure-store trait with a fail-closed unlock gate.

## 1.5.29

### Android native host (`uzor-framework`)

- The native host builds for Android. `arboard` and `tray-icon` have no Android backend, and
  the X11 flush and pointer query only run on desktop unix; Android takes the same no-op
  clipboard and tray path as iOS.
- Features `android-native-activity` and `android-game-activity` pick winit's activity glue.
  The app's `android_main` passes its `AndroidApp` in `NativeOptions::android_app`; without
  it `run_native` returns an error, because winit cannot build an event loop on Android
  otherwise.

### QuickJS bindings on Android (`uzor-anim-js`)

- `quickjs-jit-sys` ships no `aarch64-linux-android` bindings, so the native build failed
  there the same way it did on iOS. Android now enables the `bindgen` feature too (with the
  NDK sysroot in `BINDGEN_EXTRA_CLANG_ARGS_<target>`).

### iOS surface size (`uzor-framework`)

- On iOS winit's `inner_size` is the safe area, while the view, its Metal layer and every
  `Resized` event cover the whole window. The first swapchain and the `Created` echo used
  the safe area, so the opening frames were stretched and touches were off by the notch
  until a resize came in. `surface_px` sizes the surface and the echo from the whole view
  (`outer_size` on iOS).

### Soft shadows (`uzor-render-urx`)

- Blurred shadows of rects and rounded rects are soft: a stack of nested rounded rects
  builds the Canvas2D `shadowBlur` Gaussian edge (sigma = blur / 2).

### Glyph run face (`uzor-urx-glyph`, `uzor-urx-wgpu`)

- `font_css(id)` returns a registered face as CSS font words (`"400 'JetBrains Mono'"`).
  `uzor-urx-wgpu` draws a `GlyphRun` through that face, so a monospace run stays monospace.

## 1.5.28

### Multiline text area (`uzor_framework::widgets::kit::area`)

- `kit::area(id, rect)`: a multiline text field (a chat composer) on the same text store as
  `kit::field`: hard `\n` breaks, soft wrap after spaces, long words broken by character
  (`kit::area_lines` gives the laid lines), the selection painted per line, the caret, the IME
  preedit underline and the IME area at the caret. Clicks, double / triple clicks and drags
  hit by line and x; ArrowUp / ArrowDown move by laid line at the same x, Home / End (with
  Shift) to the laid line's ends. `.text_rect`, `.clip_to`, `.scroll`, `.font`,
  `.line_height`, `.colors`, `.caret_color`, `.set`, `.parent` as on `kit::field`;
  `AreaResponse` reports the line count, the content height and the caret line's top.
- Text store: `TextFieldStore::update_field_lines` (per-char x and line top),
  `has_lines`, `begin_drag_at_xy`, `on_drag_move_xy`, `select_drag_xy`,
  `select_at_click_count_xy`, `TextFieldState::boundary_at(x, y)`; the x-only methods keep
  working (single-line fields).

### Virtual list (`uzor::ui::domkit::VirtualList`)

- `set_height(i, h)` (a height known without laying the row out, e.g. from a cache),
  `height(i)` (a measured height, if any) and `tops()` (the row tops and the total height).

### Headless frames (`uzor_framework::handle::VisualView`)

- `VisualView::with_focus(id)`: a view with `id` focused, for headless renders and app tests
  of a frame (a focused field paints its caret and selection).

## 1.5.27

### DOM: scroll containers clip everything they scroll (`uzor::ui::dom`)

- `paint_box` paints inside the element's overflow clip (`Placed::clip`) itself, so a host
  that paints a laid-out tree box by box (doing its own per-box work) no longer lets text,
  placeholders, inputs or frames of an `overflow: hidden | auto | scroll` descendant leak
  out of it (e.g. under a dialog footer). `paint`, `paint_slots` and `paint_with` are
  unchanged.
- `El::scroll_top(y)`: CSS `scrollTop` for an overflow container: its descendants (in flow
  and positioned, not `fixed`) are placed `y` higher, the container stays, its padding box
  clips them; hits are cut by the same clip.
- `Placed::scroll_height`: an overflow container's content height (CSS `scrollHeight`).
- `with_clip(ctx, placed, f)` is public: paint host content (an embed, an animation) inside
  a box's overflow clip.

### Text fields clip and scroll (`uzor_framework::widgets::kit::field`)

- A kit field clips its text, placeholder, selection and caret to its rect by default
  (`.clip(false)` lets it overflow) and scrolls sideways with the caret while focused, as an
  `<input>` does: last frame's scroll is kept while the caret is in view, moved just enough
  when it is not, never past the text's end; back to the start when not focused. A long
  pasted string no longer runs past the field.
- `FieldBuilder::clip_to(rect)`: the scroll viewport the field sits in (a dialog body). Paint
  and the hit rect are cut to it; a field scrolled out of it paints nothing (no placeholder
  under a dialog's footer) and cannot be clicked there.

### iOS GPU surface (`uzor-render-hub`, `uzor-framework`)

- iOS builds the wgpu instance with `Backends::METAL` (Windows keeps DX12 through
  DirectComposition, other platforms the default backends / `WGPU_BACKEND`).
- `init_gpu_surface` requests the device without binding it to the surface (on iOS a
  surface-bound request found no device, the window spawn was cancelled and the frame stayed
  black), then configures the surface with it; only when that adapter cannot present to the
  surface is a surface-compatible device requested.
- A failed window spawn is also printed to stderr, so it shows without a logger.

## 1.5.26

### Dashboard widgets (`uzor::ui::dash`)

- Generic DOM widgets fed by plain data, monochrome (`--d-*` variables, one green live dot):
  space switcher and its menu, summary tiles with mini histograms, live agents by space and
  node, task rows with trees (`TaskNode`, `build_tree` from parent links, `flatten_tree`,
  `toggle_fold`, progress over all descendants), limit rings, task card, mini board, 24h
  activity, titled `section`, mini panels (`MiniPanel` in `PanelMode::Widget` / `Collapsed` /
  `Rail`, `PanelMode::after` for the collapse / expand hits) and monochrome provider glyphs
  (`provider_glyph`, `glyph`: claude, codex, grok, kimi, opencode, gemini, cursor, qwen,
  deepseek, human; an unknown provider shows its letter).
- Overlay glass: `glass(el)` wraps popovers, menus, select popovers and dialogs in
  `--k-glass-bg`, `--k-glass-line`, `--k-glass-blur` (`glass_vars` retunes them); embedded
  widgets stay opaque.
- CSS `backdrop-filter: blur(N)` (`Style::backdrop_blur`), painted through the new
  `UiEffectHelpers::blur_backdrop` (tiny-skia: box blur under rounded corners, through the
  current scale; canvas2d: `filter: blur()` over the canvas region, root canvas only; other
  backends: no-op, the translucent fill alone).
- `Control::Ring { frac }` (`role="meter"`): a track and a clockwise arc, `--ring-color`,
  `--ring-track`, `--ring-width`.
- Examples: `dom_widgets` page (EN/RU through `uzor::ui::i18n`), bins `dom-widgets` (native)
  and `dom-widgets-frames` (PNG shots).

## 1.5.25

### PDF text and images keep the full transform

- `PdfRenderContext` text `Tm` and image `cm` carry the current transform: rotation, shear, and independent horizontal and vertical scale. Font size stays the em size. Stroke width, dash, and radial-gradient radius still use the uniform scale factor. Paragraph `PdfTextRun`s stay axis-aligned.
- `PdfPageSpec` takes optional `trim` and `bleed` boxes in top-left, y-down points. Unset boxes are omitted from the page dict.

## 1.5.24

### Dev control, stage 2 (uzor-framework feature `dev-control`)

- `--headless` (implies `--dev`; or `<APP>_DEV=headless`): the app runs on the headless host,
  ticked in real time, with no window and no display server; screenshots are offscreen and the
  RPC is the same. `DevControlConfig::headless`; a build without the feature refuses it.
  `host::run_headless` is the loop (feature `automation`); its frames paint into a 1x1 tiny-skia
  context, so text measures with the real fonts (the same layout as the offscreen screenshots).
- `wait-for` (`target` selector with `state` present/gone/focused/enabled and `value`, or `cond`,
  a JSON subset of the state report) and `settle` (`idle_ms`: the tree, widget rects, focus,
  hover and state report unchanged), both checked once per painted frame; `timeout` on failure.
- `record` / `replay`: input is recorded as JSONL of RPC calls (`{"t_ms","method","params"}`),
  selectors preferred over coordinates, masked text written as `"<masked>"`, typing lines hold
  the field's final text and replay with `type`'s new `clear` (select all, delete); replay needs
  `params.secrets` for such lines, waits for each selector, honours `speed`. Progress goes to
  `GET /events`.
- Browser bridge: `host::run_web_with` + `WebOptions::dev_control(WebDevControl)` installs
  `window.__uzorDev` (`call(req) -> Promise`, `events(since)`, optional aliases) only when the page
  URL has `?dev=1`; served once per RAF frame like the native host. No network listener.
- The dev-control core (`Dispatcher`, `EventLog`) now builds for wasm too; the automation
  client is async (`AutomationClient::call_async`, `ReplyFuture`); hosts count painted frames
  (`AutoCmd::Frames` / `Frame`) and tap input for recording.
- `uzor-dev`: the four methods with bare arguments, `@file` values, `record off --out FILE`.

## 1.5.23

### Dev control (uzor-framework feature `dev-control`, new crate uzor-devtools)

- One switch: `uzor-framework = { version = "=1.5.23", features = ["dev-control"] }`. At run
  time an app sets `NativeOptions::dev_control` (`DevControlConfig::from_args_env(app_dir, app,
  "MYAPP_DEV")` is `Some` for `--dev` or `MYAPP_DEV=1`); the native host then serves a loopback
  JSON RPC for the whole run. A build without the feature compiles none of it, and a config set
  there is ignored with one line on stderr, so apps need no `cfg`.
- Methods: `ping`, `windows`, `dump-tree`, `click`, `hover`, `focus`, `type`, `key`, `scroll`,
  `screenshot`, `state`; `GET /events` streams the calls. Stable English error codes.
  `focus` and `type` with a selector wait until the clicked widget holds the focus.
- Access: `127.0.0.1` on a random port; exact loopback `Host` (421), no `Origin` (403), a
  32-byte bearer token compared in constant time (401). The token is only in the discovery file
  `$XDG_RUNTIME_DIR/<app>/dev-<pid>.json` (else `~/.config/<app>/`), directory 0700, file 0600,
  removed when the app exits.
- `uzor-devtools`: the transport (server, token, discovery file, event log, the `Rpc` trait) and
  the `uzor-dev` CLI. It does not depend on the framework; the RPC core is
  `uzor_framework::dev_control::Dispatcher`, the transport is re-exported as
  `dev_control::devtools`.

### Automation port (uzor-framework feature `automation`)

- `automation::channel()` gives a tool thread an `AutomationClient` (windows, tree, injected
  pointer / key / wheel / IME input, screenshots, app state); the native host answers on its loop
  thread after the frame paints, `HeadlessHost::serve_automation` does the same for tests.
- `App::automation_state` lets an app report a whitelisted state (never secrets).
- Screenshots: the presented window read back (GPU, or the software surface through
  `WindowRenderState::software_readback`), or an offscreen tiny-skia render
  (`ShotSource::{Auto, Window, Offscreen}`).
- `dev-control` turns this feature on; it is internal plumbing for most apps.

### Accessibility (uzor)

- Nodes carry `value` (a text field's text, bullets when masked), `masked`, `disabled` and the
  widget `kind`. `set_a11y_masked` / `set_a11y_disabled` on the coordinator; a kit field drawn
  masked marks itself secret.
- `a11y::query`: CSS-like selectors (`#id`, role, `[attr=|~=|^=value]` on id, name, value, kind,
  role, focused, disabled, masked, `:nth(n)`) resolving to exactly one node, with not-found and
  ambiguous errors.

## 1.5.22

### Examples (uzor-examples, uzor-framework/examples)

- Every example now builds its UI on the DOM engine and `ui::domkit`: framework `demo`
  (native and web), `image_viewer`, `monitor`, `native_two_windows`, `dashboard`,
  `kit_gallery`, plus a live `dom-gallery` page.
- `uzor-launcher`: a DOM index of all examples (filter by Native / Web / Offscreen,
  search, dark and light theme, details panel, Launch). A new example is one line in
  `EXAMPLES` (`catalog.rs`). `PageApp<P: Page>` wraps single-page examples.

### DOM engine and widget catalog (uzor)

- domkit colours are `--k-*` custom properties; `LIGHT_VARS` gives a light theme.
- Inline custom properties take part in the element's own cascade.
- Overlays know the window viewport; `kit::dom` supports `:focus` and `:focus-visible`;
  `HeadlessHost::paint_window`.
- Without a GPU the window falls back to software rendering instead of failing to open.
- A change made by an intent repaints in the same tick under on-demand redraw.

### Notes

- A kit widget registered over a DOM tree sits above DOM overlays; don't register it while
  an overlay is open.
- Apps need the `flow-flex` / `flow-grid` features; `TickRate::Dirty` is recommended for
  static apps.

## 1.5.21

### DOM engine (uzor)

- Selectors: descendant (`.a .b`) and child (`.a > .b`) combinators
  (`Sheet::resolve_in`, `Sheet::has_complex`).
- Layout: `%` widths and heights, `aspect-ratio`, `position: absolute` and
  `position: fixed` (a fixed layer placed against the viewport given to
  `dom::lay_out_in`), `border-style` (solid / dashed / dotted / none), overflow clipping.
- Built-in controls on any element (`El::control`): `Control::Switch`, `Checkbox`,
  `Spinner` and `Input` (caret, selection, placeholder, IME area). They are styled by the
  sheet (`:checked`, `:focus`, custom properties such as `--knob`).
- `El::name` is the accessible name (`Placed` exposes it with the role and the checked
  state); `El::slot` reserves a box that a kit widget paints into (`dom::paint_slots`).
- Inline `El::css` custom properties (`--name: value`) cascade to the subtree, and inline
  values resolve `var()`.
- Markdown inline runs support italic (`*x*`, `_x_`) next to bold, code and links.

### Widget catalog (uzor `ui::domkit`)

- `KIT_CSS`, `sheet()`, `sheet_with(app_css)`: the default dark theme, themed through
  `:root` variables (`--k-accent`, `--k-bg`, `--k-panel`, …).
- Controls: `button`, `switch` / `switch_at`, `checkbox`, `spinner`, `input`.
- Select: `select_trigger`, `select_popover`, `popover_at`, `picked_opt`,
  `SelectOpt::new(..).sub(..).disabled(..)`, and `select_list` with `ListView` (a
  windowed, searchable list with highlight, tick, "No matches" and a scroll thumb). The
  popover is `position: fixed`, so it does not scroll with the content under it.
- Chat blocks: `bubble`, `action_row` (hover actions), `card` (collapsible), `chip`,
  `banner`, `side_panel`, and `inline_md`.
- `VirtualList` / `Window`: only the rows in view are built.
- `icons`: `CLOSE`, `RIGHT`, `DOWN`, `REPLY`, `COPY`, `SMILE`, `MORE`, `CHECK`, `SEARCH` (SVG bodies for `icon()`).

### Framework (uzor-framework)

- `kit::dom(rect, sheet, root)`: a DOM tree inside a kit panel. It gives hit targets,
  a11y nodes, text-store-backed inputs and the IME area, and kit widgets can go in its slots.
  `kit` re-exports `domkit`.

### Examples (uzor-examples)

- `dom_gallery`: every catalog widget on one page. The `dom_gallery_frames` bin renders it
  to PNG frames.

### Size

- Float clamps with runtime bounds are written as `max(..).min(..)`. `f32::clamp` and
  `f64::clamp` kept their `min > max` / NaN assert, and with it the float `Debug`
  formatter, in every wasm build (about 3.5K raw).

### Compatibility notes

- New public fields on `ui::style::Style`, `ui::dom::El` and `ui::dom::Placed`: struct
  literals without `..Default::default()` stop compiling.
- The rewritten clamps (dock, scroll, modal, popup, state, frame view, canvas2d) no
  longer panic when a bound is NaN or `min > max`; they return the lower bound.
- Flex items: when CSS `min-*` exceeds `max-*`, the minimum wins, as in CSS. Before,
  the maximum won.
- `position: fixed` is relative to the viewport passed to `lay_out_in`, not to the
  layout origin. Pass the window rect (origin 0,0) when placing popovers in window
  coordinates.
- Custom properties set inline now reach descendants. A child that used to fall back
  to the `:root` value now sees the inline one.

## 1.5.20

### Render (uzor-render-hub)

- Native URX (`UrxWgpu`) antialiases paths with the pipeline's 4x MSAA unless AA is
  explicitly off (`msaa_samples = 1`). The autodetect default `0` used to map to one
  sample, so every autodetected `UrxWgpu` path drew hard-edged.

## 1.5.19

### Text fields (uzor, uzor-framework)

- A press outside every text field drops the caret: the store and the engine focus
  record are cleared on the press itself, so the same frame paints without a caret.
- Blurring a field clears its engagement flag (`TextFieldStore`), so the caret does not
  survive focus loss. A click on an already focused field keeps its engagement.

## 1.5.18

### Text fields (uzor-framework)

- Dragging in a text field extends the selection while the button is held: the press
  arms the drag (`begin_drag_at`), each move writes the store range, and paint reads it
  before `end_frame`. Double / triple click still selects the word / line.

## 1.5.17

### Kit fields (uzor-framework)

- `kit::input` and `kit::field` blink the caret, and only while the field is engaged
  (`TextFieldStore::cursor_visible`); borderless `field`s paint the selection fill.
- `ContentCx::time_ms()` gives widget helpers the host clock in milliseconds. It is a
  required trait method: an outside `ContentCx` implementation has to add it.

## 1.5.16

### Native host (uzor-framework)

- A visible window is created hidden and shown on the tick after `Opened`, once the
  app's icon command ran, so the taskbar button reads the app icon. On Windows the icon
  is also set as `ICON_BIG` (taskbar, Alt-Tab).

## 1.5.15

### Render family (uzor, uzor-render-hub, uzor-framework)

- The unset default `RenderFamily` is `Urx`. `UZOR_RENDER_FAMILY=vello`, a builder family
  or an explicit backend still select Vello. The native host's `build_hub` resolves the
  family from the environment (`resolve_render_family_from_process_env`).

## 1.5.14

### URX GPU strokes (uzor-urx-wgpu)

- The quad and line shaders use a 1px coverage band (`smoothstep(-0.5, 0.5, d / fwidth)`,
  the `uzor-urx-cpu` contract); the old ±fwidth ramp kept 2px strokes from reaching
  full alpha.
- Connected `MoveTo`/`LineTo`/`ClosePath` polylines with round caps and round joins go to
  the capsule line shader instead of the tessellator.
- A test parses the line and quad WGSL.

## 1.5.13

- urx: canvas images draw as GPU quads and triangles; a covering fill under one
  axis-aligned ellipse clip draws as that ellipse.
- anim-js: native scripts run on quickjs-jit 0.14.1; replay covers `drawImage`, clip,
  transform and skinned triangles.
- window: choose caption buttons and set the Windows taskbar icon.
- vello-gpu: one blob id for identical image bytes; render-hub waits on wgpu
  submissions so frame copies are reclaimed.
- ios: stub tray and clipboard, generated QuickJS bindings.

## 1.5.12

### Terminal (uzor)

- Block elements (U+2580-259F) and box drawing (U+2500-257F) are drawn as
  cell-filling rectangles snapped to device pixels instead of font glyphs, so
  adjacent cells join without gaps or dashed lines.
- The cell grid, backgrounds, cursor and underline are snapped to device
  pixels; `TermStyle::measured` sizes cells from the font actually resolved.
- The web canvas is opaque, so terminal text renders sharply.

### Widgets

- `ring_mark` colours come from tokens (`RING_MARK_INK`, `RING_MARK_STAR`,
  `RING_MARK_PAPER`); the `no_literal_colors_in_widgets` check passes.

## 1.5.11

### Inline rich text in the DOM (uzor)

- `El::runs([Run, ...])` gives an element mixed-style inline text in place of
  `text`. Each `Run` has a selector (`b`, `i`, `code`, `a.link`, ...) resolved
  against the sheet with the element as parent, plus optional inline `css` and
  an `id`.
- Runs wrap together like one text (`white-space: normal`/`pre-wrap`, forced
  newlines, and break-anywhere with `overflow-wrap: anywhere`/`break-word`).
  They size their box like text does.
- A run with a background and padding paints as a rounded chip (inline code).
  `font-style: italic` is supported.
- Each piece of a run with an `id` is a hit of its own (`Dom::hits`),
  `Dom::run_at(x, y)` finds the run under a point, and `Placed::char_at(x, y)`
  gives a char index for carets and selection. `Placed::inline` holds the laid
  lines, pieces and their bounds.

### Positioned boxes (uzor)

- `position: absolute` with `top`/`right`/`bottom`/`left`/`inset`, sized by
  `width`/`height`, both insets, or shrink-to-fit. It is placed against the
  padding box of the nearest positioned ancestor (the root otherwise) and takes
  no space in the flow.
- `position: relative` shifts a box and its subtree, leaving its slot in place.
- Positioned boxes paint and hit-test above the flow, ordered by `z-index`.
  Negative `z-index` paints under the flow.

### Corners and sides (uzor)

- Per-corner and elliptical `border-radius` (`12px 12px 0 0`,
  `20px / 10px`), plus the `border-*-*-radius` longhands.
- Per-side `border-width` and `border-color`, and the `border-top`/
  `border-right`/`border-bottom`/`border-left` shorthands and longhands. The
  content box follows each side's width.
- Uniform borders and radii paint exactly as before.
- `path_border_box` traces a box's rounded outline (for a shadow or a custom
  fill), and `clip_padding_box` clips to its padding box with the inner radii,
  so children stay inside rounded corners.

### Exact icons (uzor)

- `draw_svg_icon_exact` draws an icon without rounding its origin or
  quantising stroke widths. `shape-rendering: geometricPrecision` on a DOM
  element does the same for its `svg`.

### Press origin (uzor-framework)

- `VisualView::press_origin()` / `pressed_at(id)` give the point where the held
  press went down. `InputEngineView::press_origin(win)` gives the same point
  at the engine level.
- A drag anchored there keeps the grabbed point under the pointer, even when
  the first frame sees the pointer already moved.

### Compatibility

- New public fields: `El::runs`, `Placed::inline`, and on `Style`:
  `position`, `top`, `right`, `bottom`, `left`, `z_index`, `border_radii`,
  `border_widths`, `border_colors`, `font_style`, `overflow_wrap`,
  `shape_rendering`.
- Code that builds `Placed` with a struct literal adds `inline: None` or
  `..Default::default()`. `Placed` now implements `Default`.

## 1.5.10

### Animation nodes in the DOM (uzor)

- `El::anim(AnimNode)` is a box whose content a named `AnimScript` paints. The
  box is laid out by flex. Its `id` makes it a hit, and document order is its
  z-order. Its frame is clipped to the content box unless `overflow_visible`,
  and it gets the element's opacity.
- `dom::paint_with(ctx, &dom, &mut registry, &AnimFrame)` paints boxes and
  animations together:
  - a node outside the visible rect does not run;
  - a paused frame (hidden page, reduced motion) paints the pose for `t` without
    asking for another frame;
  - the script gets its size, its seed, up to eight args (`ANIM_ARGS`) and the
    pointer in local coordinates;
  - the pointer comes through `pointer_over(id)`, so a drawer above the node
    hides it, unless the node is `track_pointer`.
- `AnimReport` says when the next frame is due and whether any node follows the
  pointer.
- `AnimRegistry` maps names to a primary script and a fallback painter (Rust,
  `BakedAnim` or `FnAnim`):
  - when an engine is missing, the fallback paints for good;
  - when a script fails, the fallback paints and the script is retried a second
    later.

### JS animations (uzor-anim-js, new crate)

- `JsAnimHost` runs `globalThis.uzorAnims[name] = (ctx, t, p) => {}` scripts as
  `AnimScript`s:
  - on web, through the page's JS engine (scripts load with `<script src>`; no
    eval, so it works under a CSP without `unsafe-eval`);
  - on native, through QuickJS behind the `quickjs` feature (off by default).
- `JsAnimHost::install(&mut registry, names)` makes the scripts the registry's
  primary; `has(name)` says whether a script is registered.
- The scripts belong to the app; the crate ships only `hexstar.js` as an
  example.

### Op stream (uzor)

- `AnimScript`, `AnimParams`, `AnimOpWriter` and `replay_anim_ops` make a flat
  f64 stream of Canvas2D-style ops that any `RenderContext` replays.
  `BakedAnim` plays recorded frames.

### Motion math (uzor)

- Envelope primitives: `smoothstep`, `back_out`, `bell`, `arc`, `hold`, `ring`,
  `squash_stretch`, `pivot_shift` and `ellipse_lift`.
- `Rot3` turns a shape around an axis in fake 3D (projection, facing).
  `TrickCycle`, `slot_hash`, `back_in_out`, `breathe` and `turn_delta` sequence
  tricks.

### Widgets and effects (uzor)

- `ring_mark` is a polygon ring tumbling around a counter-spinning star, with
  idle, loading and busy tricks.
- `effects::text::MatrixText` is a stateless line decode, with an idle flicker
  and a scramble under the pointer.
- Composer: `voice_off` draws an unavailable voice-chat button as disabled.
- Critter: `draw_critter` and a session pill without motion paint the rest pose
  directly, without going through `critter_pose`. The critter API is unchanged.

## 1.5.9

### Input: one topmost hit target (uzor, uzor-framework)

- Pointer hit-testing is a single z-ordered pass over the whole layer stack:
  exactly one topmost widget gets hover, press, move, release, wheel and the
  cursor. Hover on widgets hidden under a higher layer is cleared.
- Opaque layers (`push_layer_opaque`, `set_layer_opaque`) and occluder rects
  (`occlude`, `occlude_default`) hide everything below them; modal layers still
  block everything. Drag capture is unchanged.
- Widgets ask the framework instead of reading the raw position:
  `pointer_over(id)`, `scroll_over(id)` and `is_topmost_at(id, x, y)`.
  `raw_pointer()` is the explicit opt-in to the unfiltered position.
- `pointer()` is deprecated: it ignores z-order.

### Clipboard: one contract on web and native (uzor-framework)

- Platform paste arrives as `InputEvent::Paste(text)`. A focused text field takes
  it; otherwise the app gets `UnhandledInput::Paste { win, text }`.
- On the web, the DOM `paste` / `copy` / `cut` events drive the clipboard:
  Ctrl/Cmd+V is no longer swallowed, and copy / cut are answered from the focused
  widget's offer (`ClipboardCmd::Offer`) through `clipboardData.setData`.
  `navigator.clipboard` remains the fallback. Native uses arboard.
- Kit text inputs use the same contract on both platforms.

### Critter motion (uzor)

- `CritterPose` (tilt, yaw, roll, squash/stretch, hop, eye shape, body morph) and
  a trick animator (`CritterTrick`, `WORKING_TRICKS`, `ATTENTION_TRICKS`,
  `trick_pose`, `trick_for`, `critter_pose`): eased tricks with slight overshoot,
  scheduled from a stateless hash of (seed, time slot), shuffled per cycle so a
  trick never repeats back to back. `draw_critter_pose` paints a pose;
  `draw_critter_motion` uses it.
- State is shown by motion only: working runs tricks continuously, attention uses
  a calmer set, idle is still (`critter_next_frame` returns `None`), reduced
  motion gets a gentle tilt only.
- Removed: the `THOUGHT` and `ATTENTION` critter colour tokens (no rings, glows,
  pulses or thought dots).
- Example: `uzor-render-tiny-skia/examples/critter_strip.rs` renders a frame strip.

### DOM layout (uzor)

- `line-clamp` / `-webkit-line-clamp` keeps N wrapped lines and ellipsizes the
  last one; the value is parsed with the float parser that is already linked.

### Size (wasm)

- Overlay ordering and style custom properties sort through `uzor::sort` and
  build maps by insert, so no extra copies of std's stable sort are linked.
