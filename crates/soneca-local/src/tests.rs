use super::*;
use std::{fs, path::PathBuf};

#[test]
fn workspace_import_is_inert_and_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let store = LocalStore::at(dir.path());
    let text = r#"version = 1
[[workspaces]]
id = "p1"
name = "Project"
project_path = "C:/work"
"#;
    fs::write(store.workspace_path(), text).unwrap();
    let loaded = store.load_workspaces().unwrap();
    assert_eq!(loaded.workspaces[0].name, "Project");
    assert!(loaded.workspaces[0].layout.sessions.is_empty());
    store.save_workspaces(&loaded).unwrap();
    assert_eq!(store.load_workspaces().unwrap(), loaded);
}

#[test]
fn bad_file_and_write_failure_are_reported_without_destroying_old_data() {
    let dir = tempfile::tempdir().unwrap();
    let store = LocalStore::at(dir.path());
    let first = WorkspaceFile {
        version: SCHEMA_VERSION,
        workspaces: vec![],
    };
    store.save_workspaces(&first).unwrap();
    fs::write(store.workspace_path(), "not = [valid").unwrap();
    assert!(store.load_workspaces().is_err());
    let blocked = LocalStore::at(store.workspace_path());
    assert!(blocked.save_workspaces(&first).is_err());
    fs::write(store.workspace_path(), toml::to_string(&first).unwrap()).unwrap();
    assert_eq!(store.load_workspaces().unwrap(), first);
}

#[test]
fn recipe_is_argv_only_disabled_by_default_and_returns_actual_result() {
    struct Fake {
        seen: Option<SpawnSpec>,
    }
    impl CommandRunner for Fake {
        fn run(&mut self, spec: &SpawnSpec, control: &RunControl) -> Result<RunOutput, RunError> {
            self.seen = Some(spec.clone());
            Ok(RunOutput {
                stdout: b"real output".to_vec(),
                stderr: vec![],
                exit_code: Some(7),
                truncated: false,
                cancelled: control.is_cancelled(),
            })
        }
    }
    let mut recipe = Recipe {
        id: "r".into(),
        name: "args".into(),
        program: "tool.exe".into(),
        args: vec!["two words".into(), "; harmless".into()],
        cwd: Some(PathBuf::from("C:/work")),
        enabled: false,
        timeout_seconds: 10,
        output_limit_bytes: 1024,
    };
    let mut runner = Fake { seen: None };
    assert!(matches!(
        recipe.execute(&mut runner, &RunControl::default()),
        Err(RunError::Disabled)
    ));
    assert!(runner.seen.is_none());
    recipe.enabled = true;
    let result = recipe.execute(&mut runner, &RunControl::default()).unwrap();
    assert_eq!(runner.seen.unwrap().args, vec!["two words", "; harmless"]);
    assert_eq!(result.output.exit_code, Some(7));
    assert_eq!(result.output.stdout, b"real output");
}

#[test]
fn cancellation_token_reaches_runner_and_output_cap_is_validated() {
    struct Fake;
    impl CommandRunner for Fake {
        fn run(&mut self, _: &SpawnSpec, c: &RunControl) -> Result<RunOutput, RunError> {
            Ok(RunOutput {
                stdout: vec![],
                stderr: vec![],
                exit_code: None,
                truncated: false,
                cancelled: c.is_cancelled(),
            })
        }
    }
    let mut r = recipe();
    r.enabled = true;
    let control = RunControl::default();
    control.cancel();
    assert!(r.execute(&mut Fake, &control).unwrap().output.cancelled);
    r.output_limit_bytes = MAX_OUTPUT_LIMIT + 1;
    assert!(r.preview().is_err());
}

#[test]
fn recipe_output_is_clamped_even_if_adapter_returns_too_much() {
    struct Overproducing;
    impl CommandRunner for Overproducing {
        fn run(&mut self, _: &SpawnSpec, _: &RunControl) -> Result<RunOutput, RunError> {
            Ok(RunOutput {
                stdout: vec![b'x'; 9],
                stderr: vec![b'y'; 9],
                exit_code: Some(0),
                truncated: false,
                cancelled: false,
            })
        }
    }
    let mut r = recipe();
    r.enabled = true;
    r.output_limit_bytes = 10;
    let result = r
        .execute(&mut Overproducing, &RunControl::default())
        .unwrap();
    assert_eq!(result.output.stdout.len() + result.output.stderr.len(), 10);
    assert!(result.output.truncated);
}

fn recipe() -> Recipe {
    Recipe {
        id: "r".into(),
        name: "test".into(),
        program: "pwsh".into(),
        args: vec![],
        cwd: None,
        enabled: false,
        timeout_seconds: 10,
        output_limit_bytes: 1024,
    }
}

#[test]
fn history_is_opt_in_private_and_retained() {
    let policy = HistoryPolicy {
        enabled: true,
        retention_days: 1,
        maximum_entries: 2,
        private_mode: false,
    };
    let mut h = HistoryStore::new(policy, vec![]);
    assert!(h.record("powershell", "first", 1_000_000));
    h.set_private(true);
    assert!(!h.record("powershell", "secret", 1_000_001));
    h.set_private(false);
    h.record("powershell", "second", 1_000_002);
    h.record("powershell", "third", 1_000_003);
    assert_eq!(
        h.entries()
            .iter()
            .map(|e| e.command.as_str())
            .collect::<Vec<_>>(),
        ["second", "third"]
    );
    let mut off = HistoryStore::new(HistoryPolicy::default(), vec![]);
    assert!(!off.record("powershell", "off", 1));
    assert!(off.entries().is_empty());
}

#[test]
fn powershell_file_reader_only_reads_new_lines_and_never_executes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.txt");
    fs::write(&path, "Write-Output safe\n; malicious-looking text\n").unwrap();
    let mut recorder = PowerShellHistoryRecorder { path, last_line: 1 };
    let mut store = HistoryStore::new(
        HistoryPolicy {
            enabled: true,
            maximum_entries: 10,
            ..HistoryPolicy::default()
        },
        vec![],
    );
    assert_eq!(recorder.read_new(&mut store, 50).unwrap(), 1);
    assert_eq!(store.entries()[0].command, "; malicious-looking text");
    assert_eq!(recorder.read_new(&mut store, 51).unwrap(), 0);
}
