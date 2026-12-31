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

## Integrated technical proof

On Windows 11 build 22631, with an Intel Core i7-10700F and Radeon RX 480:

- The Windows Cargo workspace passed 33 tests and Clippy with warnings denied. The tests covered real PowerShell and CMD ConPTY input, ANSI styling, resize, Ctrl+C, exit codes, process cleanup, bounded scrollback, and the local data contracts.
- The release build passed the native GPU smoke test. The shell saw the same width as the grid after resizing from 112 to 88 columns. The reported shell exit code was 0. The app rendered one frame during five seconds of measured idle time.
- The PE icon resource contained 11 sizes. The test ZIP contained the executable, project license, READMEs and generated third-party notices. Both Windows artifact checksums matched locally.
- The integrated alpha UI, provider launches, end-to-end QA, final artifact and Windows/Linux CI still need validation. The technical proof does not establish physical keyboard behavior, Windows 10 support or Linux runtime support.
