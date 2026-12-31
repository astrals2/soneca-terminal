//! Resource accounting for many short sessions. Kept in its own binary so
//! other tests do not disturb the process-wide counters.
#![cfg(windows)]

mod common;

use std::time::Duration;

use common::*;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetProcessHandleCount,
};

fn handles_and_threads() -> (u32, u32) {
    // SAFETY: out-pointers are valid, the entry has its size set and the
    // snapshot handle is closed once.
    unsafe {
        let mut handles = 0;
        GetProcessHandleCount(GetCurrentProcess(), &mut handles);
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        let mut entry: THREADENTRY32 = std::mem::zeroed();
        entry.dwSize = size_of::<THREADENTRY32>() as u32;
        let pid = GetCurrentProcessId();
        let mut threads = 0;
        let mut more = Thread32First(snapshot, &mut entry);
        while more != 0 {
            threads += u32::from(entry.th32OwnerProcessID == pid);
            more = Thread32Next(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
        (handles, threads)
    }
}

fn cycle(n: usize) {
    for i in 0..n {
        // Half end on their own, half are closed while running.
        if i % 2 == 0 {
            let session = start(&cmd(&["/D", "/C", "exit 0"]));
            assert_eq!(wait_exit(&session), Some(0));
        } else {
            let session = start(&cmd(&["/D"]));
            wait_text(&session, ">");
            drop(session);
        }
    }
    std::thread::sleep(Duration::from_secs(3));
}

#[test]
fn closed_sessions_do_not_accumulate_threads_or_handles() {
    cycle(4);
    let before = handles_and_threads();
    cycle(40);
    let after = handles_and_threads();
    println!(
        "40 sessions: handles {} -> {}, threads {} -> {}",
        before.0, after.0, before.1, after.1
    );
    assert!(after.1 <= before.1 + 4, "threads {before:?} -> {after:?}");
    // Windows 11 22631 keeps one handle per pseudoconsole (an exited console
    // host) even with bare CreatePseudoConsole/ClosePseudoConsole and no
    // library, so allow exactly that and nothing of our own.
    assert!(
        after.0 <= before.0 + 40 + 8,
        "handles {before:?} -> {after:?}"
    );
}
