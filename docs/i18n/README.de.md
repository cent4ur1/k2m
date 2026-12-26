[English](../../README.md) | [中文](README.zh-CN.md) | [Español](README.es.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Русский](README.ru.md) | **Deutsch** | [日本語](README.ja.md) | [한국어](README.ko.md)

# Key to Mouse (K2M)

**Key to Mouse (K2M)** (`k2m`) ist eine quelloffene Rust-Desktop-Anwendung unter der Lizenz **GPL-3.0-or-later**, mit der sich der Mauszeiger auf **macOS**, **Windows 11** und **Linux (X11 und Wayland)** vollständig über die Tastatur steuern lässt.

> **Plattformstatus**
> - **macOS (Apple Silicon & Intel):** Hauptplattform, unter macOS erstellt und visuell verifiziert.
> - **Windows 11 (x64 & ARM64):** **Ungetestete Vorschau** (in der CI kompiliert, noch nicht auf echter Windows-11-Hardware bestätigt).
> - **Linux X11 & Wayland (x64 & ARM64):** **Ungetestete Vorschau** (in der CI kompiliert, noch nicht auf echter Linux-Hardware bestätigt). Details zu Wayland-Fähigkeiten und Berechtigungen finden sich in [docs/wayland.md](../wayland.md).

---

## Funktionen

### 1. Transparentes Vollbild-Raster-Overlay
- Deckt den Bildschirm ab, auf dem sich der Mauszeiger gerade befindet — mit eckigen Kanten, ohne Seitenleiste und ohne störende Hinweistexte.
- Durchklickbar und nicht aktivierend: entzieht der aktiven Anwendung niemals den Fokus und wechselt keine Arbeitsbereiche in Tiling-Fenstermanagern (wie AeroSpace unter macOS).
- **10 Spalten über die gesamte Höhe** (`A S D F G H J K L ;`), **standardmäßig transparent** (kein Regenbogenverlauf), mit optionalen 5 benutzerdefinierten Spaltenfarben von links nach rechts (oder gespiegelt) über einen quadratischen Farbwähler, RGB-Regler (0–255) oder Hex-Eingabe per Doppelklick.
- **30 Zeilen pro Spalte:** `Q W E R T Y U I O P A S D F G H J K L ; Z X C V B N M , . /`
- **10 × 3-Unterraster** innerhalb der gewählten Zelle (`QWERTYUIOP` / `ASDFGHJKL;` / `ZXCVBNM,./`).
- **Deckkraft-Regler** von **10 %** (nahezu durchsichtig) bis **100 %** (Voreinstellungen: `10%`, `50%`, `100%`), der das gesamte Overlay einschließlich aktivierter Farben skaliert.
- Optionale sanfte **Einblend-Animation** (~160 ms Ease-out) sowie eine einstellbare **Einblendverzögerung des Rasters** (`0–1000 ms`, standardmäßig sofort; Tasten werden während der Verzögerung dennoch erkannt).

### 2. Solo-Tap-Modifier-Hotkeys & Klickmodi
- Hotkeys nutzen die **linke oder rechte** Command/Win/Super-, Option/Alt- oder Control-Taste.
- Löst **nur** aus, wenn die Taste allein angetippt und wieder losgelassen wird — normale Kürzel wie `Cmd+C` oder `Cmd+Klick` funktionieren unverändert weiter.
- **Standardmodus (Standard, voreingestellt):** Nach der Auswahl Spalte → Zeile → Unterzelle drücken Sie:
  - `G` — Linksklick
  - `H` — Rechtsklick
  - `B` — Mittelklick
  - `D` — Doppelklick
  - `T` — Dreifachklick
  - `V` — Zurück (Maustaste 4)
  - `F` — Vorwärts (Maustaste 5)
  - `Space` — Nur bewegen ohne Klick
- **Schnellmodus (Quick):** Wählen Sie eine Modifier-Familie (`Command`/`Win`/`Super`, `Option`/`Alt` oder `Control`; gemischte Paare sind nicht erlaubt).
  - Ein kurzes Tippen auf die **linke** Taste öffnet das Overlay im **Linksklick-Modus**; ein Tippen auf die **rechte** Taste im **Rechtsklick-Modus**; **`B`** vor der Spaltentaste schaltet auf **Mittelklick** um.
  - Der Klick erfolgt sofort beim Drücken der 3. (Unterraster-)Taste (z. B. linke Command-Taste antippen, dann `G`, `G`, `Q` für einen sofortigen Linksklick).
- `Backspace` geht einen Auswahlschritt zurück; `Esc` schließt das Overlay.

