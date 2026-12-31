# Análise Competitiva, Arquitetura de Referência e Licenciamento — Soneca Terminal

> **Data da pesquisa:** 2026-12-31  
> **Escopo:** Levantamento prévio em fontes primárias para orientar o spike técnico (`Fase 0`), o ADR inicial (`docs/adr/0001-terminal.md`), a direção visual (`docs/DESIGN.md`) e os módulos locais (`docs/LOCAL_DATA.md`) do **Soneca Terminal** (`Apache-2.0`, Windows 10/11 primeiro, R$ 0, local-first e offline-first).  
> **Nota metodológica:** Este relatório separa **fatos verificados** em documentação oficial/registros de pacotes de **hipóteses a validar no spike** e **recomendações**. Nenhuma funcionalidade é declarada inédita sem evidência e nenhuma superioridade de desempenho é afirmada sem benchmark controlado.

---

## 1. Resumo Executivo

1. **Lacuna real de mercado (especialmente no Windows):** O mercado de emuladores GPU maduros (Alacritty, WezTerm, Windows Terminal, Warp) e o mercado recente de gerenciadores multiagente CLI (Agent Deck, cmux, Claude Squad, Conductor, Nimbalyst) ainda operam de forma fragmentada:
   - **Ghostty** e **Kitty** não possuem aplicativo GUI oficial para Windows (Ghostty retirou o app GUI Windows do roadmap oficial e foca em `libghostty` para projetos downstream).
   - **Warp** oferece blocos, workflows e agentes no Windows, mas é proprietário, exige inicialização online no primeiro uso e centraliza sincronização/IA/colaboração em nuvem e planos pagos.
   - **Tabby** tem ótima UX e perfis, mas usa Electron (`xterm-webgl`), com alto consumo de RAM em múltiplas sessões e telemetria ativada por padrão (desativável).
   - **WezTerm** e **Windows Terminal** são excelentes bases nativas no Windows, mas não oferecem uma UX orientada a projetos/multiagentes com receitas visuais portáteis sem programação em Lua/JSON manual.
   - **Gerenciadores de agentes CLI** como `cmux` (macOS/Ghostty), `Claude Squad` e `Agent Deck` (baseados em `tmux`/TUI/Web UI) já validam o padrão de *sidebar vertical + worktrees + estados reais*, porém quase sempre dependem de macOS ou `tmux`, ou não entregam um emulador de terminal desktop nativo Windows com receitas visuais e histórico estruturado local.
2. **Recomendação técnica para o spike (`Fase 0`):**
   - **Núcleo de emulação e PTY:** Testar **`alacritty_terminal 0.26.0` (`Apache-2.0`) usando seu próprio `tty` (ConPTY nativo via `windows-sys`/`miow`/`piper`) + `event_loop`**, evitando duplicação com `portable-pty`. Manter `portable-pty 0.9.0` (`MIT`) apenas como plano B documentado caso o spike encontre bloqueio concreto no ConPTY de `alacritty_terminal` (ex.: captura de exit code ou teardown de processo no Windows).
   - **UI e renderização:** Validar **`eframe 0.38.1` (`MIT OR Apache-2.0`) com `egui-wgpu` (`wgpu ^30.0`)** e opção de fallback `glow` para GPUs antigas, impondo *repaint orientado a eventos* (CPU ociosa próxima de zero). Documentar `iced 0.14.0` (`MIT`, `wgpu` + `cosmic-text`) como principal alternativa caso `egui` falhe em shaping/Unicode/IME ou ergonomia da grade de terminal no spike. **Descartar `slint`** por incompatibilidade de licença com distribuição aberta pura em `Apache-2.0`.
3. **Princípio de integração com agentes:** Camada 1 universal via PTY real para qualquer CLI (sem alterar o funcionamento original), somada a adaptadores opt-in baseados apenas em interfaces oficiais documentadas (Claude Code Hooks, Codex `app-server`/CLI, Hermes CLI/sessões, OpenCode CLI/ACP, Gemini CLI), sem scraping frágil de texto e sem automação oculta.

---

## 2. Matriz Comparativa de Emuladores de Terminal (Fontes Primárias)

