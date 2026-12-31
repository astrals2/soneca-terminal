//! PTY sessions and terminal screen state for Soneca Terminal.
//!
//! The PTY transport is [`portable_pty`] (ConPTY on Windows); VT parsing, the
//! grid and scrollback are [`alacritty_terminal`]. Alacritty's own `tty` and
//! `event_loop` modules are deliberately unused; see `docs/adr/0001-terminal.md`.
//!
//! Everything coming out of the PTY is untrusted. Titles, clipboard writes and
//! hyperlinks are surfaced as inert data; this crate never acts on them.

mod screen;
mod session;
mod spec;

pub use screen::{Attrs, Cell, CellWidth, Color, Cursor, CursorShape, Modes, Snapshot};
pub use session::{
    DEFAULT_SCROLLBACK, MAX_SCROLLBACK, MAX_SIZE, Session, SessionError, SessionOptions,
    SessionStatus, TerminalEvent, TerminalSize,
};
pub use spec::{SpawnError, SpawnSpec};

/// Removes the current directory and `PATH` from this process's DLL search.
///
/// `portable-pty` tries `LoadLibrary("conpty.dll")` before falling back to
/// `kernel32`, so a host should call this once, before spawning anything. A
/// `conpty.dll` next to the executable is still honoured. No-op off Windows.
pub fn restrict_dll_search() {
    #[cfg(windows)]
    // SAFETY: the call takes a documented flag value and touches no memory.
    unsafe {
        use windows_sys::Win32::System::LibraryLoader::{
            LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, SetDefaultDllDirectories,
        };
        SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_DEFAULT_DIRS);
    }
}
