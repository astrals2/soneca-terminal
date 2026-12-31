//! Native project switcher, terminal splits and local, inert workspace restore.
mod launch;
mod layout;
mod pane;
#[cfg(feature="productivity")]
#[rustfmt::skip]
mod productivity;
#[cfg(feature = "productivity")]
use productivity::Productivity;
#[cfg(test)]
mod tests;

use crate::selftest::SelfTest;
use eframe::egui::{self, Color32, Event, Key, Rect, RichText, Stroke, pos2, vec2};
use launch::{Picker, Target};
use layout::{Desk, Tree};
use pane::Pane;
use soneca_local::LocalStore;
use soneca_terminal_core::{Session, SessionStatus, SpawnSpec, TerminalEvent};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
struct Palette {
    light: bool,
    bg: Color32,
    panel: Color32,
    text: Color32,
    muted: Color32,
    accent: Color32,
    ok: Color32,
    error: Color32,
    selected: Color32,
    line: Color32,
}
fn rgb(n: u32) -> Color32 {
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}
impl Palette {
    fn new(light: bool) -> Self {
        let [bg, panel, text, muted, accent, ok, error, selected, line] = if light {
            [
                0xfbf6ee, 0xf1e7de, 0x312835, 0x635364, 0x853c25, 0x375928, 0x91283c, 0xead5c7,
                0x866e78,
            ]
        } else {
            [
                0x211b21, 0x332b34, 0xf2e7d7, 0xcebec9, 0xe3ab92, 0xa6c794, 0xffaaa6, 0x4a3843,
                0xa38c9c,
            ]
        }
        .map(rgb);
        Self {
            light,
            bg,
            panel,
            text,
            muted,
            accent,
            ok,
            error,
            selected,
            line,
        }
    }
    fn apply(self, ctx: &egui::Context, still: bool) {
        ctx.set_theme(if self.light {
            egui::Theme::Light
        } else {
            egui::Theme::Dark
        });
        let mut v = if self.light {
            egui::Visuals::light()
        } else {
            egui::Visuals::dark()
        };
        v.panel_fill = self.panel;
        v.window_fill = self.panel;
        v.extreme_bg_color = self.bg;
        v.override_text_color = Some(self.text);
        v.selection.bg_fill = self.selected;
        v.selection.stroke = Stroke::new(1., self.accent);
        v.error_fg_color = self.error;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1., self.line);
        v.widgets.inactive.fg_stroke = Stroke::new(1., self.text);
        v.widgets.inactive.weak_bg_fill = self.selected;
        v.widgets.hovered.bg_stroke = Stroke::new(1., self.accent);
        v.widgets.hovered.weak_bg_fill = self.selected;
        ctx.set_visuals(v);
        ctx.global_style_mut(|s| {
            s.animation_time = if still { 0. } else { 0.1 };
            s.spacing.interact_size.y = 27.;
            s.spacing.item_spacing = vec2(6., 5.);
            s.spacing.button_padding = vec2(7., 4.);
        });
    }
}
fn project(path: &Path) -> &str {
    path.file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_else(|| path.to_str().unwrap_or("Projeto"))
}
enum Dialog {
    Launch(Picker),
    Edit(String, String),
    Close,
    Paste(String),
    Settings,
}

