//! Renderer-independent copy of the visible screen.

use std::sync::Arc;
use std::time::Duration;

use alacritty_terminal::Term;
use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::TermMode;
use alacritty_terminal::term::cell::{Cell as GridCell, Flags};
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color as VteColor, CursorShape as VteShape, NamedColor};

/// Longer OSC 8 targets are dropped.
const MAX_LINK_BYTES: usize = 2048;

/// A cell color. `Foreground`, `Background` and `Indexed(0..=15)` are meant to
/// come from the UI theme; a palette changed by the program arrives as `Rgb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    Foreground,
    Background,
    Indexed(u8),
    Rgb(u8, u8, u8),
}

/// Text attributes as a bit set.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Attrs(u8);

impl Attrs {
    pub const BOLD: Self = Self(1);
    pub const DIM: Self = Self(1 << 1);
    pub const ITALIC: Self = Self(1 << 2);
    pub const UNDERLINE: Self = Self(1 << 3);
    pub const STRIKEOUT: Self = Self(1 << 4);
    pub const INVERSE: Self = Self(1 << 5);
    pub const HIDDEN: Self = Self(1 << 6);

    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellWidth {
    Single,
    /// Occupies this column and the next one.
    Wide,
    /// Placeholder next to a wide character; draw only its background.
    Spacer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub c: char,
    /// Combining characters that follow `c`.
    pub zerowidth: Option<Box<str>>,
    pub fg: Color,
    pub bg: Color,
    pub attrs: Attrs,
    pub width: CellWidth,
    /// OSC 8 target supplied by the program. Untrusted: never open it without
    /// an explicit user action that shows the destination.
    pub link: Option<Arc<str>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorShape {
    Block,
    Underline,
    Beam,
    HollowBlock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub row: usize,
    pub col: usize,
    pub shape: CursorShape,
}

/// Modes that change how the UI must encode input.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modes {
    pub alt_screen: bool,
    pub app_cursor: bool,
    pub bracketed_paste: bool,
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub cols: usize,
    pub rows: usize,
    /// `rows * cols` cells, row by row.
    pub cells: Vec<Cell>,
    /// `None` when hidden or scrolled out of view.
    pub cursor: Option<Cursor>,
    /// Lines currently held above the screen.
    pub history: usize,
    /// How many lines the view is scrolled up.
    pub display_offset: usize,
    pub modes: Modes,
    /// Set while a synchronized update is pending: take another snapshot after
    /// this delay even if no wake-up arrives.
    pub repaint_after: Option<Duration>,
}

impl Snapshot {
    pub fn row(&self, row: usize) -> &[Cell] {
        &self.cells[row * self.cols..(row + 1) * self.cols]
    }

    /// Text of one row, without trailing blanks.
    pub fn row_text(&self, row: usize) -> String {
        let mut text = String::new();
        for cell in self.row(row) {
            if cell.width == CellWidth::Spacer {
                continue;
            }
            text.push(cell.c);
            if let Some(extra) = &cell.zerowidth {
                text.push_str(extra);
            }
        }
        text.truncate(text.trim_end().len());
        text
    }

    /// All visible rows joined by newlines.
    pub fn text(&self) -> String {
        (0..self.rows)
            .map(|r| self.row_text(r))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub(crate) fn capture<T: EventListener>(
    term: &Term<T>,
    repaint_after: Option<Duration>,
) -> Snapshot {
    let cols = term.columns();
    let rows = term.screen_lines();
    let history = term.grid().history_size();
    let content = term.renderable_content();
    let offset = content.display_offset;
    let mode = content.mode;
    let cells = content
        .display_iter
        .map(|indexed| convert(indexed.cell, content.colors))
        .collect();

    let shape = match content.cursor.shape {
        VteShape::Block => Some(CursorShape::Block),
        VteShape::Underline => Some(CursorShape::Underline),
        VteShape::Beam => Some(CursorShape::Beam),
        VteShape::HollowBlock => Some(CursorShape::HollowBlock),
        VteShape::Hidden => None,
    };
    let cursor_row = content.cursor.point.line.0 + offset as i32;
    let cursor = shape
        .filter(|_| (0..rows as i32).contains(&cursor_row))
        .map(|shape| Cursor {
            row: cursor_row as usize,
            col: content.cursor.point.column.0,
            shape,
        });

    Snapshot {
        cols,
        rows,
        cells,
        cursor,
        history,
        display_offset: offset,
        modes: Modes {
            alt_screen: mode.contains(TermMode::ALT_SCREEN),
            app_cursor: mode.contains(TermMode::APP_CURSOR),
            bracketed_paste: mode.contains(TermMode::BRACKETED_PASTE),
        },
        repaint_after,
    }
}

fn convert(cell: &GridCell, palette: &Colors) -> Cell {
    let flags = cell.flags;
    let mut attrs = Attrs::default();
    for (flag, attr) in [
        (Flags::BOLD, Attrs::BOLD),
        (Flags::DIM, Attrs::DIM),
        (Flags::ITALIC, Attrs::ITALIC),
        (Flags::STRIKEOUT, Attrs::STRIKEOUT),
        (Flags::INVERSE, Attrs::INVERSE),
        (Flags::HIDDEN, Attrs::HIDDEN),
    ] {
        if flags.contains(flag) {
            attrs.insert(attr);
        }
    }
    if flags.intersects(Flags::ALL_UNDERLINES) {
        attrs.insert(Attrs::UNDERLINE);
    }

    let width = if flags.contains(Flags::WIDE_CHAR) {
        CellWidth::Wide
    } else if flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
        CellWidth::Spacer
    } else {
        CellWidth::Single
    };

    Cell {
        // Tabs are stored in the grid to preserve them on copy.
        c: if cell.c == '\t' { ' ' } else { cell.c },
        zerowidth: cell
            .zerowidth()
            .map(|z| z.iter().collect::<String>().into()),
        fg: color(cell.fg, palette),
        bg: color(cell.bg, palette),
        attrs,
        width,
        link: cell
            .hyperlink()
            .filter(|l| l.uri().len() <= MAX_LINK_BYTES)
            .map(|l| Arc::from(l.uri())),
    }
}

fn color(color: VteColor, palette: &Colors) -> Color {
    let rgb = |c: alacritty_terminal::vte::ansi::Rgb| Color::Rgb(c.r, c.g, c.b);
    match color {
        VteColor::Spec(c) => rgb(c),
        VteColor::Indexed(i) => palette[i as usize].map_or(Color::Indexed(i), rgb),
        VteColor::Named(named) => {
            if let Some(c) = palette[named] {
                return rgb(c);
            }
            match named {
                NamedColor::Background => Color::Background,
                NamedColor::Foreground
                | NamedColor::BrightForeground
                | NamedColor::DimForeground
                | NamedColor::Cursor => Color::Foreground,
                // Dim named colors: the DIM attribute already carries the dimming.
                n if n as usize >= NamedColor::DimBlack as usize => {
                    Color::Indexed((n as usize - NamedColor::DimBlack as usize) as u8)
                }
                n => Color::Indexed(n as u8),
            }
        }
    }
}
