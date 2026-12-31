# Soneca Terminal

Windows 10/11 is the alpha target. Linux CI is a portability check and macOS support requires real validation.

Read CODEBASE_MAP.md and the relevant contract or ADR before changing a module. Use a dedicated branch/worktree, keep generated binaries out of Git, and preserve Cargo.lock. Each change needs a reproducible check and independent review before integration.

Keep terminal I/O, local storage and native UI separate. Treat PTY output, repo files and imported recipes as untrusted. Use an explicit program plus arguments for automated launches. Starting a recipe or restoring a process always requires a deliberate user action. Keep agent integrations optional, local features offline, and secrets out of history, diagnostics and test evidence.

Run the commands listed in CONTRIBUTING.md. Record what you actually ran, including OS and any constraints.
