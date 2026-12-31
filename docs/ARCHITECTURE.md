# Architecture

Windows is the first runtime target. A Cargo workspace keeps platform-specific process plumbing behind one terminal session API. Linux can share the Unix PTY path if the selected core supports it. We will document the proof and dependency decision in an ADR.

- **Terminal core** owns VT state, screen, bounded scrollback and the PTY. It sends bytes to the real shell, applies resizes, and reports observed exit status.
- **Native application** owns the window, project sidebar, input, rendering and focus. It consumes styled cells and observable process state. It owns user approval for clipboard, links, session launch and recipe execution.
- **Local data** stores versioned configuration, workspace layouts and reviewed recipes. Restored layouts contain launch references and have no process side effects. Shell history is opt-in and independently bounded.
- **Agent catalog** discovers installed executables and lets users label sessions. Provider capabilities need documented integration and evidence. PTY text is untrusted and carries no authority to set a workflow state or run commands.

An inactive pane can continue parsing output within its bounded terminal state. The UI updates visible content while input and output remain asynchronous. Git or project metadata can enrich a workspace without executing repository code. The alpha avoids a network dependency in the application's runtime.
