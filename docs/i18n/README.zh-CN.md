[English](../../README.md) | **中文** | [Español](README.es.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | [한국어](README.ko.md)

# Key to Mouse (K2M)

**Key to Mouse (K2M)**（`k2m`）是一款开源的、采用 **GPL-3.0-or-later** 许可证的 Rust 桌面应用程序，可让你完全通过键盘控制鼠标指针，支持 **macOS**、**Windows 11** 和 **Linux（X11 与 Wayland）**。

> **平台支持状态**
> - **macOS（Apple Silicon 与 Intel）：** 主要目标平台，已在 macOS 上构建并完成视觉验证。
> - **Windows 11（x64 与 ARM64）：** **未经测试的预览版**（已在 CI 中编译通过，尚未在物理 Windows 11 设备上验证）。
> - **Linux X11 与 Wayland（x64 与 ARM64）：** **未经测试的预览版**（已在 CI 中编译通过，尚未在物理 Linux 设备上验证）。请参阅 [docs/wayland.md](../wayland.md) 了解真实的 Wayland 功能支持情况与权限要求。

---

## 功能特性

### 1. 全屏半透明网格覆盖层
- 覆盖当前鼠标指针所在的显示器，采用直角边框，无侧边栏，无多余提示文字干扰。
- 支持鼠标穿透且不会抢占焦点——绝不会从当前活动应用夺走焦点，也不会在平铺式窗口管理器（如 macOS 上的 AeroSpace）中切换工作区。
- **10 个全高列**（`A S D F G H J K L ;`），**默认透明无底色**（无彩虹色调），可选启用 5 格自定义列颜色，支持从左到右或对称镜像排列，可通过方形取色器、RGB 0–255 滑块/输入框或双击输入十六进制色值进行配置。
- **每列 30 行：** `Q W E R T Y U I O P A S D F G H J K L ; Z X C V B N M , . /`
- 在所选单元格内提供 **10 × 3 子网格**（`QWERTYUIOP` / `ASDFGHJKL;` / `ZXCVBNM,./`）。
- **不透明度滑块**支持 **10%**（近乎透明）到 **100%**（预设：`10%`、`50%`、`100%`），同步缩放整个覆盖层以及所有启用的列着色。
- 可选平滑**淡入动画**（约 160 ms 缓出效果）以及可调节的**覆盖层弹出延迟**（`0–1000 ms`，默认即时弹出；延迟期间按键仍会正常响应）。

### 2. 修饰键单击快捷键与点击模式
- 快捷键可使用**左或右** Command/Win/Super、Option/Alt 或 Control 键。
- **仅在单独按下并松开时触发**——`Cmd+C` 或 `Cmd+点击` 等常规组合快捷键不受影响。
- **标准模式（Standard，默认）：** 依次按下 列 → 行 → 子格 后，按以下按键执行操作：
  - `G` — 左键单击
  - `H` — 右键单击
  - `B` — 中键单击
  - `D` — 双击
  - `T` — 三击
  - `V` — 后退（鼠标按键 4）
  - `F` — 前进（鼠标按键 5）
  - `Space` — 仅移动指针不点击
- **快速模式（Quick）：** 选择一组修饰键（`Command`/`Win`/`Super`、`Option`/`Alt` 或 `Control`，不允许混搭）。
  - 轻按**左侧**修饰键以**左键点击**模式打开覆盖层；轻按**右侧**修饰键以**右键点击**模式打开覆盖层；在按列键之前按 **`B`** 可切换为**中键点击**模式。
  - 按下第 3 个（子网格）键时立即执行点击（例如：轻按左 Command，再依次按 `G`、`G`、`Q` 即可立即左键点击）。
- 按 `Backspace` 返回上一步选择，按 `Esc` 关闭覆盖层。

### 3. 悬停模式（Hover Mode）
- 独立的连续指针移动模式，拥有专属单击快捷键（默认：**左 Option** / **左 Alt**）。轻按进入；再次轻按或按 `Esc` 退出。
- 按住方向键即可平滑移动指针（支持调节 **Pointer speed** 指针速度与 **Mouse acceleration** 鼠标加速度滑块），松开即刻停止并重置加速度。
- 按住 **Space** + 任意悬停方向键即可模拟滚轮滚动（上键向上滚动，下键向下滚动，左/右键水平滚动），支持 **Smooth scroll** 平滑滚动开关（触控板式平滑滚动或即时步进滚轮）以及 **Scroll speed** 滚动速度滑块。
- 按 `G` 执行左键点击（按住 `G` 同时移动可拖动点击），按 `H` 执行右键点击，按 `B` 执行中键点击，操作后仍保持在悬停模式中。
- 可选 **悬停模式指示器** 开关：进入悬停模式时，在当前活动屏幕顶部中央（菜单栏 / 刘海下方）显示一个小巧的灰色 `"Hover Mode"` 提示框。
- 默认同时支持 **WASD** 和 **方向键**（在设置中并排显示为两列），每个方向均可自定义，并自动防止按键冲突。

### 4. 设置、系统托盘与隐私保护
- 直角风格设置窗口包含 5 个标签页：**Introduction**（入门与快捷键）、**General**（常规与权限）、**Appearance**（外观）、**Actions**（操作）与 **About**（关于）。
- 关闭设置窗口（或 macOS 上按 `Cmd+W`）会将 K2M 隐藏至菜单栏 / 系统托盘（提供 `Open settings` 与 `Quit` 菜单），全局快捷键继续生效；在设置窗口中按 `Cmd+Q` 可完全退出应用。
- **本地隐私优先日志：** 轮转日志总大小上限 <= 1 MB，绝不记录输入的按键或个人数据，且不会自动上传任何内容。内置 **Report a bug**（自动填充版本与系统的 GitHub Issue 表单）和 **Show log file** 按钮。

---

## 界面截图

| 覆盖层（50% 默认透明） | 覆盖层（5 色自定义配色） |
| --- | --- |
| ![50% 不透明度的透明覆盖层](../screenshots/overlay-50-clear.png) | ![自定义 5 色配色的覆盖层](../screenshots/overlay-custom-colors.png) |

| 设置 — 外观（Appearance） | 设置 — 操作（Actions） |
| --- | --- |
| ![设置的外观标签页](../screenshots/settings-appearance.png) | ![设置的操作标签页](../screenshots/settings-actions-quick.png) |

---

## 从源码构建

需要较新版本的稳定版 Rust 工具链（`cargo`、`rustc`）。

### macOS
```bash
./scripts/build-macos.sh
# 输出路径：dist/macos-<arch>/Key to Mouse.app
```
在 macOS 上，请在 **系统设置 → 隐私与安全性 → 辅助功能** 中授予 **辅助功能（Accessibility）** 权限（若系统提示，也请授予 **输入监控（Input Monitoring）** 权限）。获得权限后，K2M 会自动启用全局快捷键。

#### macOS 上的 AeroSpace / 平铺式窗口管理器行为
当设置窗口打开时，K2M 会在 `NSApplicationActivationPolicyRegular` 下呈现标准的 macOS `NSWindow`（`AXStandardWindow`），使 AeroSpace 能够将其管理在打开时所在的工作区中（切换工作区时设置窗口会留在原工作区）。关闭设置窗口会将 K2M 隐藏回菜单栏（`NSApplicationActivationPolicyAccessory`）。与此同时，网格覆盖层始终使用无边框且不激活应用的 `NSPanel`（`CanJoinAllSpaces | FullScreenAuxiliary | Stationary | IgnoresCycle`，绝不激活应用），因此唤出覆盖层永远不会导致工作区切换。

### Windows 11 *（未经测试的预览版）*
```powershell
.\scripts\build-windows.ps1
# 输出路径：dist\k2m-windows-<arch>-untested-preview\
```
注意：由于 Windows UIPI 限制，非管理员权限进程无法点击管理员权限窗口内部，除非同样以管理员身份运行 K2M。

### Linux — X11 与 Wayland *（未经测试的预览版）*
```bash
./scripts/build-linux.sh
# 输出路径：dist/k2m-linux-<arch>-untested-preview/
```
请参阅 [docs/wayland.md](../wayland.md) 查看各桌面环境（Sway、Hyprland、KDE Plasma 6、GNOME/Mutter、COSMIC）的具体支持矩阵、Wayland 限制、`/dev/input` 与 `/dev/uinput` 权限说明以及合成器 IPC 命令（`k2m --trigger grid|quick-left|quick-right|hover`）。

### 重新生成图标
```bash
./scripts/generate_icons.sh
```
需要 `rsvg-convert`（librsvg，支持 SVG 高斯模糊与阴影）、`python3` 以及 `iconutil`（macOS）。

---

## 开发与验证

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## 许可证

采用 **GNU General Public License v3.0 or later**（`GPL-3.0-or-later`）许可证发布。详见 [LICENSE](../../LICENSE)。
