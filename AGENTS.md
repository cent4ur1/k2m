# AGENTS.md — working on Keyboard to Mouse

Guidance for automated agents and contributors. Read it before changing the
input policy, overlay, native backend or settings. Keep behavior that is
implemented in source distinct from behavior that has been validated on a
real Mac: compilation, unit tests and rendered screenshots cannot establish
hardware input, permission, focus or pointer behavior.

## What this project is

**Keyboard to Mouse**, abbreviated **K2M** in the interface, binary and
bundle, is a keyboard-driven pointer tool. **macOS is the only supported
platform.** Its native backend uses a CoreGraphics event tap and synthesized
mouse events. Linux and Windows compile only the unsupported
`src/platform/stub.rs`; they have no native input and are not preview
backends. Do not promise native backends or free drag/scroll support.

The stable, documented flow is **Standard** mode:

- Tapping the configured grid modifier alone (default `Right Command`) opens
  the full-display grid for the pointer's display; tapping it again closes
  the grid. **Enabled** must be on. `Esc` dismisses without acting.
- Geometry is shared with `grid.rs`: ten column keys `A S D F G H J K L ;`
  across the display and thirty row keys from `Q W E R T Y U I O P` through
  `A S D F G H J K L ;` and `Z X C V B N M , . /`. The selected cell shows a
  three-row × ten-column subgrid using the same physical QWERTY keys.
- Input is **column → row → subcell**. In Standard mode a third key `G`
  immediately left-clicks and `H` immediately right-clicks. Any other valid
  third key highlights an action-ready subcell and waits for a fourth key:
  `G` left, `H` right, `D` double, `T` triple, `M` middle, `B` back, `F`
  forward. `Space`/`Enter` move to the subcell centre without clicking and
  only when action-ready. `Backspace` steps back subcell → row → column.
  Detail belongs in `input.rs`; a backend must not invent a second priority
  order.

**Quick and Hover are wired in source but not live-validated.** The settings,
config/state gates, pure policy modules and `macos_runtime.rs` consume the
Quick modifier/button pair and the fresh-press toggle Hover model described
below. Keep those layers consistent and inspect the native event paths when
changing them; bare policy tests do not establish hardware dispatch. Old
hold-to-move Hover behavior is not evidence for this model, and the old Quick
modifier-only release is not evidence for a mouse-button trigger.

