# AGENTS.md — working on K2M

Guidance for automated agents and new contributors. Read this before changing
code; it explains the invariants that keep the renderer, the input backend and
the settings window in agreement.

## What this project is

**K2M** (“keyboard two mouse”) is a keyboard-driven cursor-control app. The
product name is always **K2M** — do not rename it, and do not call it
“Mouseless”. Its interaction is:

- A configured hotkey (`Right Command` by default on macOS) opens a
  full-display grid for the display under the pointer, unless K2M is paused.
  The native macOS backend is implemented; its event tap and physical behavior
  **still require live validation**.
- The overlay uses the full display: ten columns `A S D F G H J K L ;` left to
  right and thirty rows `Q` through `/` top to bottom, for 300 cells. White
  corner keycaps label each cell's physical column/row pair.
- Input is **column → row → subcell → action**. The chosen cell reveals a
  three-row × ten-column QWERTY subgrid. A third matrix key highlights a
  subcell without acting. Only a highlighted subcell is action-ready; a
  fourth key acts there. `G` left, `H` right, `D` double, `T` triple, `M`
  middle, `B` back, `F` forward. `Space`/`Enter` move to the subcell centre
  without clicking when action-ready. `Backspace` steps back subcell → row →
  column; `Esc` dismisses without dispatch. The macOS backend drops repeats
  while open and lingering repeats of consumed keys after closure.
- The native window is intended to be click-through, non-activating, and above
  normal windows/full-screen apps and across Spaces. Do not claim those
  physical properties are verified without live testing.

The macOS backend in `src/platform/macos.rs` implements the CoreGraphics and
AppKit side, but live keyboard, pointer, multi-display, focus and Spaces
validation is pending. Windows and Linux must keep compiling through
`src/platform/stub.rs`, an unsupported stub without native input; their real
backends are future work.

## Commands

```sh
cargo build                     # debug build
cargo test                      # unit tests (pure logic, no display needed)
cargo clippy --all-targets      # keep this warning-free
cargo fmt                       # formatting
cargo run --release             # live use; installs a keyboard tap when authorized

# Visual regression: renders every settings page + 6 actual overlay captures
# (empty, column, subgrid, highlighted, min opacity, max opacity) to PNGs.
# Never reads or writes the config file and never starts the backend/key tap.
# For automated checks, run the reviewed build directly into a fresh directory.
cargo build
./target/debug/k2m --screenshot /tmp/k2m-shots-unique

# Bundle K2M.app (release build, procedural icon, ad-hoc/identity signature)
scripts/bundle.sh [--install] [--open]
K2M_SIGN_IDENTITY="Developer ID Application: …" scripts/bundle.sh
```

After any UI or overlay change, run the screenshot harness and **look at all
eleven PNGs**: `settings-general.png`, `settings-appearance.png`,
`settings-actions.png`, `settings-permissions.png`, `settings-about.png`,
`overlay-empty.png`, `overlay-column.png`, `overlay-subgrid.png`,
`overlay-highlighted.png`, `overlay-min-opacity.png`, and
`overlay-max-opacity.png`. Update the images in `docs/screenshots/` when the
design changes in a user-visible way. Screenshots are captures of the UI, not
evidence that a live event tap works.

## Architecture map

| File | Responsibility |
| --- | --- |
| `src/main.rs` | CLI parsing (`--screenshot`, `--export-icon`, `--version`, `--help`), logging, eframe bootstrap, icon. |
| `src/action.rs` | `Action` enum, key letters, human labels/descriptions. |
| `src/config.rs` | `Hotkey`, `Accent`, `Config`; serde defaults, `sanitized()`, JSON load/save, `Config::path()`. |
| `src/grid.rs` | **Pure** geometry: `DisplayRect`, `OverlayLayout`, `overlay_layout(width, height)`, `subcell_rect`/`subcell_center`, `target_point` (display origin plus subcell centre), `cell_center` (test-only helper for whole-cell geometry), `find_display`. |
| `src/input.rs` | **Pure** state machine: `Sequence` (column, row, subcell), `Key`, `press()` returning `InputResult` (`None`, `Updated`, `Action(Action)`, `Dismiss`, `Rejected(msg)`). Column → row → subcell only highlights; action-ready gating is explicit. No dispatch. |
| `src/state.rs` | `SharedState` behind `Arc<Mutex<…>>`: config, open overlay session, sequence, feedback, runtime status, cached egui ctx. Helpers `notify`/`notify_after_unlock`. |
| `src/platform/mod.rs` | Selects and re-exports the target backend; defines the `Shared` handle type. Each backend exports `BACKEND_SUPPORTED`, `BACKEND_NAME`, `OVERLAY_TITLE`, `start`, `accessibility_trusted`, `perform_action`, `configure_overlay_window`, … |
| `src/platform/macos.rs` | Native backend: session `CGEventTap` on a background run loop, permission prompt/polling, staged input handling and repeat filtering, `CGEvent` pointer movement/click posting, `NSScreen` enumeration, AppKit overlay configuration. Not live-validated. |
| `src/platform/stub.rs` | Unsupported no-input backend with the same API for non-macOS targets. |
| `src/theme.rs` | Palette constants, accent colours, font constructors, `setup(ctx)` (fonts + dark style). |
| `src/overlay.rs` | Full-display `OverlayFrame` renderer `show(ui, &frame) -> bool` and static `preview(painter, rect, config)` using the actual renderer for the settings illustration. |
| `src/icon.rs` | Procedural 1024px RGBA icon renderer shared by `--export-icon` and the window icon. |
| `src/ui/mod.rs` | `K2mApp` (`eframe::App`), `Snapshot`, deferred overlay viewport, status refresh, debounced save, screenshot driver. |
| `src/ui/page.rs` | `Page` enum (General, Appearance, Actions, Permissions, About): nav labels, titles, subtitles, slugs. |
| `src/ui/settings.rs` | Rail + header + manual-scrolling body, five page functions, helpers (`card`, `setting_toggle`, `keycap`, `badge`, `callout`), static appearance illustration via `overlay::preview`. |
| `src/ui/widgets.rs` | Custom-painted controls: `toggle`, `segmented`, `swatches`, `slider`, `button`, `nav_item`, `paint_logo`, `paint_keycap`, `paint_icon`. |