| Terminal | Stack / GPU Renderer | Licença | Windows Nativo | Abas, Painéis e Workspaces | Blocos / Histórico / Shell Integration | Automação e Receitas | Integração IA | Configuração e Curva | Privacidade / Conta / Offline | Limitações Principais |
|---|---|---|---|---|---|---|---|---|---|---|
| **Warp** | Rust / GPU nativo | Proprietária (docs abertas) | **Sim** (x64/ARM64; PowerShell, WSL, Git Bash) | Abas, splits, sessões e Warp Drive (nuvem) | **Sim** — Command Blocks nativos, navegação/cópia por bloco | **Sim** — Workflows parametrizados + Warp Drive (nuvem/equipe) | Nativa (Agent Mode, BYOK e planos pagos) | GUI moderna, curva muito baixa | Conta opcional após init, mas **1º uso requer internet**; telemetria opt-out; nuvem para sync/IA | Código fechado; recursos colaborativos/IA atrelados à conta/nuvem; não é focado em orquestrar múltiplos agentes CLI externos em pé de igualdade |
| **WezTerm** | Rust / WebGPU (DX12, Vulkan, Metal) e OpenGL | **MIT** | **Sim** (ConPTY, Win 10 1809+) | Abas, splits, **Workspaces nomeados** e mux nativo (SSH/Unix) | **Sim** — OSC 133 (`wezterm.sh`), seleção/pulo por prompt | Alta via **Lua** (`wezterm.mux`, eventos, CLI) | Nenhuma nativa (roda CLIs em PTY) | Config em **Lua**; curva média-alta (sem GUI de configuração) | 100% local, sem conta, offline | Falta UI visual para workspaces/receitas; configuração exige escrever Lua; RAM base maior que Alacritty |
| **Ghostty** | Zig / Metal (macOS), OpenGL (Linux); `libghostty` C ABI | **MIT** | **Não oficial** (GUI Windows fora do roadmap; `libghostty-vt` testa em Windows) | Abas/splits nativos (AppKit/GTK4); sem mux próprio | **Sim** — injeção automática de shell integration (`bash`, `zsh`, `fish`, `nushell`, `elvish`), OSC 133 | Limitada ao CLI/config e wrappers externos (`libghostty`) | Nenhuma nativa | Arquivo chave-valor simples, defaults excelentes; curva baixa | 100% local, sem conta, offline | **Sem app oficial para Windows**; sem sidebar de projetos, receitas ou orquestração de agentes |
| **Alacritty** | Rust / OpenGL 3.3 / GLES 2.0 | **Apache-2.0** | **Sim** (ConPTY, Win 10 1809+) | **Não** possui abas nem splits nativos (delega a `tmux`/WM) | Scrollback + busca Vi-mode; sem blocos nem histórico estruturado | Nenhuma nativa | Nenhuma nativa | TOML simples; curva média (tudo via arquivo) | 100% local, sem conta, offline | Minimalismo proposital: exige ferramentas externas para abas, splits, sessões e automação |
| **Kitty** | C + Python / OpenGL | **GPLv3** | **Não oficial** (Linux, macOS, BSD apenas) | Abas, layouts/splits, **Session files** (`--session`) | **Sim** — shell integration nativa + pulo de prompt + protocolo gráfico Kitty | **Alta** — `kitten @` (controle remoto JSON) + Kittens em Python | Nenhuma nativa | `kitty.conf` bem documentado; curva média | 100% local, sem conta, offline | **Sem suporte oficial ao Windows**; licença **GPLv3** (copyleft incompatível com reuso em projeto Apache-2.0) |
| **Windows Terminal** | C++ / DirectX + DirectWrite (ConPTY) | **MIT** | **Sim** (first-party Win 10 19041+ / Win 11) | Abas, splits, perfis, restauração básica de janela | **Sim** — OSC 133 (`autoMarkPrompts`, scrollbar marks) via opt-in no `$PROFILE` | CLI `wt.exe` e ações JSON; sem receitas visuais multi-etapa | Não nativa no core do terminal | GUI de Settings + `settings.json`; curva baixa | Local, sem conta, offline (sujeito a diagnósticos padrão do SO quando habilitados) | Exclusivo de Windows; sem agrupamento vertical por projeto, sem gestão de agentes CLI nem receitas portáteis |
| **Tabby** | TypeScript / Electron + WebGL (`xterm-webgl`) | **MIT** | **Sim** (Windows, macOS, Linux) | Abas, splits, perfis salvos (SSH, serial, shells) | Pesquisa básica; sem blocos estruturados nem histórico por comando confiável | Ecossistema de plugins JS/TS e perfis | Plugins da comunidade | GUI completa + `config.yaml`; curva muito baixa | Sem conta obrigatória, offline; **telemetria/crash reports opt-out** | **Alto consumo de RAM** por usar Electron (centenas de MB a GB em multi-sessão); não é desenhado para ser leve |

---

