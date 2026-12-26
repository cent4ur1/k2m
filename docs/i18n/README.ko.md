[English](../../README.md) | [中文](README.zh-CN.md) | [Español](README.es.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | **한국어**

# Key to Mouse (K2M)

**Key to Mouse (K2M)**(`k2m`)는 **macOS**, **Windows 11**, **Linux(X11 및 Wayland)**에서 키보드만으로 마우스 포인터를 완전히 제어할 수 있는 오픈소스(**GPL-3.0-or-later**) Rust 데스크톱 애플리케이션입니다.

> **플랫폼 지원 현황**
> - **macOS (Apple Silicon 및 Intel):** 주요 지원 플랫폼으로, macOS에서 빌드 및 시각적 검증을 완료했습니다.
> - **Windows 11 (x64 및 ARM64):** **미검증 프리뷰** (CI에서 컴파일 완료, 실제 Windows 11 하드웨어에서는 아직 미확인).
> - **Linux X11 및 Wayland (x64 및 ARM64):** **미검증 프리뷰** (CI에서 컴파일 완료, 실제 Linux 하드웨어에서는 아직 미확인). Wayland의 정확한 지원 범위와 권한 요구 사항은 [docs/wayland.md](../wayland.md)를 참고하세요.

---

## 주요 기능

### 1. 전체 화면 반투명 그리드 오버레이
- 현재 포인터가 위치한 디스플레이를 직각 모서리로 덮으며, 사이드바나 불필요한 안내 문구가 없습니다.
- 클릭 투과 및 비활성(non-activating) 방식으로 동작하므로 실행 중인 앱의 포커스를 빼앗지 않고, 타일링 창 관리자(예: macOS의 AeroSpace)에서 작업 공간을 전환하지 않습니다.
- **전체 높이 10개 열**(`A S D F G H J K L ;`), **기본값은 투명**(무지개 색상 없음)이며, 정사각형 색상 선택기·RGB 0–255 조절기·더블 클릭 HEX 입력으로 왼쪽에서 오른쪽(또는 좌우 대칭) 5개 사용자 지정 열 색상을 선택적으로 설정할 수 있습니다.
- **열당 30개 행:** `Q W E R T Y U I O P A S D F G H J K L ; Z X C V B N M , . /`
- 선택한 셀 내부의 **10 × 3 서브 그리드**(`QWERTYUIOP` / `ASDFGHJKL;` / `ZXCVBNM,./`).
- **불투명도 슬라이더**는 **10%**(거의 투명)부터 **100%**까지 지원하며(`10%`, `50%`, `100%` 프리셋 제공), 활성화된 색상을 포함한 오버레이 전체에 적용됩니다.
- 선택적 부드러운 **페이드인 애니메이션**(약 160 ms ease-out) 및 설정 가능한 **오버레이 표시 지연**(`0–1000 ms`, 기본값 즉시 표시; 지연 중에도 키 입력은 정상 처리).

### 2. 보조 키 단독 탭 단축키 및 클릭 모드
- **왼쪽 또는 오른쪽** Command/Win/Super, Option/Alt, Control 키를 단축키로 사용할 수 있습니다.
- 키를 **단독으로 눌렀다가 뗄 때만** 작동하므로 `Cmd+C`나 `Cmd+클릭` 같은 일반 단축키는 그대로 유지됩니다.
- **표준 모드(Standard, 기본값):** 열 → 행 → 서브 셀을 선택한 뒤 아래 키를 누릅니다:
  - `G` — 왼쪽 클릭
  - `H` — 오른쪽 클릭
  - `B` — 가운데 클릭
  - `D` — 더블 클릭
  - `T` — 트리플 클릭
  - `V` — 뒤로(마우스 버튼 4)
  - `F` — 앞으로(마우스 버튼 5)
  - `Space` — 클릭 없이 이동만
- **빠른 모드(Quick):** 하나의 보조 키 계열을 선택합니다(`Command`/`Win`/`Super`, `Option`/`Alt` 또는 `Control`, 혼합 조합 불가).
  - **왼쪽** 키를 단독 탭하면 **왼쪽 클릭** 모드로, **오른쪽** 키를 단독 탭하면 **오른쪽 클릭** 모드로 오버레이가 열리며, 열 키 전에 **`B`**를 누르면 **가운데 클릭**으로 전환됩니다.
  - 3번째(서브 그리드) 키를 누르는 즉시 클릭이 실행됩니다(예: 왼쪽 Command 탭 → `G`, `G`, `Q` 입력 시 즉시 왼쪽 클릭).
- `Backspace`로 한 단계 이전 선택으로 돌아가고, `Esc`로 오버레이를 닫습니다.

### 3. 호버 모드(Hover Mode)
- 별도의 단독 탭 단축키(기본값: **왼쪽 Option** / **왼쪽 Alt**)로 진입하는 연속 포인터 이동 모드입니다. 한 번 탭하면 시작하고, 다시 탭하거나 `Esc`를 누르면 종료됩니다.
- 방향 키를 누르고 있는 동안 포인터가 부드럽게 이동하며(**Pointer speed** 및 **Mouse acceleration** 슬라이더로 조절 가능), 키를 놓으면 즉시 멈춥니다.
- **Space** + 호버 이동 키를 함께 누르면 마우스 휠처럼 스크롤됩니다(위는 위로, 아래는 아래로, 좌/우는 가로 스크롤). **Smooth scroll** 토글(터치패드 스타일 부드러운 스크롤 vs. 즉시 단계 스크롤)과 **Scroll speed** 슬라이더를 제공합니다.
- 호버 모드를 유지한 채 `G`로 왼쪽 클릭(`G`를 누른 채 이동하면 드래그 클릭), `H`로 오른쪽 클릭, `B`로 가운데 클릭을 수행할 수 있습니다.
- 선택적 **Hover Mode 표시기** 토글: 호버 모드가 활성화되어 있는 동안 커서가 있는 화면 상단 중앙(메뉴 막대 / 노치 아래)에 작은 회색 `"Hover Mode"` 상자를 표시합니다.
- 기본적으로 **WASD**와 **방향키**가 모두 작동하며(설정 화면에 두 열로 나란히 표시), 자동 충돌 방지 기능과 함께 각 방향 키를 자유롭게 변경할 수 있습니다.

### 4. 설정, 트레이 및 개인정보 보호
- 직각 디자인의 5개 탭 설정 창: **Introduction**, **General**(권한 포함), **Appearance**, **Actions**, **About**.
- 설정 창을 닫으면(macOS에서는 `Cmd+W`) K2M이 메뉴 막대 / 시스템 트레이(`Open settings`, `Quit`)로 숨겨지며 단축키는 계속 작동합니다. 설정 창에서 `Cmd+Q`를 누르면 앱이 완전히 종료됩니다.
- **개인정보 중심 로컬 로깅:** 총 <= 1 MB 이하로 제한된 순환 로그를 사용하며, 입력한 키나 개인 데이터는 절대 기록하지 않고 자동 업로드도 하지 않습니다. **Report a bug**(버전 및 OS가 미리 입력된 GitHub 이슈 양식)와 **Show log file** 버튼을 제공합니다.

---

## 스크린샷

| 오버레이 (50% 기본 투명) | 오버레이 (사용자 지정 5색) |
| --- | --- |
| ![50% 불투명도의 투명 오버레이](../screenshots/overlay-50-clear.png) | ![사용자 지정 5색 오버레이](../screenshots/overlay-custom-colors.png) |

| 설정 — Appearance | 설정 — Actions |
| --- | --- |
| ![설정 Appearance 탭](../screenshots/settings-appearance.png) | ![설정 Actions 탭](../screenshots/settings-actions-quick.png) |

---

## 소스에서 빌드하기

최신 안정 버전 Rust 툴체인(`cargo`, `rustc`)이 필요합니다.

### macOS
```bash
./scripts/build-macos.sh
# 출력: dist/macos-<arch>/Key to Mouse.app
```
macOS에서는 **시스템 설정 → 개인정보 보호 및 보안 → 손쉬운 사용**에서 **손쉬운 사용(Accessibility)** 권한을 허용하세요(요청 시 **입력 모니터링**도 허용). 권한이 부여되면 K2M이 전역 단축키를 자동으로 활성화합니다.

#### macOS의 AeroSpace / 타일링 창 관리자 동작
설정 창이 열려 있을 때 K2M은 `NSApplicationActivationPolicyRegular` 아래에서 표준 macOS `NSWindow`(`AXStandardWindow`)를 표시하므로 AeroSpace가 설정 창을 열린 작업 공간에 유지합니다(작업 공간을 전환해도 설정 창이 따라오지 않습니다). 설정 창을 닫으면 메뉴 막대(`NSApplicationActivationPolicyAccessory`)로 돌아갑니다. 한편 그리드 오버레이는 항상 테두리 없는 비활성 `NSPanel`(`CanJoinAllSpaces | FullScreenAuxiliary | Stationary | IgnoresCycle`, 앱을 절대 활성화하지 않음)을 사용하므로 오버레이를 열어도 작업 공간이 바뀌지 않습니다.

### Windows 11 *(미검증 프리뷰)*
```powershell
.\scripts\build-windows.ps1
# 출력: dist\k2m-windows-<arch>-untested-preview\
```
참고: Windows UIPI 제한으로 인해 관리자 권한 없이 실행된 프로세스는 K2M도 관리자 권한으로 실행하지 않는 한 관리자 창 내부를 클릭할 수 없습니다.

### Linux — X11 및 Wayland *(미검증 프리뷰)*
```bash
./scripts/build-linux.sh
# 출력: dist/k2m-linux-<arch>-untested-preview/
```
데스크톱 환경별 정확한 지원 매트릭스(Sway, Hyprland, KDE Plasma 6, GNOME/Mutter, COSMIC), Wayland 제약 사항, `/dev/input` 및 `/dev/uinput` 권한, 컴포지터 IPC 명령(`k2m --trigger grid|quick-left|quick-right|hover`)은 [docs/wayland.md](../wayland.md)를 참고하세요.

### 아이콘 다시 생성하기
```bash
./scripts/generate_icons.sh
```
`rsvg-convert`(SVG 가우시안 블러 및 그림자를 지원하는 librsvg), `python3`, 그리고 `iconutil`(macOS)이 필요합니다.

---

## 개발 및 검증

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## 라이선스

**GNU General Public License v3.0 or later**(`GPL-3.0-or-later`) 라이선스에 따라 배포됩니다. 자세한 내용은 [LICENSE](../../LICENSE)를 참고하세요.