pub struct TerminalApp {
    desk: Desk,
    base: PathBuf,
    store: Option<LocalStore>,
    test: Option<SelfTest>,
    palette: Palette,
    zoom: f32,
    collapsed: bool,
    still: bool,
    mascot: bool,
    atlas: egui::TextureHandle,
    dialog: Option<Dialog>,
    #[cfg(feature = "productivity")]
    productivity: Productivity,
    tools: bool,
    search: bool,
    query: String,
    focus_find: bool,
    keyboard: bool,
    message: String,
    events: Vec<Event>,
}
impl TerminalApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        spec: &SpawnSpec,
        test: Option<SelfTest>,
        explicit: bool,
    ) -> Self {
        let ctx = &cc.egui_ctx;
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let palette = Palette::new(false);
        palette.apply(ctx, true);
        let image = eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/mascot.png"))
            .expect("bundled mascot");
        let atlas = ctx.load_texture(
            "mascot",
            egui::ColorImage::from_rgba_unmultiplied([160, 32], &image.rgba),
            egui::TextureOptions::NEAREST,
        );
        let mut message = String::new();
        let store = if test.is_some() {
            None
        } else {
            LocalStore::for_user().ok()
        };
        let mut desk = Desk::default();
        if !explicit && let Some(s) = &store {
            match s.load_workspaces().ok().and_then(Desk::restore) {
                Some(restored) => desk = restored,
                None => message = "Layout inválido. O arquivo foi preservado.".into(),
            }
        }
        if explicit {
            desk.insert(Pane::spawn(ctx, spec), None)
        }
        Self {
            desk,
            base: spec.cwd.clone(),
            store,
            test,
            palette,
            zoom: 15.,
            collapsed: false,
            still: true,
            mascot: true,
            atlas,
            dialog: None,
            #[cfg(feature = "productivity")]
            productivity: Productivity::default(),
            tools: false,
            search: false,
            query: String::new(),
            focus_find: false,
            keyboard: true,
            message,
            events: vec![],
        }
    }
    fn focus(&mut self, id: u64) {
        if self.desk.panes.contains_key(&id) {
            self.desk.active = id;
            self.keyboard = true;
            self.search = false;
            self.query.clear();
        }
    }
    fn launch(&mut self, target: Target) {
        let target = if self.desk.current().is_none() {
            Target::New
        } else {
            target
        };
        if !matches!(target, Target::Restart) && self.desk.panes.len() >= 128 {
            self.message = "Limite de 128 sessões.".into();
            return;
        }
        let cwd = self
            .desk
            .current()
            .map_or(self.base.as_path(), |p| p.cwd.as_path());
        self.dialog = Some(Dialog::Launch(Picker::new(target, cwd)));
    }
    fn edit(&mut self) {
        if let Some(p) = self.desk.current() {
            self.dialog = Some(Dialog::Edit(p.title.clone(), p.kind.clone()));
        }
    }
    fn save(&mut self) {
        self.message = match self
            .store
            .as_ref()
            .map(|s| s.save_workspaces(&self.desk.snapshot()))
        {
            Some(Ok(())) => "Layout salvo · os processos serão iniciados manualmente.".into(),
            _ => "Não foi possível salvar o layout.".into(),
        };
    }
    fn find(&mut self) {
        self.search = true;
        self.focus_find = true;
    }
    fn handle(&mut self, ctx: &egui::Context) {
        for event in std::mem::take(&mut self.events) {
            if self.dialog.is_some() || self.tools || self.search {
                break;
            }
            let id = self.desk.active;
            if let Event::Key {
                key,
                pressed: true,
                modifiers: m,
                ..
            } = event
            {
                if m.ctrl
                    && !m.alt
                    && m.shift
                    && !matches!(key, Key::Plus | Key::Equals | Key::Minus)
                {
                    match key {
                        Key::T => self.launch(Target::New),
                        Key::D | Key::E => self.launch(Target::Split(key == Key::D)),
                        Key::W => {
                            if id != 0 {
                                self.dialog = Some(Dialog::Close)
                            }
                        }
                        Key::B => self.collapsed = !self.collapsed,
                        Key::S => self.save(),
                        Key::F => self.find(),
                        Key::L => {
                            self.keyboard = false;
                            break;
                        }
                        #[cfg(feature = "productivity")]
                        Key::P => self.tools = true,
                        Key::C => {
                            if let Some(p) = self.desk.current() {
                                p.copy(ctx)
                            }
                        }
                        Key::V => ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste),
                        Key::ArrowDown | Key::ArrowRight | Key::ArrowLeft | Key::ArrowUp => {
                            let keys: Vec<_> = self.desk.panes.keys().copied().collect();
                            if let Some(i) = keys.iter().position(|n| *n == id) {
                                let step = if matches!(key, Key::ArrowDown | Key::ArrowRight) {
                                    1
                                } else {
                                    keys.len() - 1
                                };
                                self.focus(keys[(i + step) % keys.len()]);
                            }
                        }
                        _ => {
                            if let Ok(n) = key.name().parse::<usize>()
                                && let Some(&id) = self.desk.panes.keys().nth(n.wrapping_sub(1))
                            {
                                self.focus(id)
                            }
                        }
                    }
                    continue;
                }
                if m.ctrl && !m.alt {
                    match key {
                        Key::Plus | Key::Equals => {
                            self.zoom = (self.zoom + 1.).min(32.);
                            continue;
                        }
                        Key::Minus => {
                            self.zoom = (self.zoom - 1.).max(10.);
                            continue;
                        }
                        Key::Num0 => {
                            self.zoom = 15.;
                            continue;
                        }
                        _ => {}
                    }
                }
                if key == Key::F2 {
                    self.edit();
                    continue;
                }
            }
            let Some(p) = self.desk.panes.get_mut(&id) else {
                continue;
            };

            if let Event::Paste(text) = &event {
                if text.len() > 1024 * 1024 {
                    self.message = "Colagem acima de 1 MiB.".into();
                    break;
                }
                if text.chars().any(char::is_control) {
                    self.dialog = Some(Dialog::Paste(text.clone()));
                    break;
                }
            }
            p.send(&event)
        }
    }
    fn sidebar(&mut self, ui: &mut egui::Ui, rail: bool) {
        let p = self.palette;
        let panel = if rail {
            egui::Panel::left("rail").exact_size(54.).resizable(false)
        } else {
            egui::Panel::left("projects")
                .resizable(true)
                .default_size(224.)
                .size_range(186.0..=340.)
        };
        panel
            .frame(egui::Frame::NONE.fill(p.panel).inner_margin(9))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if !rail {
                        if self.mascot {
                            let n = self.desk.current().map_or(0, |s| s.pose(self.still)) as f32;
                            if n == 1. && ui.input(|i| i.focused) {
                                ui.ctx().request_repaint_after(Duration::from_millis(610))
                            }
                            let (_, r) = ui.allocate_space(vec2(32., 32.));
                            ui.painter().image(
                                self.atlas.id(),
                                r,
                                Rect::from_min_max(pos2(n / 5., 0.), pos2((n + 1.) / 5., 1.)),
                                Color32::WHITE,
                            );
                        }
                        ui.label(RichText::new("Soneca").size(21.).strong().color(p.text));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button(if rail { "»" } else { "«" })
                            .on_hover_text("Projetos · Ctrl+Shift+B")
                            .clicked()
                        {
                            self.collapsed = !self.collapsed;
                        }
                    });
                });
                ui.add_space(8.);
                if ui
                    .add_sized(
                        [ui.available_width(), 32.],
                        egui::Button::new(
                            RichText::new(if rail { "+" } else { "+   Nova sessão" })
                                .color(p.bg)
                                .strong(),
                        )
                        .fill(p.accent),
                    )
                    .on_hover_text("Ctrl+Shift+T")
                    .clicked()
                {
                    self.launch(Target::New)
                }
                ui.add_space(8.);
                let mut activate = None;
                let mut groups: std::collections::BTreeMap<&Path, Vec<u64>> = Default::default();
                for (&id, pane) in &self.desk.panes {
                    groups.entry(&pane.cwd).or_default().push(id)
                }
                let h = (ui.available_height()
                    - if cfg!(feature = "productivity") {
                        113.
                    } else {
                        81.
                    })
                .max(60.);
                ui.allocate_ui(vec2(ui.available_width(), h), |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for (dir, ids) in groups {
                                if !rail {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(project(dir)).color(p.muted).strong(),
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(dir.display().to_string());
                                }
                                for id in ids {
                                    let pane = &self.desk.panes[&id];
                                    let active = id == self.desk.active;
                                    let status = pane.status();
                                    let tag = match pane.kind.as_str() {
                                        "PowerShell" | "PowerShell 7" => "PS",
                                        "Claude Code" => "CC",
                                        "Codex" => "CX",
                                        "CMD" => ">_",
                                        "Layout" => "--",
                                        other => other.get(..2).unwrap_or(">_"),
                                    };
                                    let label = if rail {
                                        tag.to_owned()
                                    } else {
                                        format!("{tag}    {}", pane.title)
                                    };
                                    let tone = match pane.pose(false) {
                                        2 => p.ok,
                                        3 => p.error,
                                        4 => p.accent,
                                        _ if status == "Ativa" => p.ok,
                                        _ => p.muted,
                                    };
                                    let mut btn =
                                        egui::Button::new(RichText::new(label).color(if active {
                                            p.accent
                                        } else {
                                            p.text
                                        }))
                                        .truncate()
                                        .fill(
                                            if active {
                                                p.selected
                                            } else {
                                                Color32::TRANSPARENT
                                            },
                                        );
                                    if !rail {
                                        btn = btn.right_text(
                                            RichText::new(&status).size(12.).color(tone),
                                        );
                                    }
                                    if !self.keyboard && active {
                                        btn = btn.stroke(Stroke::new(1., p.line))
                                    }
                                    let r = ui
                                        .add_sized([ui.available_width(), 31.], btn)
                                        .on_hover_text(format!(
                                            "{} · {} · {}\n{}",
                                            pane.title,
                                            pane.kind,
                                            status,
                                            dir.display()
                                        ));
                                    if active {
                                        ui.painter().vline(
                                            r.rect.left(),
                                            r.rect.y_range(),
                                            Stroke::new(3., p.accent),
                                        );
                                    }
                                    if r.clicked() {
                                        activate = Some(id)
                                    }
                                }
                                ui.add_space(8.);
                            }
                        });
                });
                if let Some(id) = activate {
                    self.focus(id)
                }
                ui.separator();
                #[cfg(feature = "productivity")]
                if ui
                    .button(if rail { "H" } else { "Histórico e receitas" })
                    .on_hover_text("Histórico e receitas · Ctrl+Shift+P")
                    .clicked()
                {
                    self.tools = true;
                }
                if ui
                    .button(if rail { "S" } else { "Salvar layout" })
                    .on_hover_text("Salvar layout · Ctrl+Shift+S")
                    .clicked()
                {
                    self.save()
                }
                if ui
                    .button(if rail { "Aa" } else { "Aparência e atalhos" })
                    .on_hover_text("Aparência e atalhos")
                    .clicked()
                {
                    self.dialog = Some(Dialog::Settings)
                }
            });
    }
    fn dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let response = egui::Modal::new(egui::Id::unique("dialog")).show(ctx, |ui| {
            ui.set_width(400f32.min(ctx.content_rect().width() - 48.));
            egui::ScrollArea::vertical()
                .max_height(ctx.content_rect().height() - 86.)
                .show(ui, |ui| {
                    self.dialog_body(ui, &mut dialog);
                });
            if ui
                .button(if matches!(dialog, Dialog::Settings) {
                    "Concluir"
                } else {
                    "Cancelar"
                })
                .clicked()
            {
                ui.close()
            }
        });
        if !response.should_close() {
            self.dialog = Some(dialog)
        } else {
            self.keyboard = true;
            ctx.request_repaint();
        }
    }
    fn dialog_body(&mut self, ui: &mut egui::Ui, dialog: &mut Dialog) {
        match dialog {
            Dialog::Launch(picker) => {
                if let Some(spec) = picker.show(ui) {
                    let mut pane = Pane::spawn(ui.ctx(), &spec);
                    match picker.target {
                        Target::New => self.desk.insert(pane, None),
                        Target::Split(v) => self.desk.insert(pane, Some(v)),
                        Target::Restart => {
                            if let Some(old) = self.desk.panes.get_mut(&self.desk.active) {
                                pane.title.clone_from(&old.title);
                                *old = pane;
                            }
                        }
                    }
                    self.focus(self.desk.active);
                    ui.close();
                }
            }
            Dialog::Edit(title, kind) => {
                ui.heading("Editar sessão");
                ui.label("Nome");
                ui.add(egui::TextEdit::singleline(title).char_limit(90));
                ui.label("Tipo manual · apenas para identificação");
                ui.add(egui::TextEdit::singleline(kind).char_limit(32));
                if ui
                    .add_enabled(
                        !title.trim().is_empty() && !kind.trim().is_empty(),
                        egui::Button::new("Aplicar"),
                    )
                    .clicked()
                {
                    if let Some(pane) = self.desk.panes.get_mut(&self.desk.active) {
                        pane.title = title.trim().into();
                        pane.kind = kind.trim().into()
                    }
                    ui.close();
                }
            }
            Dialog::Close => {
                if let Some(pane) = self.desk.current() {
                    ui.heading(format!("Fechar {}?", pane.title));
                    if pane
                        .session
                        .as_ref()
                        .is_some_and(|s| s.status() == SessionStatus::Running)
                    {
                        ui.label("O processo ativo será encerrado.");
                    }
                }
                if ui.button("Fechar sessão").clicked() {
                    self.desk.close();
                    ui.close()
                }
            }
            Dialog::Paste(text) => {
                ui.heading("Revisar colagem");
                ui.label(
                    "Quebras de linha podem executar comandos. Controles extras serão removidos.",
                );
                text.retain(|c| !c.is_control() || matches!(c, '\r' | '\n' | '\t'));
                ui.add(
                    egui::TextEdit::multiline(text)
                        .desired_width(f32::INFINITY)
                        .desired_rows(5)
                        .font(egui::TextStyle::Monospace),
                );
                if ui.button("Colar na sessão").clicked() {
                    text.retain(|c| !c.is_control() || matches!(c, '\r' | '\n' | '\t'));
                    if let Some(p) = self.desk.panes.get_mut(&self.desk.active) {
                        p.send(&Event::Paste(std::mem::take(text)))
                    }
                    ui.close()
                }
            }
            Dialog::Settings => {
                ui.heading("Aparência");
                let mut light = self.palette.light;
                let change = ui.checkbox(&mut light, "Tema claro").changed();
                ui.checkbox(&mut self.mascot, "Mostrar mascote");
                if ui.checkbox(&mut self.still, "Reduzir movimento").changed() || change {
                    self.palette = Palette::new(light);
                    self.palette.apply(ui.ctx(), self.still);
                }
                ui.add(
                    egui::Slider::new(&mut self.zoom, 10.0..=32.0)
                        .text("Fonte")
                        .integer(),
                );
                ui.separator();
                ui.label("Ctrl + Shift +");
                ui.monospace("T  Nova sessão     W  Fechar\nD  À direita       E  Abaixo\nB  Barra lateral   S  Salvar layout\nC  Copiar          V  Colar\nF  Localizar       L  Foco na interface\nTab  Navegar   Esc  Voltar\nSetas  Alternar sessões");
                ui.label("F2 edita a sessão. Ctrl + / − ajusta a fonte. Ctrl + 0 restaura.");
            }
        }
    }
    fn workspace(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let ctx = ui.ctx().clone();
        if self.desk.panes.is_empty() {
            self.search = false;
            self.query.clear();
            ui.vertical_centered(|ui| {
                ui.add_space((ui.available_height() * 0.31).max(16.));
                if self.mascot {
                    let (_, r) = ui.allocate_space(vec2(64., 64.));
                    ui.painter().image(
                        self.atlas.id(),
                        r,
                        Rect::from_min_max(pos2(0., 0.), pos2(0.2, 1.)),
                        Color32::WHITE,
                    );
                }
                ui.heading("Soneca Terminal");
                ui.label("Escolha um shell ou agente para começar.");
                ui.add_space(10.);
                if ui.button("Abrir sessão    Ctrl+Shift+T").clicked() {
                    self.launch(Target::New)
                }
                if !self.message.is_empty() {
                    ui.label(&self.message);
                }
            });
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .button("Dividir à direita")
                .on_hover_text("Ctrl+Shift+D")
                .clicked()
            {
                self.launch(Target::Split(true))
            }
            if ui
                .button("Dividir abaixo")
                .on_hover_text("Ctrl+Shift+E")
                .clicked()
            {
                self.launch(Target::Split(false))
            }
            if ui.button("Buscar").on_hover_text("Ctrl+Shift+F").clicked() {
                self.find()
            }
            if ui.button("Editar").on_hover_text("F2").clicked() {
                self.edit()
            }
            if ui.button("Fechar").on_hover_text("Ctrl+Shift+W").clicked()
                && self.desk.current().is_some()
            {
                self.dialog = Some(Dialog::Close);
            }
        });
        if self.search {
            ui.horizontal_wrapped(|ui| {
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .desired_width(160.)
                        .hint_text("Texto na saída")
                        .char_limit(128),
                );
                if self.focus_find {
                    r.request_focus();
                    self.focus_find = false;
                }
                for (s, up) in [("Anterior", true), ("Próxima", false)] {
                    if ui.button(s).clicked()
                        && let Some(current) = self.desk.panes.get_mut(&self.desk.active)
                    {
                        current.find(&self.query, up);
                    }
                }
                if ui.button("×").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    self.focus(self.desk.active);
                }
            });
        }
        if !self.message.is_empty() {
            ui.horizontal_wrapped(|ui| {
                if ui.button("×").clicked() {
                    self.message.clear()
                }
                ui.label(&self.message);
            });
        }
        let active = self.desk.active;
        let mut areas = vec![];
        let available = ui.available_rect_before_wrap();
        if let Some(tree) = self.desk.tabs.iter_mut().find(|t| t.contains(active)) {
            if fits(tree, available) {
                divide(tree, ui, available, p, &mut areas)
            } else {
                areas.push((active, available));
            }
        }
        let mut next = None;
        let mut start = None;
        for (id, rect) in areas {
            let pane = self.desk.panes.get_mut(&id).unwrap();
            let selected = id == active;
            let mut child = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(rect));
            child.set_clip_rect(rect.intersect(ui.clip_rect()));
            let painter = child.painter().clone();
            painter.rect_filled(rect, 0., p.bg);
            let bar = Rect::from_min_size(rect.min, vec2(rect.width(), 30.));
            let title = format!("{}   /   {}", project(&pane.cwd), pane.title);
            let caption = egui::Button::new(RichText::new(title).color(if selected {
                p.accent
            } else {
                p.muted
            }))
            .fill(if selected { p.selected } else { p.panel })
            .truncate();
            if child
                .put(bar, caption)
                .on_hover_text(format!(
                    "{} · {}\n{}",
                    pane.kind,
                    pane.status(),
                    pane.cwd.display()
                ))
                .clicked()
            {
                next = Some(id)
            }
            if selected {
                painter.hline(bar.x_range(), bar.bottom(), Stroke::new(2., p.accent));
            }
            if let Some(e) = &pane.error {
                child.colored_label(p.error, e);
            }
            let running = pane
                .session
                .as_ref()
                .is_some_and(|s| s.status() == SessionStatus::Running);
            if !running {
                child.horizontal_wrapped(|ui| {
                    ui.label(pane.status());
                    if ui.button("Iniciar sessão").clicked() {
                        start = Some(id);
                    }
                });
            }
            if pane.session.is_some() {
                let grid = child.available_rect_before_wrap();
                if grid.is_positive() {
                    let style = pane::Grid {
                        palette: p,
                        zoom: self.zoom,
                        active: selected
                            && self.keyboard
                            && !self.search
                            && self.dialog.is_none()
                            && !self.tools,
                        query: if selected { &self.query } else { "" },
                    };
                    let r = pane.grid(&mut child, grid, style);
                    if r.clicked() || r.drag_started() {
                        next = Some(id)
                    }
                }
            }
        }
        if let Some(id) = next {
            self.focus(id);
            ctx.request_repaint()
        }
        if let Some(id) = start {
            self.focus(id);
            self.launch(Target::Restart)
        }
    }
}
fn fits(tree: &Tree, r: Rect) -> bool {
    match tree {
        Tree::Leaf(_) => r.width() >= 166. && r.height() >= 112.,
        Tree::Fork(v, n, pair) => {
            let [a, b, _] = split_rect(r, *v, *n);
            fits(&pair[0], a) && fits(&pair[1], b)
        }
    }
}
fn split_rect(r: Rect, v: bool, n: u8) -> [Rect; 3] {
    let mut a = r;
    let mut b = r;
    if v {
        let x = (r.left() + r.width() * n as f32 / 100.).round();
        a.max.x = x - 3.;
        b.min.x = x + 3.;
        [a, b, Rect::from_min_max(a.right_top(), b.left_bottom())]
    } else {
        let y = (r.top() + r.height() * n as f32 / 100.).round();
        a.max.y = y - 3.;
        b.min.y = y + 3.;
        [a, b, Rect::from_min_max(a.left_bottom(), b.right_top())]
    }
}
fn divide(t: &mut Tree, ui: &mut egui::Ui, r: Rect, p: Palette, areas: &mut Vec<(u64, Rect)>) {
    match t {
        Tree::Leaf(id) => areas.push((*id, r)),
        Tree::Fork(v, n, pair) => {
            let [a, b, line] = split_rect(r, *v, *n);
            let hit = ui
                .allocate_rect(line, egui::Sense::drag())
                .on_hover_cursor(if *v {
                    egui::CursorIcon::ResizeHorizontal
                } else {
                    egui::CursorIcon::ResizeVertical
                });
            ui.painter()
                .rect_filled(line, 0., if hit.hovered() { p.accent } else { p.panel });
            if hit.dragged()
                && let Some(pt) = hit.interact_pointer_pos()
            {
                let rel = if *v {
                    (pt.x - r.left()) / r.width()
                } else {
                    (pt.y - r.top()) / r.height()
                };
                let ratio = (rel * 100.).clamp(15., 85.) as u8;
                let [x, y, _] = split_rect(r, *v, ratio);
                if fits(&pair[0], x) && fits(&pair[1], y) {
                    *n = ratio;
                }
            }
            divide(&mut pair[0], ui, a, p, areas);
            divide(&mut pair[1], ui, b, p, areas);
        }
    }
}
impl eframe::App for TerminalApp {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        if let Some(test) = &mut self.test {
            raw.events.append(&mut test.input)
        }
        if self.dialog.is_some() || self.tools || self.search {
            return;
        }
        if !self.keyboard {
            if raw.events.iter().any(|e| {
                matches!(
                    e,
                    Event::Key {
                        key: Key::Escape,
                        pressed: true,
                        ..
                    }
                )
            }) {
                self.keyboard = true
            }
            return;
        }
        // Keep terminal keys, particularly Tab, away from desktop focus traversal.
        raw.events.retain(|e| {
            if matches!(
                e,
                Event::Text(_)
                    | Event::Ime(_)
                    | Event::Copy
                    | Event::Paste(_)
                    | Event::Cut
                    | Event::Key { .. }
            ) {
                self.events.push(e.clone());
                false
            } else {
                true
            }
        })
    }
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        self.palette.bg.to_normalized_gamma_f32()
    }
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        for pane in self.desk.panes.values_mut() {
            if let Some(s) = &pane.session {
                // Ignore OSC requests and titles, including those from background tabs.
                pane.bell |= s
                    .take_events()
                    .iter()
                    .any(|e| matches!(e, TerminalEvent::Bell));
            }
        }
        self.handle(&ctx);
        let rail = self.collapsed;
        ui.scope(|ui| {
            if self.dialog.is_some() || self.tools {
                ui.disable()
            }
            self.sidebar(ui, rail);
            egui::CentralPanel::no_frame()
                .frame(egui::Frame::NONE.fill(self.palette.bg).inner_margin(6))
                .show(ui, |ui| self.workspace(ui));
        });
        #[cfg(feature = "productivity")]
        if self.tools {
            self.productivity.show(
                &ctx,
                &mut self.tools,
                self.desk
                    .current()
                    .filter(|p| p.session.is_some())
                    .map(|p| p.cwd.as_path()),
            );
            if !self.tools {
                self.keyboard = true;
            }
        }
        self.dialog(&ctx);
        if let Some(test) = &mut self.test {
            test.step(&ctx, self.desk.current().and_then(|p| p.session.as_ref()));
        }
    }
}
