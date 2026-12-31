//! End-to-end tests against the real Windows ConPTY with cmd.exe and
//! Windows PowerShell. No mocks.
#![cfg(windows)]

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use common::*;
use soneca_terminal_core::{
    Attrs, Color, Session, SessionError, SessionOptions, SessionStatus, SpawnSpec, TerminalEvent,
    TerminalSize,
};

#[test]
fn cmd_reports_its_exit_code() {
    let session = start(&cmd(&["/D", "/C", "exit 7"]));
    assert_eq!(wait_exit(&session), Some(7));
    assert_eq!(session.write(b"x"), Err(SessionError::Closed));
}

#[test]
fn cmd_takes_input_byte_by_byte() {
    let session = start(&cmd(&["/D"]));
    wait_text(&session, ">");
    type_text(&session, "set /a 6*7\r");
    wait_text(&session, "42");
    type_text(&session, "exit 3\r");
    assert_eq!(wait_exit(&session), Some(3));
}

#[test]
fn powershell_takes_input_byte_by_byte() {
    let session = start(&powershell(&[]));
    wait_text(&session, "PS ");
    type_text(&session, "Write-Output ('so' + 'neca')\r");
    wait_text(&session, "\nsoneca");
    type_text(&session, "exit 5\r");
    assert_eq!(wait_exit(&session), Some(5));
}

#[test]
fn ansi_colors_and_attributes_reach_the_cells() {
    let script = "$e=[char]27; [Console]::Out.Write($e+'[31mRED'+$e+'[0m '\
                  +$e+'[1;38;2;10;20;30mTRUE'+$e+'[0m '+$e+'[4;48;5;100mUNDER'+$e+'[0m')";
    let session = start(&powershell(&["-Command", script]));
    wait_exit(&session);
    let snapshot = session.snapshot();
    let row = (0..snapshot.rows)
        .find(|&r| snapshot.row_text(r).contains("RED TRUE UNDER"))
        .unwrap_or_else(|| panic!("marker missing:\n{}", snapshot.text()));
    let cell = |col: usize| &snapshot.row(row)[col];

    assert_eq!(cell(0).fg, Color::Indexed(1));
    assert_eq!(cell(4).fg, Color::Rgb(10, 20, 30));
    assert!(cell(4).attrs.contains(Attrs::BOLD));
    assert_eq!(cell(9).bg, Color::Indexed(100));
    assert!(cell(9).attrs.contains(Attrs::UNDERLINE));
    // conhost may leave invisible blanks in the previous colour, so the reset
    // is checked on a printed character.
    assert_eq!(cell(9).fg, Color::Foreground);
    assert_eq!(cell(3).bg, Color::Background);
}

#[test]
fn resize_reaches_the_program_and_the_screen() {
    let session = start(&powershell(&[]));
    wait_text(&session, "PS ");
    session
        .resize(TerminalSize {
            cols: 132,
            rows: 41,
        })
        .unwrap();
    let snapshot = session.snapshot();
    assert_eq!((snapshot.cols, snapshot.rows), (132, 41));
    assert_eq!(snapshot.cells.len(), 132 * 41);

    type_text(
        &session,
        "'size=' + [Console]::WindowWidth + 'x' + [Console]::WindowHeight\r",
    );
    wait_text(&session, "size=132x41");

    // Out-of-range sizes are clamped instead of reaching the OS.
    session.resize(TerminalSize { cols: 0, rows: 0 }).unwrap();
    let snapshot = session.snapshot();
    assert_eq!((snapshot.cols, snapshot.rows), (2, 1));
}

/// Child half of `arguments_and_cwd_survive_spaces_quotes_and_accents`: this
/// test binary run inside the PTY.
#[test]
fn child_print_args() {
    if std::env::var_os("SONECA_PRINT_ARGS").is_none() {
        return;
    }
    for arg in std::env::args().skip(4) {
        println!("ARG<{arg}>");
    }
    println!("CWD<{}>", std::env::current_dir().unwrap().display());
    println!("ENV<{}>", std::env::var("SONECA_PRINT_ARGS").unwrap());
}

