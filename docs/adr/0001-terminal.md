# ADR 0001: Terminal core, PTY transport and native window

- Status: proposed, pending independent review.
- Scope: Phase 0 spike. Windows is the runtime target; Linux is only type-checked.

## Decision

| Concern | Choice | License | Minimum Rust |
| --- | --- | --- | --- |
| VT parser, grid, scrollback | `alacritty_terminal =0.26.0`, `Term` only, no default features (re-exports `vte` 0.15) | Apache-2.0 | 1.85 |
| PTY (ConPTY on Windows) | `portable-pty =0.9.0` | MIT | not declared |
| Window and GPU | `eframe =0.38.1` with the `wgpu` renderer | MIT OR Apache-2.0 | 1.95 |

The workspace uses edition 2024 and `rust-version = 1.95`. There is no async runtime: each session owns a reader, a writer and a waiter thread. Versions are pinned; update them together with the tests below.

`alacritty_terminal` ships its own `tty` and `event_loop`. They are not used, so there is one PTY implementation and one event loop. The `tty` module is still compiled as dead code.

## PTY transport comparison

Both backends ran the same throwaway probe (release build, Windows 11 22631; the probe is not part of the repository).

| Check | `alacritty_terminal::tty` 0.26.0 | `portable-pty` 0.9.0 |
| --- | --- | --- |
| Handles after 30 sessions | 102 to 282 (+6 per session) | 411 to 441 (+1 per session) |
| Threads after 30 sessions | 6 to 36 (+1 per session) | 57 to 57 |
| Wrong exit codes, 30 sessions | 0 | 0 |
| Lost output tail, 20 runs | 0 | 0 |
| Close during output flood | 12 ms | 16 ms |

The deciding result is teardown: the `alacritty` tty leaks a thread and several handles for every closed session. Loss of the output tail and a deadlock on close were plausible risks but did **not** reproduce with either backend.

Reading the 0.26.0 source also showed that `alacritty`'s Windows tty passes the program path unquoted with a null application name, does not close all pipe and process handles, and panics if creating or resizing the pseudoconsole fails.

The remaining handle per session with `portable-pty` is not from the library. Plain `CreatePseudoConsole` plus `ClosePseudoConsole`, with no dependency, leaves the same one process handle per cycle on this build of Windows. `tests/leaks.rs` allows for it and fails on anything more.

Behaviour of `portable-pty` that the core compensates for:

- It rebuilds the environment from the registry: the core clears it and sets every variable itself.
- It silently replaces an invalid working directory with the user profile: the core validates `cwd` first.
- It loads a `conpty.dll` if one is found: `restrict_dll_search()` limits the search. A DLL placed next to the executable is still honoured, so the install directory must not be writable by others.
- The result check of its `kill()` is inverted: the core ignores that result.

Writing the ConPTY layer directly on `windows-sys` was rejected: more `unsafe` code to maintain and no Unix path for the Linux build.

## Window

`eframe` with `wgpu` gives a native window, input and a GPU renderer without a web view, and repaints only on demand. The core wakes the UI when output arrives or the process ends; the UI draws no cursor blink, so an idle window stays asleep.

Measured on the release build (AMD RX 480, Vulkan):

- CPU time over 30 s idle: 0 ms, with PowerShell and with CMD.
- Working set about 130 to 205 MB, private memory about 245 to 320 MB. This is high for a terminal and is dominated by the GPU stack; DX12 (`WGPU_BACKEND=dx12`) was not lower.
- Executable size: 12.8 MiB.

No fallback renderer is built in. If a machine fails to start with `wgpu`, the next step is enabling the `glow` feature of `eframe` (OpenGL). If per-cell text drawing through egui proves too slow, the fallback is `winit` + `wgpu` + `glyphon` behind the same core contract. Neither was needed or tested.

## Core to UI contract