### 3. Schwebemodus (Hover Mode)
- Eigener Modus für kontinuierliche Zeigerbewegung mit eigenem Solo-Tap-Hotkey (Standard: **linke Option** / **linke Alt-Taste**). Zum Aktivieren antippen; zum Beenden erneut antippen oder `Esc` drücken.
- Der Mauszeiger bewegt sich flüssig, solange eine Richtungstaste gedrückt bleibt (mit Reglern für **Pointer speed** und **Mouse acceleration**), und stoppt beim Loslassen sofort.
- Halten Sie **Space** + eine Hover-Richtungstaste zum Scrollen (Hoch scrollt nach oben, Runter nach unten, Links/Rechts horizontal), mit der Option **Smooth scroll** (weiches Touchpad-Scrollen vs. direkte Mausrad-Schritte) und dem Regler **Scroll speed**.
- `G` führt einen Linksklick aus (`G` während der Bewegung gedrückt halten zum Ziehen/Drag-and-Drop), `H` einen Rechtsklick und `B` einen Mittelklick, ohne den Hover-Modus zu verlassen.
- Optionaler Schalter für einen **Hover-Mode-Hinweis**, der ein kleines graues `"Hover Mode"`-Feld oben mittig auf dem aktiven Bildschirm (unterhalb von Menüleiste / Notch) anzeigt, solange der Hover-Modus aktiv ist.
- Sowohl **WASD** als auch die **Pfeiltasten** sind standardmäßig aktiv (in den Einstellungen nebeneinander in zwei Spalten dargestellt); jede Richtung lässt sich mit automatischer Konfliktprüfung frei belegen.

### 4. Einstellungen, Systemleiste & Datenschutz
- Eckiges Einstellungsfenster mit 5 Reitern: **Introduction**, **General** (inkl. Berechtigungen), **Appearance**, **Actions** und **About**.
- Beim Schließen der Einstellungen (oder `Cmd+W` unter macOS) blendet sich K2M in die Menüleiste / den System-Tray aus (`Open settings`, `Quit`), während die Hotkeys weiter funktionieren; `Cmd+Q` im Fenster beendet K2M vollständig.
- **Lokale, datenschutzfreundliche Protokollierung:** Rotierende Logdateien mit maximal <= 1 MB Gesamtgröße, die niemals getippte Tasten oder persönliche Daten aufzeichnen und nichts automatisch hochladen. Enthält die Schaltflächen **Report a bug** (vorausgefülltes GitHub-Issue-Formular) und **Show log file**.

---

## Screenshots

| Overlay (50 % transparent, Standard) | Overlay (5 eigene Farben) |
| --- | --- |
| ![Transparentes Overlay mit 50 % Deckkraft](../screenshots/overlay-50-clear.png) | ![Overlay mit 5 benutzerdefinierten Farben](../screenshots/overlay-custom-colors.png) |

| Einstellungen — Appearance | Einstellungen — Actions |
| --- | --- |
| ![Reiter Appearance der Einstellungen](../screenshots/settings-appearance.png) | ![Reiter Actions der Einstellungen](../screenshots/settings-actions-quick.png) |

---

## Aus dem Quellcode bauen

Erfordert eine aktuelle stabile Rust-Toolchain (`cargo`, `rustc`).

### macOS
```bash
./scripts/build-macos.sh
# Ausgabe: dist/macos-<arch>/Key to Mouse.app
```
Erteilen Sie unter macOS die Berechtigung **Bedienungshilfen** unter **Systemeinstellungen → Datenschutz & Sicherheit → Bedienungshilfen** (sowie **Eingabeüberwachung**, falls abgefragt). Sobald die Berechtigung erteilt ist, aktiviert K2M die globalen Hotkeys automatisch.

#### Verhalten mit AeroSpace / Tiling-Fenstermanagern unter macOS
Wenn das Einstellungsfenster geöffnet ist, zeigt K2M ein reguläres macOS-`NSWindow` (`AXStandardWindow`) unter `NSApplicationActivationPolicyRegular`, sodass AeroSpace es auf dem Arbeitsbereich verwaltet, auf dem es geöffnet wurde (beim Wechseln des Arbeitsbereichs bleiben die Einstellungen sauber dort). Beim Schließen wechselt K2M zurück in die Menüleiste (`NSApplicationActivationPolicyAccessory`). Das Raster-Overlay nutzt hingegen immer ein rahmenloses, nicht aktivierendes `NSPanel` (`CanJoinAllSpaces | FullScreenAuxiliary | Stationary | IgnoresCycle`, ohne die App zu aktivieren), sodass das Öffnen des Overlays niemals den Arbeitsbereich wechselt.

### Windows 11 *(Ungetestete Vorschau)*
```powershell
.\scripts\build-windows.ps1
# Ausgabe: dist\k2m-windows-<arch>-untested-preview\
```
Hinweis: Windows UIPI verhindert, dass Prozesse ohne Administratorrechte in Administrator-Fenstern klicken, sofern K2M nicht ebenfalls mit erhöhten Rechten gestartet wird.

### Linux — X11 & Wayland *(Ungetestete Vorschau)*
```bash
./scripts/build-linux.sh
# Ausgabe: dist/k2m-linux-<arch>-untested-preview/
```
Siehe [docs/wayland.md](../wayland.md) für die genaue Desktop-Unterstützungsmatrix (Sway, Hyprland, KDE Plasma 6, GNOME/Mutter, COSMIC), Wayland-Einschränkungen, `/dev/input`- & `/dev/uinput`-Berechtigungen sowie Compositor-IPC-Befehle (`k2m --trigger grid|quick-left|quick-right|hover`).

### Icons neu erzeugen
```bash
./scripts/generate_icons.sh
```
Erfordert `rsvg-convert` (librsvg mit Unterstützung für SVG-Gaußschen Weichzeichner und Schlagschatten), `python3` und `iconutil` (unter macOS).

---

## Entwicklung & Überprüfung

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Lizenz

Lizenziert unter der **GNU General Public License v3.0 or later** (`GPL-3.0-or-later`). Siehe [LICENSE](../../LICENSE).
