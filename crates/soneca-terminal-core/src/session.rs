//! One PTY, one child process, one screen.
//!
//! Each session has three threads, all blocked in the OS while idle:
//! a reader that feeds the parser, a writer that drains queued input, and a
//! waiter that reaps the child and closes the PTY.

use std::collections::VecDeque;
use std::fmt;
use std::io::{ErrorKind, Read, Write};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Instant;

use alacritty_terminal::Term;
use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{ClipboardType, Config, Osc52};
use alacritty_terminal::vte::ansi::Processor;
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::screen::{self, Snapshot};
use crate::spec::{self, SpawnError, SpawnSpec};

pub const DEFAULT_SCROLLBACK: usize = 10_000;
pub const MAX_SCROLLBACK: usize = 100_000;
/// Upper bound for columns and rows.
pub const MAX_SIZE: u16 = 1000;

const INPUT_QUEUE: usize = 1024;
const MAX_EVENTS: usize = 64;
const MAX_TITLE_CHARS: usize = 512;
const MAX_CLIPBOARD_BYTES: usize = 1024 * 1024;

/// Grid size in cells. Out-of-range values are clamped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalSize {
    pub cols: u16,
    pub rows: u16,
}

impl TerminalSize {
    fn clamped(self) -> Self {
        Self {
            cols: self.cols.clamp(2, MAX_SIZE),
            rows: self.rows.clamp(1, MAX_SIZE),
        }
    }

    fn pty(self) -> PtySize {
        PtySize {
            cols: self.cols,
            rows: self.rows,
            pixel_width: 0,
            pixel_height: 0,
        }
    }
}

impl Default for TerminalSize {
    fn default() -> Self {
        Self { cols: 80, rows: 24 }
    }
}

impl Dimensions for TerminalSize {
    fn total_lines(&self) -> usize {
        self.rows.into()
    }

    fn screen_lines(&self) -> usize {
        self.rows.into()
    }

