[English](../../README.md) | [中文](README.zh-CN.md) | [Español](README.es.md) | [Français](README.fr.md) | **Português** | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | [한국어](README.ko.md)

# Key to Mouse (K2M)

**Key to Mouse (K2M)** (`k2m`) é um aplicativo de desktop de código aberto em Rust sob a licença **GPL-3.0-or-later** para controlar o ponteiro do mouse inteiramente pelo teclado no **macOS**, **Windows 11** e **Linux (X11 e Wayland)**.

> **Status das plataformas**
> - **macOS (Apple Silicon e Intel):** Plataforma principal, compilada e verificada visualmente no macOS.
> - **Windows 11 (x64 e ARM64):** **Prévia não testada** (compilada em CI, ainda não confirmada em hardware físico com Windows 11).
> - **Linux X11 e Wayland (x64 e ARM64):** **Prévia não testada** (compilada em CI, ainda não confirmada em hardware físico com Linux). Consulte [docs/wayland.md](../wayland.md) para detalhes reais de recursos e permissões do Wayland.

---

## Recursos

### 1. Sobreposição de grade translúcida em tela cheia
- Cobre o monitor atualmente sob o ponteiro com cantos quadrados, sem barra lateral e sem textos de ajuda poluindo a tela.
- Permite cliques através dela e não rouba o foco — nunca tira o foco do aplicativo ativo nem troca de área de trabalho em gerenciadores de janelas em mosaico (como o AeroSpace no macOS).
- **10 colunas de altura total** (`A S D F G H J K L ;`), **transparentes por padrão** (sem arco-íris), com 5 cores de coluna personalizáveis opcionais da esquerda para a direita (ou espelhadas), configuráveis por meio de um seletor quadrado, controles RGB 0–255 ou entrada hexadecimal com clique duplo.
- **30 linhas por coluna:** `Q W E R T Y U I O P A S D F G H J K L ; Z X C V B N M , . /`
- **Subgrade 10 × 3** dentro da célula escolhida (`QWERTYUIOP` / `ASDFGHJKL;` / `ZXCVBNM,./`).
- **Controle deslizante de opacidade** de **10%** (quase transparente) a **100%** (predefinições: `10%`, `50%`, `100%`), ajustando toda a sobreposição incluindo quaisquer cores ativadas.
- **Animação suave de surgimento (fade-in)** opcional (~160 ms ease-out) e **atraso de exibição da grade** configurável (`0–1000 ms`, instantâneo por padrão; as teclas continuam funcionando durante o atraso).

### 2. Atalhos de toque único com modificadores e modos de clique
- Os atalhos usam Command/Win/Super, Option/Alt ou Control (**esquerdo ou direito**).
- Acionam **somente** quando pressionados e soltos sozinhos — atalhos normais como `Cmd+C` ou `Cmd+Clique` continuam funcionando normalmente.
- **Modo padrão (Standard):** após selecionar Coluna → Linha → Subcélula, pressione:
  - `G` — Clique esquerdo
  - `H` — Clique direito
  - `B` — Clique do meio
  - `D` — Clique duplo
  - `T` — Clique triplo
  - `V` — Voltar (botão 4 do mouse)
  - `F` — Avançar (botão 5 do mouse)
  - `Space` — Mover sem clicar
- **Modo rápido (Quick):** escolha uma família de modificadores (`Command`/`Win`/`Super`, `Option`/`Alt` ou `Control`; pares mistos não são permitidos).
  - Toque na tecla **esquerda** para abrir no modo **clique esquerdo**; toque na tecla **direita** para abrir no modo **clique direito**; opcionalmente pressione **`B`** antes da tecla de coluna para **clique do meio**.
  - Clica imediatamente ao pressionar a 3.ª tecla (subgrade) (por exemplo, toque em Command esquerdo e depois `G`, `G`, `Q` para clicar com o botão esquerdo imediatamente).
- Pressione `Backspace` para voltar uma etapa da seleção, ou `Esc` para fechar a sobreposição.

### 3. Modo de movimento contínuo (Hover Mode)
- Modo contínuo separado com seu próprio atalho de toque único (padrão: **Option esquerdo** / **Alt esquerdo**). Toque para entrar; toque novamente ou pressione `Esc` para sair.
- O ponteiro se move suavemente enquanto uma tecla de direção é mantida pressionada (com controles deslizantes **Pointer speed** e **Mouse acceleration**) e para imediatamente ao soltar.
- Mantenha **Space** + qualquer tecla de direção do Hover para rolar (Cima rola para cima, Baixo para baixo, Esquerda/Direita rola horizontalmente), com a opção **Smooth scroll** (rolagem suave estilo touchpad ou passos instantâneos da roda) e o controle **Scroll speed**.
- `G` faz clique esquerdo (segure `G` enquanto se move para arrastar), `H` faz clique direito e `B` faz clique do meio mantendo-se no modo Hover.
- Alternador opcional do **indicador de Hover Mode** que exibe uma pequena caixa cinza `"Hover Mode"` no topo central da tela ativa (abaixo da barra de menus / entalhe) enquanto o modo Hover está ativo.
- Tanto **WASD** quanto as **teclas de seta** funcionam por padrão (mostradas lado a lado em duas colunas nas Configurações), e cada direção pode ser personalizada com prevenção automática de conflitos.