## 3. Gerenciadores Contemporâneos de Agentes CLI (Fontes Primárias)

> **Regra de honestidade competitiva:** Organizar agentes CLI em sidebar vertical, isolar sessões em Git worktrees e exibir estados (`running` / `waiting` / `idle`) **já existe** em ferramentas contemporâneas. O Soneca não deve anunciar esses conceitos isolados como inéditos.

| Ferramenta | Tipo / Base Técnica | Plataformas | Licença | Pontos Fortes Verificados | Limitações frente aos Requisitos do Soneca |
|---|---|---|---|---|---|
| **cmux** (`cmux.com`) | Terminal nativo construído sobre **Ghostty** | **macOS apenas** | Open source | Sidebar vertical com abas/splits, rastreamento de branch/PR, notificações e spawn nativo de sub-agentes (ex.: Claude Code) em splits sem `tmux` | Restrito a macOS; não atende Windows 10/11 |
| **Agent Deck** (`asheshgoplani/agent-deck`) | Binário Go (TUI, CLI e Web UI) sobre sessões de terminal | Linux / macOS / WSL (depende de ambiente Unix/`tmux`) | Open source | Suporta múltiplos agentes (Claude, Codex, Gemini, OpenCode), status ao vivo, worktrees Git e handoff entre agentes | Não é um emulador de terminal GPU nativo Windows; depende de TUI/Web UI e camada externa de multiplexação |
| **Claude Squad** (`smtg-ai/claude-squad`) | Orquestrador TUI baseado em `tmux` | Linux / macOS / WSL | Open source | Executa múltiplos agentes CLI em paralelo isolados por `git worktree`, com visão unificada de tarefas | Depende de `tmux` (fricção no Windows nativo); foco principal em modo autônomo/background, não substitui o terminal diário |
| **Conductor** (`conductor.build`) | App desktop/orquestrador paralelo de workspaces | macOS (foco inicial) | Proprietário / comercial | Lança Claude Code, Codex e Cursor em workspaces isolados com fluxo guiado de revisão e merge | Proprietário; focado em orquestração de agentes, não em substituir o emulador de terminal geral local-first |
| **AWS CLI Agent Orchestrator** (`awslabs/cli-agent-orchestrator`) | Orquestrador CLI multiagente (Claude Code, Kiro, Codex) | Unix / `tmux` | Open source | Coordenação estruturada entre múltiplos agentes em sessões isoladas | Ferramenta de orquestração sobre `tmux`, sem GUI nativa nem foco em produtividade geral de terminal |
| **Nimbalyst** (evolução do **Crystal**) | Workspace visual desktop multi-sessão | Desktop | Open source | Executa Claude Code e Codex lado a lado com kanban de sessões, editor de docs/diagramas e diff inline | Posiciona-se como IDE/workspace visual de documentos + agentes, não como emulador de terminal leve, nativo e ultra-rápido |

---

## 4. Interfaces Oficiais de Agentes CLI, Automação e Privacidade

### 4.1 Mapa de Provedores e Interfaces Oficiais

| Agente CLI | Licença / Termos | Execução Básica (Camada 1) | Interface Oficial Avançada (Camada 2 — Opt-in) | Retomada de Sessão Verificada | Restrições e Privacidade |
|---|---|---|---|---|---|
| **Claude Code** | Proprietário (Anthropic) | PTY real (`claude`) | **Hooks oficiais** em `.claude/settings.json` (eventos: `SessionStart`, `PreToolUse`, `PermissionRequest`, `Stop`, `Notification`; handlers comando/HTTP; controle por exit code `2` ou JSON) | `--resume` / `--continue` (CLI oficial) | Nunca editar `~/.claude/settings.json` sem consentimento explícito; hooks devem ser opt-in, rápidos e reversíveis; nunca auto-aprovar `PermissionRequest` |
| **OpenAI Codex CLI** | **Apache-2.0** (`openai/codex`) | PTY real (`codex`) | **`codex app-server`**: protocolo **JSON-RPC 2.0 bidirecional** (`stdio` line-delimited JSON; WebSocket/socket experimental) com `thread/resume`, streaming de eventos/diffs e fluxo explícito de `approval_policy` + `sandbox_mode` | `codex resume` (CLI) e `thread/resume` (`app-server`) | Respeitar autenticação/assinatura já configurada pelo usuário; nunca ler tokens nem contornar sandbox |
| **Hermes Agent** | **MIT** (`NousResearch/hermes-agent`) | PTY real (`hermes`) | Persistência local em SQLite (`~/.hermes/state.db`) e flags/comandos oficiais de sessão | `hermes --resume <id\|título>`, `hermes --continue` (`-c`), `/resume` | Não acoplar a schema interno não documentado do SQLite; usar flags CLI oficiais para retomada |
| **OpenCode** | **MIT** (`anomalyco/opencode`, ex-`sst/opencode`) | PTY real (`opencode`) | Modo headless (`opencode run`), modos `build`/`plan`, suporte a MCP e protocolos padronizados de controle (ACP) | Retomada de sessões via CLI oficial | Multi-provedor local; Soneca não deve gerenciar nem armazenar chaves de API no lugar do OpenCode |
| **Gemini CLI** | **Apache-2.0** (`google-gemini/gemini-cli`) | PTY real (`gemini`) | Configurações hierárquicas (`.gemini/settings.json`), suporte a hooks/sessões/ACP; ecossistema também evoluindo em conjunto com ferramentas Google Antigravity | Flags oficiais de retomada de sessão da CLI | Respeitar login Google/Workspace/API já existente; nunca chamar API paga automaticamente |
| **Cursor CLI** | **Proprietário** (Anysphere ToS) | PTY real (`agent`) | Flags documentadas: `-p` (headless), `--plan` / `--mode=ask`, `--worktree`, respeita `.cursor/rules`, `AGENTS.md` e `mcp.json` | `--resume <chatId>` | **Não redistribuir** nem embutir; apenas detectar/invocar binário já instalado e licenciado pelo usuário |