    fn columns(&self) -> usize {
        self.cols.into()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SessionOptions {
    pub size: TerminalSize,
    /// History lines, capped at [`MAX_SCROLLBACK`].
    pub scrollback: usize,
}

impl Default for SessionOptions {
    fn default() -> Self {
        Self {
            size: TerminalSize::default(),
            scrollback: DEFAULT_SCROLLBACK,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionStatus {
    Running,
    /// The child ended and all of its output is in the screen. `code` is the
    /// Windows exit code (for example `0xC000013A` after Ctrl+C or close), or
    /// `None` if it could not be read.
    Exited {
        code: Option<u32>,
    },
}

/// Things the program asked for. All strings are untrusted data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalEvent {
    Title(String),
    ResetTitle,
    Bell,
    /// OSC 52 write request. The UI decides, with user consent, whether to
    /// touch the clipboard. Clipboard reads are never answered.
    ClipboardStore {
        selection: bool,
        text: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionError {
    /// The process has ended or the session was closed.
    Closed,
    /// The program is not reading its input and the queue is full.
    InputFull,
    Pty(String),
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closed => f.write_str("the terminal session is closed"),
            Self::InputFull => f.write_str("the program is not reading input"),
            Self::Pty(e) => write!(f, "terminal error: {e}"),
        }
    }
}

impl std::error::Error for SessionError {}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

enum Input {
    Bytes(Vec<u8>),
    Shutdown,
}

#[derive(Clone)]
struct Events {
    queue: Arc<Mutex<VecDeque<TerminalEvent>>>,
    input: SyncSender<Input>,
}

impl Events {
    fn push(&self, event: TerminalEvent) {
        let mut queue = lock(&self.queue);
        if queue.len() == MAX_EVENTS {
            queue.pop_front();
        }
        queue.push_back(event);
    }
}

impl EventListener for Events {
    fn send_event(&self, event: Event) {
        match event {
            // Replies to terminal queries. Never block the reader: a program
            // that floods queries without reading just loses replies.
            Event::PtyWrite(reply) => {
                let _ = self.input.try_send(Input::Bytes(reply.into_bytes()));
            }
            Event::Title(title) => self.push(TerminalEvent::Title(
                title.chars().take(MAX_TITLE_CHARS).collect(),
            )),
            Event::ResetTitle => self.push(TerminalEvent::ResetTitle),
            Event::Bell => self.push(TerminalEvent::Bell),
            Event::ClipboardStore(kind, text) if text.len() <= MAX_CLIPBOARD_BYTES => {
                self.push(TerminalEvent::ClipboardStore {
                    selection: kind == ClipboardType::Selection,
                    text,
                });
            }
            _ => {}
        }
    }
}

struct Screen {
    term: Term<Events>,
    parser: Processor,
}

struct Shared {
    screen: FairMutex<Screen>,
    status: Mutex<SessionStatus>,
    events: Events,
    wake: Box<dyn Fn() + Send + Sync>,
}

type Master = Arc<Mutex<Option<Box<dyn MasterPty + Send>>>>;

/// A running terminal. Dropping it closes the PTY and ends the process.
pub struct Session {
    shared: Arc<Shared>,
    master: Master,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
    process_id: Option<u32>,
}

impl Session {
    /// Starts `spec` in a new PTY.
    ///
    /// `wake` runs on a background thread whenever the screen, the events or
    /// the status may have changed. It must return quickly and must not call
    /// back into the session; typically it only requests a repaint.
    pub fn spawn(
        spec: &SpawnSpec,
        options: SessionOptions,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, SpawnError> {
        let resolved = spec::resolve(spec)?;
        let size = options.size.clamped();
        let pty_error = |e: &dyn fmt::Display| {
            // The underlying message can echo the whole command line; keep
            // only the OS error so arguments never reach diagnostics.
            let text = e.to_string();
            let os = text.rsplit_once("failed: ").map_or(text.as_str(), |t| t.1);
            SpawnError::Pty(os.to_owned())
        };

        let pair = native_pty_system()
            .openpty(size.pty())
            .map_err(|e| pty_error(&e))?;
        let reader = pair.master.try_clone_reader().map_err(|e| pty_error(&e))?;
        let writer = pair.master.take_writer().map_err(|e| pty_error(&e))?;

        let mut command = CommandBuilder::new(&resolved.program);
        command.args(&spec.args);
        command.cwd(&spec.cwd);
        // portable-pty would otherwise overlay registry values on top of the
        // environment this process actually inherited.
        command.env_clear();
        for (key, value) in &resolved.env {
            command.env(key, value);
        }
        allow_ctrl_c_in_children();
        let mut child = pair
            .slave
            .spawn_command(command)
            .map_err(|e| pty_error(&e))?;
        drop(pair.slave);

        let (input, input_rx) = sync_channel(INPUT_QUEUE);
        let events = Events {
            queue: Arc::default(),
            input,
        };
        let config = Config {
            scrolling_history: options.scrollback.min(MAX_SCROLLBACK),
            osc52: Osc52::OnlyCopy,
            ..Config::default()
        };
        let shared = Arc::new(Shared {
            screen: FairMutex::new(Screen {
                term: Term::new(config, &size, events.clone()),
                parser: Processor::new(),
            }),
            status: Mutex::new(SessionStatus::Running),
            events,
            wake: Box::new(wake),
        });
        let master: Master = Arc::new(Mutex::new(Some(pair.master)));
        let killer = child.clone_killer();
        let process_id = child.process_id();

        let spawn_error = |e: std::io::Error| SpawnError::Pty(e.to_string());
        thread::Builder::new()
            .name("soneca-pty-writer".into())
            .spawn(move || write_loop(writer, input_rx))
            .map_err(spawn_error)?;
        let reader_shared = Arc::clone(&shared);
        let reader_thread = thread::Builder::new()
            .name("soneca-pty-reader".into())
            .spawn(move || read_loop(reader, &reader_shared))
            .map_err(spawn_error)?;
        let waiter_shared = Arc::clone(&shared);
        let waiter_master = Arc::clone(&master);
        thread::Builder::new()
            .name("soneca-pty-waiter".into())
            .spawn(move || {
                let code = child.wait().ok().map(|status| status.exit_code());
                // Closing the ConPTY flushes its last frame and ends the pipe,
                // so the reader sees everything before reporting EOF.
                let master = lock(&waiter_master).take();
                drop(master);
                let _ = reader_thread.join();
                *lock(&waiter_shared.status) = SessionStatus::Exited { code };
                let _ = waiter_shared.events.input.try_send(Input::Shutdown);
                (waiter_shared.wake)();
            })
            .map_err(spawn_error)?;

        Ok(Self {
            shared,
            master,
            killer: Mutex::new(killer),
            process_id,
        })
    }

    /// Queues bytes for the program. Returns without waiting for it to read.
    pub fn write(&self, bytes: &[u8]) -> Result<(), SessionError> {
        if lock(&self.master).is_none() {
            return Err(SessionError::Closed);
        }
        self.shared
            .events
            .input
            .try_send(Input::Bytes(bytes.to_vec()))
            .map_err(|e| match e {
                TrySendError::Full(_) => SessionError::InputFull,
                TrySendError::Disconnected(_) => SessionError::Closed,
            })
    }

    /// Resizes the screen and, while the process runs, the PTY.
    pub fn resize(&self, size: TerminalSize) -> Result<(), SessionError> {
        let size = size.clamped();
        let result = match lock(&self.master).as_ref() {
            Some(master) => master
                .resize(size.pty())
                .map_err(|e| SessionError::Pty(e.to_string())),
            None => Ok(()),
        };
        self.shared.screen.lock().term.resize(size);
        (self.shared.wake)();
        result
    }

    pub fn snapshot(&self) -> Snapshot {
        let mut guard = self.shared.screen.lock();
        let Screen { term, parser } = &mut *guard;
        // A program that opens a synchronized update and never closes it must
        // not freeze the screen.
        let mut repaint_after = None;
        if let Some(deadline) = parser.sync_timeout().sync_timeout() {
            match deadline.checked_duration_since(Instant::now()) {
                Some(left) if !left.is_zero() => repaint_after = Some(left),
                _ => parser.stop_sync(term),
            }
        }
        screen::capture(term, repaint_after)
    }

    /// Scrolls the view through history; positive moves up.
    pub fn scroll(&self, lines: i32) {
        self.shared
            .screen
            .lock()
            .term
            .scroll_display(Scroll::Delta(lines));
    }

    pub fn scroll_to_bottom(&self) {
        self.shared
            .screen
            .lock()
            .term
            .scroll_display(Scroll::Bottom);
    }

    pub fn status(&self) -> SessionStatus {
        *lock(&self.shared.status)
    }

    pub fn process_id(&self) -> Option<u32> {
        self.process_id
    }

    /// Removes and returns pending events, oldest first.
    pub fn take_events(&self) -> Vec<TerminalEvent> {
        lock(&self.shared.events.queue).drain(..).collect()
    }

    /// Closes the PTY, which ends every process attached to its console.
    /// Returns immediately; [`Session::status`] turns `Exited` when done.
    pub fn close(&self) {
        let Some(master) = lock(&self.master).take() else {
            return;
        };
        let mut killer = lock(&self.killer).clone_killer();
        // ClosePseudoConsole can wait for output to drain, so keep it off the
        // caller's (usually the UI) thread.
        thread::spawn(move || {
            drop(master);
            // In case the root process ignored the console closing. Fails
            // harmlessly when it has already exited.
            let _ = killer.kill();
        });
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.close();
    }
}

/// "Ignore Ctrl+C" is a process attribute that children inherit, and a host
/// started in a new process group has it set. Clear it so that `0x03` written
/// to the PTY interrupts the running program.
fn allow_ctrl_c_in_children() {
    #[cfg(windows)]
    // SAFETY: a null handler with `FALSE` only restores default Ctrl+C
    // processing for this process.
    unsafe {
        windows_sys::Win32::System::Console::SetConsoleCtrlHandler(None, 0);
    }
}

fn read_loop(mut reader: Box<dyn Read + Send>, shared: &Shared) {
    let mut buffer = vec![0; 64 * 1024];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => {
                {
                    let mut guard = shared.screen.lock();
                    let Screen { term, parser } = &mut *guard;
                    parser.advance(term, &buffer[..n]);
                }
                (shared.wake)();
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            // A broken pipe (or EIO on Unix) is the normal end of a PTY.
            Err(_) => break,
        }
    }
    // Apply anything still held by an unterminated synchronized update.
    let mut guard = shared.screen.lock();
    let Screen { term, parser } = &mut *guard;
    if parser.sync_timeout().sync_timeout().is_some() {
        parser.stop_sync(term);
    }
}

fn write_loop(mut writer: Box<dyn Write + Send>, input: Receiver<Input>) {
    while let Ok(Input::Bytes(bytes)) = input.recv() {
        if writer
            .write_all(&bytes)
            .and_then(|()| writer.flush())
            .is_err()
        {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    //! Escape sequences that ConPTY may not forward are fed straight to the parser.
    use super::*;
    use crate::screen::capture;

    fn run(bytes: &[u8]) -> (Screen, Events, Receiver<Input>) {
        let (input, input_rx) = sync_channel(16);
        let events = Events {
            queue: Arc::default(),
            input,
        };
        let config = Config {
            osc52: Osc52::OnlyCopy,
            ..Config::default()
        };
        let mut screen = Screen {
            term: Term::new(config, &TerminalSize::default(), events.clone()),
            parser: Processor::new(),
        };
        screen.parser.advance(&mut screen.term, bytes);
        (screen, events, input_rx)
    }

    #[test]
    fn clipboard_write_is_only_data_and_read_is_never_answered() {
        // "soneca" in base64, then a paste request.
        let (_screen, events, input) = run(b"\x1b]52;c;c29uZWNh\x07\x1b]52;c;?\x07");
        let queued: Vec<_> = lock(&events.queue).drain(..).collect();
        assert_eq!(
            queued,
            [TerminalEvent::ClipboardStore {
                selection: false,
                text: "soneca".into()
            }]
        );
        assert!(input.try_recv().is_err(), "nothing may be sent back");
    }

    #[test]
    fn hyperlinks_are_cell_data() {
        let (screen, ..) = run(b"\x1b]8;;https://example.invalid/\x07link\x1b]8;;\x07 x");
        let snapshot = capture(&screen.term, None);
        assert_eq!(
            snapshot.row(0)[0].link.as_deref(),
            Some("https://example.invalid/")
        );
        assert_eq!(snapshot.row(0)[5].link, None);
    }

    #[test]
    fn terminal_queries_are_answered() {
        let (_screen, _events, input) = run(b"\x1b[6n");
        let Ok(Input::Bytes(reply)) = input.try_recv() else {
            panic!("no cursor position report");
        };
        assert_eq!(reply, b"\x1b[1;1R");
    }

    #[test]
    fn event_queue_is_bounded() {
        let (_screen, events, _input) = run(&b"\x07".repeat(MAX_EVENTS * 3));
        assert_eq!(lock(&events.queue).len(), MAX_EVENTS);
    }
}
