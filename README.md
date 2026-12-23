# K2M — keyboard two mouse

**A keyboard-driven cursor designed around macOS.** One tap of a modifier
opens a full-display coordinate grid on the monitor under your pointer. Ten
columns and thirty rows divide the display into 300 cells; each cell opens a
3 × 10 subgrid for the final 10 × 30 placement. A highlighted subcell is ready
for an action, never an accidental click.

![The K2M overlay with column D, row D and subcell G highlighted](docs/screenshots/overlay-highlighted.png)

K2M is small on purpose: quick to open, quick to read, and gone the moment you
are done. The overlay is intended to stay **click-through** and non-activating,
above normal windows, full-screen apps and across Spaces. The native macOS
window configuration and input handling are implemented; live validation is
still pending.

> **Status:** macOS has a native CoreGraphics backend whose keyboard event tap,
> hotkey, click-through/non-activation and physical target placement have
> **not been validated on live hardware yet**. The grid, input state machine,
> settings window and overlay renderer are platform independent. Windows and
> Linux compile against an unsupported stub with no native input; real
> backends are on the roadmap.

---

## How it works

1. **Summon** — press the enabled hotkey (`Right Cmd` by default) to open the
   grid on the monitor that contains the pointer. Press it again, or `Esc`, to
   dismiss without acting.
2. **Pick a column, then a row** — columns run `A S D F G H J K L ;` left to
   right; rows run `Q` through `/` top to bottom. The white corner keycaps
   show each cell's physical pair, such as `A Q` at the top-left and `; /` at
   the bottom-right.
3. **Highlight a subcell** — the chosen cell reveals a three-row, ten-column
   subgrid. Type its physical key to highlight it. This third key only
   highlights, even when it is an action letter.
4. **Act once ready** — once a subcell is highlighted, use the fourth-key
   actions below. Space or Enter moves the pointer to that subcell's centre
   without clicking; the click actions target the same subcell.

| Ready-state key | Action                                  |
| --------------- | --------------------------------------- |
| `G`             | Left click                             |
| `H`             | Right click                            |
| `D`             | Double click                           |
| `T`             | Triple click                           |
| `M`             | Middle click                           |
| `B`             | Back (user-facing mouse button 4)       |
| `F`             | Forward (user-facing mouse button 5)    |
| `Space` / `↵`   | Move the pointer only                  |
| `Backspace`     | Step back: subcell, then row, then column |
| `Esc`           | Dismiss without acting                 |

The same physical letters change role by stage: `G` can be a column, `H` a row
and `D` a subcell before it becomes an action. While choosing a subcell, an
action letter highlights rather than acts; repeating it is a separate fourth
press. Back and Forward map to raw CoreGraphics buttons 3 and 4, distinct from
the user-facing mouse buttons 4 and 5.

The native backend is designed to ignore key repeats while open and drop
lingering repeats of keys it consumed after closure, so holding a key does not
skip highlights or leak into the underlying app. While open it consumes mapped
keys, including invalid ones; keys the tap ignores still reach other apps.
These repeat and consumption safeguards await live validation.

Looking for the settings window? See the [General page](docs/screenshots/settings.png)
and [Appearance page](docs/screenshots/settings-appearance.png).

## Features

- **Monitor-aware overlay** — implemented to open on the display under the
  pointer, sized to that display's resolution and scale. The macOS window
  configuration is intended to cover the exact display frame at screen-saver
  level, join all Spaces and full-screen auxiliary contexts, and let clicks
  through. Live validation of the native window and pointer events is pending.
- **Polished settings window** with five pages:
  - **General** — hotkey (`Right Cmd`, `Right Opt`, `Right Ctrl`), master
    enable switch that pauses the hotkey and prevents opening, a staged
    quick-start guide, and an “Open grid now” control with the current overlay
    display, column/row readout and last reported action. The control's
    intended behavior is click-through without activation; it is disabled
    while K2M is paused.
  - **Appearance** — five accent palettes (Ion, Mint, Ember, Orchid, Rose),
    backdrop opacity from 10% to 96% inclusive, fade-in animation and a static
    illustration painted by the actual overlay renderer. The illustration
    shows D / D with subcell `(4, 1)` and does not follow keyboard selection.
    Accent is settings-only; the overlay uses fixed column tints. The sidebar
    legend and bloom controls are gone.
  - **Actions** — click and move actions, the three-step highlight and
    fourth-key gate, coordinate-key roles and qualified repeat behavior.
  - **Permissions** — live Accessibility status with buttons to request access
    or open System Settings, event-tap diagnostics and the detected displays
    (resolution, scale, main/built-in badges, full-display grid target).
  - **About** — white corner labels, staged gating, symmetric tints,
    implementation status/roadmap, licensing and credits.
- **Overlay design** — a full-display backdrop with mirrored orange to
  yellow-green and pale-green column tints, a ten-by-thirty-cell grid, white
  physical-key labels and a three-by-ten subgrid in the chosen cell. No
  sidebar, decorative chrome, legend, glow or badges.
- **Persistent preferences** — every change applies immediately and saves to
  JSON (debounced while dragging sliders, flushed on exit). Writes use a
  sibling temporary file and rename for atomic replacement.
- **Bundlable** — `scripts/bundle.sh` produces a signed `K2M.app` with a
  procedurally rendered icon.

## Requirements

- macOS 11 or newer (Apple silicon or Intel).
- [Accessibility access](#accessibility-permission) for K2M (or for the
  terminal/editor when running from source).
- For building: Rust **1.95+** (edition 2024). `scripts/bundle.sh` also needs
  the Xcode command line tools (`iconutil`, `sips`, `codesign`).

## Build & run

