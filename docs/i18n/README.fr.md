[English](../../README.md) | [中文](README.zh-CN.md) | [Español](README.es.md) | **Français** | [Português](README.pt.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | [한국어](README.ko.md)

# Key to Mouse (K2M)

**Key to Mouse (K2M)** (`k2m`) est une application de bureau open source écrite en Rust sous licence **GPL-3.0-or-later** permettant de contrôler le pointeur de la souris entièrement au clavier sur **macOS**, **Windows 11** et **Linux (X11 et Wayland)**.

> **État des plateformes**
> - **macOS (Apple Silicon et Intel) :** Plateforme principale, compilée et vérifiée visuellement sur macOS.
> - **Windows 11 (x64 et ARM64) :** **Aperçu non testé** (compilé en CI, pas encore confirmé sur une machine physique Windows 11).
> - **Linux X11 et Wayland (x64 et ARM64) :** **Aperçu non testé** (compilé en CI, pas encore confirmé sur une machine physique Linux). Consultez [docs/wayland.md](../wayland.md) pour connaître en toute transparence les capacités et permissions Wayland.

---

## Fonctionnalités

### 1. Grille superposée translucide plein écran
- Couvre l'écran situé sous le pointeur, avec des coins carrés, sans barre latérale ni texte d'aide superflu.
- Transparente aux clics et non activante : ne vole jamais le focus à votre application active et ne change pas d'espace de travail dans les gestionnaires de fenêtres en mosaïque (comme AeroSpace sur macOS).
- **10 colonnes pleine hauteur** (`A S D F G H J K L ;`), **transparentes par défaut** (sans arc-en-ciel), avec 5 couleurs de colonnes personnalisables en option de gauche à droite (ou en miroir) via un sélecteur de couleur carré, des réglages RGB 0–255 ou la saisie hexadécimale par double-clic.
- **30 lignes par colonne :** `Q W E R T Y U I O P A S D F G H J K L ; Z X C V B N M , . /`
- **Sous-grille 10 × 3** à l'intérieur de la cellule choisie (`QWERTYUIOP` / `ASDFGHJKL;` / `ZXCVBNM,./`).
- **Curseur d'opacité** de **10 %** (quasi transparent) à **100 %** (préréglages : `10%`, `50%`, `100%`), redimensionnant l'ensemble de la superposition y compris les teintes activées.
- **Animation d'apparition en fondu** optionnelle (~160 ms ease-out) et **délai d'apparition de la grille** réglable (`0–1000 ms`, instantané par défaut ; les touches restent prises en compte pendant le délai).

### 2. Raccourcis de touche modificatrice seule et modes de clic
- Les raccourcis utilisent Command/Win/Super, Option/Alt ou Control (**gauche ou droit**).
- Se déclenchent **uniquement** lorsqu'on appuie et relâche la touche seule : les raccourcis habituels comme `Cmd+C` ou `Cmd+Clic` continuent de fonctionner normalement.
- **Mode standard (Standard, par défaut) :** après avoir sélectionné Colonne → Ligne → Sous-cellule, appuyez sur :
  - `G` — Clic gauche
  - `H` — Clic droit
  - `B` — Clic milieu
  - `D` — Double-clic
  - `T` — Triple-clic
  - `V` — Précédent (bouton 4 de la souris)
  - `F` — Suivant (bouton 5 de la souris)
  - `Space` — Déplacer sans cliquer
- **Mode rapide (Quick) :** choisissez une famille de modificateurs (`Command`/`Win`/`Super`, `Option`/`Alt` ou `Control` ; les paires mixtes sont interdites).
  - Appuyez sur la touche **gauche** pour ouvrir en mode **clic gauche** ; appuyez sur la touche **droite** pour ouvrir en mode **clic droit** ; appuyez sur **`B`** avant la touche de colonne pour un **clic milieu**.
  - Le clic s'effectue immédiatement dès l'appui sur la 3e touche (sous-grille) (par ex., appuyez sur Command gauche puis `G`, `G`, `Q` pour cliquer à gauche immédiatement).
- Appuyez sur `Backspace` pour revenir d'une étape en arrière, ou sur `Esc` pour fermer la superposition.

### 3. Mode survol (Hover Mode)
- Mode continu distinct avec son propre raccourci de pression seule (par défaut : **Option gauche** / **Alt gauche**). Appuyez pour entrer ; appuyez à nouveau ou sur `Esc` pour quitter.
- Le pointeur se déplace avec fluidité tant qu'une touche directionnelle est maintenue (avec curseurs **Pointer speed** et **Mouse acceleration**) et s'arrête immédiatement au relâchement.
- Maintenez **Space** + une touche directionnelle Hover pour faire défiler comme avec une molette (Haut défile vers le haut, Bas vers le bas, Gauche/Droite à l'horizontale), avec l'option **Smooth scroll** (défilement fluide type pavé tactile ou crans instantanés) et le curseur **Scroll speed**.
- `G` effectue un clic gauche (maintenez `G` en vous déplaçant pour glisser-déposer), `H` un clic droit et `B` un clic milieu tout en restant en mode Hover.
- Option d'**indicateur Hover Mode** affichant un petit encadré gris `"Hover Mode"` en haut au centre de l'écran actif (sous la barre de menus / l'encoche) lorsque le mode Hover est actif.
- **WASD** et les **touches fléchées** fonctionnent tous deux par défaut (affichés côte à côte en deux colonnes dans les paramètres), et chaque direction est personnalisable avec prévention automatique des conflits.

### 4. Paramètres, barre système et confidentialité
- Fenêtre de paramètres à coins carrés avec 5 onglets : **Introduction**, **General** (incluant Permissions), **Appearance**, **Actions** et **About**.
- Fermer les paramètres (ou `Cmd+W` sur macOS) masque K2M dans la barre de menus / zone de notification (`Open settings`, `Quit`) tout en gardant les raccourcis actifs ; `Cmd+Q` depuis la fenêtre quitte complètement K2M.
- **Journalisation locale respectueuse de la vie privée :** journaux rotatifs limités à <= 1 Mo au total, n'enregistrant jamais les touches saisies ni aucune donnée personnelle, sans aucun envoi automatique. Inclut les boutons **Report a bug** (formulaire GitHub prérempli) et **Show log file**.

---

## Captures d'écran

| Superposition (50 % transparent par défaut) | Superposition (5 couleurs personnalisées) |
| --- | --- |
| ![Superposition transparente à 50 % d'opacité](../screenshots/overlay-50-clear.png) | ![Superposition avec 5 couleurs personnalisées](../screenshots/overlay-custom-colors.png) |

| Paramètres — Appearance | Paramètres — Actions |
| --- | --- |
| ![Onglet Appearance des paramètres](../screenshots/settings-appearance.png) | ![Onglet Actions des paramètres](../screenshots/settings-actions-quick.png) |

---

## Compiler depuis les sources

Nécessite une chaîne d'outils Rust stable récente (`cargo`, `rustc`).

### macOS
```bash
./scripts/build-macos.sh
# Sortie : dist/macos-<arch>/Key to Mouse.app
```
Sur macOS, accordez l'autorisation **Accessibilité** dans **Réglages Système → Confidentialité et sécurité → Accessibilité** (et **Surveillance de l'entrée** si demandé). K2M active automatiquement les raccourcis globaux dès que l'autorisation est accordée.

#### Comportement avec AeroSpace / gestionnaires en mosaïque sur macOS
Lorsque la fenêtre de paramètres est ouverte, K2M affiche une `NSWindow` macOS standard (`AXStandardWindow`) sous `NSApplicationActivationPolicyRegular` afin qu'AeroSpace la gère sur l'espace de travail où elle a été ouverte (changer d'espace laisse proprement les paramètres sur leur espace). Fermer les paramètres masque de nouveau K2M dans la barre de menus (`NSApplicationActivationPolicyAccessory`). Parallèlement, la grille superposée utilise toujours un `NSPanel` sans bordure et non activant (`CanJoinAllSpaces | FullScreenAuxiliary | Stationary | IgnoresCycle`, sans jamais activer l'application), de sorte que l'ouverture de la superposition ne change jamais d'espace de travail.

### Windows 11 *(Aperçu non testé)*
```powershell
.\scripts\build-windows.ps1
# Sortie : dist\k2m-windows-<arch>-untested-preview\
```
Remarque : Windows UIPI empêche les processus non élevés de cliquer dans des fenêtres Administrateur, sauf si K2M est également exécuté avec des privilèges élevés.

### Linux — X11 et Wayland *(Aperçu non testé)*
```bash
./scripts/build-linux.sh
# Sortie : dist/k2m-linux-<arch>-untested-preview/
```
Consultez [docs/wayland.md](../wayland.md) pour la matrice exacte des environnements de bureau (Sway, Hyprland, KDE Plasma 6, GNOME/Mutter, COSMIC), les limitations Wayland, les permissions `/dev/input` et `/dev/uinput`, ainsi que les commandes IPC du compositeur (`k2m --trigger grid|quick-left|quick-right|hover`).

### Régénérer les icônes
```bash
./scripts/generate_icons.sh
```
Nécessite `rsvg-convert` (librsvg, prenant en charge le flou gaussien et les ombres portées SVG), `python3` et `iconutil` (sur macOS).

---

## Développement et vérification

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Licence

Distribué sous licence **GNU General Public License v3.0 or later** (`GPL-3.0-or-later`). Voir [LICENSE](../../LICENSE).
