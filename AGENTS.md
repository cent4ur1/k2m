# AGENTS.md — Key to Mouse (K2M)

## Overview

**Key to Mouse (K2M)** (`k2m`) is an open-source, GPL-3.0-or-later Rust desktop application that lets users control the mouse pointer entirely from the keyboard on **macOS**, **Windows 11**, and **Linux (X11 and Wayland)**.

This project is written completely from scratch. Never copy code from any earlier project or from any commercial product.

---

## Architecture & Module Layout

All platform-independent logic lives in pure, thoroughly unit-tested Rust modules. All OS-specific integration sits behind one shared platform interface (`src/platform/mod.rs`).

```text
k2m/
├── Cargo.toml
├── LICENSE                       # GPL-3.0-or-later
├── AGENTS.md                     # Architecture, rules, and implementation plan
├── README.md                     # User & contributor documentation
├── assets/
│   └── icons/
│       ├── k2m_icon.svg          # Original master SVG icon (unmodified)
│       ├── k2m_small.svg         # Solid pointer icon (16–32 px & tray, no characters)
│       ├── k2m_tray_template.svg # Solid monochrome pointer silhouette for macOS menu bar
│       ├── k2m.icns              # macOS app icon
│       ├── k2m.ico               # Windows icon (16–256 px)
│       ├── tray.png              # 32 px outlined tray icon (light & dark readable)
│       ├── tray_template.png     # 36 px @2x macOS template tray icon
│       └── linux/                # hicolor PNGs (16, 24, 32, 48, 64, 128, 256, 512)
├── docs/
│   ├── i18n/                     # Translated README files (zh-CN, es, fr, pt, ru, de, ja, ko)
│   ├── wayland.md                # Honest Wayland capability matrix & permissions
│   └── screenshots/              # Verified UI & overlay screenshots
├── scripts/
│   ├── generate_icons.sh         # Renders .icns, .ico, Linux PNGs, and tray icons
│   ├── build-macos.sh            # Builds binary + Key to Mouse.app bundle (no secrets/personal paths)
│   ├── build-linux.sh            # Builds Linux preview binary + icon/desktop staging
│   └── build-windows.ps1         # Builds Windows preview binary + staging directory
├── .github/
│   ├── ISSUE_TEMPLATE/
│   │   └── bug_report.yml        # Structured GitHub bug report form
│   └── workflows/
│       ├── ci.yml                # Build & test macOS/Linux/Windows (x64 & ARM64), read-only
│       └── ai-fix.yml            # Owner-only /fix workflow using Gemini API key -> PR
└── src/
    ├── main.rs                   # Entry point, CLI flags (including screenshot & Linux IPC helpers)
    ├── lib.rs                    # Library exports for unit & integration tests
    ├── icons.rs                  # Embedded icon PNG/ICO bytes & decoders
    ├── core/
    │   ├── mod.rs
    │   ├── keys.rs               # Logical key enums (Grid, SubGrid, Modifier, Hover, Action)
    │   ├── grid.rs               # 10x30 grid & 10x3 sub-grid geometry, colors, opacity, fade curve
    │   ├── tap.rs                # Solo modifier tap-and-release state machine
    │   ├── config.rs             # Persistent settings, defaults, conflict validation
    │   ├── state.rs              # Pure input engine (Idle, Grid Standard/Quick, Hover)
    │   └── logging.rs            # Local size-limited rotating logger (never logs keys/PII)
    ├── render/
    │   ├── mod.rs
    │   ├── canvas.rs             # Pure-Rust premultiplied RGBA software canvas primitives
    │   ├── overlay.rs            # Pixel-accurate translucent grid & sub-grid renderer
    │   └── egui_software.rs      # Pure-Rust egui ClippedPrimitive RGBA software rasterizer
    ├── ui/
    │   ├── mod.rs
    │   ├── settings.rs           # Square-cornered Settings window (5 tabs + live preview hooks)
    │   └── theme.rs              # Clean dark-neutral square-cornered UI palette & styling
    └── platform/
        ├── mod.rs                # Shared PlatformBackend trait, capabilities, launch dispatcher
        ├── keymaps.rs            # Pure cross-platform Windows VK and Linux evdev/X11 keymaps
        ├── macos/                # AppKit NSPanel overlay, CGEventTap, CGEvent mouse, tray, AX
        ├── windows/              # Win32 layered overlay, LL hooks, SendInput, DWM square window, tray
        └── linux/                # X11 (x11rb/XTest/XI2) + Wayland (wlr-layer-shell/evdev/uinput) + SNI tray + IPC
```

