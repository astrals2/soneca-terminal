use crate::{HistoryEntry, HistoryPolicy, RecipeBook, SCHEMA_VERSION, Workspace, WorkspaceFile};
use directories::ProjectDirs;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("local data I/O failed at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid local TOML: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("could not encode local TOML: {0}")]
    Encode(#[from] toml::ser::Error),
    #[error("unsupported schema version {0}")]
    Version(u32),
}

#[derive(Debug, Clone)]
pub struct LocalStore {
    root: PathBuf,
}

impl LocalStore {
    pub fn for_user() -> Result<Self, StoreError> {
        let dirs = ProjectDirs::from("org", "AstralStudio", "SonecaTerminal").ok_or_else(|| {
            StoreError::Io {
                path: PathBuf::new(),
                source: std::io::Error::other("user data directory unavailable"),
            }
        })?;
        Ok(Self::at(dirs.data_dir()))
    }

    /// Explicit root is useful for embedding and isolated tests.
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn workspace_path(&self) -> PathBuf {
        self.root.join("workspaces.toml")
    }
    pub fn recipes_path(&self) -> PathBuf {
        self.root.join("recipes.toml")
    }
    pub fn history_path(&self) -> PathBuf {
        self.root.join("history.toml")
    }

    pub fn load_workspaces(&self) -> Result<WorkspaceFile, StoreError> {
        match self.read_optional(&self.workspace_path())? {
            Some(s) => {
                let v: WorkspaceFile = toml::from_str(&s)?;
                check_version(v.version)?;
                Ok(v)
            }
            None => Ok(WorkspaceFile {
                version: SCHEMA_VERSION,
                workspaces: vec![],
            }),
        }
    }

    pub fn save_workspaces(&self, value: &WorkspaceFile) -> Result<(), StoreError> {
        check_version(value.version)?;
        self.write_atomic(&self.workspace_path(), &toml::to_string_pretty(value)?)
    }

    pub fn load_recipes(&self) -> Result<RecipeBook, StoreError> {
        match self.read_optional(&self.recipes_path())? {
            Some(s) => {
                let v: RecipeBook = toml::from_str(&s)?;
                check_version(v.version)?;
                Ok(v)
            }
            None => Ok(RecipeBook::default()),
        }
    }
    pub fn save_recipes(&self, value: &RecipeBook) -> Result<(), StoreError> {
        check_version(value.version)?;
        self.write_atomic(&self.recipes_path(), &toml::to_string_pretty(value)?)
    }

    pub fn load_history(&self) -> Result<(HistoryPolicy, Vec<HistoryEntry>), StoreError> {
        match self.read_optional(&self.history_path())? {
            Some(s) => {
                let v: HistoryFile = toml::from_str(&s)?;
                check_version(v.version)?;
                Ok((v.policy, v.entries))
            }
            None => Ok((HistoryPolicy::default(), vec![])),
        }
    }
    pub fn save_history(
        &self,
        policy: &HistoryPolicy,
        entries: &[HistoryEntry],
    ) -> Result<(), StoreError> {
        self.write_atomic(
            &self.history_path(),
            &toml::to_string_pretty(&HistoryFile {
                version: SCHEMA_VERSION,
                policy: policy.clone(),
                entries: entries.to_vec(),
            })?,
        )
    }

    fn read_optional(&self, path: &Path) -> Result<Option<String>, StoreError> {
        match fs::read_to_string(path) {
            Ok(s) => Ok(Some(s)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(StoreError::Io {
                path: path.into(),
                source,
            }),
        }
    }
    fn write_atomic(&self, path: &Path, contents: &str) -> Result<(), StoreError> {
        fs::create_dir_all(&self.root).map_err(|source| StoreError::Io {
            path: self.root.clone(),
            source,
        })?;
        let mut temp =
            tempfile::NamedTempFile::new_in(&self.root).map_err(|source| StoreError::Io {
                path: self.root.clone(),
                source,
            })?;
        temp.write_all(contents.as_bytes())
            .and_then(|_| temp.as_file().sync_all())
            .map_err(|source| StoreError::Io {
                path: path.into(),
                source,
            })?;
        temp.persist(path)
            .map(|_| ())
            .map_err(|error| StoreError::Io {
                path: path.into(),
                source: error.error,
            })
    }
}

fn check_version(v: u32) -> Result<(), StoreError> {
    if v == SCHEMA_VERSION {
        Ok(())
    } else {
        Err(StoreError::Version(v))
    }
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct HistoryFile {
    version: u32,
    policy: HistoryPolicy,
    entries: Vec<HistoryEntry>,
}

#[allow(dead_code)]
fn _workspace_type_anchor(_: Workspace) {}
