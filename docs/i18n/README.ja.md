[English](../../README.md) | [中文](README.zh-CN.md) | [Español](README.es.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | **日本語** | [한국어](README.ko.md)

# Key to Mouse (K2M)

**Key to Mouse (K2M)**（`k2m`）は、**macOS**、**Windows 11**、**Linux（X11 および Wayland）** でマウスカーソルをキーボードだけで完全に操作できる、**GPL-3.0-or-later** ライセンスのオープンソース Rust デスクトップアプリケーションです。

> **プラットフォーム対応状況**
> - **macOS（Apple Silicon / Intel）：** 主要ターゲット。macOS 上でビルドおよび視覚的検証済み。
> - **Windows 11（x64 / ARM64）：** **未検証プレビュー**（CI でコンパイル済み、Windows 11 実機での確認は未実施）。
> - **Linux X11 / Wayland（x64 / ARM64）：** **未検証プレビュー**（CI でコンパイル済み、Linux 実機での確認は未実施）。Wayland の正確な機能制限と権限要件については [docs/wayland.md](../wayland.md) をご覧ください。

---

## 主な機能

### 1. フルスクリーン半透明グリッドオーバーレイ
- 現在のカーソルがあるディスプレイ全体を角丸なしの四角形で覆い、サイドバーや不要なヒント表示を排除しています。
- クリックスルーかつ非アクティブ化設計のため、使用中のアプリからフォーカスを奪わず、タイル型ウィンドウマネージャ（macOS の AeroSpace など）でワークスペースが切り替わることもありません。
- **全高 10 列**（`A S D F G H J K L ;`）。**デフォルトは透明**（レインボー着色なし）で、オプションで 5 色のカスタム列カラーを左から右（または左右対称ミラー）に設定可能。正方形カラーピッカー、RGB 0–255 スライダー/入力、またはダブルクリックによる HEX 入力に対応しています。
- **各列 30 行：** `Q W E R T Y U I O P A S D F G H J K L ; Z X C V B N M , . /`
- 選択したセル内の **10 × 3 サブグリッド**（`QWERTYUIOP` / `ASDFGHJKL;` / `ZXCVBNM,./`）。
- **不透明度スライダー**は **10%**（ほぼ透明）〜 **100%**（プリセット：`10%`、`50%`、`100%`）に対応し、有効にしたカラー着色を含めてオーバーレイ全体に適用されます。
- オプションの滑らかな**フェードインアニメーション**（約 160 ms イーズアウト）と設定可能な**オーバーレイ表示遅延**（`0–1000 ms`、デフォルトは即時表示。遅延中もキー入力は有効）。

### 2. 修飾キー単独タップのホットキーとクリックモード
- ホットキーには **左右いずれか** の Command/Win/Super、Option/Alt、Control を割り当てられます。
- **単独で押して離したときのみ**反応するため、`Cmd+C` や `Cmd+クリック` のような通常のショートカットはそのまま使えます。
- **標準モード（Standard、デフォルト）：** 列 → 行 → サブセル の順に選んだあと、次のキーで操作します。
  - `G` — 左クリック
  - `H` — 右クリック
  - `B` — 中クリック
  - `D` — ダブルクリック
  - `T` — トリプルクリック
  - `V` — 戻る（マウスボタン 4）
  - `F` — 進む（マウスボタン 5）
  - `Space` — クリックせず移動のみ
- **クイックモード（Quick）：** 修飾キーの種類を 1 つ選択します（`Command`/`Win`/`Super`、`Option`/`Alt`、または `Control`。異なる種類の混在は不可）。
  - **左側**のキーを単独タップすると**左クリックモード**、**右側**のキーを単独タップすると**右クリックモード**でオーバーレイが開きます。列キーの前に **`B`** を押すと**中クリック**に切り替わります。
  - 3 つ目（サブグリッド）のキーを押した瞬間に即座にクリックします（例：左 Command を単独タップ → `G` → `G` → `Q` で即座に左クリック）。
- `Backspace` で選択を 1 つ前に戻り、`Esc` でオーバーレイを閉じます。

### 3. ホバーモード（Hover Mode）
- 独自の単独タップホットキー（デフォルト：**左 Option** / **左 Alt**）で切り替える連続カーソル移動モードです。タップで開始し、もう一度タップするか `Esc` で終了します。
- 方向キーを押し続けている間、カーソルが滑らかに移動し（**Pointer speed** と **Mouse acceleration** スライダーで調整可能）、離すと即座に停止します。
- **Space** キーを押しながら任意のホバー移動キーを押すとマウスホイールのようにスクロールします（上で上スクロール、下で下スクロール、左/右で横スクロール）。**Smooth scroll**（タッチパッド風の滑らかなスクロール / 即時ステップ切替）と **Scroll speed** スライダーを備えています。
- ホバーモードのまま `G` で左クリック（`G` を押しながら移動するとドラッグ）、`H` で右クリック、`B` で中クリックが可能です。
- オプションの **Hover Mode インジケーター** トグル：ホバーモード中、カーソルがある画面の上部中央（メニューバー / ノッチの下）に小さなグレーの `"Hover Mode"` ボックスを表示します。
- デフォルトで **WASD** と **矢印キー** の両方に対応しており（設定画面では 2 列並びで表示）、各方向は競合防止機能付きで自由にカスタマイズできます。

### 4. 設定、メニューバー / トレイ、プライバシー
- 角ばったデザインの 5 タブ設定ウィンドウ：**Introduction**、**General**（権限を含む）、**Appearance**、**Actions**、**About**。
- 設定ウィンドウを閉じる（macOS では `Cmd+W`）と K2M はメニューバー / システムトレイ（`Open settings`、`Quit`）に格納され、ホットキーはそのまま動作し続けます。設定ウィンドウから `Cmd+Q` を押すとアプリを完全に終了します。
- **プライバシー重視のローカルログ：** ローテーション対応で合計 <= 1 MB 上限。入力したキーや個人データは一切記録せず、自動アップロードも行いません。**Report a bug**（バージョン・OS 入力済みの GitHub Issue フォームを開く）および **Show log file** ボタンを備えています。

---

## スクリーンショット

| オーバーレイ（50% デフォルト透明） | オーバーレイ（カスタム 5 色） |
| --- | --- |
| ![不透明度 50% の透明オーバーレイ](../screenshots/overlay-50-clear.png) | ![カスタム 5 色オーバーレイ](../screenshots/overlay-custom-colors.png) |

| 設定 — Appearance | 設定 — Actions |
| --- | --- |
| ![設定の Appearance タブ](../screenshots/settings-appearance.png) | ![設定の Actions タブ](../screenshots/settings-actions-quick.png) |

---

## ソースからのビルド

比較的新しい安定版 Rust ツールチェーン（`cargo`、`rustc`）が必要です。

### macOS
```bash
./scripts/build-macos.sh
# 出力: dist/macos-<arch>/Key to Mouse.app
```
macOS では、**システム設定 → プライバシーとセキュリティ → アクセシビリティ** で **アクセシビリティ** 権限を許可してください（プロンプトが出た場合は **入力監視** も許可）。権限が付与されると、K2M は自動的にグローバルホットキーを有効化します。

#### macOS での AeroSpace / タイル型ウィンドウマネージャの挙動
設定ウィンドウを開いている間、K2M は `NSApplicationActivationPolicyRegular` のもとで標準の macOS `NSWindow`（`AXStandardWindow`）として表示されるため、AeroSpace が開いたワークスペース上で適切に管理します（ワークスペースを切り替えても設定ウィンドウは元のワークスペースに残ります）。設定を閉じるとメニューバー常駐（`NSApplicationActivationPolicyAccessory`）に戻ります。一方、グリッドオーバーレイは常に枠なし・非アクティブ化の `NSPanel`（`CanJoinAllSpaces | FullScreenAuxiliary | Stationary | IgnoresCycle`、アプリを一切アクティブ化しない）を使用するため、オーバーレイ起動でワークスペースが切り替わることはありません。

### Windows 11 *（未検証プレビュー）*
```powershell
.\scripts\build-windows.ps1
# 出力: dist\k2m-windows-<arch>-untested-preview\
```
注：Windows UIPI により、管理者権限なしで起動されたプロセスは、K2M 自体も管理者として実行しない限り管理者ウィンドウ内をクリックできません。

### Linux — X11 および Wayland *（未検証プレビュー）*
```bash
./scripts/build-linux.sh
# 出力: dist/k2m-linux-<arch>-untested-preview/
```
各デスクトップ環境（Sway、Hyprland、KDE Plasma 6、GNOME/Mutter、COSMIC）の対応表、Wayland の制約、`/dev/input` と `/dev/uinput` の権限、コンポジタ IPC コマンド（`k2m --trigger grid|quick-left|quick-right|hover`）については [docs/wayland.md](../wayland.md) を参照してください。

### アイコンの再生成
```bash
./scripts/generate_icons.sh
```
`rsvg-convert`（SVG のガウスぼかしおよびドロップシャドウ対応の librsvg）、`python3`、および `iconutil`（macOS）が必要です。

---

## 開発と検証

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## ライセンス

**GNU General Public License v3.0 or later**（`GPL-3.0-or-later`）の下でライセンスされています。詳細は [LICENSE](../../LICENSE) をご覧ください。