### 4.2 Integração com Shells (OSC 133) e Limites de Confiabilidade

- **Padrão adotado pelo mercado:** **OSC 133** (FinalTerm / FTCS — `A`: início do prompt, `B`: fim do prompt/início do comando, `C`: início da saída, `D;<exit>`: fim do comando + código de saída), usado por WezTerm, Windows Terminal e Ghostty.
- **Realidade no Windows (crucial para `v0.1.0-alpha.1`):**
  - **PowerShell 7 / Windows PowerShell:** Não emite OSC 133 por padrão; exige hook opt-in no `$PROFILE` (integrado a `PSReadLine`), exatamente como documentado pela Microsoft para o Windows Terminal.
  - **CMD (`cmd.exe`):** Não suporta hooks nativos de prompt/OSC 133.
  - **Bash / Zsh / Fish / Nushell (WSL, Git Bash, Linux):** Fish 4+ e Nushell têm suporte moderno mais direto; Bash/Zsh usam scripts leves de shell integration opt-in (modelo WezTerm/Ghostty).
- **Segurança obrigatória (para Arima e Hide):**
  - Sequências **OSC 133, OSC 8 (hyperlinks), OSC 52 (clipboard)** e `stdout` vêm do processo filho e devem ser tratadas como **dados não confiáveis**. Nunca executar texto impresso como comando nem confiar em OSC para decisões de segurança.
  - Histórico por comando (Hide): deve ser **opt-in**, com limite de saída capturada, modo privado, exclusão/retenção configurável e **bloqueio de captura em entradas sem eco** (ex.: prompts de senha via modo `ECHO` desligado na PTY/ConPTY ou detecção explícita de entrada mascarada).
  - Detecção de agentes em execução: combinar **árvore de processos real da sessão PTY** (Windows Toolhelp / Win32 process snapshot por PID filho) + **adaptadores oficiais opt-in** + **classificação manual**, nunca apenas título da janela ou regex de texto na tela.

---

## 5. Auditoria de Bibliotecas Rust e Compatibilidade de Licenças (`Apache-2.0`)

Metadados verificados diretamente na API oficial do `crates.io` em **2026-12-31**:

