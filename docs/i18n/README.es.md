[English](../../README.md) | [中文](README.zh-CN.md) | **Español** | [Français](README.fr.md) | [Português](README.pt.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | [한국어](README.ko.md)

# Key to Mouse (K2M)

**Key to Mouse (K2M)** (`k2m`) es una aplicación de escritorio de código abierto escrita en Rust bajo licencia **GPL-3.0-or-later** para controlar el puntero del ratón completamente desde el teclado en **macOS**, **Windows 11** y **Linux (X11 y Wayland)**.

> **Estado por plataforma**
> - **macOS (Apple Silicon e Intel):** Plataforma principal, compilada y verificada visualmente en macOS.
> - **Windows 11 (x64 y ARM64):** **Vista previa sin probar** (compilada en CI, aún sin confirmar en hardware físico con Windows 11).
> - **Linux X11 y Wayland (x64 y ARM64):** **Vista previa sin probar** (compilada en CI, aún sin confirmar en hardware físico con Linux). Consulta [docs/wayland.md](../wayland.md) para ver los detalles reales de compatibilidad y permisos en Wayland.

---

## Características

### 1. Cuadrícula superpuesta translúcida a pantalla completa
- Cubre la pantalla que se encuentra actualmente bajo el puntero, con esquinas cuadradas, sin barra lateral y sin textos de ayuda que estorben.
- Deja pasar los clics y no roba el foco: nunca quita el foco a tu aplicación activa ni cambia de espacio de trabajo en gestores de ventanas en mosaico (como AeroSpace en macOS).
- **10 columnas de altura completa** (`A S D F G H J K L ;`), **transparentes por defecto** (sin arcoíris) con 5 colores de columna personalizables opcionales de izquierda a derecha (o en espejo), configurables mediante un selector de color cuadrado, controles RGB 0–255 o introducción de códigos hexadecimales con doble clic.
- **30 filas por columna:** `Q W E R T Y U I O P A S D F G H J K L ; Z X C V B N M , . /`
- **Subcuadrícula de 10 × 3** dentro de la celda elegida (`QWERTYUIOP` / `ASDFGHJKL;` / `ZXCVBNM,./`).
- **Control deslizante de opacidad** del **10%** (casi transparente) al **100%** (preajustes: `10%`, `50%`, `100%`), que escala toda la superposición incluidos los tintes activados.
- **Animación de aparición gradual** opcional (~160 ms con curva ease-out) y **retraso de aparición de la superposición** configurable (`0–1000 ms`, instantáneo por defecto; las teclas siguen respondiendo durante el retraso).

### 2. Atajos de toque único con modificadores y modos de clic
- Los atajos utilizan Command/Win/Super, Option/Alt o Control **izquierdo o derecho**.
- Se activan **únicamente** al pulsar y soltar la tecla sola: los atajos normales como `Cmd+C` o `Cmd+Clic` siguen funcionando sin cambios.
- **Modo estándar (Standard, por defecto):** tras elegir Columna → Fila → Subcelda, pulsa:
  - `G` — Clic izquierdo
  - `H` — Clic derecho
  - `B` — Clic central
  - `D` — Doble clic
  - `T` — Triple clic
  - `V` — Atrás (botón 4 del ratón)
  - `F` — Adelante (botón 5 del ratón)
  - `Space` — Mover sin hacer clic
- **Modo rápido (Quick):** elige una familia de modificadores (`Command`/`Win`/`Super`, `Option`/`Alt` o `Control`; no se permiten pares mixtos).
  - Pulsa la tecla **izquierda** para abrir en modo **clic izquierdo**; pulsa la tecla **derecha** para abrir en modo **clic derecho**; opcionalmente pulsa **`B`** antes de la tecla de columna para **clic central**.
  - Hace clic de inmediato al pulsar la 3.ª tecla (subcuadrícula) (por ejemplo, pulsa Command izquierdo y luego `G`, `G`, `Q` para hacer clic izquierdo al instante).
- Pulsa `Backspace` para retroceder un paso en la selección, o `Esc` para cerrar la superposición.

### 3. Modo de desplazamiento continuo (Hover Mode)
- Modo independiente de movimiento continuo del puntero con su propio atajo de toque único (por defecto: **Option izquierdo** / **Alt izquierdo**). Tócalo para entrar; vuelve a tocarlo o pulsa `Esc` para salir.
- El puntero se mueve con suavidad mientras mantienes pulsada una tecla de dirección (con controles deslizantes de **Pointer speed** y **Mouse acceleration**) y se detiene al instante al soltarla.
- Mantén pulsada **Space** + cualquier tecla de dirección en modo Hover para desplazarte como con la rueda del ratón (arriba desplaza hacia arriba, abajo hacia abajo, izquierda/derecha en horizontal), con la opción **Smooth scroll** (desplazamiento suave estilo panel táctil o pasos instantáneos de rueda) y el control **Scroll speed**.
- `G` hace clic izquierdo (mantén `G` mientras te mueves para arrastrar), `H` hace clic derecho y `B` hace clic central sin salir del modo Hover.
- Opción de **indicador de Hover Mode** que muestra un pequeño recuadro gris `"Hover Mode"` en la parte superior central de la pantalla activa (debajo de la barra de menú / muesca) mientras el modo Hover está activo.
- Tanto **WASD** como las **teclas de flecha** funcionan por defecto (mostradas una junto a la otra en dos columnas en Ajustes) y cada dirección se puede personalizar con prevención automática de conflictos.

### 4. Ajustes, bandeja del sistema y privacidad
- Ventana de Ajustes con esquinas cuadradas y 5 pestañas: **Introduction**, **General** (incluye Permisos), **Appearance**, **Actions** y **About**.
- Al cerrar Ajustes (o pulsar `Cmd+W` en macOS), K2M se oculta en la barra de menú / bandeja del sistema (`Open settings`, `Quit`) mientras los atajos siguen activos; pulsar `Cmd+Q` desde la ventana cierra K2M por completo.
- **Registro local centrado en la privacidad:** registros rotativos limitados a <= 1 MB en total, sin guardar nunca las teclas pulsadas ni datos personales y sin envíos automáticos. Incluye los botones **Report a bug** (formulario de GitHub prellenado) y **Show log file**.

---

## Capturas de pantalla

| Superposición (50% transparente por defecto) | Superposición (5 colores personalizados) |
| --- | --- |
| ![Superposición transparente al 50% de opacidad](../screenshots/overlay-50-clear.png) | ![Superposición con 5 colores personalizados](../screenshots/overlay-custom-colors.png) |

| Ajustes — Appearance | Ajustes — Actions |
| --- | --- |
| ![Pestaña Appearance de Ajustes](../screenshots/settings-appearance.png) | ![Pestaña Actions de Ajustes](../screenshots/settings-actions-quick.png) |

---

## Compilar desde el código fuente

Requiere una versión reciente y estable de la cadena de herramientas de Rust (`cargo`, `rustc`).

### macOS
```bash
./scripts/build-macos.sh
# Salida: dist/macos-<arch>/Key to Mouse.app
```
En macOS, concede el permiso de **Accesibilidad** en **Ajustes del Sistema → Privacidad y seguridad → Accesibilidad** (y **Monitorización de entrada** si se solicita). K2M activa los atajos globales automáticamente en cuanto se concede el permiso.

#### Comportamiento con AeroSpace / gestores de ventanas en mosaico en macOS
Cuando la ventana de Ajustes está abierta, K2M muestra una `NSWindow` estándar de macOS (`AXStandardWindow`) bajo `NSApplicationActivationPolicyRegular`, de modo que AeroSpace la gestiona en el espacio de trabajo donde se abrió (al cambiar de espacio de trabajo, Ajustes permanece limpiamente en el suyo). Al cerrar Ajustes, K2M vuelve a ocultarse en la barra de menú (`NSApplicationActivationPolicyAccessory`). Mientras tanto, la cuadrícula superpuesta usa siempre un `NSPanel` sin bordes y sin activación (`CanJoinAllSpaces | FullScreenAuxiliary | Stationary | IgnoresCycle`, sin activar nunca la app), por lo que abrir la superposición nunca cambia de espacio de trabajo.

### Windows 11 *(Vista previa sin probar)*
```powershell
.\scripts\build-windows.ps1
# Salida: dist\k2m-windows-<arch>-untested-preview\
```
Nota: Windows UIPI impide que los procesos sin privilegios elevados hagan clic dentro de ventanas de Administrador a menos que K2M también se ejecute como Administrador.

### Linux — X11 y Wayland *(Vista previa sin probar)*
```bash
./scripts/build-linux.sh
# Salida: dist/k2m-linux-<arch>-untested-preview/
```
Consulta [docs/wayland.md](../wayland.md) para ver la matriz exacta de compatibilidad por escritorio (Sway, Hyprland, KDE Plasma 6, GNOME/Mutter, COSMIC), las limitaciones de Wayland, los permisos de `/dev/input` y `/dev/uinput`, y los comandos IPC del compositor (`k2m --trigger grid|quick-left|quick-right|hover`).

### Regenerar los iconos
```bash
./scripts/generate_icons.sh
```
Requiere `rsvg-convert` (librsvg, compatible con desenfoque gaussiano y sombras SVG), `python3` e `iconutil` (en macOS).

---

## Desarrollo y verificación

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Licencia

Distribuido bajo la licencia **GNU General Public License v3.0 or later** (`GPL-3.0-or-later`). Consulta [LICENSE](../../LICENSE).
