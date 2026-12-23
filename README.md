# K2M — keyboard two mouse

**A keyboard-driven cursor for macOS.** One tap of a modifier opens a 26 × 26
coordinate grid on the display your pointer is already on. Two letters pick a
cell, a third key decides what happens there. No mouse, no hunting for icons.

![The K2M overlay with column M and row A selected](docs/screenshots/overlay.png)

K2M is small on purpose: quick to open, quick to read, and gone the moment you
are done. The overlay stays **click-through**, never takes focus, and works
above normal windows, full-screen apps and across Spaces.

> **Status:** macOS is fully supported today. The grid engine, input state
> machine, settings window and overlay renderer are platform independent;
> Windows and Linux backends are on the roadmap and currently compile as
> preview-only stubs.

---

## How it works

1. **Summon** — press the hotkey (`Right Cmd` by default) to open the grid on
   the monitor that contains the pointer. Press it again, or `Esc`, to close.
2. **Pick a cell** — columns run `A`–`Z` left to right, rows run `A`–`Z` top to
   bottom. The column is typed first, then the row. `A` `A` is the top-left
   cell, `Z` `Z` the bottom-right one.
3. **Act** — a third key fires an action at the centre of that cell.

| Key         | Action                           |
| ----------- | -------------------------------- |
| `G`         | Left click                       |
| `H`         | Right click                      |
| `D`         | Double click                     |
| `T`         | Triple click                     |
| `M`         | Middle click                     |
| `B`         | Back (mouse button 3)            |
| `F`         | Forward (mouse button 4)         |
| `Space` / `↵` | Move the pointer only           |
| `Backspace` | Step back one letter             |
| `Esc`       | Close without acting             |

`G`, `H`, etc. are letters like any other: while the coordinate is incomplete
they are read as column or row letters (column `G`, row `H`, …). Holding a key
down registers once, so a stray key repeat can never skip a cell. While the
grid is open every keystroke is swallowed so nothing leaks into the app
underneath.

Looking for a feel of the settings window? See
[docs/screenshots/settings.png](docs/screenshots/settings.png) and
[docs/screenshots/settings-appearance.png](docs/screenshots/settings-appearance.png).

## Features

- **Monitor-aware overlay** — the grid opens on the display under the pointer,
  sized for that display's resolution and scale, with exact per-display window
  placement (`NSScreenSaverWindowLevel`, joins all Spaces, full-screen
  auxiliary, mouse passthrough).
- **Polished settings window** with five pages:
  - **General** — hotkey (`Right Cmd`, `Right Opt`, `Right Ctrl`), master
    enable switch, quick-start guide, “Open grid now” preview button with live
    coordinate readout and the last executed action.
  - **Appearance** — five accent palettes (Ion, Mint, Ember, Orchid, Rose),
    scrim opacity, sidebar legend toggle, fade-in animation, accent bloom and
    a live miniature preview.
  - **Actions** — every action and keycap, plus behaviour while the grid is
    open.
  - **Permissions** — live Accessibility status with buttons to request access
    or open System Settings, event-tap diagnostics and the detected displays
    (resolution, scale, main/built-in badges, grid target).
  - **About** — coordinate examples, roadmap and credits.
- **Overlay design** — column/row highlight bands, crosshair, glowing selected
  cell with its coordinate, A–Z header ticks, a sidebar with coordinate tiles,
  progress pips and the action legend, a contextual status pill, and a compact
  layout for small displays or when the sidebar is hidden.
- **Persistent preferences** — every change applies immediately and saves to
  JSON (debounced while dragging sliders, flushed on exit).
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

K2M uses Accessibility for exactly two things: watching for the hotkey/letters
while the grid is open (a `CGEventTap`), and synthesizing the pointer movement
and click you asked for. Nothing is logged to disk by default and nothing ever
leaves the machine. If macOS disables the event tap because of a timeout, K2M
re-enables it automatically.

## Command line

```text
k2m [OPTIONS]

  --screenshot <DIR>     Render every settings page and several overlay states
                         to PNGs in DIR, then exit. Never touches saved settings.
  --export-icon <FILE>   Write the 1024×1024 app icon as a PNG and exit.
  -h, --help             Show help.
  -V, --version          Show the version.
```

`--screenshot` (or `K2M_SHOT_DIR=<dir>`) is the visual regression harness: it
steps through the five settings pages and four overlay states, saves the raw
framebuffer images and exits. It does not install the keyboard tap and never
writes the config file.

## Configuration

Settings are stored as JSON at:

```text
~/Library/Application Support/K2M/config.json
```

Missing or unknown fields fall back to sensible defaults, and out-of-range
values (for example a scrim opacity outside 0.55–0.96) are clamped on load.

## Roadmap

- **Free mode** — move the pointer without opening the grid at all.
- **Drag & drop and scrolling** — grab, drop and scroll from the keyboard.
- **Windows** — native hooks backend, with `Right Alt` as the default hotkey.
- **Linux · X11** — XTEST/XInput backend.
- **Linux · Wayland** — portal and virtual-input protocols where the
  compositor allows them.

All of these reuse `src/grid.rs`, `src/input.rs`, `src/state.rs` and the UI;
only the platform backend changes.

## Project layout

```text
src/
  main.rs            CLI flag parsing, logging, eframe bootstrap
  action.rs          Action keys, labels and descriptions
  config.rs          Preferences, serde defaults, sanitising, JSON load/save
  grid.rs            Pure 26×26 layout maths and pointer target mapping
  input.rs           Coordinate/action state machine
  state.rs           Shared state between the UI and platform backend
  overlay.rs         Fullscreen overlay renderer (custom-painted egui)
  theme.rs           Colours, fonts, dark style
  icon.rs            Procedural app icon renderer
  ui/
    mod.rs           eframe::App, deferred overlay viewport, autosave, screenshots
    page.rs          The five settings pages
    settings.rs      Navigation rail and page content
    widgets.rs       Custom-painted buttons, toggles, sliders, icons, logo
  platform/
    mod.rs           Backend selection and shared result/status types
    macos.rs         CoreGraphics/AppKit backend (event tap, CGEvent, NSScreen)
    stub.rs          Preview-only backend for other operating systems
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