| Crate | Versão Verificada | Licença SPDX | Última Atualização | Compatível com `Apache-2.0`? | Papel / Avaliação Técnica |
|---|---|---|---|---|---|
| `alacritty_terminal` | `0.26.0` | `Apache-2.0` | 2026-04-06 | **Sim** | Emulador VT/ANSI completo (`vte ^0.15`), grid, scrollback, seleção, busca (`regex-automata`), damage tracking e **PTY/ConPTY nativo integrado** (`windows-sys ^0.59`, `miow ^0.6`, `piper ^0.2`, `polling ^3.8`, `rustix-openpty ^0.2`). |
| `vte` | `0.15.0` | `Apache-2.0 OR MIT` | 2025-02-02 | **Sim** | Parser ANSI/VT já incluído em `alacritty_terminal`; não precisa ser duplicado. |
| `portable-pty` | `0.9.0` | `MIT` | 2025-02-11 | **Sim** | Abstração PTY/ConPTY do WezTerm (`MasterPty`, `Child`, `Read`/`Write`). Ótima alternativa isolada, mas **duplicaria a camada de PTY** se usada junto com `alacritty_terminal::tty`. |
| `eframe` | `0.38.1` | `MIT OR Apache-2.0` | 2026-12-15 | **Sim** | Shell nativo para `egui 0.38.1`; usa `winit 0.30.13`, `egui-wgpu` (`wgpu ^30.0`) e fallback `egui_glow` (`glow ^0.17`). |
| `egui` / `egui-wgpu` | `0.38.1` | `MIT OR Apache-2.0` | 2026-12-15 | **Sim** | UI immediate-mode rápida para iterar sidebar/painéis/modais; requer disciplina de *repaint on event* para CPU ociosa ~0% e atenção a IME CJK/AccessKit. |
| `wgpu` | `31.0.1` (`^30.0` via `eframe`) | `MIT OR Apache-2.0` | 2026-12-05 | **Sim** | Backend GPU portátil (DX12/Vulkan no Windows; suporta AMD RX 480). **Atenção:** `eframe 0.38.1` fixa `wgpu ^30.0`. |
| `winit` | `0.30.13` estável (`0.31.0-beta.5` pré) | `Apache-2.0` | 2026-03-02 | **Sim** | Janelamento e input multiplataforma; manter na linha estável `0.30.x` alinhada ao framework UI. |
| `iced` | `0.14.0` | `MIT` | 2025-12-07 | **Sim** | UI retained-mode (Elm), `wgpu` + fallback `tiny-skia`, usa `cosmic-text` nativamente (melhor shaping/Unicode e pipeline AccessKit via COSMIC). Maior custo inicial para layouts/splits customizados. |
| `gpui` | `0.3.0` | `Apache-2.0` | 2026-12-09 | **Sim** | Framework de altíssima performance (Zed), porém pré-1.0 (`0.3.x`), alto churn de API e acessibilidade mínima. |
| `glyphon` | `0.12.0` | `MIT OR Apache-2.0 OR Zlib` | 2026-07-09 | **Sim** | Renderização de texto `wgpu` sobre `cosmic-text`; útil se o renderer de grade for custom `wgpu` (conferir alinhamento de major do `wgpu`). |
| `cosmic-text` | `0.19.0` | `MIT OR Apache-2.0` | 2026-04-22 | **Sim** | Shaping, bidi, fallback de fontes e cache de glifos de alta qualidade em Rust puro. |
| `slint` | `1.19.1` | `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0` | 2026-11-24 | **Não recomendado (restrições)** | Embora tenha ótimo IME/acessibilidade, sua licença exige GPLv3 ou termos específicos Royalty-Free/Comercial, conflitando com a simplicidade do projeto aberto **Apache-2.0**. |
| `serde` / `toml` | `1.0.230` / `1.2.3+spec-1.1.0` | `MIT OR Apache-2.0` | 2026-12-08 / 2026-11-25 | **Sim** | Padrão maduro para schemas versionados (`.soneca/tasks.toml`, workspaces, config). |
| `tracing` | `0.1.45` | `MIT` | 2026-12-14 | **Sim** | Diagnósticos estruturados locais sem custo de rede. |
| `tokio` | `1.55.1` | `MIT` | 2026-12-27 | **Sim** | **Usar somente sob demanda** (ex.: adaptadores IPC/JSON-RPC na v0.2); desnecessário na Fase 0 se o event loop síncrono do `alacritty_terminal` atender. |
| `unicode-width` | `0.2.3` | `MIT OR Apache-2.0` | 2026-10-28 | **Sim** | Largura de caracteres largos/combining (já usado pelo `alacritty_terminal`). |

### 5.1 Decisões Comparativas para o ADR (`0001-terminal.md`)

1. **`alacritty_terminal::tty` + `event_loop` vs `portable-pty`:**
   - **Recomendação primária:** Avaliar primeiro **`alacritty_terminal` completo (emulação + `tty` + `event_loop`)** no spike. Ele já empacota ConPTY (`windows-sys` + `miow` + `piper`) e Unix PTY (`rustix-openpty`), usa `parking_lot` + `polling` sem exigir `tokio`, e evita manter duas camadas de PTY.
   - **Critério objetivo de fallback para `portable-pty`:** Migrar apenas o transporte PTY para `portable-pty 0.9.0` (alimentando `alacritty_terminal::Term` manualmente) se o spike demonstrar falha concreta em: (a) leitura confiável do código de saída de processos filhos no Windows ConPTY; (b) `SpawnSpec` com `program` + `args` separados + `cwd` e caminhos com espaços/acentos; ou (c) encerramento limpo sem processos órfãos/deadlock de pipes no Windows.
   - **Sobre `libghostty-vt` (`MIT`, 1.0 C ABI):** Apesar de madura e compatível em licença, adiciona dependência de toolchain Zig/C ABI e FFI `unsafe` no Windows, aumentando a fricção para contribuidores Rust e CI inicial. Guardar apenas como referência arquitetural futura.
