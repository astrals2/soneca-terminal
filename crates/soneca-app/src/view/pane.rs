use super::*;
use egui::{Align2, FontId, Pos2, Rect, Sense, Stroke, Vec2, vec2};
use soneca_terminal_core::{Attrs, Cell, CellWidth, Color, CursorShape, Snapshot, TerminalSize};

pub(super) struct Pane {
    pub title: String,
    pub cwd: PathBuf,
    pub kind: String,
    pub session: Option<Session>,
    pub started: Option<Instant>,
    pub bell: bool,
    pub selection: Option<(usize, usize)>,
    size: TerminalSize,
    scroll: f32,
    pub error: Option<String>,
}

impl Pane {
    pub fn inert(cwd: PathBuf, title: String) -> Self {
        Self {
            cwd,
            title,
            kind: "Layout".into(),
            session: None,
            started: None,
            bell: false,
            selection: None,
            size: TerminalSize::default(),
            scroll: 0.,
            error: None,
        }
    }
    pub fn spawn(ctx: &egui::Context, spec: &SpawnSpec) -> Self {
        let context = ctx.clone();
        let kind = launch::label(Path::new(&spec.program));
        let mut pane = Self::inert(spec.cwd.clone(), kind.clone());
        pane.kind = kind;
        match Session::spawn(spec, Default::default(), move || context.request_repaint()) {
            Ok(s) => {
                pane.session = Some(s);
                pane.started = Some(Instant::now())
            }
            Err(e) => pane.error = Some(e.to_string()),
        }
        pane
    }
    pub fn status(&self) -> String {
        match self.session.as_ref().map(Session::status) {
            None if self.error.is_some() => "Falha".into(),
            None => "Parada".into(),
            Some(SessionStatus::Running) if self.bell => "Aviso".into(),
            Some(SessionStatus::Running) => "Ativa".into(),
            Some(SessionStatus::Exited { code: Some(n) }) => format!("Saiu · {n}"),
            Some(SessionStatus::Exited { code: None }) => "Encerrada".into(),
        }
    }
    pub fn pose(&self, still: bool) -> usize {
        match self.session.as_ref().map(Session::status) {
            Some(SessionStatus::Running) if self.bell => 4,
            Some(SessionStatus::Running)
                if !still
                    && self
                        .started
                        .is_some_and(|t| t.elapsed() < Duration::from_millis(600)) =>
            {
                1
            }
            Some(SessionStatus::Exited { code: Some(0) }) => 2,
            Some(SessionStatus::Exited { code: Some(_) }) => 3,
            None if self.error.is_some() => 3,
            _ => 0,
        }
    }
    pub fn find(&mut self, query: &str, up: bool) {
        let Some(s) = &self.session else { return };
        if query.is_empty() {
            return;
        }
        let step = if up { 1 } else { -1 };
        let mut snap = s.snapshot();
        let mut bound = self
            .selection
            .map(|(a, b)| if up { a.min(b) } else { a.max(b) });
        // One action scans at most 32 screens to keep the event loop responsive.
        for _ in 0..32 {
            let mut hits = (0..snap.rows).flat_map(|row| {
                matches(&snap, row, query)
                    .into_iter()
                    .map(move |m| (row * snap.cols + *m.start(), row * snap.cols + *m.end()))
            });
            let found = if up {
                hits.rev().find(|(_, b)| bound.is_none_or(|i| *b < i))
            } else {
                hits.find(|(a, _)| bound.is_none_or(|i| *a > i))
            };
            if found.is_some() {
                self.selection = found;
                return;
            }
            let previous = snap.display_offset;
            s.scroll(step * snap.rows as i32);
            snap = s.snapshot();
            if snap.display_offset == previous {
                break;
            }
            bound = None;
        }
        self.selection = None;
    }
    pub fn copy(&self, ctx: &egui::Context) {
        if let (Some(s), Some(selection)) = (&self.session, self.selection) {
            let text = selected(&s.snapshot(), selection);
            if !text.is_empty() {
                ctx.copy_text(text);
            }
        }
    }
    pub fn send(&mut self, event: &egui::Event) {
        let Some(s) = &self.session else { return };
        if let egui::Event::Key {
            key: key @ (egui::Key::PageUp | egui::Key::PageDown),
            pressed: true,
            modifiers,
            ..
        } = event
            && modifiers.shift
        {
            self.selection = None;
            s.scroll(i32::from(self.size.rows) * if *key == egui::Key::PageUp { 1 } else { -1 });
            return;
        }
        if matches!(event, egui::Event::Key { pressed: false, .. }) {
            return;
        }
        let modes = if matches!(event, egui::Event::Paste(_) | egui::Event::Key { .. }) {
            s.snapshot().modes
        } else {
            Default::default()
        };
        if let Some(bytes) = crate::input::encode(event, modes) {
            self.selection = None;
            self.bell = false;
            s.scroll_to_bottom();
            self.error = s.write(&bytes).err().map(|e| e.to_string());
        }
    }
    pub fn grid(&mut self, ui: &mut egui::Ui, area: Rect, style: Grid<'_>) -> egui::Response {
        let response = ui
            .allocate_rect(area, Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::Text);
        let Some(s) = &self.session else {
            return response;
        };
        let font = FontId::monospace(style.zoom);
        let cell = ui
            .ctx()
            .fonts_mut(|f| vec2(f.glyph_width(&font, 'M'), f.row_height(&font).ceil() + 2.));
        let inner = area.shrink(9.);
        let size = TerminalSize {
            cols: (inner.width() / cell.x).floor().clamp(2., 1000.) as u16,
            rows: (inner.height() / cell.y).floor().clamp(1., 1000.) as u16,
        };
        if size != self.size {
            self.size = size;
            self.selection = None;
            if let Err(e) = s.resize(size) {
                self.error = Some(e.to_string())
            }
        }
        if response.hovered() {
            self.scroll += ui.input(|i| i.smooth_scroll_delta().y) / cell.y;
            let lines = self.scroll.trunc();
            if lines != 0. {
                s.scroll(lines as i32);
                self.scroll -= lines;
                self.selection = None;
            }
        }
        let snap = s.snapshot();
        if let Some(delay) = snap.repaint_after {
            ui.ctx()
                .request_repaint_after(delay.max(Duration::from_millis(1)))
        }
        let locate = |p: Pos2| {
            let offset = p - inner.min;
            let row = (offset.y / cell.y).floor().max(0.) as usize;
            let col = (offset.x / cell.x).floor().max(0.) as usize;
            let i = row.min(snap.rows - 1) * snap.cols + col.min(snap.cols - 1);
            if snap.cells[i].width == CellWidth::Spacer {
                i.saturating_sub(1)
            } else {
                i
            }
        };
        if response.clicked() {
            self.selection = None;
            self.bell = false;
        }
        if response.dragged()
            && let Some(to) = response.interact_pointer_pos()
        {
            let start = self
                .selection
                .map(|s| s.0)
                .filter(|_| !response.drag_started())
                .unwrap_or_else(|| locate(ui.input(|i| i.pointer.press_origin()).unwrap_or(to)));
            self.selection = Some((start, locate(to)));
        }
        let painter = ui.painter_at(area);
        draw(
            &painter,
            &snap,
            inner.min,
            cell,
            &font,
            self.selection,
            style,
        );
        response
    }
}
pub(super) struct Grid<'a> {
    pub palette: Palette,
    pub zoom: f32,
    pub active: bool,
    pub query: &'a str,
}
fn selected(s: &Snapshot, (a, b): (usize, usize)) -> String {
    let mut text = String::new();
    let mut line = String::new();
    for i in a.min(b)..=a.max(b).min(s.cells.len() - 1) {
        let c = &s.cells[i];
        if c.width != CellWidth::Spacer && !c.attrs.contains(Attrs::HIDDEN) {
            line.push(c.c);
            line.extend(c.zerowidth.as_deref());
        }
        if (i + 1) % s.cols == 0 && i < a.max(b) {
            text.push_str(line.trim_end());
            text.push('\n');
            line.clear()
        }
    }
    text.push_str(line.trim_end());
    text
}
fn matches(s: &Snapshot, row: usize, query: &str) -> Vec<std::ops::RangeInclusive<usize>> {
    if query.is_empty() {
        return vec![];
    }
    let mut line = String::new();
    let mut cols = vec![];
    for (i, c) in s.row(row).iter().enumerate() {
        if c.width == CellWidth::Spacer {
            continue;
        }
        if c.attrs.contains(Attrs::HIDDEN) {
            line.push(' ')
        } else {
            line.extend(c.c.to_lowercase());
            line.extend(c.zerowidth.as_deref());
        }
        cols.resize(line.len(), i);
    }
    line.match_indices(&query.to_lowercase())
        .map(|(i, m)| cols[i]..=cols[i + m.len() - 1])
        .collect()
}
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

