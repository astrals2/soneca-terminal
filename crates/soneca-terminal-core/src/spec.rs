//! What to launch: an explicit program plus an argument vector, never a shell string.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::path::{Path, PathBuf};

/// A process to start inside a PTY.
///
/// `program` is either an absolute path or a bare name looked up in `PATH`.
/// Nothing is interpreted by a shell unless `program` itself is a shell; note
/// that `cmd.exe` re-parses its command line with its own metacharacter rules.
#[derive(Clone, PartialEq, Eq)]
pub struct SpawnSpec {
    pub program: OsString,
    pub args: Vec<OsString>,
    /// Absolute path of an existing directory.
    pub cwd: PathBuf,
    /// Variables added to (or replacing those of) the inherited environment.
    pub env: Vec<(OsString, OsString)>,
}

impl SpawnSpec {
    pub fn new(program: impl Into<OsString>, cwd: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            cwd: cwd.into(),
            env: Vec::new(),
        }
    }

    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    pub fn env(mut self, key: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }
}

/// Arguments and environment values may hold secrets, so only their count and
/// the variable names are printed.
impl fmt::Debug for SpawnSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SpawnSpec")
            .field("program", &self.program)
            .field("args", &format_args!("<{} redacted>", self.args.len()))
            .field("cwd", &self.cwd)
            .field("env", &self.env.iter().map(|(k, _)| k).collect::<Vec<_>>())
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpawnError {
    /// Empty, contains NUL, or is a relative path such as `.\tool.exe`.
    InvalidProgram(OsString),
    ProgramNotFound(OsString),
    /// On Windows only `.exe` and `.com` run; batch files would silently go
    /// through `cmd.exe` and its quoting rules.
    UnsupportedProgramType(PathBuf),
    InvalidArgument,
    InvalidCwd(PathBuf),
    InvalidEnv(OsString),
    /// The OS refused to create the PTY or the process.
    Pty(String),
}

impl fmt::Display for SpawnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidProgram(p) => write!(f, "invalid program {p:?}"),
            Self::ProgramNotFound(p) => write!(f, "program not found: {p:?}"),
            Self::UnsupportedProgramType(p) => {
                write!(f, "unsupported program type: {}", p.display())
            }
            Self::InvalidArgument => f.write_str("argument contains a NUL character"),
            Self::InvalidCwd(p) => {
                write!(f, "working directory is not usable: {}", p.display())
            }
            Self::InvalidEnv(k) => write!(f, "invalid environment variable {k:?}"),
            Self::Pty(e) => write!(f, "could not start the terminal process: {e}"),
        }
    }
}

impl std::error::Error for SpawnError {}

/// A validated spec: resolved program and complete environment.
pub(crate) struct Resolved {
    pub program: PathBuf,
    pub env: Vec<(OsString, OsString)>,
}

pub(crate) fn resolve(spec: &SpawnSpec) -> Result<Resolved, SpawnError> {
    if spec.args.iter().any(|a| has_nul(a)) {
        return Err(SpawnError::InvalidArgument);
    }
    if !spec.cwd.is_absolute() || !spec.cwd.is_dir() {
        return Err(SpawnError::InvalidCwd(spec.cwd.clone()));
    }
    if let Some((key, _)) = spec.env.iter().find(|(k, v)| {
        k.is_empty() || k.as_encoded_bytes().contains(&b'=') || has_nul(k) || has_nul(v)
    }) {
        return Err(SpawnError::InvalidEnv(key.clone()));
    }

    let mut env: Vec<(OsString, OsString)> = std::env::vars_os().collect();
    env.push(("TERM".into(), "xterm-256color".into()));
    env.push(("COLORTERM".into(), "truecolor".into()));
    env.extend(spec.env.iter().cloned());

    let path = env
        .iter()
        .rev()
        .find(|(k, _)| is_path_key(k))
        .map(|(_, v)| v.as_os_str());
    let program = resolve_program(&spec.program, path)?;
    Ok(Resolved { program, env })
}

fn has_nul(s: &OsStr) -> bool {
    s.as_encoded_bytes().contains(&0)
}

fn is_path_key(key: &OsStr) -> bool {
    if cfg!(windows) {
        key.eq_ignore_ascii_case("PATH")
    } else {
        key == "PATH"
    }
}

