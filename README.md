**English** | [中文](docs/i18n/README.zh-CN.md) | [Español](docs/i18n/README.es.md) | [Français](docs/i18n/README.fr.md) | [Português](docs/i18n/README.pt.md) | [Русский](docs/i18n/README.ru.md) | [Deutsch](docs/i18n/README.de.md) | [日本語](docs/i18n/README.ja.md) | [한국어](docs/i18n/README.ko.md)

# Key to Mouse (K2M)

**Key to Mouse (K2M)** (`k2m`) is an open-source, **GPL-3.0-or-later** Rust desktop application for controlling the mouse pointer entirely from the keyboard on **macOS**, **Windows 11**, and **Linux (X11 and Wayland)**.

> **Platform Status**
> - **macOS (Apple Silicon & Intel):** Primary target, built and visually verified on macOS.
> - **Windows 11 (x64 & ARM64):** **Untested preview** (compiled in CI, not yet confirmed on physical Windows 11 hardware).
> - **Linux X11 & Wayland (x64 & ARM64):** **Untested preview** (compiled in CI, not yet confirmed on physical Linux hardware). See [docs/wayland.md](docs/wayland.md) for honest Wayland capability and permission details.

---

## Features

### 1. Full-Screen Translucent Grid Overlay
- Covers the display currently under the pointer with square corners, no sidebar, and no overlay hint clutter.
- Click-through and non-activating—never steals focus from your active app or moves workspaces in tiling window managers (such as AeroSpace on macOS).
- **10 full-height columns** (`A S D F G H J K L ;`), **clear by default** (no rainbow hue) with optional 5-slot custom column colors configurable left-to-right (or mirrored) using a square color picker, RGB 0–255 controls, or double-click hex entry.
- **30 rows per column:** `Q W E R T Y U I O P A S D F G H J K L ; Z X C V B N M , . /`
- **10 × 3 sub-grid** inside the chosen cell (`QWERTYUIOP` / `ASDFGHJKL;` / `ZXCVBNM,./`).
- **Opacity slider** from **10%** (nearly transparent) to **100%** (presets: `10%`, `50%`, `100%`), scaling the entire overlay including any enabled tints.
- Optional smooth **fade-in animation** (~160 ms ease-out) and configurable **overlay pop-up delay** (`0–1000 ms`, instant by default; keys still register during the delay).

### 2. Solo-Tap Modifier Hotkeys & Click Modes
- Hotkeys use **Left or Right** Command/Win/Super, Option/Alt, or Control.
- Triggers **only** when tapped and released alone—normal shortcuts like `Cmd+C` or `Cmd+Click` continue working untouched.
- **Standard mode** (default): after selecting Column → Row → Sub-cell, press:
  - `G` — Left-click
  - `H` — Right-click
  - `B` — Middle-click
  - `D` — Double-click
  - `T` — Triple-click
  - `V` — Back (mouse button 4)
  - `F` — Forward (mouse button 5)
  - `Space` — Move without clicking
- **Quick mode**: choose one modifier family (`Command`/`Win`/`Super`, `Option`/`Alt`, or `Control`; mixed pairs are disallowed).
  - Tap the **Left** key to open in **left-click** mode; tap the **Right** key to open in **right-click** mode.
  - Clicks immediately when the 3rd (sub-grid) key is pressed (e.g., tap Left Command, then `G`, `G`, `Q` to left-click immediately).
- Press `Backspace` to step back one selection, or `Esc` to close the overlay.

