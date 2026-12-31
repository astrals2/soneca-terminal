//! The window: draws a core snapshot and forwards input to the session.

use std::time::Duration;

use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2, ViewportCommand, pos2, vec2,
};
use soneca_terminal_core::{
    Attrs, Cell, CellWidth, Color, CursorShape, Session, SessionOptions, SessionStatus, Snapshot,
    SpawnSpec, TerminalEvent, TerminalSize,
};

use crate::input;
use crate::selftest::SelfTest;

const BACKGROUND: Color32 = Color32::from_rgb(0x21, 0x1b, 0x21);
const PANEL: Color32 = Color32::from_rgb(0x33, 0x2b, 0x34);
const FOREGROUND: Color32 = Color32::from_rgb(0xf2, 0xe7, 0xd7);
const PEACH: Color32 = Color32::from_rgb(0xe3, 0xab, 0x92);
const FONT_SIZE: f32 = 14.0;

/// ANSI 0..=15, derived from the project theme.
const ANSI: [(u8, u8, u8); 16] = [
    (0x33, 0x2b, 0x34),
    (0xd9, 0x7b, 0x7b),
    (0xa6, 0xc7, 0x94),
    (0xe3, 0xc0, 0x8a),
    (0x8f, 0xa8, 0xd6),
    (0xc7, 0x9a, 0xc4),
    (0x8c, 0xc4, 0xbd),
    (0xd8, 0xce, 0xc0),
    (0x7a, 0x6c, 0x7c),
    (0xec, 0x98, 0x92),
    (0xbf, 0xdc, 0xae),
    (0xf0, 0xd5, 0xa4),
    (0xae, 0xc2, 0xea),
    (0xdc, 0xb6, 0xd9),
    (0xac, 0xdc, 0xd5),
    (0xf2, 0xe7, 0xd7),
];

fn indexed(index: u8) -> Color32 {
    let (r, g, b) = match index {
        0..=15 => ANSI[index as usize],
        16..=231 => {
            let level = |v: u8| if v == 0 { 0 } else { 55 + 40 * v };
            let i = index - 16;
            (level(i / 36), level(i / 6 % 6), level(i % 6))
        }
        232..=255 => {
            let v = 8 + 10 * (index - 232);
            (v, v, v)
        }
    };
    Color32::from_rgb(r, g, b)
}

fn resolve(color: Color) -> Color32 {
    match color {
        Color::Foreground => FOREGROUND,
        Color::Background => BACKGROUND,
        Color::Indexed(i) => indexed(i),
        Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
    }
}

/// Foreground and background after bold, dim, inverse and hidden.
fn colors(cell: &Cell) -> (Color32, Color32) {
    let fg = match cell.fg {
        Color::Indexed(i @ 0..=7) if cell.attrs.contains(Attrs::BOLD) => indexed(i + 8),
        other => resolve(other),
    };
    let mut fg = fg;
    let mut bg = resolve(cell.bg);
    if cell.attrs.contains(Attrs::DIM) {
        fg = fg.gamma_multiply(0.66);
    }
    if cell.attrs.contains(Attrs::INVERSE) {
        std::mem::swap(&mut fg, &mut bg);
    }
    if cell.attrs.contains(Attrs::HIDDEN) {
        fg = bg;
    }
    (fg, bg)
}

pub struct TerminalApp {
    session: Result<Session, String>,
    size: TerminalSize,
    scroll_remainder: f32,
    test: Option<SelfTest>,
}

impl TerminalApp {
    pub fn new(cc: &eframe::CreationContext<'_>, spec: &SpawnSpec, test: Option<SelfTest>) -> Self {
        let context = cc.egui_ctx.clone();
        let size = TerminalSize::default();
        let options = SessionOptions {
            size,
            ..SessionOptions::default()
        };
        // The only source of repaints while the user is idle.
        let session = Session::spawn(spec, options, move || context.request_repaint())
            .map_err(|e| e.to_string());
        Self {
            session,
            size,
            scroll_remainder: 0.0,
            test,
        }
    }

    fn handle_input(&mut self, ui: &egui::Ui, cell: Vec2) {
        let Ok(session) = &self.session else { return };
        let (events, wheel) = ui.input(|i| (i.events.clone(), i.smooth_scroll_delta().y));
        let modes = session.snapshot().modes;
        for event in &events {
            if let egui::Event::Key {
                key: key @ (egui::Key::PageUp | egui::Key::PageDown),
                pressed: true,
                modifiers,
                ..
            } = event
                && modifiers.shift
            {
                let page = i32::from(self.size.rows);
                session.scroll(if *key == egui::Key::PageUp {
                    page
                } else {
                    -page
                });
                continue;
            }
            if let Some(bytes) = input::encode(event, modes) {
                session.scroll_to_bottom();
                // A closed session or a stuck program drops the keystroke; the
                // status bar already says why.
                let _ = session.write(&bytes);
            }
        }
        self.scroll_remainder += wheel / cell.y;
        let lines = self.scroll_remainder.trunc();
        if lines != 0.0 {
            self.scroll_remainder -= lines;
            session.scroll(lines as i32);
        }
    }

