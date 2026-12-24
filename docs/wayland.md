# Wayland Limitations, Desktop Support & Required Permissions

> **Status:** Linux (X11 and Wayland) builds are **untested previews** until verified on real Linux hardware.

By design, Wayland isolates applications from one another. Unlike macOS (`CGEventTap` + `NSPanel`) and X11 (`XInput2` + `XTest` + override-redirect windows), Wayland does not provide one universal protocol for global solo-tap modifier hotkeys, click-through full-screen overlays, or simulated pointer input.

**Key to Mouse (K2M) never fakes unsupported Wayland features.** At startup it probes the actual compositor Wayland registry and `/dev/input` permissions and reports real availability in **Settings → Permissions**.

---

## Capability Matrix by Desktop / Compositor

| Desktop / Compositor | Settings Window (`xdg-shell`) | Full-Screen Click-Through Overlay (`wlr-layer-shell`) | Simulated Pointer & Clicks | Global Solo-Tap Hotkeys | System Tray (`StatusNotifierItem`) |
| --- | --- | --- | --- | --- | --- |
| **Sway / Hyprland / River / Wayfire / Labwc** (wlroots) | Supported | **Supported** (`zwlr_layer_shell_v1`) | **Supported** (`zwlr_virtual_pointer_v1` or `/dev/uinput`) | Requires `input` group (`evdev`) **or** compositor shortcut → `k2m --trigger …` | Supported (Waybar / panel SNI host) |
| **KDE Plasma 6 (Wayland)** | Supported | **Supported** (`zwlr_layer_shell_v1`) | Requires `/dev/uinput` udev rule (Plasma does not expose `wlr-virtual-pointer`) | Requires `input` group (`evdev`) **or** KDE custom shortcut → `k2m --trigger …` | Supported natively |
| **GNOME / Mutter (Wayland)** | Supported | **Not supported** (Mutter does not implement `wlr-layer-shell`) | Requires `/dev/uinput` udev rule (Mutter blocks `wlr-virtual-pointer`) | Requires `input` group (`evdev`) **or** GNOME custom shortcut → `k2m --trigger …` | Requires AppIndicator GNOME Shell extension |
| **COSMIC (Wayland)** | Supported | **Supported** (`zwlr_layer_shell_v1`) | Requires `/dev/uinput` udev rule unless virtual-pointer protocol is enabled | Requires `input` group (`evdev`) **or** compositor shortcut → `k2m --trigger …` | Supported natively |
| **X11 (any WM / DE)** | Supported | **Supported** (32-bit ARGB override-redirect + `XShape`; needs a compositor such as picom/KWin/XFWM4 for alpha) | **Supported** (`XTest`) | **Supported** (`XInput2` raw events + keyboard grab) | Supported (SNI tray host) |

---

## Detailed Limitations

### 1. Click-Through Full-Screen Overlays
- K2M uses `zwlr_layer_shell_v1` (`Layer::Overlay`, anchored to all 4 edges, `exclusive_zone = -1`, empty `wl_region` input mask) on compositors that implement it.
- **GNOME / Mutter** does not implement `wlr-layer-shell`. Regular `xdg_toplevel` windows cannot be positioned over panels/top bar or made click-through reliably across workspaces, so K2M reports **Overlay: Unavailable** on GNOME Wayland rather than faking support. (Users on GNOME can switch to an X11 session where supported, or use a `wlr-layer-shell` compositor.)

### 2. Global Solo-Tap Modifier Hotkeys
- Wayland prevents unprivileged clients from observing raw modifier key-up/key-down events while unfocused. Even `xdg-desktop-portal` `GlobalShortcuts` only handles standard shortcut combinations, not solo modifier taps (e.g., tapping Left Super alone without breaking `Super+C`).
- K2M provides two honest paths on Wayland:
  1. **Direct `evdev` monitoring** (supports true solo-tap hotkeys): add your user to the `input` group (see below).
  2. **Compositor shortcut + local IPC** (no `input` group needed): bind a compositor shortcut to invoke:
     - `k2m --trigger grid` (Standard grid overlay)
     - `k2m --trigger quick-left` (Quick left-click overlay)
     - `k2m --trigger quick-right` (Quick right-click overlay)
     - `k2m --trigger hover` (Toggle Hover mode)
     - `k2m --trigger settings` (Open Settings window)

### 3. Simulated Pointer Movement & Clicks
- On **wlroots compositors** (Sway, Hyprland, River, Wayfire, Labwc), K2M uses `zwlr_virtual_pointer_v1` directly—no extra permissions needed for pointer movement and clicks.
- On **KDE Plasma 6**, **GNOME**, and compositors without `wlr-virtual-pointer`, K2M falls back to `/dev/uinput`, which requires write permission on `/dev/uinput`.

### 4. Multi-Monitor Pointer Location on Wayland
- Wayland does not expose global cursor coordinates to clients outside a focused surface, so `wlr-layer-shell` binds to the compositor's active output (`output = None`) rather than querying global cursor coordinates directly.

---

## Required Permissions Setup (Linux Wayland)

### A. Enable `evdev` global solo-tap hotkeys (`input` group)
```bash
sudo usermod -aG input "$USER"
```
Log out and log back in for group membership to take effect.

> **Security note:** Membership in the `input` group allows processes running as your user to read raw `/dev/input/event*` devices. If you prefer not to grant `input` group membership, skip this step and use compositor IPC triggers (`k2m --trigger …`).

### B. Enable `/dev/uinput` for pointer/click synthesis (KDE Plasma / GNOME / non-wlroots)
Create `/etc/udev/rules.d/99-k2m-uinput.rules`:
```udev
KERNEL=="uinput", GROUP="input", MODE="0660", OPTIONS+="static_node=uinput"
```
Then reload udev rules and ensure the `uinput` kernel module is loaded:
```bash
sudo modprobe uinput
sudo udevadm control --reload-rules
sudo udevadm trigger
```

### C. System Tray on GNOME
Install and enable the **AppIndicator and KStatusNotifierItem Support** GNOME Shell extension so the K2M tray menu (`Open settings`, `Quit`) is visible in the top bar.
