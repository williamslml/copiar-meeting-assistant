//! Conversión de atajos de texto ("Ctrl+Shift+E") a teclas globales y desde eventos de egui.
use eframe::egui;
use global_hotkey::hotkey::{Code, HotKey, Modifiers};

/// ¿Sirve como atajo global? Una tecla suelta (o solo con Mayús) dejaría de escribirse en otras apps.
pub fn is_safe(combo: &str) -> bool {
    let modified = ["Ctrl+", "Alt+", "Win+"].iter().any(|m| combo.contains(m));
    let function = combo
        .rsplit('+')
        .next()
        .is_some_and(|k| k.len() > 1 && k.starts_with('F') && k[1..].parse::<u8>().is_ok());
    parse(combo).is_some() && (modified || function)
}

pub fn parse(s: &str) -> Option<HotKey> {
    let mut mods = Modifiers::empty();
    let mut code = None;
    for part in s.split('+') {
        match part.trim().to_lowercase().as_str() {
            "ctrl" | "control" => mods |= Modifiers::CONTROL,
            "alt" => mods |= Modifiers::ALT,
            "shift" => mods |= Modifiers::SHIFT,
            "cmd" | "meta" | "win" | "super" => mods |= Modifiers::META,
            other => code = Some(code_of(other)?),
        }
    }
    Some(HotKey::new(
        if mods.is_empty() { None } else { Some(mods) },
        code?,
    ))
}

fn code_of(k: &str) -> Option<Code> {
    Some(match k {
        "up" => Code::ArrowUp,
        "down" => Code::ArrowDown,
        "left" => Code::ArrowLeft,
        "right" => Code::ArrowRight,
        "enter" | "return" => Code::Enter,
        "space" => Code::Space,
        "tab" => Code::Tab,
        "\\" => Code::Backslash,
        "[" => Code::BracketLeft,
        "]" => Code::BracketRight,
        "," => Code::Comma,
        "." => Code::Period,
        "/" => Code::Slash,
        "-" => Code::Minus,
        "=" => Code::Equal,
        "a" => Code::KeyA,
        "b" => Code::KeyB,
        "c" => Code::KeyC,
        "d" => Code::KeyD,
        "e" => Code::KeyE,
        "f" => Code::KeyF,
        "g" => Code::KeyG,
        "h" => Code::KeyH,
        "i" => Code::KeyI,
        "j" => Code::KeyJ,
        "k" => Code::KeyK,
        "l" => Code::KeyL,
        "m" => Code::KeyM,
        "n" => Code::KeyN,
        "o" => Code::KeyO,
        "p" => Code::KeyP,
        "q" => Code::KeyQ,
        "r" => Code::KeyR,
        "s" => Code::KeyS,
        "t" => Code::KeyT,
        "u" => Code::KeyU,
        "v" => Code::KeyV,
        "w" => Code::KeyW,
        "x" => Code::KeyX,
        "y" => Code::KeyY,
        "z" => Code::KeyZ,
        "0" => Code::Digit0,
        "1" => Code::Digit1,
        "2" => Code::Digit2,
        "3" => Code::Digit3,
        "4" => Code::Digit4,
        "5" => Code::Digit5,
        "6" => Code::Digit6,
        "7" => Code::Digit7,
        "8" => Code::Digit8,
        "9" => Code::Digit9,
        "f1" => Code::F1,
        "f2" => Code::F2,
        "f3" => Code::F3,
        "f4" => Code::F4,
        "f5" => Code::F5,
        "f6" => Code::F6,
        "f7" => Code::F7,
        "f8" => Code::F8,
        "f9" => Code::F9,
        "f10" => Code::F10,
        "f11" => Code::F11,
        "f12" => Code::F12,
        _ => return None,
    })
}

pub fn key_name(k: egui::Key) -> Option<String> {
    use egui::Key as K;
    let s = match k {
        K::ArrowUp => "Up",
        K::ArrowDown => "Down",
        K::ArrowLeft => "Left",
        K::ArrowRight => "Right",
        K::Enter => "Enter",
        K::Space => "Space",
        K::Tab => "Tab",
        K::Backslash => "\\",
        K::OpenBracket => "[",
        K::CloseBracket => "]",
        K::Comma => ",",
        K::Period => ".",
        K::Slash => "/",
        K::Minus => "-",
        K::Equals => "=",
        K::F1 => "F1",
        K::F2 => "F2",
        K::F3 => "F3",
        K::F4 => "F4",
        K::F5 => "F5",
        K::F6 => "F6",
        K::F7 => "F7",
        K::F8 => "F8",
        K::F9 => "F9",
        K::F10 => "F10",
        K::F11 => "F11",
        K::F12 => "F12",
        other => {
            let n = other.name();
            if n.len() == 1 {
                return Some(n.to_uppercase());
            }
            return None;
        }
    };
    Some(s.to_string())
}

/// Atajo completo a partir de un evento de teclado de egui (p. ej. "Ctrl+Shift+E").
pub fn combo(key: egui::Key, m: egui::Modifiers) -> Option<String> {
    let name = key_name(key)?;
    let mut s = String::new();
    if m.ctrl || m.command {
        s.push_str("Ctrl+");
    }
    if m.alt {
        s.push_str("Alt+");
    }
    if m.shift {
        s.push_str("Shift+");
    }
    s.push_str(&name);
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{default_keybinds, KEYBIND_ACTIONS};

    #[test]
    fn every_default_keybind_parses() {
        let defaults = default_keybinds();
        for action in KEYBIND_ACTIONS {
            let combo = defaults
                .get(action)
                .unwrap_or_else(|| panic!("falta el atajo {action}"));
            assert!(
                parse(combo).is_some(),
                "no se puede registrar {action}: {combo}"
            );
        }
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse("").is_none());
        assert!(parse("Ctrl+").is_none());
        assert!(parse("Ctrl+Nada").is_none());
    }

    #[test]
    fn bare_keys_are_not_accepted_as_shortcuts() {
        assert!(!is_safe("E") && !is_safe("Shift+E") && !is_safe("F") && !is_safe("Enter"));
        assert!(is_safe("Ctrl+E") && is_safe("F8") && is_safe("Alt+Shift+Up"));
        for combo in default_keybinds().values() {
            assert!(is_safe(combo), "{combo}");
        }
    }

    #[test]
    fn builds_combo_text() {
        let m = egui::Modifiers {
            ctrl: true,
            shift: true,
            ..Default::default()
        };
        assert_eq!(combo(egui::Key::E, m).as_deref(), Some("Ctrl+Shift+E"));
        assert_eq!(
            combo(egui::Key::ArrowUp, egui::Modifiers::CTRL).as_deref(),
            Some("Ctrl+Up")
        );
    }
}