```rust
SpawnSpec::new(program, cwd).args(args).env(key, value)
Session::spawn(&spec, SessionOptions { size, scrollback }, wake) -> Result<Session, SpawnError>

session.write(&bytes)        // never blocks; InputFull or Closed
session.resize(size)         // clamped to 2..=1000 columns, 1..=1000 rows
session.snapshot()           // visible cells, cursor, modes, scroll position
session.scroll(lines) / session.scroll_to_bottom()
session.status()             // Running, or Exited { code: Option<u32> }
session.take_events()        // Title, ResetTitle, Bell, ClipboardStore
session.close()              // non-blocking; Drop calls it
```

- `wake` is called from session threads. The UI only schedules a repaint in it.
- When `snapshot.repaint_after` is set, the application is in a synchronized update: repaint again after that delay.
- Cells carry character, combining marks, colours, attributes, width and an optional OSC 8 link.
- Scrollback defaults to 10 000 lines and is capped at 100 000.

## Process and trust rules

- The program and each argument stay separate. There is no shell interpolation by Soneca.
- A program is an absolute path or a bare name found in an absolute `PATH` entry, never in the working directory. On Windows only `.exe` and `.com` start; scripts must name their interpreter.
- `cmd.exe` applies its own parsing to its arguments, so metacharacters passed to it are interpreted by CMD.
- `Debug` output of `SpawnSpec` and spawn errors omit argument and environment values.
- Terminal output is data. OSC 52 writes reach the UI as `ClipboardStore` with at most 1 MiB and are dropped by the spike; OSC 52 reads are never answered. Links are never opened. Titles are stripped of control characters. At most 64 events are queued.
- The session ends when the root process exits; processes still attached to its console are terminated. Closing a session reports a code such as `0xC000013A` for processes it interrupts.
- The child receives the parent environment plus `TERM=xterm-256color` and `COLORTERM=truecolor`.

## Spike application

```text
soneca-app [--cwd DIR] [-- PROGRAM [ARGS...]]
soneca-app [--cwd DIR] --self-test DIR
```

Without a program it starts Windows PowerShell. `--self-test` drives the real window: it injects egui keyboard events, checks coloured output, resizes the window, compares the width reported by the shell, reads one frame back from the GPU, counts repaints while idle and waits for exit code 0. It writes `report.txt` and `frame.bmp` to `DIR` and returns a non-zero code on failure. It needs an interactive desktop, so it is not part of `cargo test`. The frame shows the working directory: check it before sharing.

The injected events enter at the egui layer. Physical keyboard handling in the operating system and `winit`, including dead keys and AltGr layouts, has not been tested by hand.

## Known limits

- No text selection or copy, search, tabs, splits, settings or consent dialogs.
- Ctrl+C and Ctrl+X always go to the program; Ctrl+V pastes. Shift+PageUp and Shift+PageDown scroll.
- Alt+key sends no escape prefix, modifiers on arrows and function keys are ignored, and there is no mouse reporting or IME composition.
- Italic is not drawn; bold only brightens the first eight colours. No fallback fonts for CJK or emoji beyond egui's defaults.
- Every snapshot copies the visible grid and the view draws cell by cell. Throughput and frame time under heavy output were not measured.
- Events and the window title are not processed while the window is minimized.
- OSC 4/10/11 colour queries and text area size queries are not answered.
- Linux: `cargo clippy --target x86_64-unknown-linux-gnu` passes; nothing was linked or run.
- Windows 10 was not tested.

## Dependencies and licenses

`cargo deny --locked check` passes with one scoped exception added to `deny.toml`: `epaint_default_fonts`, the fonts bundled by egui, is `(MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0`. Both font licenses allow redistribution with their texts, so a release must include them in `THIRD_PARTY_NOTICES.txt`. Loading an installed system font instead would remove the exception.

## Verification

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --release --locked
cargo deny --locked check
target/release/soneca-app --self-test <empty directory>
```

`crates/soneca-terminal-core/tests/conpty.rs` runs real CMD and PowerShell through ConPTY: byte-by-byte input, ANSI colours, resize, exit codes, arguments and directories with spaces and accents, scrollback bound, Ctrl+C, process tree cleanup, close during a flood and no wake-ups while idle.