fn resolve_program(program: &OsStr, path: Option<&OsStr>) -> Result<PathBuf, SpawnError> {
    let invalid = || SpawnError::InvalidProgram(program.to_owned());
    if program.is_empty() || has_nul(program) || program.as_encoded_bytes().contains(&b'"') {
        return Err(invalid());
    }

    let candidate = Path::new(program);
    let found = if candidate.is_absolute() {
        candidate.is_file().then(|| candidate.to_owned())
    } else {
        // A bare name has exactly one component: no `.\x`, `sub\x` or `C:x`.
        if candidate.file_name() != Some(program) {
            return Err(invalid());
        }
        let mut name = program.to_owned();
        if cfg!(windows) && candidate.extension().is_none() {
            name.push(".exe");
        }
        // Relative PATH entries (including "" and ".") are skipped so that the
        // working directory can never shadow a system program.
        path.into_iter()
            .flat_map(std::env::split_paths)
            .filter(|dir| dir.is_absolute())
            .map(|dir| dir.join(&name))
            .find(|p| p.is_file())
    };
    let found = found.ok_or_else(|| SpawnError::ProgramNotFound(program.to_owned()))?;

    if cfg!(windows) {
        // Windows drops trailing dots and spaces, so `x.bat.` would run a batch file.
        let text = found.as_os_str().to_string_lossy();
        let executable = !text.ends_with(['.', ' '])
            && found
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe") || e.eq_ignore_ascii_case("com"));
        if !executable {
            return Err(SpawnError::UnsupportedProgramType(found));
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn here() -> PathBuf {
        std::env::current_dir().unwrap()
    }

    #[test]
    fn debug_output_hides_arguments_and_env_values() {
        let spec = SpawnSpec::new("tool", here())
            .args(["--token=hunter2"])
            .env("API_KEY", "s3cret");
        let text = format!("{spec:?}");
        assert!(text.contains("API_KEY"));
        assert!(!text.contains("hunter2") && !text.contains("s3cret"));
    }

    #[test]
    fn rejects_relative_paths_and_bad_input() {
        for program in ["", "./tool", "sub/tool", "a\"b", "nul\0byte"] {
            let err = resolve(&SpawnSpec::new(program, here())).err().unwrap();
            assert!(
                matches!(err, SpawnError::InvalidProgram(_)),
                "{program:?}: {err}"
            );
        }
        let exe = std::env::current_exe().unwrap();
        assert_eq!(
            resolve(&SpawnSpec::new(&exe, here()).args(["a\0b"])).err(),
            Some(SpawnError::InvalidArgument)
        );
        assert!(matches!(
            resolve(&SpawnSpec::new(&exe, "relative")).err(),
            Some(SpawnError::InvalidCwd(_))
        ));
        assert!(matches!(
            resolve(&SpawnSpec::new(&exe, here()).env("A=B", "c")).err(),
            Some(SpawnError::InvalidEnv(_))
        ));
    }

    #[test]
    fn unknown_names_are_not_found() {
        let err = resolve(&SpawnSpec::new("soneca-no-such-program", here())).err();
        assert!(matches!(err, Some(SpawnError::ProgramNotFound(_))));
    }

    #[cfg(windows)]
    #[test]
    fn path_lookup_ignores_the_working_directory_and_relative_entries() {
        let dir = std::env::temp_dir().join(format!("soneca-path-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("planted.exe"), b"").unwrap();

        // Only relative entries: nothing may be found.
        let relative = resolve_program(OsStr::new("planted"), Some(OsStr::new(".;;")));
        assert!(matches!(relative, Err(SpawnError::ProgramNotFound(_))));
        let absolute = resolve_program(OsStr::new("planted"), Some(dir.as_os_str()));
        assert_eq!(absolute.unwrap(), dir.join("planted.exe"));

        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn batch_and_script_files_are_refused() {
        let dir = std::env::temp_dir().join(format!("soneca-bat-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["run.bat", "run.cmd", "run.ps1"] {
            let file = dir.join(name);
            std::fs::write(&file, b"").unwrap();
            let got = resolve_program(file.as_os_str(), None);
            assert!(
                matches!(got, Err(SpawnError::UnsupportedProgramType(_))),
                "{name}"
            );
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
