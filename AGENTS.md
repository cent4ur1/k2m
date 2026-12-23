# AGENTS.md — working on K2M

Guidance for automated agents and new contributors. Read this before changing
code; it explains the invariants that keep the renderer, the input backend and
the settings window in agreement.

## What this project is

**K2M** (“keyboard two mouse”) is a keyboard-driven cursor-control app. The
product name is always **K2M** — do not rename it, and do not call it
“Mouseless”. Its core interaction is fixed:

- A hotkey (`Right Command` on macOS; `Right Alt` is the planned default for
  Windows/Linux) opens a fullscreen overlay **only on the monitor where the
  pointer currently is**.
- The overlay shows a large square **26 × 26** grid: columns `A`–`Z` left to
  right, rows `A`–`Z` top to bottom.
- The **column letter is typed first, then the row letter**. `A` `A` is the
  top-left cell, `Z` `Z` the bottom-right. The coordinate letters and the
  action letters share the same A–Z keys; the first two complete letters are
  always the coordinate, and only a third key is an action.
- Actions: `G` left click, `H` right click, `D` double, `T` triple, `M` middle,
  `B` back, `F` forward, `Space`/`Return` move only. `Backspace` steps back,
  `Esc` closes. Keys are swallowed while the grid is open; auto-repeat is
  ignored.
- While the grid is open the overlay is click-through, non-activating and
  above normal windows/full-screen apps/Spaces.

The current release targets **macOS first**. Windows and Linux must keep
compiling through `src/platform/stub.rs` (preview-only settings window) but
their real backends are future work.

## Commands

```sh
cargo build                     # debug build
cargo test                      # unit tests (pure logic, no display needed)
cargo clippy --all-targets      # keep this warning-free
cargo fmt                       # formatting
cargo run --release             # run live (installs the keyboard tap)

# Visual regression: renders every settings page + 4 overlay states to PNGs,
# never touches the config file, never installs the key tap.
K2M_SHOT_DIR=/tmp/k2m-shots cargo run
./target/debug/k2m --screenshot /tmp/k2m-shots

# Bundle K2M.app (release build, procedural icon, ad-hoc/identity signature)
scripts/bundle.sh [--install] [--open]
K2M_SIGN_IDENTITY="Developer ID Application: …" scripts/bundle.sh
```

After any UI or overlay change, run the screenshot harness and **look at the
PNGs** (settings-general/appearance/actions/permissions/about and
overlay-empty/column/selected/compact). Update the images in
`docs/screenshots/` when the design changes in a user-visible way.

## Architecture map

| File | Responsibility |
| --- | --- |
| `src/main.rs` | CLI parsing (`--screenshot`, `--export-icon`, `--version`, `--help`), logging, eframe bootstrap, icon. |
| `src/action.rs` | `Action` enum, key letters, human labels/descriptions. |
| `src/config.rs` | `Hotkey`, `Accent`, `Config`; serde defaults, `sanitized()`, JSON load/save, `Config::path()`. |
| `src/grid.rs` | **Pure** geometry: `DisplayRect`, `OverlayLayout`, `overlay_layout`, `cell_center`, `target_point`, `find_display`. |
| `src/input.rs` | **Pure** state machine: `Sequence`, `Key`, `press()` returning `InputResult` (`None`, `Updated`, `Rejected(msg)`, `Action(Action)`, `Dismiss`). |
| `src/state.rs` | `SharedState` behind `Arc<Mutex<…>>`: config, open overlay session, sequence, feedback, runtime status, cached egui ctx. Helpers `notify`/`notify_after_unlock`. |
| `src/platform/mod.rs` | Selects and re-exports the target backend; defines the `Shared` handle type. Each backend exports `BACKEND_SUPPORTED`, `BACKEND_NAME`, `OVERLAY_TITLE`, `start`, `accessibility_trusted`, `perform_action`, `configure_overlay_window`, … |
| `src/platform/macos.rs` | `CGEventTap` on a background run loop, permission prompt/polling, `CGEvent` mouse synthesis, `NSScreen` display enumeration, AppKit overlay window configuration. |
| `src/platform/stub.rs` | No-op backend with the same API for non-macOS targets. |
| `src/theme.rs` | Palette constants, accent colours, font constructors, `setup(ctx)` (fonts + dark style), `card_shadow()`. |
| `src/overlay.rs` | Custom-painted overlay (`OverlayFrame`, `show(ui, &frame) -> bool` animating). |
| `src/icon.rs` | Procedural 1024px RGBA icon renderer shared by `--export-icon` and the window icon. |
| `src/ui/mod.rs` | `K2mApp` (`eframe::App`), `Snapshot`, deferred overlay viewport, status refresh, debounced save, screenshot driver. |
| `src/ui/page.rs` | `Page` enum (General, Appearance, Actions, Permissions, About): nav labels, titles, subtitles, slugs. |
| `src/ui/settings.rs` | Rail + header + manual-scrolling body, five page functions, helpers (`card`, `setting_toggle`, `keycap`, `badge`, `callout`), mini appearance preview. |
| `src/ui/widgets.rs` | Custom-painted controls: `toggle`, `segmented`, `swatches`, `slider`, `button`, `nav_item`, `paint_logo`, `paint_keycap`, `paint_icon`, `radial_glow`. |