### 4. Configurações, bandeja do sistema e privacidade
- Janela de Configurações com cantos quadrados e 5 abas: **Introduction**, **General** (incluindo Permissões), **Appearance**, **Actions** e **About**.
- Fechar as Configurações (ou `Cmd+W` no macOS) oculta o K2M na barra de menus / bandeja do sistema (`Open settings`, `Quit`) enquanto os atalhos continuam funcionando; pressionar `Cmd+Q` na janela encerra o K2M por completo.
- **Registro local com foco em privacidade:** arquivos de log rotativos limitados a <= 1 MB no total, sem jamais gravar teclas digitadas ou dados pessoais, e sem envios automáticos. Inclui os botões **Report a bug** (formulário do GitHub pré-preenchido) e **Show log file**.

---

## Capturas de tela

| Sobreposição (50% transparente padrão) | Sobreposição (5 cores personalizadas) |
| --- | --- |
| ![Sobreposição transparente a 50% de opacidade](../screenshots/overlay-50-clear.png) | ![Sobreposição com 5 cores personalizadas](../screenshots/overlay-custom-colors.png) |

| Configurações — Appearance | Configurações — Actions |
| --- | --- |
| ![Aba Appearance das Configurações](../screenshots/settings-appearance.png) | ![Aba Actions das Configurações](../screenshots/settings-actions-quick.png) |

---

## Compilando a partir do código-fonte

Requer uma toolchain Rust estável recente (`cargo`, `rustc`).

### macOS
```bash
./scripts/build-macos.sh
# Saída: dist/macos-<arch>/Key to Mouse.app
```
No macOS, conceda permissão de **Acessibilidade** em **Ajustes do Sistema → Privacidade e Segurança → Acessibilidade** (e **Monitoramento de Entrada**, se solicitado). O K2M ativa os atalhos globais automaticamente assim que a permissão é concedida.

#### Comportamento com AeroSpace / gerenciadores em mosaico no macOS
Quando a janela de Configurações está aberta, o K2M apresenta uma `NSWindow` padrão do macOS (`AXStandardWindow`) sob `NSApplicationActivationPolicyRegular`, para que o AeroSpace a gerencie no espaço de trabalho onde foi aberta (trocar de espaço de trabalho deixa as Configurações no seu espaço original). Fechar as Configurações oculta o K2M novamente na barra de menus (`NSApplicationActivationPolicyAccessory`). Enquanto isso, a sobreposição de grade usa sempre um `NSPanel` sem bordas e não ativante (`CanJoinAllSpaces | FullScreenAuxiliary | Stationary | IgnoresCycle`, sem nunca ativar o aplicativo), portanto acionar a sobreposição nunca troca de espaço de trabalho.

### Windows 11 *(Prévia não testada)*
```powershell
.\scripts\build-windows.ps1
# Saída: dist\k2m-windows-<arch>-untested-preview\
```
Observação: o Windows UIPI impede que processos sem elevação cliquem dentro de janelas de Administrador, a menos que o K2M também seja executado como Administrador.

### Linux — X11 e Wayland *(Prévia não testada)*
```bash
./scripts/build-linux.sh
# Saída: dist/k2m-linux-<arch>-untested-preview/
```
Consulte [docs/wayland.md](../wayland.md) para a matriz exata de suporte por ambiente de desktop (Sway, Hyprland, KDE Plasma 6, GNOME/Mutter, COSMIC), limitações do Wayland, permissões de `/dev/input` e `/dev/uinput`, e comandos IPC do compositor (`k2m --trigger grid|quick-left|quick-right|hover`).

### Regenerando os ícones
```bash
./scripts/generate_icons.sh
```
Requer `rsvg-convert` (librsvg, com suporte a desfoque gaussiano e sombras em SVG), `python3` e `iconutil` (no macOS).

---

## Desenvolvimento e verificação

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Licença

Licenciado sob a **GNU General Public License v3.0 or later** (`GPL-3.0-or-later`). Consulte [LICENSE](../../LICENSE).
