use crate::SCHEMA_VERSION;
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use thiserror::Error;

pub const DEFAULT_OUTPUT_LIMIT: usize = 256 * 1024;
pub const MAX_OUTPUT_LIMIT: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeBook {
    pub version: u32,
    #[serde(default)]
    pub recipes: Vec<Recipe>,
}
impl Default for RecipeBook {
    fn default() -> Self {
        Self {
            version: SCHEMA_VERSION,
            recipes: vec![],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub id: String,
    pub name: String,
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_timeout")]
    pub timeout_seconds: u64,
    #[serde(default = "default_output_limit")]
    pub output_limit_bytes: usize,
}
fn default_timeout() -> u64 {
    300
}
fn default_output_limit() -> usize {
    DEFAULT_OUTPUT_LIMIT
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnSpec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    pub output_limit_bytes: usize,
    pub timeout: Duration,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOutput {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub exit_code: Option<i32>,
    pub truncated: bool,
    pub cancelled: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipeRun {
    pub recipe_id: String,
    pub preview: SpawnSpec,
    pub output: RunOutput,
}

#[derive(Debug, Default)]
pub struct RunControl {
    cancelled: AtomicBool,
}
impl RunControl {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
}

#[derive(Debug, Error)]
pub enum RunError {
    #[error("recipe is disabled; explicit opt-in is required")]
    Disabled,
    #[error("invalid recipe: {0}")]
    Invalid(String),
    #[error("runner failed: {0}")]
    Runner(String),
}

/// Adapter implemented by core. It must use program+argv+cwd directly; no shell interpolation.
pub trait CommandRunner {
    fn run(&mut self, spec: &SpawnSpec, control: &RunControl) -> Result<RunOutput, RunError>;
}

impl Recipe {
    pub fn validate(&self) -> Result<(), RunError> {
        if self.id.trim().is_empty() || self.name.trim().is_empty() {
            return Err(RunError::Invalid("id and name must be non-empty".into()));
        }
        if self.program.trim().is_empty() {
            return Err(RunError::Invalid("program must be non-empty".into()));
        }
        if self.program.contains('\0') || self.args.iter().any(|a| a.contains('\0')) {
            return Err(RunError::Invalid(
                "NUL is not allowed in program or arguments".into(),
            ));
        }
        if self.timeout_seconds == 0 {
            return Err(RunError::Invalid(
                "timeout must be greater than zero".into(),
            ));
        }
        if self.output_limit_bytes == 0 || self.output_limit_bytes > MAX_OUTPUT_LIMIT {
            return Err(RunError::Invalid(format!(
                "output limit must be 1..={MAX_OUTPUT_LIMIT} bytes"
            )));
        }
        if self.cwd.as_ref().is_some_and(|p| p.as_os_str().is_empty()) {
            return Err(RunError::Invalid("cwd cannot be empty".into()));
        }
        Ok(())
    }
    pub fn preview(&self) -> Result<SpawnSpec, RunError> {
        self.validate()?;
        Ok(SpawnSpec {
            program: self.program.clone(),
            args: self.args.clone(),
            cwd: self.cwd.clone(),
            output_limit_bytes: self.output_limit_bytes,
            timeout: Duration::from_secs(self.timeout_seconds),
        })
    }
    pub fn execute<R: CommandRunner>(
        &self,
        runner: &mut R,
        control: &RunControl,
    ) -> Result<RecipeRun, RunError> {
        if !self.enabled {
            return Err(RunError::Disabled);
        }
        let preview = self.preview()?;
        let mut output = runner.run(&preview, control)?;
        let retained = output.stdout.len().saturating_add(output.stderr.len());
        if retained > preview.output_limit_bytes {
            output.stdout.truncate(preview.output_limit_bytes);
            let remaining = preview
                .output_limit_bytes
                .saturating_sub(output.stdout.len());
            output.stderr.truncate(remaining);
            output.truncated = true;
        }
        Ok(RecipeRun {
            recipe_id: self.id.clone(),
            preview,
            output,
        })
    }
}