### Invariants and gotchas

- **One layout for drawing and clicking.** The renderer and native backend
  share `grid::overlay_layout(width, height)` and subcell geometry/target
  calculations. `subcell_rect` and `subcell_center` are the production renderer/targeting geometry; the test-only `cell_center` describes whole cells, not click targets. Actions target
  `target_point`, which includes the selected display's origin. Never
  hard-code target positions or restore the old sidebar parameter; change
  `grid.rs` and its tests.
- **Coordinate spaces.** CoreGraphics global rects use a top-left origin with Y
  down. AppKit window frames use a bottom-left origin anchored to the *primary*
  display (the `NSScreen` whose frame origin is `(0, 0)`, not `mainScreen`).
  `configure_overlay_window` flips with the primary screen height and applies
  the frame with `setFrame_display` so a 1× secondary and a 2× built-in display
  both get exact coverage. Log lines around `K2M overlay covering display`
  show CG target and AppKit frame.
- **Lock discipline.** `SharedState` is behind a mutex. Never call egui
  (`request_repaint`, `notify`) while holding it: clone `repaint_ctx()` inside,
  drop the guard, then call `state::notify_after_unlock(ctx)`. The tap callback
  runs on its own CFRunLoop thread; UI runs on the main thread.
- **Overlay viewport.** `ui/mod.rs` calls `ctx.show_viewport_deferred` on every
  frame with `overlay_viewport_id()`. Its callback is replaced each frame, so
  the session, shared state and config are moved in as captured values. Keep
  the `ViewportBuilder` constant except `visible`, `position` and
  `inner_size`; changing other fields recreates the window. The window is
  located by the title `platform::OVERLAY_TITLE` (`"K2M Overlay"`), which
  `configure_overlay_window` searches for.
- **egui 0.38 API.** `eframe::App` uses `fn ui(&mut self, ui: &mut egui::Ui,
  &mut eframe::Frame)` (not `update`). Styles are set through
  `ctx.all_styles_mut` / `ctx.set_visuals_of(Theme::Dark, …)` /
  `ctx.set_theme(ThemePreference::Dark)`. `Frame::new()`, `Margin::same(i8)`,
  `CornerRadius::same(u8)`. `ColorImage::resolution()` returns `[w, h]`.
  `Ui::scope_id()` replaced `Ui::id()`.
- **Settings save path.** Widgets mutate `app.config` and call
  `app.config_changed(ctx, immediate)`. That sanitises, updates
  `state.config` immediately (so the running tap sees it), repaints the
  overlay, and either saves now (`immediate`, toggles/segmented/swatches) or
  schedules a debounced save (`save_due`, ~300 ms, for slider drags). `on_exit`
  flushes a pending save. In screenshot mode nothing is saved.
- **Screenshots.** `ui/capture.rs` owns the batch state machine and
  `ui/mod.rs` drives it from the root UI pass. Root observations come from
  `App::ui`; overlay observations come only from the deferred callback with a
  live overlay session. Two matching, finite geometry/scale observations
  issue a single ticket, and only that ticket may request
  `ViewportCommand::Screenshot` for its viewport. Reject stale, duplicate or
  wrong-token deliveries. A PNG must encode, decode and compare equal to the
  accepted RGBA callback bytes before the driver advances to the next shot.
  This confirms delivery and lossless persistence, not the requested page or
  sequence, visual quality, OS compositing, or real click-through. All
  accepted images still require human review. Keep the driver's saved
  opacity restoration and cancellation paths intact.
