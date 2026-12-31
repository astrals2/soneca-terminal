# Soneca local data crate

`crates/soneca-local` is independent of UI and PTY crates. It owns versioned Serde/TOML
models, per-user app data, inert workspace restoration, opt-in recipes, and basic opt-in
PowerShell history. Schema version is `1` (`0.1.0-alpha.1`). Unknown fields are rejected;
unsupported schema versions fail visibly instead of being silently rewritten.

## Storage and restoration

`LocalStore::for_user()` resolves an OS application data directory (`directories`). On Windows
this is the per-user LocalAppData location. `LocalStore::at(path)` supports tests and embedders.
Files are `workspaces.toml`, `recipes.toml`, and `history.toml`. Saves write and sync a sibling
temporary file before replacement. Loading a workspace returns only IDs, paths, titles, and
layout references; it never starts a shell, opens a project, or invokes a recipe. The UI must
ask the user before acting on any restored path/reference.

## Recipe API and core contract

Recipes are disabled on import unless `enabled = true` is saved by an explicit user choice.
`Recipe::validate` and `preview` produce a `SpawnSpec { program, args, cwd, timeout, output_limit_bytes }`.
The application renders that argv/cwd preview, then calls `Recipe::execute` only after an explicit
Run action. `CommandRunner` is the integration seam for the terminal core. Its implementation must
start the exact program with a vector of arguments and optional cwd; it must not compose a shell
command or interpret output as instructions. It returns captured stdout/stderr, actual exit status,
truncation and cancellation. Cancellation is cooperative through `RunControl`; the core adapter
must terminate/close its process and report the real final result. This crate does not provide an
OS process runner, PTY adapter, output collector, or async UI task management.

Both streams are bounded by the adapter to `output_limit_bytes` total (default 256 KiB, maximum
4 MiB). Adapters should split the budget between stdout/stderr, continue draining pipes after
retention stops to avoid deadlock, and mark `truncated`. `timeout` must be enforced by the adapter.
The value `exit_code: None` means unavailable/terminated without a final code, not success.

## History and privacy

History defaults off. `PowerShellHistoryRecorder` is a deliberately basic Windows-friendly source:
the UI opts in, obtains PowerShell's PSReadLine history path using documented shell configuration,
constructs the recorder, and explicitly polls `read_new`. No profile/hooks are edited or installed.
The caller persists `HistoryStore` with `LocalStore::save_history`. Imported line content remains
untrusted text and is never executed; OSC, stdout, inferred prompts, and exit status are not used
as trusted command boundaries. PowerShell history may omit non-echoed input and can include
sensitive commands, so the UI must disclose that limitation, allow selective deletion, and support
private mode. Private mode blocks recording while active. Retention is enforced by `prune`/`record`
using a maximum age and maximum entry count; the UI should call prune during load and before save.
This first version does not identify secrets automatically or promise complete shell capture.

## UI integration still required

- Editors, import/export flows, visible validation errors, recipe preview and deliberate execution.
- Workspace/layout presentation and a user confirmation before opening references; no automatic
  session/process restoration.
- Recipe execution lifecycle UI, progress, cancellation affordance, timeout enforcement, bounded
  PTY capture, stream decoding, and truthful status display through a `CommandRunner` adapter.
- PowerShell history path discovery/polling UX, opt-in explanation, per-entry deletion/search, and
  reliable private-mode wiring to application focus/session state.
- Cross-process locking and crash recovery policy for simultaneous app instances. Current sibling
  temp names are process-specific; one process should own writes per file.

## Local validation

From this worktree: `cargo test --manifest-path crates/soneca-local/Cargo.toml` and
`cargo clippy --manifest-path crates/soneca-local/Cargo.toml --all-targets -- -D warnings`.
The standalone manifest intentionally has its own dependency resolution; the root workspace and
root `Cargo.lock` are not modified. Kaneki can add the crate to the main workspace and regenerate
the integrated lockfile during merge.