2. **`eframe`/`egui` (`wgpu`) vs `iced` vs `winit + wgpu + glyphon`:**
   - **Recomendação para o spike (`Fase 0`):** Validar **`eframe 0.38.1` com feature `wgpu`** (DX12/Vulkan no Windows) e manter documentada a flag de fallback `glow` para GPUs antigas/drivers problemáticos. A grade do terminal pode iniciar com renderização direta sobre células sujas (`damage` / snapshot imutável) e evoluir para callback `egui_wgpu` + atlas de glifos se o profiling exigir.
   - **Critérios de validação obrigatórios no spike para manter `eframe`:**
     - CPU ociosa próxima de 0% (usando `Context::request_repaint()` disparado apenas pelo `EventListener` da PTY e eventos de input — nunca modo contínuo).
     - Latência de digitação e scrollback aceitáveis sob saída contínua (`backpressure` no canal PTY → UI).
     - Suporte funcional a teclado Windows (atalhos `Ctrl+C`, setas, AltGr/acentuação PT-BR, colar, resize sem flicker) e renderização correta de Unicode básico + cores true color.
   - **Plano B claro:** Se `eframe` apresentar gargalo estrutural na grade de texto, fallback de fontes/Unicode ou input Windows durante o spike, pivotar antes da v0.1 para **`iced 0.14.0`** (ganhando `cosmic-text` e retained-mode) ou **`winit 0.30 + wgpu + glyphon`** (apenas se o escopo da UI inicial for drasticamente simplificado).

---

## 6. Desempenho e Lacunas de Benchmark

### 6.1 Princípios de Comparação Válida

Comparações de desempenho de terminais só são válidas quando separam **três dimensões distintas** e mantêm a mesma metodologia, plataforma, fonte, grade (`80x24` ou `120x40`) e taxa de atualização:

1. **Throughput de parsing/PTY (`vtebench`):** Mede velocidade de leitura do PTY, parser VTE/ANSI, atualização de grade e scroll sob cargas padronizadas (não usar `cat` ad-hoc).
2. **Latência tecla-a-pixel (`Typometer` ou medição hardware-in-the-loop):** Mede o atraso entre o evento de tecla e o pixel renderizado, tanto em repouso quanto sob carga de saída (onde starvation de event loop aparece).
3. **Consumo de recursos e frame pacing:** RSS ocioso após abertura com config padrão, CPU ociosa, FPS sustentado durante scroll/animação intensa e crescimento de RAM sob scrollback cheio.

### 6.2 Tendências Arquiteturais Conhecidas (Sem Números Não Comparáveis)

- **Alacritty** destaca-se em eficiência de CPU e baixo consumo de memória ociosa em cargas longas, podendo sofrer aumento de latência sob inundação extrema de `stdout` caso não haja backpressure/priorização de input.
- **WezTerm** entrega renderização consistente via `wgpu` e shaping rico, tendendo a consumo base de RAM superior ao de terminais minimalistas.
- **Windows Terminal** tem integração profunda com DirectWrite/ConPTY, com custo base de memória e latência historicamente acima de emuladores minimalistas nativos, mas excelente compatibilidade no Windows.
- **Tabby** (Electron) apresenta consumo de RAM significativamente superior (centenas de MB a múltiplos GB com várias abas/sessões), fato reconhecido pelos próprios mantenedores.
- **Ghostty** e **Kitty** têm forte reputação em latência/throughput em macOS e Linux, **mas não são comparáveis ao pipeline Windows ConPTY** por não possuírem aplicativo GUI oficial no Windows.

### 6.3 Lacunas Explícitas e Protocolo Recomendado para o QA (Amon)

