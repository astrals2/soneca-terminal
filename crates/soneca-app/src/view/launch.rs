use super::*;

#[derive(Clone)]
pub(super) struct Tool {
    name: String,
    path: PathBuf,
    args: Vec<String>,
}
pub(super) fn label(path: &Path) -> String {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    match name.to_ascii_lowercase().as_str() {
        "powershell" => "PowerShell",
        "pwsh" => "PowerShell 7",
        "cmd" => "CMD",
        "claude" => "Claude Code",
        "codex" => "Codex",
        "hermes" => "Hermes",
        "opencode" => "OpenCode",
        "gemini" => "Gemini",
        "wsl" => "WSL",
        "cursor-agent" => "Cursor Agent",
        "bash" => "Bash",
        _ => return name.into_owned(),
    }
    .into()
}
fn tools() -> Vec<Tool> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    #[cfg(windows)]
    {
        let root =
            PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()));
        dirs.extend([
            root.join(r"System32\WindowsPowerShell\v1.0"),
            root.join("System32"),
        ]);
        if let Some(p) = std::env::var_os("ProgramFiles") {
            dirs.extend([
                Path::new(&p).join(r"PowerShell\7"),
                Path::new(&p).join(r"Git\bin"),
            ]);
        }
        if let Some(p) = std::env::var_os("USERPROFILE") {
            dirs.push(Path::new(&p).join(r".local\bin"))
        }
        if let Some(p) = std::env::var_os("LOCALAPPDATA") {
            dirs.extend([
                Path::new(&p).join(r"Programs\OpenAI\Codex\bin"),
                Path::new(&p).join(r"hermes\bin"),
            ]);
        }
    }
    #[cfg(not(windows))]
    dirs.extend([
        PathBuf::from("/bin"),
        PathBuf::from("/usr/bin"),
        PathBuf::from("/usr/local/bin"),
    ]);
    // Fixed basenames only. No script shims, cwd search or version probes.
    let mut found = Vec::new();
    for name in [
        "powershell",
        "pwsh",
        "cmd",
        "wsl",
        "bash",
        "sh",
        "zsh",
        "fish",
        "nu",
        "codex",
        "claude",
        "hermes",
        "opencode",
        "gemini",
        "cursor-agent",
    ] {
        let file = if cfg!(windows) {
            format!("{name}.exe")
        } else {
            name.to_owned()
        };
        if let Some(path) = dirs
            .iter()
            .filter(|d| d.is_absolute())
            .map(|dir| dir.join(&file))
            .find(|p| p.is_file())
        {
            let args = match name {
                "powershell" | "pwsh" => vec!["-NoLogo".into()],
                "cmd" => vec!["/d".into()],
                _ => vec![],
            };
            found.push(Tool {
                name: label(&path),
                path,
                args,
            });
        }
    }
    found
}
#[derive(Copy, Clone)]
pub(super) enum Target {
    New,
    Split(bool),
    Restart,
}
pub(super) struct Picker {
    pub target: Target,
    tools: Vec<Tool>,
    choice: usize,
    path: String,
    args: String,
    cwd: String,
    error: String,
}
impl Picker {
    pub fn new(target: Target, cwd: &Path) -> Self {
        let mut this = Self {
            tools: tools(),
            target,
            choice: 0,
            path: String::new(),
            args: String::new(),
            cwd: cwd.display().to_string(),
            error: String::new(),
        };
        this.select();
        this
    }
    fn select(&mut self) {
        self.error.clear();
        self.path.clear();
        self.args.clear();
        if let Some(tool) = self.tools.get(self.choice) {
            self.path = tool.path.display().to_string();
            self.args = tool.args.join("\n");
        }
    }
    fn spec(&self) -> Result<SpawnSpec, String> {
        let path = PathBuf::from(&self.path);
        if !path.is_absolute()
            || !path.is_file()
            || (cfg!(windows)
                && !path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("exe")))
        {
            return Err("Selecione um executável válido com caminho absoluto.".into());
        }
        let cwd = PathBuf::from(&self.cwd);
        if !cwd.is_absolute() || !cwd.is_dir() {
            return Err("Informe uma pasta de projeto existente com caminho completo.".into());
        }
        if label(&path) == "CMD" && !matches!(self.args.as_str(), "" | "/d") {
            return Err("O CMD só aceita /d neste lançador.".into());
        }
        Ok(SpawnSpec::new(path, cwd).args(self.args.lines().filter(|a| !a.is_empty())))
    }
    pub fn show(&mut self, ui: &mut egui::Ui) -> Option<SpawnSpec> {
        ui.heading(match self.target {
            Target::New => "Nova sessão",
            Target::Restart => "Iniciar sessão",
            Target::Split(true) => "Dividir à direita",
            Target::Split(false) => "Dividir abaixo",
        });
        ui.label("Shell ou agente instalado");
        let before = self.choice;
        let custom = self.tools.len();
        egui::ComboBox::from_id_salt("tools")
            .width(ui.available_width())
            .selected_text(
                self.tools
                    .get(before)
                    .map_or("Outro executável", |t| &t.name),
            )
            .show_ui(ui, |ui| {
                for (i, t) in self.tools.iter().enumerate() {
                    ui.selectable_value(&mut self.choice, i, &t.name);
                }
                ui.selectable_value(&mut self.choice, custom, "Outro executável");
            });
        if before != self.choice {
            self.select()
        }
        ui.label("Confira a origem antes de executar");
        if self.choice == custom {
            ui.text_edit_singleline(&mut self.path);
        } else {
            ui.monospace(&self.path);
        }
        ui.label("Pasta do projeto");
        ui.add(egui::TextEdit::singleline(&mut self.cwd).desired_width(f32::INFINITY));
        ui.label("Argumentos · um por linha, sem aspas externas");
        ui.add(
            egui::TextEdit::multiline(&mut self.args)
                .desired_rows(2)
                .desired_width(f32::INFINITY),
        );
        if !self.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &self.error);
        }
        if ui.button("Iniciar processo").clicked() {
            match self.spec() {
                Ok(spec) => return Some(spec),
                Err(e) => self.error = e,
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_absolute_paths_and_literal_argv() {
        let cwd = std::env::temp_dir();
        let mut picker = Picker::new(Target::New, &cwd);
        assert!(
            picker
                .tools
                .iter()
                .all(|t| t.path.is_absolute() && t.path.is_file())
        );
        picker.path = "./example.exe".into();
        assert!(picker.spec().is_err());
        picker.path = std::env::current_exe().unwrap().display().to_string();
        picker.args = "a b\nc&d\n--flag".into();
        let spec = picker.spec().unwrap();
        assert_eq!(spec.args, ["a b", "c&d", "--flag"]);
        assert_eq!(spec.cwd, cwd);
    }
}
