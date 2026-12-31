use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{BufRead, BufReader},
    path::PathBuf,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryPolicy {
    pub enabled: bool,
    #[serde(default = "retention_default")]
    pub retention_days: u32,
    #[serde(default)]
    pub maximum_entries: usize,
    #[serde(default)]
    pub private_mode: bool,
}
fn retention_default() -> u32 {
    7
}
impl Default for HistoryPolicy {
    fn default() -> Self {
        Self {
            enabled: false,
            retention_days: 7,
            maximum_entries: 2_000,
            private_mode: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryEntry {
    pub timestamp_unix: u64,
    pub shell: String,
    pub command: String,
}

#[derive(Debug, Clone)]
pub struct HistoryStore {
    policy: HistoryPolicy,
    entries: Vec<HistoryEntry>,
}
impl HistoryStore {
    pub fn new(policy: HistoryPolicy, entries: Vec<HistoryEntry>) -> Self {
        Self { policy, entries }
    }
    pub fn entries(&self) -> &[HistoryEntry] {
        &self.entries
    }
    pub fn set_private(&mut self, private: bool) {
        self.policy.private_mode = private;
    }
    pub fn record(&mut self, shell: &str, command: &str, now: u64) -> bool {
        if !self.policy.enabled || self.policy.private_mode || command.trim().is_empty() {
            return false;
        }
        self.entries.push(HistoryEntry {
            timestamp_unix: now,
            shell: shell.into(),
            command: command.into(),
        });
        self.prune(now);
        true
    }
    pub fn prune(&mut self, now: u64) {
        let oldest =
            now.saturating_sub(u64::from(self.policy.retention_days).saturating_mul(86_400));
        self.entries.retain(|e| e.timestamp_unix >= oldest);
        let max = self.policy.maximum_entries;
        if self.entries.len() > max {
            self.entries.drain(..self.entries.len() - max);
        }
    }
}

/// Reads PowerShell's per-user history file at an explicit sync point; it does not install hooks.
/// Caller chooses the file and controls polling. A line is user-selected persisted history,
/// never trusted as OSC metadata or executable input by this crate.
#[derive(Debug, Clone)]
pub struct PowerShellHistoryRecorder {
    pub path: PathBuf,
    pub last_line: usize,
}
impl PowerShellHistoryRecorder {
    pub fn read_new(&mut self, store: &mut HistoryStore, now: u64) -> std::io::Result<usize> {
        let file = match fs::File::open(&self.path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(e),
        };
        let mut added = 0;
        let mut total_lines = 0;
        for (i, line) in BufReader::new(file).lines().enumerate() {
            total_lines = i + 1;
            if i < self.last_line {
                continue;
            }
            let line = line?;
            // The native history file can contain command text only; do not infer success,
            // timestamps, secrecy, or trust from its contents.
            if store.record("powershell", &line, now) {
                added += 1;
            }
        }
        self.last_line = total_lines;
        Ok(added)
    }
}