No hardware/live validation has been recorded in this repository yet. See
[Documentation and verification](#documentation-and-verification) for what
is still unproven.

## Commands

```sh
cargo build
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo run --release                 # launches the native path; may install a tap

# Renders 5 settings pages and 6 overlay states without touching config or the tap.
./target/debug/k2m --screenshot /tmp/k2m-shots-unique

scripts/bundle.sh [--install] [--open]
K2M_SIGN_IDENTITY="Developer ID Application: …" scripts/bundle.sh
```

`Cargo.toml` declares Rust edition 2024 and `rust-version = "1.95"`. CI
currently installs Rust 1.100.0 and runs the three checks above. CI is
compile/unit-test evidence only; its six runner rows do not represent six
backends. Do not say formatting or tests live-validate macOS input.

The bundle script builds `dist/K2M.app` from the release binary, using the
Xcode Command Line Tools (`sips`, `iconutil`, `codesign`). It signs ad hoc by
default unless `K2M_SIGN_IDENTITY` is set. Packaging is not proof of
Developer ID signing, notarization or a published release. Package version
0.1.0 is likewise not a release claim.

## Architecture map

| File | Responsibility |
| --- | --- |
| `src/main.rs` | CLI ( `--screenshot`, `--export-icon`, help/version), logging and eframe bootstrap. |
| `src/action.rs` | Action definitions and labels. |
| `src/config.rs` | `Hotkey`, click modes, Quick fields, `Accent`, hover bindings and `Config`; serde defaults, candidate validation, sanitization, private snapshot JSON load/save and path. |
| `src/grid.rs` | Pure geometry: `DisplayRect`, layout and subcell geometry, `target_point` including display origin, display lookup. |
| `src/input.rs` | Pure key state machine. `Sequence` holds column/row/subcell; its return values distinguish update, action, dismissal and asked-to-finish feedback. |
| `src/hover.rs` | Pure hover bindings: direction parsing, aliases, per-direction and cross-direction validation, reserved `G`/`H`, sanitization. |
| `src/state.rs` | Shared runtime state behind a mutex: config, overlay session, input, hover activity, status/displays and repaint context. |
| `src/platform/mod.rs` | Target selection and shared backend boundary. |
| `src/platform/macos.rs` | macOS event tap, native input dispatch, CoreGraphics events, NSScreen discovery and AppKit overlay configuration. **Not live-validated.** |
| `src/platform/macos_input.rs` | Pure macOS gesture policy: hardware keycodes for six side-specific modifiers, `ModifierGesture` clean-solo-release detection, and `HoverMotion` direction toggle policy, with tests. |
| `src/platform/tray.rs` | macOS status-bar/tray setup and the one-shot Open settings request. |
| `src/platform/stub.rs` | No-input unsupported backend for non-macOS builds; mirrors the platform API. |
| `src/theme.rs` | Palette, accents, embedded font families and egui style setup. |
| `src/overlay.rs` | Actual grid renderer and the static settings illustration derived from it. |
| `src/icon.rs` | Procedural icon shared by export and windowing. |
| `src/ui/mod.rs` | `K2mApp`, snapshot/status refresh, overlay viewport, debounced save and screenshot driver. |
| `src/ui/page.rs` | The five pages: General, Appearance, Actions, Permissions, About. |
| `src/ui/settings.rs` | Page bodies, cards, controls and explanatory copy. |
| `src/ui/widgets.rs` | Custom-painted buttons, toggles, segmented control, swatches, slider, navigation and logo. |
| `src/ui/capture.rs` | Screenshot request/ticket state machine, accepted RGBA checks and PNG verification. |
| `src/ui/` (remaining) | Supporting UI helpers. |

## Invariants and gotchas

### Geometry, focus and the overlay

- **One layout for drawing and clicking.** Renderer and backend consume
  `grid::overlay_layout(width, height)` and the same subcell geometry and
  `target_point`, including the selected display's origin. `subcell_rect` and
  `subcell_center` are production geometry; the test-only `cell_center`
  describes whole cells, not click targets. Do not restore the removed
  sidebar parameter. Change geometry and its tests in `grid.rs`, not a copy
  in the backend.
- **Coordinate spaces.** CoreGraphics global rectangles have a top-left Y-down
  origin. AppKit window frames are bottom-left and anchored to the primary
  display: the `NSScreen` whose origin is `(0, 0)`, not `mainScreen`.
  `refresh_displays` flips NSScreen Y against the primary display's height;
  `configure_overlay_window` applies the AppKit frame with
  `setFrame_display`. Mixed 1×/2× or off-primary displays remain a live
  validation target.
- **Lock discipline.** `SharedState` is behind a mutex. Never call egui while
  holding it: copy the repaint context, drop the guard, then notify. The event
  tap runs on its own run-loop thread; UI runs on the main thread. Backend
  code must not make blocking UI calls inside a tap callback.
- **Overlay viewport.** `ui/mod.rs` calls `ctx.show_viewport_deferred` every
  frame. Its callback is replaced each frame, capturing the current session
  and state. Keep the `ViewportBuilder` constant except `visible`, `position`
  and `inner_size`; changing other fields recreates the window. Native window
  lookup uses the title in `platform::OVERLAY_TITLE` (`"K2M Overlay"`).
- **egui 0.38.** `eframe::App` uses `fn ui(&mut self, ui: &mut egui::Ui,
  &mut eframe::Frame)`, not `update`. Use `ctx.all_styles_mut`,
  `ctx.set_visuals_of(Theme::Dark, …)` and
  `ctx.set_theme(ThemePreference::Dark)`. APIs include `Frame::new()`,
  `Margin::same(i8)`, `CornerRadius::same(u8)`, `ColorImage::resolution()` and
  `Ui::scope_id()`.
- **Painting is not a live proof.** The overlay is intended to be
  click-through, non-activating and available above normal windows and across
  Spaces/full-screen apps. Those are required physical checks, not facts
  established by an egui screenshot.

### Input and macOS event handling

- Side matters. The six configurable modifiers are left/right Command,
  Option and Control, identified by hardware keycode; generic CG modifier
  flags alone do not distinguish sides. Keep side-specific recognition in
  `macos_input.rs`. `ModifierGesture` records held modifiers/non-modifier
  keys and fires a configured modifier only after a clean solo release; a
  chord, intervening key, repeated edge, unseen press or tap gap invalidates
  the candidate. `reset()` requires all observed keys to be released before
  another hotkey can fire.
- A pure gesture module being declared is not proof the live tap calls it.
  When wiring it, feed `FlagsChanged`, non-modifier key down/up and gap/reset
  events consistently. Preserve its tests and check the integration path.
- `HoverMotion` is the new toggle policy: a fresh press on the active
  direction stops motion, a different direction switches and an idle press
  starts. It does not disable hover mode itself. Any timer, scroll/motion
  event source, reset on activation, `Esc` behavior and persisted toggle must
  be checked in the live handler and Settings together. Old held/repeat
  16 px steps are not evidence that this policy is wired. Pick one model,
  implement it in both places and document only that model.
- Quick click mode needs the same care. Config validation requires a
  physically same-side modifier/button pair and distinct grid, Quick and
  hover modifiers. Before documenting a trigger, confirm actual down/up
  handling, click suppression, third-key behavior and whether the mouse
  button opens the grid at all. A tooltip/setting description is not proof of
  dispatch, and legacy comments are not proof of a finished workflow.
- When a sequence completes, resolve the exact display/subcell target and
  submit only the requested action through `perform_action_for_epoch`, tied to
  the input epoch that resolved it. Clear/reset input and pointer event state
  before posting `MouseMoved` and the down/up pair. The worker checks queued
  authorization before acquiring the posting gate and holds its guard across
  the full move and click attempt, including release.
  Left/right use `LeftMouse*`/`RightMouse*`; middle, Back and Forward use
  `OtherMouseDown`/`OtherMouseUp` with CoreGraphics button state driven at
  `CGEventTapLocation::HID`. The internal event's mouse-button number and
  public button index differ; verify constants against the posting code and
  tests. Back/Forward are user-facing buttons 4/5. Double/triple clicks set
  `MOUSE_EVENT_CLICK_STATE`; move-only must not post a click. Repeats and
  consumed-key key-up restoration need explicit live checks.
- Keep the stub in sync with any platform API added by `macos.rs` and
  `platform/mod.rs`: no-op implementations may compile, but must not claim
  native support or silently start as a supported backend.
  `BACKEND_SUPPORTED` controls capability copy; normal startup reports the
  unsupported OS, while rendering/capture paths may still use the stub.
- AppKit window/tray calls, Accessibility trust, event-tap enable/disable
  recovery and tap installation are all native behaviors, not covered by
  pure tests. The tray is source-only: accessory process with no Dock/menu
  bar app menu, an `NSStatusItem` titled `Keyboard to Mouse`, and a menu with
  Open settings and Quit. The Open settings request is one-shot and
  repaint-driven. None of this is validated yet.

### Settings, configuration and state

- Settings widgets mutate `app.config`, then call
  `config_changed(ctx, immediate)`. It validates without rewriting: an
  invalid candidate restores the last accepted config, keeps the validation
  error for display and does not update shared state or save. An accepted
  candidate finishes its widget edit, becomes the new last accepted config,
  revokes the current input generation, updates shared state and notifies the
  overlay. A rejected edit must never overwrite unrelated valid settings.
  Toggles/segmented controls/swatches save immediately; slider drags use the
  debounced save (about 300 ms); `on_exit` flushes. Validation and persistence
  are separate: a failed write leaves the accepted config live and shows the
  save error. There is no rollback or automatic retry of a failed immediate
  save; another accepted edit (or exit) attempts to save again.
- Do not add a control with no backing field or runtime consumer. The visible
  Hover enable switch persists and gates the source backend alongside the
  Hover modifier. As with Quick, neither persistence nor source wiring is
  evidence of live input; check the control, config, state and runtime
  together before copying explanatory copy into public docs.
- Configuration is saved at
  `~/Library/Application Support/Keyboard to Mouse/config.json`, via a
  uniquely named private sibling, synced before replacement by rename.
  This prevents truncated or mixed writes through this save path, but does
  not fsync the parent directory or guarantee crash durability. If that file
  is absent, `Config::load_path` reads the old
  `~/Library/Application Support/K2M/config.json`; the next
  settings edit is written to the new canonical path and the old file is not
  removed. Malformed/missing JSON falls back to defaults; unknown fields are
  ignored for compatibility; legacy fields including
  `show_sidebar` and `bloom` are preserved for round-tripping but do not
  affect current geometry/painting. Defaults include Right Command grid,
  Standard mode, Left Command/Left click for Quick, Left Option Hover,
  `W, Up`/`A, Left`/`S, Down`/`D, Right`, enabled, Ion accent, 0.88 opacity
  and fade-in enabled. Re-read fields before asserting defaults; new
  switches can change this list.
- Painted backdrop opacity is finite and clamped to 0.10–0.96 inclusive
  (non-finite input becomes the 0.88 default). It is independent from the
  whole-window native AppKit alpha applied during an entrance fade. With
  fade-in enabled, sample alpha is monotonically eased over about 180 ms and
  `overlay::show` hands only the animation clock to native alpha rather than
  fading painted colours a second time; hiding resets the window alpha.
  This is source/unit-test evidence, not native compositor validation.
- Hover keys are one ASCII letter
  (case-insensitive) or a spelled arrow; empty, digits, modifiers and
  unknown names are invalid, `G`/`H` are reserved and keys must be unique
  within and across directions. Validation messages and sanitization tests
  live in `config.rs`/`hover.rs`.
- Appearance's five accents (Ion, Mint, Ember, Orchid, Rose) style the
  settings UI and illustrations; overlay column tints stay fixed. The
  appearance cell illustration is static, not a live keyboard preview.
  Public copy should not reintroduce sidebar, old bloom or fourth-key-only
  Standard behavior.
- Accessibility is checked live by the backend. Launching through Terminal/
  iTerm/editor may make that process the trusted app; a bundled app is
  separate. The UI can request trust and open System Settings, but never
  state it is already granted unless the API reports it, and never promise
  that a particular launch path or macOS version is approved.

### Screenshots and assets

- `src/ui/capture.rs` owns a ticket state machine driven by `App::ui` (root)
  and the deferred callback (overlay). Accept only finite, matching geometry
  observations; each window/ticket may take only its own screenshot. Reject
  duplicate, stale or wrong-token callbacks. A PNG must encode, decode and
  compare equal to accepted RGBA bytes before advancing. Preserve opacity
  restoration and cancellation on errors.
- The harness renders settings-general, settings-appearance,
  settings-actions, settings-permissions, settings-about, overlay-empty,
  overlay-column, overlay-subgrid, overlay-highlighted, overlay-min-opacity
  and overlay-max-opacity. It **never reads/writes config or installs an
  event tap**. Its equality check proves lossless delivery/encoding, not a
  correct page/ticket sequence, visual quality or OS compositing. Inspect
  every image after a UI or overlay change.
- Link only tracked, current screenshots in user docs. Do not embed the stale
  old captures or untracked output under `docs/screenshots/`; verify the
  actual paths before adding a Markdown image. Never cite screenshots as
  evidence that live input works.
- Inter and JetBrains Mono are embedded from `assets/fonts/` (all six faces),
  registered as named families in `theme.rs` with egui-icons fallback. Prefer
  `theme::font_*` helpers. No binary artwork is generated into source; the
  icon comes from `src/icon.rs`. Keep GPL-3.0-or-later notices/metadata and
  the font OFL license intact.

## Documentation and verification

- **Naming/support:** Use *Keyboard to Mouse* as the product name and K2M as
  its abbreviation. Do not rename or nickname the project. Say macOS-only and
  identify Linux/Windows as unsupported stubs wherever scope is mentioned.
- **Evidence ladder:** Source reading proves presence, not execution. CI and
  `cargo test` prove formatting and pure tests compile/pass. `--screenshot`
  proves the renderer delivered an image (and reduces no live risk). Only a
  recorded live test on a real Mac with the appropriate Accessibility grant
  proves hardware behavior. CI matrices and toolchain versions are not live
  tests; six runners are not six native backends.
- **Do not copy contradictory UI text into README or docs.** For Quick,
  Hover and the Hover switch, reconcile Settings copy with config, state and
  the dispatch handler. If they disagree, report the discrepancy rather than
  advertising unverified behavior. Source wiring does not replace live tests.
- When authorized to do live validation, record host macOS version and
  hardware, display arrangement and scales, accessibility status, and exact
  steps: grid appears on the pointer display, key stages/actions hit that
  target, all seven click actions and move-only behave as documented,
  dismissal and Backspace work, enabled/pause gates input, modifier tap does
  not leak/stick under chords/repeats/gaps, and
  focus/Spaces/full-screen/click-through behave as intended. Also check menu
  bar Open settings/Quit and permission transitions. If not performed, say
  so; do not imply validation from CI.
- Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and
  `cargo test` for every code change. Add pure tests for new policy and
  geometry. Keep this file's invariants and the user README current when
  behavior changes.
- Do not commit, push, reset, stash or discard others' changes without
  authorization. Preserve concurrent edits; inspect the diff before editing.
  When asked to commit, use a short imperative subject.
