//! Native workspace for Soneca Terminal.
//!
//! ```text
//! soneca-app [--cwd DIR] [--self-test DIR] [-- PROGRAM [ARGS...]]
//! ```

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod input;
mod selftest;
mod view;

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use eframe::egui;
use soneca_terminal_core::SpawnSpec;

fn default_shell() -> (OsString, Vec<OsString>) {
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        let shell = PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        (shell.into(), vec!["-NoLogo".into()])
    } else {
        let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/sh".into());
        (shell, Vec::new())
    }
}

struct Options {
    spec: SpawnSpec,
    explicit: bool,
    self_test: Option<PathBuf>,
}

fn parse(mut args: impl Iterator<Item = OsString>) -> Result<Options, String> {
    let mut cwd = None;
    let mut self_test = None;
    let mut command: Option<(OsString, Vec<OsString>)> = None;
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg:?} needs a value"));
        match arg.to_str() {
            Some("--cwd") => cwd = Some(PathBuf::from(value()?)),
            Some("--self-test") => self_test = Some(PathBuf::from(value()?)),
            Some("--") => {
                let program = value()?;
                command = Some((program, args.by_ref().collect()));
            }
            _ => return Err(format!("unknown argument {arg:?}")),
        }
    }
    let explicit = cwd.is_some() || command.is_some() || self_test.is_some();
    let cwd = match cwd {
        Some(dir) => std::path::absolute(dir).map_err(|e| e.to_string())?,
        None => std::env::current_dir().map_err(|e| e.to_string())?,
    };
    if self_test.is_some() && command.is_some() {
        return Err("--self-test drives the default shell and takes no program".into());
    }
    let (program, mut program_args) = command.unwrap_or_else(default_shell);
    if self_test.is_some() {
        // Deterministic prompt for the scripted run.
        program_args.push("-NoProfile".into());
    }
    Ok(Options {
        explicit,
        spec: SpawnSpec::new(program, cwd).args(program_args),
        self_test,
    })
}

fn main() -> ExitCode {
    soneca_terminal_core::restrict_dll_search();
    let options = match parse(std::env::args_os().skip(1)) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("soneca-app: {error}");
            return ExitCode::from(2);
        }
    };
    let testing = options.self_test.is_some();
    let verdict = selftest::Verdict::default();
    let app_verdict = verdict.clone();

    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Soneca Terminal")
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!(concat!(
                    env!("OUT_DIR"),
                    "/window-icon.png"
                )))
                .expect("build includes a valid Soneca window icon"),
            )
            .with_min_inner_size([540.0, 360.0])
            .with_inner_size([1140.0, 720.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    let result = eframe::run_native(
        "soneca-terminal",
        native,
        Box::new(move |cc| {
            let test = options
                .self_test
                .map(|dir| selftest::SelfTest::new(cc, dir, app_verdict));
            Ok(Box::new(view::TerminalApp::new(
                cc,
                &options.spec,
                test,
                options.explicit,
            )))
        }),
    );
    match result {
        Ok(()) if !testing || verdict.passed() => ExitCode::SUCCESS,
        Ok(()) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("soneca-app: {error}");
            ExitCode::FAILURE
        }
    }
}