- **Lacuna 1 — Ausência de benchmark unificado no Windows ConPTY:** Não há suite pública recente e reproduzível comparando Windows Terminal, WezTerm, Alacritty, Warp e Tabby juntos no mesmo Windows 10/11 com hardware equivalente ao de referência (**Intel Core i7-10700F, AMD RX 480 4 GB, 16 GB RAM, SSD NVMe**).
- **Lacuna 2 — Variabilidade de drivers e fontes:** Resultados publicados em blogs/GitHub misturam macOS/Linux/Windows, 60Hz/144Hz, vsync ligado/desligado e fontes diferentes.
- **Protocolo para medição real no Soneca (fase de QA com Amon):**
  - Executar no mesmo Windows real, mesma fonte monoespaçada, mesma grade fixa (`120x40`), monitor a 60Hz, contra **Windows Terminal**, **Alacritty**, **WezTerm**, **Warp** e **Tabby** (versões fixadas e registradas).
  - Coletar e publicar em tabela separada: (a) tempo de startup frio até prompt pronto; (b) Working Set / Private Bytes ocioso (1 aba e 4 abas); (c) CPU ociosa média em 30s; (d) throughput padronizado sob carga controlada de ANSI/scrollback limitado; (e) latência subjetiva + medição reproduzível de input durante carga.
  - Comparar contra as **metas iniciais (hipóteses, não garantias)**: startup frio `< 2s`, RAM ociosa `< 150 MB`, `60 FPS` em uso normal, CPU ociosa `~0%`.

---

## 7. Proposta de Diferenciação e Recomendações Acionáveis

### 7.1 Posicionamento Diferenciado do Soneca

Em vez de competir em "IA própria na nuvem" (Warp) ou em "orquestrador headless de tmux" (Claude Squad / Agent Deck), o Soneca ocupa um nicho objetivo e mal atendido no Windows (e expansível para Linux/macOS):

> **Terminal nativo GPU em Rust (`Apache-2.0`, 100% local-first, offline, R$ 0, sem conta) que funciona como terminal diário de primeira classe e adiciona, de forma modular e opcional: (1) Soneca Agent Workspace com sidebar vertical por projeto; (2) convivência neutra entre múltiplos agentes CLI via PTY real + adaptadores oficiais opt-in com estados verificáveis; (3) receitas visuais portáteis (`.soneca/tasks.toml`) compartilháveis via Git sem nuvem; e (4) histórico estruturado por comando com controles rígidos de privacidade.**

### 7.2 Recomendações Acionáveis por Especialista

1. **Para o Spike / ADR (Arima — `spike/terminal`):**
   - Testar `alacritty_terminal 0.26.0` com seu próprio `tty` (ConPTY) + `event_loop` antes de considerar `portable-pty`, evitando duas camadas de PTY.
   - Validar `eframe 0.38.1` (`wgpu`) com repaint estritamente orientado a eventos; documentar no ADR se a combinação atende CPU ociosa `~0%`, input PT-BR/teclas de controle (`Ctrl+C`, setas, resize) e saída volumosa com backpressure.
   - Manter o contrato `soneca-terminal-core` desacoplado da UI: `SpawnSpec { program, args, cwd, env }` sem interpolação de shell; snapshots imutáveis de células com estilo + scrollback limitado; OSC/URLs/clipboard expostos apenas como dados inertes.
   - Verificar explicitamente a captura de código de saída no Windows ConPTY (PowerShell, PowerShell 7 e CMD) e o encerramento limpo de árvores de processos no fechamento da aba.
   - Não introduzir `tokio` na Fase 0 a menos que haja necessidade comprovada.
2. **Para Design e Identidade (Touka — `design/workspace`):**
   - Projetar a sidebar vertical por projeto para ser **compacta, recolhível para ícones e densa sem visual de "cards de dashboard"** (inspiração funcional na clareza operacional de ferramentas como `cmux`, porém com estética quente/autoral do Soneca: `#211B21` / `#332B34` / `#F2E7D7` / `#E3AB92` / `#A6C794`).
   - Diferenciar visualmente os 6 estados reais de sessão (*ativo*, *aguardando entrada*, *aguardando aprovação*, *concluído*, *encerrado com erro/sucesso*, *desconhecido*) sem spinners infinitos enganosos.
   - Garantir modo sem animação (`prefers-reduced-motion` / toggle local) e suspensão de animações da mascote quando a janela estiver inativa/minimizada (crítico para CPU ociosa `~0%` no `eframe`).
3. **Para Dados Locais, Receitas e Histórico (Hide — `feat/local-data`):**
   - Adotar `serde` + `toml` versionados (`schema_version`) com gravação atômica tolerante a falhas no diretório de dados por usuário.
   - Tratar workspaces restaurados e receitas importadas (`.soneca/tasks.toml`) como **inertes até aprovação explícita**; argumentos sempre em `argv` estruturado (nunca string passada a shell implícito).
   - No histórico básico opt-in da v0.1, mirar **PowerShell 7 / Windows PowerShell** via integração documentada (e/ou mecanismo explícito opt-in) sem presumir que OSC ou `stdout` sejam confiáveis, com redação/bloqueio de segredos, modo privado e retenção limitada.