```sh
# Run straight from source (development build)
cargo run --release

# Run the test suite
cargo test

# Build a proper K2M.app in dist/
scripts/bundle.sh

# Build, copy to /Applications and optionally launch
scripts/bundle.sh --install --open
```

`K2M_SIGN_IDENTITY="Developer ID Application: …" scripts/bundle.sh` signs the
bundle with your own identity. Without it the bundle is signed ad-hoc.

The first time K2M runs, open the **Permissions** page in the app and grant
Accessibility access.

### Running from a terminal

macOS attributes Accessibility permission to the *responsible* app. When you
start K2M with `cargo run` (or from an editor), that is your terminal (Terminal,
iTerm, VS Code, …). Add that app under **System Settings → Privacy & Security →
Accessibility**, then relaunch K2M. A bundled `K2M.app` only needs to be added
once.

Rebuilding an ad-hoc-signed `K2M.app` changes its code signature, so macOS may
ask you to toggle Accessibility off and on again after each rebuild. Signing
with a stable certificate avoids that.

### Accessibility permission

K2M uses Accessibility to listen for modifier-only hotkey transitions and
coordinate/action keys through a session `CGEventTap`, and to post the pointer
movement and click you asked for. The implementation attempts to re-enable the
tap after system timeouts. Accessibility status and tap-installation
diagnostics are surfaced in the app. Whether those events behave correctly
with a real keyboard, mouse and display is still pending live validation; the
pure input and geometry rules are covered by unit tests.

## Command line

```text
k2m [OPTIONS]

  --screenshot <DIR>     Render five settings pages and six actual overlay
                         states to PNGs in DIR, then exit. Never touches your
                         saved settings. (Also: K2M_SHOT_DIR=<DIR>.)
  --export-icon <FILE>   Write the 1024×1024 app icon as a PNG and exit.
  -h, --help             Show help.
  -V, --version          Show the version.
```

`--screenshot` (or `K2M_SHOT_DIR=<dir>`) is the visual regression harness. It
steps through the five settings pages and six actual overlay captures: empty,
column selected, subgrid open, subcell highlighted, minimum backdrop opacity
and maximum backdrop opacity. It saves PNGs and exits without installing the
keyboard tap or writing the config file. The settings Appearance illustration
is a separate, static painting that uses the actual overlay renderer; it is
not a live pointer or keyboard handle.

Output names are never overwritten. Each shot waits for matching viewport
geometry observations, requests a capture for that viewport only, and checks
that the saved RGBA pixels round-trip losslessly before advancing. The
resulting exit status therefore covers the capture protocol and file
round-trip, not visual correctness. Review every PNG, check viewport sizes and
alpha as appropriate, and diagnose any renderer or window-configuration
warnings separately. These captures do not establish OS-level transparency,
click-through or pointer/keyboard behavior.

## Configuration

Settings are stored as JSON at:

```text
~/Library/Application Support/K2M/config.json
```

Missing fields use their defaults; unknown fields are ignored. Malformed JSON
falls back to the default configuration. Finite backdrop opacity outside the
inclusive `0.10`–`0.96` range is clamped; a nonfinite value reaching
sanitization is reset to the default `0.88`. Values inside the range, including
the old lower bound `0.55`, are preserved. The legacy `show_sidebar` and
`bloom` fields are still accepted and round-tripped for compatibility, but
have no visual effect.

## Roadmap

- **macOS physical validation** — verify the event tap, hotkey, click-through,
  nonactivation, exact display coverage and action targets on real hardware.
- **Windows** — planned native hooks backend, with `Right Alt` as the planned
  default hotkey. The current non-macOS stub does not provide input handling.
- **Linux · X11** — planned XTEST/XInput backend.
- **Linux · Wayland** — planned research into portal and virtual-input
  protocols where the compositor allows them.
- **Free mode, drag & drop and scrolling** — future exploration; not available
  in this redesign.

The grid engine, input state machine, shared state and UI are platform
independent. Each real backend would adapt physical events to that interface.

## Project layout

```text
src/
  main.rs            CLI flag parsing, logging, eframe bootstrap
  action.rs          Action keys, labels and descriptions
  config.rs          Preferences, serde defaults, sanitising, JSON load/save
  grid.rs            Shared full-display 10×30 geometry, 3×10 subcells, targets
  input.rs           Pure column → row → subcell → action state machine
  state.rs           Shared configuration, overlay session, sequence, feedback, status
  overlay.rs         Full-display renderer and static settings illustration
  theme.rs           Colours, fonts, dark style
  icon.rs            Procedural app icon renderer
  ui/
    mod.rs           eframe::App, deferred overlay viewport, autosave, screenshots
    page.rs          The five settings pages
    settings.rs      Navigation rail and page content
    widgets.rs       Custom-painted buttons, toggles, sliders, icons, logo
  platform/
    mod.rs           Backend selection and shared result/status types
    macos.rs         Native CoreGraphics/AppKit backend; live validation pending
    stub.rs          Unsupported no-input stub for other operating systems
assets/fonts/        Inter and JetBrains Mono (SIL OFL 1.1)
packaging/Info.plist Template used by scripts/bundle.sh
scripts/bundle.sh    Builds and signs dist/K2M.app
docs/screenshots/    Images used in this README
```

See [AGENTS.md](AGENTS.md) for architecture invariants and contributor notes.

## License

K2M is free software: you can redistribute it and/or modify it under the terms
of the **GNU General Public License v3.0 or later** (GPL-3.0-or-later). See
[LICENSE](LICENSE) for the full text.

Copyright © 2026 K2M contributors.

Bundled typefaces: **Inter** © 2016 The Inter Project Authors and **JetBrains
Mono** © 2020 The JetBrains Mono Project Authors, both licensed under the SIL
Open Font License 1.1 — see [assets/fonts/OFL.txt](assets/fonts/OFL.txt).