- **Fonts.** Inter/JetBrains Mono are embedded from `assets/fonts/` (all
  six faces) and registered as named families (`"Inter Medium"`,
  `"Inter SemiBold"`, `"Inter Bold"`, `"Mono Bold"`, …) with `egui-icons` as
  fallback. Prefer `theme::font_*` helpers over ad-hoc `FontId`s.
- **No binary artwork in source.** The icon is rendered by `src/icon.rs`.

### macOS implementation notes (`src/platform/macos.rs`)

- `start(shared)` spawns the native backend's permission watcher and tap run
  loop; screenshot captures do not call it. The watcher checks Accessibility
  trust, requests access with `AXIsProcessTrustedWithOptions` when needed and
  installs the tap once granted, retrying on failure. The tap is installed
  on a named background thread.
- Tap: `CGEventTap::new(Session, HeadInsertEventTap, Default, …)` observes
  `KeyDown`, `KeyUp` and `FlagsChanged`. Watchdog code re-enables the tap when
  macOS disables it. This behavior awaits live verification.
- Hotkey detection is in `FlagsChanged`: match the configured right-side
  keycode (`RIGHT_COMMAND` = 54, `RIGHT_OPTION` = 61, `RIGHT_CONTROL` = 62),
  when enabled, and track the rising/falling edge of the generic modifier
  flag. It opens using the display under the pointer rather than blindly
  toggling on every key-down. This checks a right-side keycode and a generic
  flag, not distinct left/right modifier flags.
- The tap tracks consumed keycodes until matching key-up. Key-down repeats
  while open are dropped; lingering repeats of consumed keys after closure
  are also dropped. Once a sequence is action-ready, direction/button keys
  are actions: Matrix letters selected the third highlight, an action letter
  as the third key only highlights, and repeating it acts after highlighting.
  `Space`/`Enter` only move when action-ready. Direction resolution belongs
  to `input.rs`; the native layer must not reimplement matrix priority.
- `handle_key_down` permits an action only when column, row and subcell are
  staged and the overlay session is consumed. It resolves the exact
  display/subcell target; `perform_action` only posts the requested pointer
  event. Input is reset
  before posting `MouseMoved` at the target and the click down/up pairs at
  `CGEventTapLocation::HID`. Left/right use `LeftMouse*`/`RightMouse*`;
  middle/Back/Forward use `OtherMouseDown`/`OtherMouseUp` with
  `CGMouseButton::Center` and `MOUSE_EVENT_BUTTON_NUMBER` values **2, 3 and 4**.
  The user-facing names **Back and Forward correspond to mouse buttons 4 and
  5**, so raw CG button 3 is labeled Back and raw 4 Forward. Double and triple
  clicks set `MOUSE_EVENT_CLICK_STATE` and repeat the down/up pair. MoveOnly
  posts movement without a click. Live targeting is not yet validated.
- Display enumeration lives in `refresh_displays` (NSScreen with Y flip).
- Keep the stub in sync: any new `platform::` function needs a matching no-op
  in `stub.rs` (or platform-gated implementation).

## Adding a platform backend

1. Create `src/platform/<os>.rs` implementing the full API used by `mod.rs`,
   `ui/mod.rs`, `settings.rs` and `main.rs` (see `stub.rs` for the list).
2. Select it in `src/platform/mod.rs` with `#[cfg(target_os = …)]` and set
   `BACKEND_SUPPORTED = true`, `BACKEND_NAME`, and the default hotkey (use
   `Right Alt` on Windows/Linux).
3. Reuse `grid`, `input`, `state`, `config` untouched; only add tests for new
   platform-specific maths (DPI/scale conversions) in the backend module.
4. Update the roadmap/README/Permissions copy where it says “macOS-only”.

## Style & verification checklist

- Run `cargo fmt`, `cargo clippy --all-targets` (must be warning-free) and
  `cargo test`.
- New pure logic in `grid.rs`/`input.rs`/`config.rs` should come with unit
  tests; the input and layout tests encode the product rules above.
- Live behaviour remains required evidence, not something compilation, unit
  tests or screenshots establish. When authorized to validate on real
  displays, check that the overlay opens on the display under the pointer,
  covers it exactly at each scale, stays click-through/non-activating across
  Spaces and full-screen apps, that staged input highlights then acts at the
  matching subcell within that display, `Esc` dismisses, the hotkey/Enable
  switch behave as documented, and repeats/restoration do not leak keys. Note
  that while open the native tap consumes mapped global keystrokes.
- Keep the GPL-3.0-or-later headers/metadata intact; third-party assets need
  their license recorded (fonts: `assets/fonts/OFL.txt`).
- Commit messages: short imperative subject (`Add …`, `Fix …`); the repository
  is licensed GPLv3. Do not commit, push, reset, stash or discard changes
  merely to make `git status` clean without the user's authorization.
