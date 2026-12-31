//! Local, inert Soneca state. This crate never launches a process while loading data.
#![forbid(unsafe_code)]

mod history;
mod recipes;
mod storage;
mod workspace;

pub use history::{HistoryEntry, HistoryPolicy, HistoryStore, PowerShellHistoryRecorder};
pub use recipes::{
    CommandRunner, DEFAULT_OUTPUT_LIMIT, MAX_OUTPUT_LIMIT, Recipe, RecipeBook, RecipeRun,
    RunControl, RunError, RunOutput, SpawnSpec,
};
pub use storage::{LocalStore, StoreError};
pub use workspace::{Layout, PaneRef, SessionRef, Workspace, WorkspaceFile};

pub const SCHEMA_VERSION: u32 = 1;

#[cfg(test)]
mod tests;

/// A reference to a user choice, never a request to restore or spawn a process.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RestorePlan {
    pub workspace: Workspace,
    pub layout: Layout,
}

impl RestorePlan {
    pub fn from_workspace(workspace: Workspace) -> Self {
        let layout = workspace.layout.clone();
        Self { workspace, layout }
    }
}
