//! Shared helpers for the real-PTY tests.
#![allow(dead_code)] // Each test binary uses a different subset.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use soneca_terminal_core::{Session, SessionOptions, SessionStatus, SpawnSpec, TerminalSize};

pub const TIMEOUT: Duration = Duration::from_secs(30);

pub fn system32(relative: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").expect("SystemRoot"))
        .join("System32")
        .join(relative)
}

pub fn cmd(args: &[&str]) -> SpawnSpec {
    SpawnSpec::new(system32("cmd.exe"), std::env::temp_dir()).args(args.iter().copied())
}

pub fn powershell(args: &[&str]) -> SpawnSpec {
    SpawnSpec::new(
        system32(r"WindowsPowerShell\v1.0\powershell.exe"),
        std::env::temp_dir(),
    )
    .args(["-NoLogo", "-NoProfile"])
    .args(args.iter().copied())
}

pub fn start(spec: &SpawnSpec) -> Session {
    start_sized(spec, 100, 30)
}

pub fn start_sized(spec: &SpawnSpec, cols: u16, rows: u16) -> Session {
    let options = SessionOptions {
        size: TerminalSize { cols, rows },
        ..SessionOptions::default()
    };
    Session::spawn(spec, options, || {}).expect("spawn")
}

/// Polls until `text` is visible, failing with the screen contents.
pub fn wait_text(session: &Session, text: &str) {
    wait(session, &format!("text {text:?}"), |s| {
        s.snapshot().text().contains(text)
    });
}

pub fn wait_exit(session: &Session) -> Option<u32> {
    wait(session, "exit", |s| s.status() != SessionStatus::Running);
    match session.status() {
        SessionStatus::Exited { code } => code,
        SessionStatus::Running => unreachable!(),
    }
}

pub fn wait(session: &Session, what: &str, mut done: impl FnMut(&Session) -> bool) {
    let start = Instant::now();
    while !done(session) {
        assert!(
            start.elapsed() < TIMEOUT,
            "timed out waiting for {what}; status {:?}; screen:\n{}",
            session.status(),
            session.snapshot().text()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Sends one byte per write, like someone typing.
pub fn type_text(session: &Session, text: &str) {
    for byte in text.as_bytes() {
        session.write(&[*byte]).expect("write");
        std::thread::sleep(Duration::from_millis(2));
    }
}