### Invariants and gotchas

- **One layout for drawing and clicking.** `overlay::show` and the input handler
  in `macos.rs` both call `grid::overlay_layout(width, height, show_sidebar)`.
  Never hard-code positions in either place; change `grid.rs` and its tests.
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
- **Screenshots.** The driver in `ui/mod.rs` uses
  `ctx.request_screenshot(cb)` for the root window and, inside the overlay
  viewport callback, `ViewportCommand::Screenshot` with an
  `Arc<Mutex<Option<PathBuf>>>` handoff. RGBA bytes come from
  `image.as_raw()`.
- **Fonts.** Inter/JetBrains Mono are embedded from `assets/fonts/` (all
  six faces) and registered as named families (`"Inter Medium"`,
  `"Inter SemiBold"`, `"Inter Bold"`, `"Mono Bold"`, …) with `egui-icons` as
  fallback. Prefer `theme::font_*` helpers over ad-hoc `FontId`s.
- **No binary artwork in source.** The icon is rendered by `src/icon.rs`.

### macOS implementation notes (`src/platform/macos.rs`)

- `start(shared)` spawns a permission watcher (prompts once with
  `AXIsProcessTrustedWithOptions`, polls trust, installs the tap when granted
  and retries on failure) and the tap run loop.
- Tap: `CGEventTap::new(Session, HeadInsertEventTap, Default, …)` for
  `KeyDown`, `KeyUp`, `FlagsChanged`, `TapDisabledByTimeout`,
  `TapDisabledByUserInput`. Swallow with `CallbackResult::Drop`. Re-enable via
  `CGEventTapEnable` when the system disables the tap.
- Hotkey detection is in `FlagsChanged`: match the right-side keycode
  (`RIGHT_COMMAND` = 54, `RIGHT_OPTION` = 61, `RIGHT_CONTROL` = 62) and its flag
  transition; toggle only on press.
- `perform_action` posts a `MouseMoved` event to the target point, then
  click down/up pairs at `CGEventTapLocation::HID`. Left/right use the dedicated
  `LeftMouse*`/`RightMouse*` types; middle/back/forward use
  `OtherMouseDown`/`OtherMouseUp` with `CGMouseButton::Center` and
  `MOUSE_EVENT_BUTTON_NUMBER` fields 2, 3 and 4 respectively. Double and triple
  clicks set `MOUSE_EVENT_CLICK_STATE` and repeat the down/up pair.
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
- Verify live behaviour on real displays when touching `macos.rs` or
  `overlay.rs`: overlay opens on the display under the pointer (check the
  `K2M overlay covering display at CG …` log line), a coordinate moves/clicks
  at the matching point (`K2M <Action> at (x, y) for coordinate …`), `Esc`
  closes, hotkey toggles. Be mindful that while the overlay is open the app
  swallows global keystrokes.
- Keep the GPL-3.0-or-later headers/metadata intact; third-party assets need
  their license recorded (fonts: `assets/fonts/OFL.txt`).
- Commit messages: short imperative subject (`Add …`, `Fix …`); the repository
  is licensed GPLv3 and should be left with a clean `git status`.