4. **O que NÃO antecipar antes da `v0.1.0-alpha.1`:**
   - Não implementar `codex app-server`, hooks automáticos do Claude Code, worktrees Git integrados, protocolo gráfico Kitty, SSH mux remoto nem servidor MCP local nesta primeira etapa — manter apenas a interface extensível (`AgentProvider` / contratos documentados) e focar em um terminal nativo Windows sólido, rápido e testado.

---

## 8. Referências Oficiais (Fontes Primárias)

### Emuladores de Terminal e Shell Integration
- Alacritty (repositório e licença Apache-2.0): https://github.com/alacritty/alacritty
- WezTerm (documentação, shell integration e workspaces): https://wezterm.org/ | https://wezterm.org/shell-integration.html | https://wezterm.org/recipes/workspaces.html
- Ghostty & `libghostty` (documentação oficial e licença MIT): https://ghostty.org/docs | https://lib.ghostty.org | https://github.com/ghostty-org/ghostty
- Kitty (documentação oficial, remote control, kittens e sessions — GPLv3): https://sw.kovidgoyal.net/kitty/ | https://github.com/kovidgoyal/kitty
- Windows Terminal & ConPTY (Microsoft Learn e repositório MIT): https://learn.microsoft.com/windows/terminal/ | https://learn.microsoft.com/windows/console/creating-a-pseudoconsole-session | https://github.com/microsoft/terminal
- Warp (documentação oficial — blocks, workflows, privacy, Windows): https://docs.warp.dev/ | https://docs.warp.dev/terminal/blocks/
- Tabby (site oficial e repositório MIT): https://tabby.sh/ | https://github.com/Eugeny/tabby

### Gerenciadores Contemporâneos de Agentes CLI
- Agent Deck: https://github.com/asheshgoplani/agent-deck
- cmux: https://cmux.com/
- Claude Squad: https://github.com/smtg-ai/claude-squad
- Conductor: https://conductor.build/
- AWS CLI Agent Orchestrator: https://github.com/awslabs/cli-agent-orchestrator
- Nimbalyst (evolução do Crystal): https://nimbalyst.com/

### Interfaces Oficiais dos Agentes CLI
- Claude Code Hooks: https://code.claude.com/docs/en/hooks
- OpenAI Codex (repositório Apache-2.0 e plataforma/app-server): https://github.com/openai/codex | https://developers.openai.com/blog/codex-as-a-platform
- Hermes Agent (repositório MIT e guia de sessões): https://github.com/NousResearch/hermes-agent | https://hermesagent.com/docs/user-guide/sessions
- OpenCode (site oficial e repositório MIT): https://opencode.ai/ | https://github.com/anomalyco/opencode
- Gemini CLI (site oficial e repositório Apache-2.0): https://geminicli.com/ | https://github.com/google-gemini/gemini-cli
- Cursor CLI (documentação e termos proprietários): https://cursor.com/

### Crates Rust e Registro Oficial (`crates.io` / `docs.rs`)
- `alacritty_terminal`: https://docs.rs/alacritty_terminal/latest/alacritty_terminal/ | https://crates.io/crates/alacritty_terminal
- `vte`: https://crates.io/crates/vte
- `portable-pty`: https://docs.rs/portable-pty/latest/portable_pty/ | https://crates.io/crates/portable-pty
- `eframe` / `egui` / `egui-wgpu`: https://crates.io/crates/eframe | https://github.com/emilk/egui
- `wgpu` / `winit`: https://crates.io/crates/wgpu | https://crates.io/crates/winit
- `glyphon` / `cosmic-text`: https://crates.io/crates/glyphon | https://crates.io/crates/cosmic-text
- `iced` / `gpui` / `slint`: https://crates.io/crates/iced | https://crates.io/crates/gpui | https://crates.io/crates/slint
- `serde` / `toml` / `tracing` / `tokio` / `unicode-width`: https://crates.io/crates/serde | https://crates.io/crates/toml | https://crates.io/crates/tracing | https://crates.io/crates/tokio | https://crates.io/crates/unicode-width
- Ferramentas de metodologia de benchmark: `vtebench` (https://github.com/alacritty/vtebench) e `Typometer` (https://github.com/pavelfatin/typometer)