#[test]
fn arguments_and_cwd_survive_spaces_quotes_and_accents() {
    let base = std::env::temp_dir().join(format!("soneca ação {}", std::process::id()));
    let cwd = base.join("pasta com espaço & símbolo");
    std::fs::create_dir_all(&cwd).unwrap();
    // A copy of this binary, so the program path itself needs quoting.
    let program = base.join("meu programa é.exe");
    std::fs::copy(std::env::current_exe().unwrap(), &program).unwrap();

    let args = [
        "um dois",
        "ação é ñ",
        r#"aspas "no" meio"#,
        r"barra final\",
        "a & b | c > d %PATH%",
        "",
    ];
    let spec = SpawnSpec::new(&program, &cwd)
        .args(["--exact", "child_print_args", "--nocapture"])
        .args(args)
        .env("SONECA_PRINT_ARGS", "válido 1");
    let session = start_sized(&spec, 300, 40);
    assert_eq!(wait_exit(&session), Some(0));

    let screen = session.snapshot().text();
    for arg in args {
        assert!(
            screen.contains(&format!("ARG<{arg}>")),
            "{arg:?} in:\n{screen}"
        );
    }
    assert!(screen.contains("pasta com espaço & símbolo>"), "{screen}");
    assert!(screen.contains("ENV<válido 1>"), "{screen}");

    drop(session);
    // The image may stay locked for a moment after the process exits.
    for _ in 0..50 {
        if std::fs::remove_dir_all(&base).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn scrollback_is_bounded_and_the_tail_is_not_lost() {
    let options = SessionOptions {
        size: TerminalSize { cols: 80, rows: 20 },
        scrollback: 100,
    };
    let spec = cmd(&[
        "/D",
        "/C",
        "for /L %i in (1,1,3000) do @echo line%i & echo TAILMARK",
    ]);
    let session = Session::spawn(&spec, options, || {}).unwrap();
    wait_exit(&session);

    let bottom = session.snapshot();
    assert!(bottom.text().contains("line3000"), "{}", bottom.text());
    assert!(bottom.text().contains("TAILMARK"), "{}", bottom.text());
    assert_eq!(bottom.history, 100);

    session.scroll(1_000_000);
    let top = session.snapshot();
    assert_eq!(top.display_offset, 100);
    assert_eq!(top.cursor, None);
    assert!(!top.text().contains("line3000"));
    session.scroll_to_bottom();
    assert_eq!(session.snapshot().display_offset, 0);
}

#[test]
fn ctrl_c_interrupts_the_running_command() {
    let session = start(&cmd(&["/D"]));
    wait_text(&session, ">");
    type_text(&session, "ping -n 60 127.0.0.1\r");
    wait_text(&session, "127.0.0.1:");
    session.write(b"\x03").unwrap();
    std::thread::sleep(Duration::from_millis(500));
    type_text(&session, "set /a 1000+337\r");
    wait_text(&session, "1337");
    type_text(&session, "exit 0\r");
    assert_eq!(wait_exit(&session), Some(0));
}

#[test]
fn window_title_is_reported_as_data() {
    let session = start(&cmd(&["/D", "/K", "title soneca-titulo"]));
    let mut titles = Vec::new();
    wait(&session, "title event", |s| {
        titles.extend(s.take_events().into_iter().filter_map(|e| match e {
            TerminalEvent::Title(t) => Some(t),
            _ => None,
        }));
        titles.iter().any(|t| t.contains("soneca-titulo"))
    });
}

#[test]
fn close_ends_the_whole_process_tree() {
    let session = start(&cmd(&["/D", "/C", "ping -n 120 127.0.0.1"]));
    wait_text(&session, "127.0.0.1:");
    let root = session.process_id().expect("pid");
    let children = tree::children(root);
    assert!(!children.is_empty(), "ping should be a child of cmd");
    let handles: Vec<_> = children
        .iter()
        .map(|&pid| tree::Process::open(pid))
        .collect();

    session.close();
    assert!(wait_exit(&session).is_some());
    for process in handles {
        assert!(process.wait_gone(Duration::from_secs(10)), "orphan process");
    }
    assert_eq!(session.write(b"x"), Err(SessionError::Closed));
    session.close(); // idempotent
}

#[test]
fn close_during_an_output_flood_does_not_hang() {
    let session = start(&cmd(&[
        "/D",
        "/C",
        "for /L %i in () do @echo yyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyy",
    ]));
    wait_text(&session, "yyyy");
    std::thread::sleep(Duration::from_secs(1));
    session.close();
    wait_exit(&session);
}

#[test]
fn input_to_a_busy_program_never_blocks_the_caller() {
    let session = start(&cmd(&["/D", "/C", "ping -n 30 127.0.0.1"]));
    wait_text(&session, "127.0.0.1:");
    let chunk = vec![b'x'; 64 * 1024];
    let start = std::time::Instant::now();
    for _ in 0..4096 {
        if session.write(&chunk) == Err(SessionError::InputFull) {
            break;
        }
    }
    assert!(start.elapsed() < Duration::from_secs(10));
    session.close();
    wait_exit(&session);
}

#[test]
fn an_idle_shell_does_not_wake_the_ui() {
    let wakes = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&wakes);
    let session = Session::spawn(&cmd(&["/D"]), SessionOptions::default(), move || {
        counter.fetch_add(1, Ordering::Relaxed);
    })
    .unwrap();
    wait_text(&session, ">");
    std::thread::sleep(Duration::from_secs(1));
    let before = wakes.load(Ordering::Relaxed);
    assert!(before > 0);
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(wakes.load(Ordering::Relaxed), before);
    assert_eq!(session.status(), SessionStatus::Running);
}

/// Minimal process-tree queries for the orphan check.
mod tree {
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };

    pub fn children(parent: u32) -> Vec<u32> {
        let mut found = Vec::new();
        // SAFETY: the entry is zeroed with its size set, as the API requires,
        // and the snapshot handle is closed once.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(snapshot, &mut entry);
            while more != 0 {
                if entry.th32ParentProcessID == parent {
                    found.push(entry.th32ProcessID);
                }
                more = Process32NextW(snapshot, &mut entry);
            }
            CloseHandle(snapshot);
        }
        found
    }

    pub struct Process(HANDLE);

    impl Process {
        pub fn open(pid: u32) -> Self {
            // SAFETY: plain call; a null result is checked below.
            let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
            assert!(!handle.is_null(), "OpenProcess({pid})");
            Self(handle)
        }

        pub fn wait_gone(&self, timeout: Duration) -> bool {
            // SAFETY: the handle is valid until drop.
            unsafe { WaitForSingleObject(self.0, timeout.as_millis() as u32) == WAIT_OBJECT_0 }
        }
    }

    impl Drop for Process {
        fn drop(&mut self) {
            // SAFETY: owned handle, closed once.
            unsafe { CloseHandle(self.0) };
        }
    }
}
