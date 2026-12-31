//! Translation of egui input events to the bytes a VT program expects.

use eframe::egui::{Event, ImeEvent, Key, Modifiers};
use soneca_terminal_core::Modes;

/// Bytes to send for `event`, or `None` if it is not terminal input.
pub fn encode(event: &Event, modes: Modes) -> Option<Vec<u8>> {
    match event {
        Event::Text(text) | Event::Ime(ImeEvent::Commit(text)) => Some(text.clone().into_bytes()),
        // egui turns Ctrl+C and Ctrl+X into these. Without text selection in
        // the spike they are always meant for the program.
        Event::Copy => Some(vec![0x03]),
        Event::Cut => Some(vec![0x18]),
        Event::Paste(text) => Some(paste(text, modes.bracketed_paste)),
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } => key_bytes(*key, *modifiers, modes.app_cursor),
        _ => None,
    }
}

fn paste(text: &str, bracketed: bool) -> Vec<u8> {
    let text = text.replace("\r\n", "\r").replace('\n', "\r");
    if !bracketed {
        return text.into_bytes();
    }
    // Pasted text must not be able to end the bracket early.
    let inner = text.replace('\x1b', "");
    format!("\x1b[200~{inner}\x1b[201~").into_bytes()
}

fn key_bytes(key: Key, modifiers: Modifiers, app_cursor: bool) -> Option<Vec<u8>> {
    if modifiers.ctrl && !modifiers.alt {
        if key == Key::Space {
            return Some(vec![0]);
        }
        if let [letter @ b'A'..=b'Z'] = key.name().as_bytes() {
            return Some(vec![letter - b'A' + 1]);
        }
    }
    let cursor = |suffix: char| {
        let prefix = if app_cursor { "\x1bO" } else { "\x1b[" };
        format!("{prefix}{suffix}")
    };
    let text = match key {
        Key::Enter => "\r".into(),
        Key::Backspace if modifiers.ctrl => "\x08".into(),
        Key::Backspace => "\x7f".into(),
        Key::Tab if modifiers.shift => "\x1b[Z".into(),
        Key::Tab => "\t".into(),
        Key::Escape => "\x1b".into(),
        Key::ArrowUp => cursor('A'),
        Key::ArrowDown => cursor('B'),
        Key::ArrowRight => cursor('C'),
        Key::ArrowLeft => cursor('D'),
        Key::Home => cursor('H'),
        Key::End => cursor('F'),
        Key::Insert => "\x1b[2~".into(),
        Key::Delete => "\x1b[3~".into(),
        Key::PageUp => "\x1b[5~".into(),
        Key::PageDown => "\x1b[6~".into(),
        Key::F1 => "\x1bOP".into(),
        Key::F2 => "\x1bOQ".into(),
        Key::F3 => "\x1bOR".into(),
        Key::F4 => "\x1bOS".into(),
        Key::F5 => "\x1b[15~".into(),
        Key::F6 => "\x1b[17~".into(),
        Key::F7 => "\x1b[18~".into(),
        Key::F8 => "\x1b[19~".into(),
        Key::F9 => "\x1b[20~".into(),
        Key::F10 => "\x1b[21~".into(),
        Key::F11 => "\x1b[23~".into(),
        Key::F12 => "\x1b[24~".into(),
        _ => return None,
    };
    Some(String::into_bytes(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    #[test]
    fn control_keys_and_cursor_modes() {
        let normal = Modes::default();
        let app = Modes {
            app_cursor: true,
            ..normal
        };
        let up = key(Key::ArrowUp, Modifiers::NONE);
        assert_eq!(encode(&up, normal).unwrap(), b"\x1b[A");
        assert_eq!(encode(&up, app).unwrap(), b"\x1bOA");
        assert_eq!(encode(&key(Key::D, Modifiers::CTRL), normal).unwrap(), [4]);
        assert_eq!(encode(&Event::Copy, normal).unwrap(), [3]);
        assert_eq!(encode(&key(Key::D, Modifiers::NONE), normal), None);
    }

    #[test]
    fn paste_cannot_escape_the_bracket() {
        let modes = Modes {
            bracketed_paste: true,
            ..Modes::default()
        };
        let evil = Event::Paste("a\x1b[201~\nrm".into());
        assert_eq!(
            encode(&evil, modes).unwrap(),
            b"\x1b[200~a[201~\rrm\x1b[201~"
        );
    }
}