fn indexed(index: u8, p: Palette) -> Color32 {
    let (r, g, b) = match index {
        0..=15 if p.light => [
            (42, 32, 44),
            (153, 38, 56),
            (48, 91, 47),
            (124, 76, 22),
            (47, 76, 151),
            (126, 52, 132),
            (18, 100, 104),
            (107, 96, 108),
            (102, 85, 103),
            (177, 48, 50),
            (45, 111, 65),
            (133, 82, 25),
            (47, 91, 181),
            (139, 59, 143),
            (18, 109, 125),
            (72, 61, 74),
        ][index as usize],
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

fn resolve(color: Color, p: Palette) -> Color32 {
    match color {
        Color::Foreground => p.text,
        Color::Background => p.bg,
        Color::Indexed(i) => indexed(i, p),
        Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
    }
}

/// Foreground and background after bold, dim, inverse and hidden.
fn colors(cell: &Cell, p: Palette) -> (Color32, Color32) {
    let fg = match cell.fg {
        Color::Indexed(i @ 0..=7) if cell.attrs.contains(Attrs::BOLD) => indexed(i + 8, p),
        other => resolve(other, p),
    };
    let mut fg = fg;
    let mut bg = resolve(cell.bg, p);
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

fn draw(
    painter: &egui::Painter,
    snapshot: &Snapshot,
    origin: Pos2,
    cell: Vec2,
    font: &FontId,
    selection: Option<(usize, usize)>,
    style: Grid<'_>,
) {
    let p = style.palette;
    for row in 0..snapshot.rows {
        let hits = matches(snapshot, row, style.query);
        for (col, item) in snapshot.row(row).iter().enumerate() {
            let at = origin + vec2(col as f32 * cell.x, row as f32 * cell.y);
            let width = if item.width == CellWidth::Wide {
                2.0
            } else {
                1.0
            };
            let area = Rect::from_min_size(at, vec2(cell.x * width, cell.y));
            let (mut fg, mut bg) = colors(item, p);
            let index = row * snapshot.cols + col;
            if selection.is_some_and(|(a, b)| (a.min(b)..=a.max(b)).contains(&index)) {
                fg = p.bg;
                bg = p.accent;
            } else if hits.iter().any(|hit| hit.contains(&col)) {
                fg = p.bg;
                bg = p.ok;
            }
            if bg != p.bg && item.width != CellWidth::Spacer {
                painter.rect_filled(area, 0.0, bg);
            }
            if style.active
                && let Some(cursor) = snapshot.cursor
                && (cursor.row, cursor.col) == (row, col)
            {
                match cursor.shape {
                    CursorShape::Block => {
                        painter.rect_filled(area, 0.0, p.accent);
                        fg = p.bg;
                    }
                    CursorShape::Beam => {
                        let beam = Rect::from_min_size(at, vec2(2.0, cell.y));
                        painter.rect_filled(beam, 0.0, p.accent);
                    }
                    CursorShape::Underline => {
                        painter.hline(
                            area.x_range(),
                            area.bottom() - 1.0,
                            Stroke::new(2.0, p.accent),
                        );
                    }
                    CursorShape::HollowBlock => {
                        painter.rect_stroke(
                            area,
                            0.0,
                            Stroke::new(1.0, p.accent),
                            egui::StrokeKind::Inside,
                        );
                    }
                }
            }
            if item.width == CellWidth::Spacer {
                continue;
            }
            if item.c != ' ' && !item.attrs.contains(Attrs::HIDDEN) {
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
