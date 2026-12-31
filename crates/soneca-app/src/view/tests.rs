use super::*;
use eframe::App;
use egui::{Modifiers, RawInput};
fn frame(
    app: &mut TerminalApp,
    ctx: &egui::Context,
    events: Vec<Event>,
    size: [f32; 2],
) -> egui::FullOutput {
    let mut raw = RawInput {
        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size.into())),
        events,
        ..Default::default()
    };
    app.raw_input_hook(ctx, &mut raw);
    let mut output = ctx.run_ui(raw, |ui| app.ui(ui, &mut eframe::Frame::_new_kittest()));
    output.textures_delta.clear();
    output
}
fn app() -> (TerminalApp, egui::Context) {
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let spec = SpawnSpec::new("", std::env::temp_dir());
    let mut app = TerminalApp::new(&cc, &spec, None, true);
    app.desk = Desk::default();
    app.store = None;
    (app, ctx)
}
fn shortcut(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers {
            ctrl: true,
            shift: true,
            ..Default::default()
        },
    }
}
#[test]
fn keyboard_focus_modals_and_splits() {
    let (mut app, ctx) = app();
    for (n, s) in [None, Some(true), Some(false)].into_iter().enumerate() {
        app.desk
            .insert(Pane::inert("Project".into(), format!("pane {n}")), s)
    }
    for light in [false, true] {
        app.palette = Palette::new(light);
        app.palette.apply(&ctx, true);
        for size in [[1140., 720.], [540., 360.]] {
            let out = frame(&mut app, &ctx, vec![], size);
            assert!(!out.shapes.is_empty());
        }
    }
    let size = [900., 600.];
    frame(&mut app, &ctx, vec![shortcut(Key::ArrowLeft)], size);
    assert_eq!(app.desk.active, 2);
    frame(
        &mut app,
        &ctx,
        vec![shortcut(Key::B), shortcut(Key::F)],
        size,
    );
    assert!(app.collapsed && app.search);
    frame(&mut app, &ctx, vec![shortcut(Key::W)], size);
    assert!(app.dialog.is_none());
    app.focus(2);
    frame(&mut app, &ctx, vec![Event::Paste("one\ntwo".into())], size);
    assert!(matches!(app.dialog, Some(Dialog::Paste(_))));
    frame(&mut app, &ctx, vec![shortcut(Key::W)], size);
    assert_eq!(app.desk.panes.len(), 3);
    assert!(matches!(app.dialog, Some(Dialog::Paste(_))));
}

#[cfg(windows)]
#[test]
fn independent_windows_shells_search_copy_and_restore() {
    let (mut app, ctx) = app();
    let dir = std::env::temp_dir().join(format!(
        "soneca-window-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    let store = LocalStore::at(&dir);
    let cmd = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(r"System32\cmd.exe");
    let spec = SpawnSpec::new(cmd, std::env::temp_dir()).args(["/D", "/Q"]);
    for split in [None, Some(true), Some(false)] {
        app.desk.insert(Pane::spawn(&ctx, &spec), split);
    }
    let size = [1080., 700.];
    frame(&mut app, &ctx, vec![], size);
    for id in 1..=3 {
        app.focus(id);
        frame(
            &mut app,
            &ctx,
            vec![
                Event::Paste(format!("echo SONECA_MARK_{id}")),
                Event::Text("\r".into()),
            ],
            size,
        );
    }
    let start = Instant::now();
    loop {
        let mut ready = true;
        for (id, pane) in &app.desk.panes {
            let snap = pane.session.as_ref().unwrap().snapshot();
            ready &= (0..snap.rows).any(|r| snap.row_text(r) == format!("SONECA_MARK_{id}"));
            assert!(!snap.text().contains(&format!("SONECA_MARK_{}", id % 3 + 1)));
        }
        if ready {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(30));
    }
    frame(&mut app, &ctx, vec![], size);
    app.desk
        .panes
        .get_mut(&3)
        .unwrap()
        .find("soneca_mark_3", true);
    let out = frame(&mut app, &ctx, vec![shortcut(Key::C)], size);
    assert!(
        out.platform_output
            .commands
            .iter()
            .any(|c| matches!(c,egui::OutputCommand::CopyText(s) if s=="SONECA_MARK_3"))
    );
    store.save_workspaces(&app.desk.snapshot()).unwrap();
    let inert = Desk::restore(store.load_workspaces().unwrap()).unwrap();
    assert_eq!(inert.snapshot(), app.desk.snapshot());
    assert!(inert.panes.values().all(|p| p.session.is_none()));
    app.desk.close();
    assert_eq!(app.desk.panes.len(), 2);
    drop(app);
    std::fs::remove_file(store.workspace_path()).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn pointer_rename_settings_and_close() {
    let (mut app, ctx) = app();
    let size = [960., 640.];
    app.desk
        .insert(Pane::inert("Soneca".into(), "Editor".into()), None);
    let click = |app: &mut TerminalApp, label: &str| {
        for _ in 0..3 {
            frame(app, &ctx, vec![], size);
        }
        let out = frame(app, &ctx, vec![], size);
        let pos = out
            .shapes
            .iter()
            .rev()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("controle não encontrado: {label}"));
        frame(app, &ctx, vec![Event::PointerMoved(pos)], size);
        for pressed in [true, false] {
            frame(
                app,
                &ctx,
                vec![Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: Modifiers::NONE,
                }],
                size,
            );
        }
    };
    click(&mut app, "Editar");
    let Some(Dialog::Edit(name, kind)) = &mut app.dialog else {
        panic!("editar")
    };
    *name = "Camada de dados".into();
    *kind = "Teste".into();
    click(&mut app, "Aplicar");
    assert!(app.dialog.is_none());
    assert_eq!(app.desk.current().unwrap().title, "Camada de dados");
    click(&mut app, "Aparência e atalhos");
    click(&mut app, "Tema claro");
    click(&mut app, "Mostrar mascote");
    click(&mut app, "Concluir");
    assert!(app.palette.light && !app.mascot);
    click(&mut app, "Dividir abaixo");
    click(&mut app, "Cancelar");
    assert_eq!(app.desk.panes.len(), 1);
    click(&mut app, "Fechar");
    click(&mut app, "Fechar sessão");
    assert!(app.desk.panes.is_empty());
}
