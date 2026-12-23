# Keyboard to Mouse (K2M)

Keyboard to Mouse is a keyboard-driven pointer tool for macOS. A modifier tap
opens a full-display coordinate grid; a few keystrokes choose a precise spot
and perform the click you asked for. K2M is the short name used in the
interface, the bundle (`K2M.app`) and the command-line binary (`k2m`).

> **Current status.** macOS is the only supported platform. Its native
> CoreGraphics backend is implemented in the source but has **not been
> validated on live hardware yet**. Linux and Windows are unsupported stubs
> that compile with no native input. There is no published, signed or
> notarized release. Quick and Hover are wired into the macOS event tap in
> source, but their native behavior remains unvalidated; see
> [Quick and Hover](#quick-and-hover).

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

## Quick and Hover

The settings window exposes a **Quick** click mode and **Hover** controls, and
the macOS event tap in source consumes them. **Neither has been validated on
live hardware**, so the following describes the intended controls, not a
verified workflow. Standard mode remains the reference interaction.

### Quick

Quick requires **Enabled** and a valid same-side modifier/button pair. With
the overlay closed, hold the configured Quick modifier and press its paired
mouse button. The button opens the grid instead of acting on the application
underneath. Its matching release remains consumed even if you release the
modifier first. Selecting a subcell with the third key clicks immediately
with the configured button. Changing configuration or revoking input clears
Quick state; a release still owed by the tap must be observed before another
Quick gesture can open the grid.

### Hover

Hover requires **Enabled**, **Hover** enabled and the configured hover hotkey
active. A fresh physical press of a mapped direction key starts motion in that
direction; another mapped direction switches to it without revoking input.
A fresh press on the active direction toggles movement off and revokes input,
even if a different physical key is mapped to that direction. Hover remains
enabled in settings. Releasing a direction key ends only that physical hold:
motion stays on without revoking input, and a later fresh press of the
released key can start motion again. Repeats on a key already held or consumed
are swallowed without restarting motion, revoking again or resetting pacing.
The grid's `G` and `H` keys remain click actions while the overlay is open.
`Esc` or disabling/revoking input stops motion and cancels the current
authorization.

While due (at most once every 16 ms), the event-timer loop requests a move of
three points in the chosen direction on one axis, clamped to the pointer's
display when the move is requested. It uses the same serialized posting gate
as grid actions. These are requested movements, not a guarantee that macOS
delivers them: native pointer movement and the actual step size await live
measurement. A failed or cancelled request is not counted as the next pacing
tick. Revoking Hover cancels its current authorization; a fresh authorization
starts with an idle direction and fresh pacing bookkeeping. Revocation cannot
recall already posted pointer events or erase held-key tracking or a matching
Quick mouse-up still owed to the tap.

## Settings

The settings window has five pages: **General**, **Appearance**, **Actions**,
**Permissions** and **About**.

- **General** lets you choose the grid modifier, enable or pause K2M, choose
  Standard or Quick click mode, configure Quick and Hover, read a quick-start
  guide, and request a grid immediately with
  **Open grid now**.
- **Appearance** offers the Ion, Mint, Ember, Orchid and Rose accent colours,
  a **Backdrop opacity** slider from 10% to 96%, and a **Fade-in animation**
  switch. Backdrop opacity sets the alpha of the painted dimming layer; it is
  independent of the overlay window's transparency. When Fade-in animation is
  on, the intended macOS effect is a whole-window AppKit alpha fade from 0 to
  1 over about 180 ms, so the grid and backdrop enter together. The window is
  reset to opaque when hidden. There is no blur. This native animation is
  implemented in source but has not been measured on a Mac. Accent colour
  belongs to settings and illustrations; the overlay's column tints stay
  fixed. The illustration is a static example of the renderer, not a live
  preview that follows your keyboard.
- **Actions** is a reference for the click actions and the keys that trigger
  them, including the button used by Quick.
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
| Quick modifier / button | Left Command / Left click |
| Hover | Enabled; Left Option; `W`/`A`/`S`/`D` and arrows |
| Enabled | On |
| Accent | Ion |
| Backdrop opacity | 0.88 |
| Fade-in animation | On |

Quick and Hover settings persist like the other fields. Changing a valid
setting revokes the current input authorization, so a pending hover movement
or grid action from the older setting will not be posted; events already
posted cannot be recalled. See [Quick and Hover](#quick-and-hover) for their
intended controls and the native validation still required.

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
- **Opacity and entrance animation are not live-validated.** Unit tests check
  the fade envelope and its independence from shadow opacity, and the native
  bridge is compiled, but no macOS compositor measurement confirms the native
  fade, transparency, or recovery after an interrupted entrance. Painted
  corner radii and shadows are settings-renderer styling; they are not proof
  of the native window's corners, dimensions, or shadow.
- **Unexpected tap exit is handled in source, not live-validated.** If the
  event-tap worker exits normally without a stop or an existing pause, the
  handler revokes input authorization, clears local Hover motion and latches
  the worker paused with a quit-and-reopen message. It retains records of keys
  and mouse buttons the dropped tap may still own, including an owed Quick
  mouse-up, instead of synthesizing a release. Injected tests can discharge
  those records, but do not establish native release delivery, safety under
  every thread interleaving or a general shutdown guarantee.
- **Native input remains unproven.** Quick trigger/release filtering, Hover
  motion, synthesized down/up delivery, modifier cleanup across chords and
  tap gaps, and the pointer's behavior under focus changes still need
  recorded testing on a real Mac. Serialized posting and pure policy tests do
  not establish those results.

## Contributing and license

See [AGENTS.md](AGENTS.md) for the architecture, invariants and verification
discipline. Keep documented behavior separate from what compilation, unit
tests or screenshots can prove, and record live validation explicitly.

K2M is copyright © 2026 K2M contributors and licensed under the
[GNU General Public License v3.0 or later](LICENSE). The embedded Inter and
JetBrains Mono fonts are licensed under the SIL Open Font License 1.1; see
[assets/fonts/OFL.txt](assets/fonts/OFL.txt).