---

## Core Design Specifications

### 1. Overlay & Grid
- Full-screen, translucent, click-through, non-activating overlay on the display currently under the pointer. Square corners, no sidebar, no hint text on the overlay.
- **10 full-height columns**: `A S D F G H J K L ;`
- **30 rows per column**:
  `Q W E R T Y U I O P A S D F G H J K L ; Z X C V B N M , . /`
- Each cell displays its column key and row key in crisp thin white labels separated cleanly inside the cell, divided by thin white grid lines.
- **Clear by default + custom 5-color palette**: The overlay renders clear by default (no rainbow hue). Users can optionally enable 5 customizable column colors (`1`–`5`, left-to-right or mirrored) edited via vertical color swatches (single-click to select, double-click for hex `#RRGGBB`) and a square HSV color picker with RGB `0..255` sliders/inputs.
- **Opacity slider**: 10% (`0.10`) to 100% (`1.00`) with `10%`, `50%`, and `100%` presets, scaling the entire overlay including any enabled tints. At 10% the overlay is nearly transparent.
- **Fade-in animation & pop-up delay**: Optional fade-in animation (~160 ms ease-out) plus a configurable `0–1000 ms` pop-up delay slider (`overlay_delay_ms`, default `0 ms`) before showing the grid overlay (keys still register during the delay).

### 2. Input & Click Modes
- **3-key targeting**: Column key -> Row key -> Sub-grid key (`10 x 3` keyboard layout inside the chosen cell: `QWERTYUIOP` / `ASDFGHJKL;` / `ZXCVBNM,./`).
- **Modifier solo-tap**: Hotkeys can be Left or Right Command/Super, Option/Alt, or Control. They trigger **only** when pressed and released alone (no other key or mouse button pressed while held), preserving shortcuts like `Cmd+C` or `Cmd+Click`.
- **Standard mode**: After the 3 selection keys, pointer moves to the chosen sub-cell and waits for an action key:
  - `G`: left-click
  - `H`: right-click
  - `B`: middle-click
  - `D`: double-click
  - `T`: triple-click
  - `V`: back (mouse button 4)
  - `F`: forward (mouse button 5)
  - `Space`: move without clicking
- **Quick mode**: User chooses one modifier family (`Command`, `Option`, or `Control`; mixed pairs disallowed).
  - Left modifier solo-tap -> opens overlay in left-click mode.
  - Right modifier solo-tap -> opens overlay in right-click mode.
  - Click happens immediately upon pressing the 3rd (sub-grid) key.
  - Quick mode is explained only in Settings, never on the overlay.
- **Navigation**: `Backspace` steps back one selection; `Esc` closes the overlay.

### 3. Hover Mode
- Separate mode with its own solo-tap hotkey (default: **Left Option** / Left Alt) and configurable `0–1000 ms` activation delay (`hover_delay_ms`, default `0 ms`). Tap to enter; tap again or press `Esc` to leave (exiting is always immediate).
- Holding a direction key moves the pointer smoothly (with configurable **Pointer speed** and **Mouse acceleration** sliders); releasing stops movement and resets acceleration immediately.
- Holding `Space` + a movement key acts as the scroll wheel (Up scrolls up, Down scrolls down, Left/Right scroll horizontally), with a **Smooth scroll** toggle (touchpad-style smooth pixels vs. instant wheel steps) and a **Scroll speed** slider.
- `G` presses/releases the left mouse button (tap to left-click, hold `G` while moving to drag-click); `H` performs a right-click; `B` performs a middle-click (remaining in Hover mode).
- Optional **Hover Mode indicator box** toggle (`hover_show_indicator`, default on): shows a small, click-through, non-activating grey `"Hover Mode"` box at the top center of the active display's usable area (below the macOS menu bar / camera notch) while Hover mode is active, following the cursor across monitors.
- Default movement keys: **both** `WASD` and Arrow keys, presented side-by-side in two columns in Settings, with full user customization for Up, Down, Left, and Right.
- Conflict prevention: No overlap allowed between Grid and Hover hotkeys (including either side of a Quick modifier pair), or between Hover movement keys, `G`/`H`/`B`/`Space`, `Esc`, and duplicate directions.

