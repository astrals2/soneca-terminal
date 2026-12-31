# Alpha acceptance

All items start pending. The integrated revision and tested artifact must be recorded with the results. For each check report environment, Git commit, method and evidence. Use distinct statuses for automated, manual Windows, CI, unavailable and failed checks.

| Gate | Evidence required |
| --- | --- |
| Terminal | Real PTY; stdout/stderr/exit; Unicode and wide cells; colors, cursor, alternate screen, input and signals; resize, selection, clipboard, search and scrollback |
| Sessions | Shell discovery and launch; independent tabs and horizontal/vertical splits; close and process cleanup; simultaneous output; paths with spaces and accents |
| Workspace | Project sidebar, themes, optional mascot and reduced motion; layout saved and restored without process launch |
| Agents | Installed CLI launch and a grounded process state or manual label; record provider availability and authentication for simultaneous Codex/Claude checks |
| History | At least one real shell; opt-in, inactivity in private mode, retention and selective recording |
| Recipes | Editable argv/cwd preview with explicit launch; success, nonzero exit, invalid parameters, cancel and import without side effects |
| Trust | Untrusted terminal output, URLs, OSC and repository data cannot trigger commands, clipboard writes or external actions |
| Offline and performance | Local shell usable offline; bounded bulk output; cold start, idle memory and CPU measured with method and limits |
| Release | fmt, clippy, tests and release build; Windows/Linux CI; advisories and licenses; Windows execution; packaging and SHA-256 verifiable; screenshots from real application |

Independent code/security review by Akira. Independent end-to-end QA by Amon.
