# Codebase map

| Area | Ownership | Entry point |
| --- | --- | --- |
| Terminal engine and process lifecycle | Arima | `crates/soneca-terminal-core/` |
| Native UI and terminal rendering | Touka and Kaneki | `crates/soneca-app/` |
| Local workspaces, history and recipes | Hide | `crates/soneca-local/` |
| Asset provenance and visual guidance | Touka | `assets/` and `docs/DESIGN.md` when integrated |
| CI, packaging and release | Kaneki | `.github/workflows/` and `scripts/` |
| Independent review and QA | Akira and Amon | `docs/ALPHA_ACCEPTANCE.md` |