### 4. Settings, Tray & Window Manager Behavior
- Square-cornered Settings window with 5 sections: **Introduction**, **General** (including OS Permissions), **Appearance**, **Actions**, **About**.
- Guides the user through OS-specific permissions (macOS Accessibility / Input Monitoring, Windows UIPI notes, Linux X11 / Wayland capabilities and permissions) inside **General**.
- Closing Settings (or `Cmd+W` on macOS) hides the window to the menu bar / system tray ("Open settings" and "Quit"); hotkeys continue working. Pressing `Cmd+Q` from the Settings window on macOS fully quits the application.
- **Tiling WM / AeroSpace safety (macOS)**:
  - Settings is a genuine `NSWindow` (`Titled | Closable | Miniaturizable | Resizable | FullSizeContentView`, `AXStandardWindow`) opened under `NSApplicationActivationPolicyRegular`, so AeroSpace keeps Settings pinned to its workspace and hides/tiles it properly when switching workspaces.
  - Closing Settings calls `orderOut` and switches back to `NSApplicationActivationPolicyAccessory` (menu bar only; hotkeys keep working).
  - Overlay is a borderless `NonactivatingPanel` (`canBecomeKey = false`, `canBecomeMain = false`, `ignoresMouseEvents = true`, `CanJoinAllSpaces | FullScreenAuxiliary | Stationary | IgnoresCycle`) and never calls `activate`, so opening the overlay never switches workspaces.

### 5. Logging, Privacy & Issue Reporting
- Local rotating log file (capped at <= 1 MB total across active + 1 rotated file).
- **Strict privacy invariant**: Never log typed keys, keycodes, window titles, screen contents, or personal paths/identifiers.
- No automatic network uploads. "Report a bug" opens the pre-filled GitHub bug report form URL in the default browser; "Show log file" reveals the local log directory/file.

---

## Engineering Rules

1. **Zero code copying**: Every line is newly authored under GPL-3.0-or-later.
2. **Pure core / thin platform boundary**: Grid geometry, color/opacity math, tap detection, input state machine, hover motion, config validation, and overlay rendering must live in platform-independent modules with unit tests.
3. **Verification gate before every commit**:
   - `cargo fmt --check` (after `cargo fmt`)
   - `cargo clippy --all-targets -- -D warnings`
   - `cargo test`
4. **Git discipline**: Commit after each self-contained change with a clear English message and push to `origin main`. Never force-push. Never commit secrets, build output (`/target/`, `/dist/`), or reference screenshots.
5. **Honesty**: Never fake unsupported Wayland features and never claim anything works without verifying it. Clearly label Windows and Linux builds as untested previews until verified on real hardware.
6. **English only** for all code comments, commits, core docs, UI text, and responses (with translated README files kept under `docs/i18n/`).

---

## Implementation Plan

1. **Phase 0 — Bootstrap**: `.gitignore`, `AGENTS.md`, move `k2m_icon.svg` to `assets/icons/k2m_icon.svg`, initialize Cargo project.
2. **Phase 1 & 2 & 3 Core — Pure Logic & Software Renderer**: Implement `core::{keys, grid, tap, config, state, logging}` and `render::{canvas, overlay, egui_software}` with comprehensive unit tests.
3. **Phase 1–4 macOS Runtime & Settings UI**: Implement Settings UI (`src/ui/`), macOS backend (`NSPanel` overlay with fade-in, `CGEventTap` solo-tap & key swallowing, `CGEvent` mouse synthesis, smooth Hover tick loop, `NSStatusItem` tray, Accessibility checks, AeroSpace-safe square-cornered Settings panel).
4. **Phase 5 — Icons**: Create solid-pointer small/tray SVG (`k2m_small.svg`), render `.icns`, `.ico`, Linux PNGs (16–512 px), and tray PNG via `rsvg-convert` + `iconutil` + `magick` / Python ICO builder; wire into macOS bundle, Windows resource, Linux packaging, and UI/tray.
5. **Phase 6 — Windows 11 & Linux (X11 + Wayland)**: Implement `src/platform/windows/` and `src/platform/linux/` (X11 + Wayland + SNI tray) behind the shared trait, plus honest `docs/wayland.md` capability and permission guide.
6. **Phase 7 & 8 — Build Scripts, CI, Bug Reports & AI Fix**: Add `scripts/build-{macos,linux}.sh`, `scripts/build-windows.ps1`, `.github/workflows/ci.yml`, `.github/ISSUE_TEMPLATE/bug_report.yml`, `.github/workflows/ai-fix.yml`, and complete `README.md`.
7. **Verification**: Capture and visually inspect screenshots of the overlay (at multiple opacities and sub-grid state) and Settings tabs on macOS; verify `cargo fmt`, `cargo clippy`, `cargo test`, `README.md` / `AGENTS.md` accuracy, and clean git history pushed to `origin main`.