    fn handle_events(&self, context: &egui::Context) {
        let Ok(session) = &self.session else { return };
        for event in session.take_events() {
            match event {
                TerminalEvent::Title(title) => {
                    let title: String = title.chars().filter(|c| !c.is_control()).collect();
                    context.send_viewport_cmd(ViewportCommand::Title(format!("{title} - Soneca")));
                }
                TerminalEvent::ResetTitle => {
                    context.send_viewport_cmd(ViewportCommand::Title("Soneca Terminal".into()));
                }
                // Clipboard requests need a consent UI, which the spike does
                // not have, so they are dropped.
                TerminalEvent::ClipboardStore { .. } | TerminalEvent::Bell => {}
            }
        }
    }
}

fn draw(painter: &egui::Painter, snapshot: &Snapshot, origin: Pos2, cell: Vec2, font: &FontId) {
    for row in 0..snapshot.rows {
        for (col, item) in snapshot.row(row).iter().enumerate() {
            let at = origin + vec2(col as f32 * cell.x, row as f32 * cell.y);
            let width = if item.width == CellWidth::Wide {
                2.0
            } else {
                1.0
            };
            let area = Rect::from_min_size(at, vec2(cell.x * width, cell.y));
            let (mut fg, bg) = colors(item);
            if bg != BACKGROUND && item.width != CellWidth::Spacer {
                painter.rect_filled(area, 0.0, bg);
            }
            if let Some(cursor) = snapshot.cursor
                && (cursor.row, cursor.col) == (row, col)
            {
                match cursor.shape {
                    CursorShape::Block => {
                        painter.rect_filled(area, 0.0, PEACH);
                        fg = BACKGROUND;
                    }
                    CursorShape::Beam => {
                        let beam = Rect::from_min_size(at, vec2(2.0, cell.y));
                        painter.rect_filled(beam, 0.0, PEACH);
                    }
                    CursorShape::Underline => {
                        painter.hline(area.x_range(), area.bottom() - 1.0, Stroke::new(2.0, PEACH));
                    }
                    CursorShape::HollowBlock => {
                        painter.rect_stroke(
                            area,
                            0.0,
                            Stroke::new(1.0, PEACH),
                            egui::StrokeKind::Inside,
                        );
                    }
                }
            }
            if item.width == CellWidth::Spacer {
                continue;
            }
            if item.c != ' ' {
                let mut text = String::from(item.c);
                text.extend(item.zerowidth.as_deref());
                painter.text(at, Align2::LEFT_TOP, text, font.clone(), fg);
            }
            if item.attrs.contains(Attrs::UNDERLINE) || item.link.is_some() {
                painter.hline(area.x_range(), area.bottom() - 1.0, Stroke::new(1.0, fg));
            }
            if item.attrs.contains(Attrs::STRIKEOUT) {
                painter.hline(area.x_range(), area.center().y, Stroke::new(1.0, fg));
            }
        }
    }
}

impl eframe::App for TerminalApp {
    fn raw_input_hook(&mut self, _context: &egui::Context, raw_input: &mut egui::RawInput) {
        if let Some(test) = &mut self.test {
            raw_input.events.append(&mut test.input);
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        BACKGROUND.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let context = ui.ctx().clone();
        let area = ui.available_rect_before_wrap();
        ui.allocate_rect(area, Sense::hover());
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, BACKGROUND);

        let font = FontId::monospace(FONT_SIZE);
        let cell = context.fonts_mut(|f| vec2(f.glyph_width(&font, 'M'), f.row_height(&font)));
        let inner = area.shrink(6.0);

        let size = TerminalSize {
            cols: (inner.width() / cell.x).floor().clamp(2.0, 1000.0) as u16,
            rows: (inner.height() / cell.y).floor().clamp(1.0, 1000.0) as u16,
        };
        if size != self.size
            && let Ok(session) = &self.session
        {
            self.size = size;
            if let Err(error) = session.resize(size) {
                eprintln!("soneca-app: {error}");
            }
        }

        self.handle_input(ui, cell);
        self.handle_events(&context);

        let status = match &self.session {
            Ok(session) => {
                let snapshot = session.snapshot();
                draw(&painter, &snapshot, inner.min, cell, &font);
                if let Some(delay) = snapshot.repaint_after {
                    context.request_repaint_after(delay.max(Duration::from_millis(1)));
                }
                match session.status() {
                    SessionStatus::Running => None,
                    SessionStatus::Exited { code: Some(code) } => {
                        Some(format!("processo encerrado (código {code})"))
                    }
                    SessionStatus::Exited { code: None } => Some("processo encerrado".into()),
                }
            }
            Err(error) => Some(error.clone()),
        };
        if let Some(status) = status {
            let bar = Rect::from_min_max(pos2(area.left(), area.bottom() - 24.0), area.max);
            painter.rect_filled(bar, 0.0, PANEL);
            painter.text(bar.center(), Align2::CENTER_CENTER, status, font, PEACH);
        }

        if let Some(test) = &mut self.test {
            test.step(&context, self.session.as_ref().ok());
        }
    }
}
