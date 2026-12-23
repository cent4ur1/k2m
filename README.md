# Keyboard to Mouse (K2M)

Keyboard to Mouse is a keyboard-driven pointer tool for macOS. A modifier tap
opens a full-display coordinate grid; a few keystrokes choose a precise spot
and perform the click you asked for. K2M is the short name used in the
interface, the bundle (`K2M.app`) and the command-line binary (`k2m`).

> **Current status.** macOS is the only supported platform. Its native
> CoreGraphics backend is implemented in the source but has **not been
> validated on live hardware yet**. Linux and Windows are unsupported stubs
> that compile with no native input. There is no published, signed or
> notarized release. Quick and Hover controls are being wired up; see
> [Quick and Hover](#quick-and-hover-work-in-progress).

## Standard mode

**Standard** is the default. It separates choosing a target from clicking it.

1. **Open the grid.** Tap `Right Command` on its own (the default hotkey).
   The grid appears on the display that contains the pointer. Tap that
   modifier again to close the grid without clicking, or press `Esc` to
   dismiss it.
2. **Choose a column.** Press one of `A S D F G H J K L ;`, from left to
   right.
3. **Choose a row.** Press one of `Q W E R T Y U I O P A S D F G H J K L ; Z X
   C V B N M , . /`, from top to bottom. The chosen cell opens a three-row by
   ten-column subgrid.
4. **Choose a subcell.** Its keys are the same physical QWERTY rows, from
   left to right. Input is always **column → row → subcell**. The subgrid
   letters are the keycaps drawn in that subgrid, not a separate letter
   alphabet.
5. **Click, if you asked for one.** In Standard mode the third key can click
   immediately: `G` is a left click and `H` is a right click. Any other
   third key highlights the subcell and waits for one of these fourth-key
   actions:

| Ready-state key | Action |
| --- | --- |
| `G` | Left click |
| `H` | Right click |
| `D` | Double click |
| `T` | Triple click |
| `M` | Middle click |
| `B` | Back (user-facing mouse button 4) |
| `F` | Forward (user-facing mouse button 5) |
| `Space` / `Enter` | Move the pointer to the subcell's centre without clicking |

`Space` and `Enter` only move the pointer when the subcell is action-ready;
otherwise K2M asks you to finish choosing a column, a row and a subcell.
`Backspace` steps back through subcell → row → column, then does nothing.
`Esc` dismisses the grid without acting. Back and Forward are mouse buttons
4 and 5 to the user; CoreGraphics uses its own lower-numbered internal button
values.

The same physical keys change role by stage: `G` can select a column, `H` a
row and `D` a subcell before they become actions. In Standard mode an action
letter used as the other third keys highlights rather than acts. The overlay
is drawn over the full display with ten column selectors and thirty row
selectors. It does not provide a drag, scroll or free-movement mode.

The grid renderer, the input state machine and their unit tests cover this
flow. The native event tap, key-repeat filtering and pointer placement are
implemented but still require live validation; see
[Verification and limitations](#verification-and-limitations).

## Quick and Hover (work in progress)

The settings window exposes a **Quick** click mode and **Hover** controls.
They are **source-only for now**: their native macOS behavior is still under
active implementation and has not been validated. The current Quick trigger
and Hover controls are therefore not documented as a supported workflow; use
Standard mode for the documented interaction above. This section
will be replaced with concrete, tested instructions once the wiring is
complete. Settings copy that promises a trigger does not establish that the
event tap consumes it.

## Settings

The settings window has five pages: **General**, **Appearance**, **Actions**,
**Permissions** and **About**.

- **General** lets you choose the grid modifier, enable or pause K2M, choose
  Standard or Quick click mode, configure the source-only Quick and Hover
  controls, read a quick-start guide, and request a grid immediately with
  **Open grid now**.
- **Appearance** offers the Ion, Mint, Ember, Orchid and Rose accent colours,
  a **Backdrop opacity** slider from 10% to 96%, and a **Fade-in animation**
  switch. Accent colour belongs to settings and illustrations; the overlay's
  column tints stay fixed. The illustration is a static example of the
  renderer, not a live preview that follows your keyboard.
- **Actions** is a reference for the click actions and the keys that trigger
  them. It does not establish that Quick and Hover are wired to native input.
- **Permissions** shows the current macOS Accessibility status, actions to
  request access or open System Settings, event-tap diagnostics, and the
  discovered displays with their sizes, scales and main/built-in badges.
- **About** contains project and licensing information.

### Accessibility permission

K2M needs macOS Accessibility permission to observe the keyboard and move the
pointer. Open **System Settings → Privacy & Security → Accessibility** and
allow the process that launches K2M. macOS attributes that permission to the
launching process: when running with `cargo run`, approval may therefore
apply to Terminal, iTerm or your editor; the bundled `K2M.app` is approved
separately. The settings window explains the current source of trust and
can open the correct pane.

The source includes the permission request, polling and tap installation
paths, but granting access and the resulting live keyboard and pointer
behavior have not been validated in this repository. Never enable
Accessibility for an app you did not choose to run.

## Build and run

Rust 1.95 or newer is required by the manifest. Only macOS is supported.

```sh
cargo run --release

# Checks used by CI
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Running from source installs the input tap once macOS grants Accessibility
permission. The pure logic tests need no display or permission.

To build the application bundle:

```sh
scripts/bundle.sh              # release binary → dist/K2M.app
scripts/bundle.sh --install    # also copy the bundle to /Applications
scripts/bundle.sh --open       # also open the newly built bundle
```

The script needs the Xcode Command Line Tools (including `codesign`), builds
a release binary, embeds the icon and fonts and assembles `dist/K2M.app`.
It signs ad hoc by default; `K2M_SIGN_IDENTITY` can select another identity
available to `codesign`. Building the bundle is not a notarized release and
does not establish that the live native behavior works.

## Command line

```text
k2m [--screenshot <DIR>] [--export-icon <FILE>] [-h | --help] [-V | --version]
```

| Option | Purpose |
| --- | --- |
| `--screenshot <DIR>` | Render every settings page and six overlay states to PNGs. `K2M_SHOT_DIR` sets the same option. |
| `--export-icon <FILE>` | Render the procedural application icon to a PNG file. |
| `-h`, `--help` | Print usage. |
| `-V`, `--version` | Print the version. |

`--screenshot` is a capture harness: it never reads or writes the config file
and never starts the backend or installs an event tap. Its images are useful
for reviewing the renderer, not for proving that macOS sees the keyboard or
that a live click lands at the target. The acceptance checks confirm that
the captured RGBA data was delivered without loss and encoded into a PNG
that decodes identically; they do not establish visual quality, OS
compositing, click-through or real clicks.

## Configuration

Settings are saved to:

```text
~/Library/Application Support/Keyboard to Mouse/config.json
```

On first launch, if no file exists at the new location, K2M reads the older
`~/Library/Application Support/K2M/config.json`. The next settings change is
saved to the new location; the old file is left in place.

Use the Settings window to change values. Invalid edits are rejected and do
not replace the previous valid configuration. Unknown JSON fields are
ignored and malformed JSON falls back to defaults.

Important defaults:

| Setting | Default |
| --- | --- |
| Grid hotkey | Right Command |
| Click mode | Standard |
| Enabled | On |
| Accent | Ion |
| Backdrop opacity | 0.88 |
| Fade-in animation | On |

The source also defines fields and validation for the Quick and Hover
controls. Those definitions are not a tested workflow; see
[Quick and Hover](#quick-and-hover-work-in-progress).

## Verification and limitations

- **No live validation yet.** The macOS backend exists in source, including
  the CoreGraphics event tap, synthesized mouse events, AppKit overlay and
  tray setup. Its permission flow, hotkeys, display targeting, click
  placement, click-through/non-activation, full-screen and Spaces behavior,
  repeat suppression and key restoration are not verified on live hardware.
- **CI is build-only evidence.** The workflow runs formatting, Clippy and
  unit tests on six hosted runners: two macOS, two Linux and two Windows.
  The Linux and Windows jobs compile the unsupported stub; they do not give
  those systems a native backend. A green matrix does not validate a
  keyboard tap, pointer positioning or Accessibility.
- **No release artifacts.** Version 0.1.0 is the manifest version, not a
  claim that a downloadable release exists. The repository does not establish
  Developer ID signing or notarization.
- **Source-only features need live checks.** The tray menu, opening settings
  from it, and window behavior across Spaces, full-screen apps and multiple
  displays are implemented in source and await validation.

## Contributing and license

See [AGENTS.md](AGENTS.md) for the architecture, invariants and verification
discipline. Keep documented behavior separate from what compilation, unit
tests or screenshots can prove, and record live validation explicitly.

K2M is copyright © 2026 K2M contributors and licensed under the
[GNU General Public License v3.0 or later](LICENSE). The embedded Inter and
JetBrains Mono fonts are licensed under the SIL Open Font License 1.1; see
[assets/fonts/OFL.txt](assets/fonts/OFL.txt).