### 3. Hover Mode
- Separate continuous pointer mode with its own solo-tap hotkey (default: **Left Option** / **Left Alt**) and configurable **activation delay** (`0–1000 ms`, instant by default). Tap to enter; tap again or press `Esc` to leave.
- Pointer moves smoothly while a direction key is held (with adjustable **Pointer speed** and **Mouse acceleration** sliders) and stops immediately upon release.
- Hold **Space** + any Hover movement key to scroll (Up scrolls up, Down scrolls down, Left/Right scroll horizontally), with a **Smooth scroll** toggle (touchpad-style smooth glide vs. instant wheel steps) and a **Scroll speed** slider.
- `G` left-clicks (hold `G` while moving to drag-click), `H` right-clicks, and `B` middle-clicks while staying in Hover mode.
- Optional **Hover Mode indicator** toggle displaying a small grey `"Hover Mode"` box at the top center of the active screen (positioned cleanly below the menu bar / notch) while Hover mode is active.
- Both **WASD** and **Arrow keys** work by default (shown side by side in two columns in Settings) and every direction can be customized with automatic conflict prevention.

### 4. Settings, Tray & Privacy
- Square-cornered Settings window with 5 tabs: **Introduction**, **General** (including Permissions), **Appearance**, **Actions**, and **About**.
- Closing Settings (or `Cmd+W` on macOS) hides K2M to the menu bar / system tray (`Open settings`, `Quit`) while hotkeys keep working; pressing `Cmd+Q` from the Settings window on macOS quits K2M completely.
- **Local privacy-first logging**: rotating logs capped at <= 1 MB total, never recording typed keys or personal data, with zero automatic uploads. Includes **Report a bug** (pre-filled GitHub issue form) and **Show log file** buttons.

---

## Screenshots

| Overlay (50% Clear Default) | Overlay (5 Custom Colors) |
| --- | --- |
| ![Clear overlay at 50% opacity](docs/screenshots/overlay-50-clear.png) | ![Overlay with custom 5-color hues](docs/screenshots/overlay-custom-colors.png) |

| Settings — Appearance | Settings — Actions |
| --- | --- |
| ![Settings Appearance tab](docs/screenshots/settings-appearance.png) | ![Settings Actions tab](docs/screenshots/settings-actions-quick.png) |

---

## Building from Source

Requires a recent stable Rust toolchain (`cargo`, `rustc`).

### macOS
```bash
./scripts/build-macos.sh
# Output: dist/macos-<arch>/Key to Mouse.app
```
On macOS, grant **Accessibility** permission in **System Settings → Privacy & Security → Accessibility** (and **Input Monitoring** if prompted). K2M automatically activates global hotkeys once permission is granted.

#### AeroSpace / Tiling Window Manager Behavior on macOS
When Settings is open, K2M presents a standard macOS `NSWindow` (`AXStandardWindow`) under `NSApplicationActivationPolicyRegular` so AeroSpace manages it on the workspace where it was opened (switching workspaces leaves Settings cleanly behind on its workspace). Closing Settings hides K2M back to the menu bar (`NSApplicationActivationPolicyAccessory`). Meanwhile, the Grid overlay always uses a borderless non-activating `NSPanel` (`CanJoinAllSpaces | FullScreenAuxiliary | Stationary | IgnoresCycle`, never activating the app), so triggering the overlay never moves workspaces.

### Windows 11 *(Untested Preview)*
```powershell
.\scripts\build-windows.ps1
# Output: dist\k2m-windows-<arch>-untested-preview\
```
Note: Windows UIPI prevents non-elevated processes from clicking inside Administrator windows unless K2M is also run elevated.

### Linux — X11 & Wayland *(Untested Preview)*
```bash
./scripts/build-linux.sh
# Output: dist/k2m-linux-<arch>-untested-preview/
```
See [docs/wayland.md](docs/wayland.md) for the exact desktop support matrix (Sway, Hyprland, KDE Plasma 6, GNOME/Mutter, COSMIC), Wayland limitations, `/dev/input` & `/dev/uinput` permissions, and compositor IPC commands (`k2m --trigger grid|quick-left|quick-right|hover`).

### Regenerating Icons
```bash
./scripts/generate_icons.sh
```
Requires `rsvg-convert` (librsvg, supporting SVG Gaussian blur and drop shadows), `python3`, and `iconutil` (on macOS).

---

## Development & Verification

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## License

Licensed under the **GNU General Public License v3.0 or later** (`GPL-3.0-or-later`). See [LICENSE](LICENSE).
