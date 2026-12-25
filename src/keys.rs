//! Conversión de atajos de texto ("Ctrl+Shift+E") a teclas globales y desde eventos de egui.
use eframe::egui;
use global_hotkey::hotkey::{Code, HotKey, Modifiers};

/// ¿Sirve como atajo global? Una tecla suelta (o solo con Mayús) dejaría de escribirse en otras apps.
pub fn is_safe(combo: &str) -> bool {
    use Code::{F1, F10, F11, F12, F2, F3, F4, F5, F6, F7, F8, F9};
    // Se mira lo que de verdad se registraría, no cómo está escrito.
    let modifiers = Modifiers::CONTROL | Modifiers::ALT | Modifiers::META;
    parse(combo).is_some_and(|hk| {
        hk.mods.intersects(modifiers)
            || matches!(
                hk.key,
                F1 | F2 | F3 | F4 | F5 | F6 | F7 | F8 | F9 | F10 | F11 | F12
            )
    })
}

/// Qué hacer con lo que se pulsa al capturar un atajo.
#[derive(Debug, PartialEq)]
pub enum Captured {
    Combo(String),
    NeedsModifier,
    /// Ctrl+Alt con un número, un signo o la E: es lo que envía AltGr para escribir @, # o €.
    AltGr,
    Unsupported,
}

pub fn capture(key: egui::Key, m: egui::Modifiers) -> Captured {
    let ctrl = m.ctrl || m.command;
    let letter = key.name().len() == 1 && key.name().chars().all(|c| c.is_ascii_alphabetic());
    // Letras (salvo la E, que da €), F1-F12, flechas e Intro no chocan con AltGr.
    let safe_with_altgr = (letter && key != egui::Key::E)
        || matches!(
            key,
            egui::Key::ArrowUp
                | egui::Key::ArrowDown
                | egui::Key::ArrowLeft
                | egui::Key::ArrowRight
                | egui::Key::Enter
                | egui::Key::Space
        )
        || key.name().starts_with('F') && key.name().len() > 1;
    if ctrl && m.alt && !safe_with_altgr {
        return Captured::AltGr;
    }
    match combo(key, m).filter(|c| parse(c).is_some()) {
        Some(c) if is_safe(&c) => Captured::Combo(c),
        Some(_) => Captured::NeedsModifier,
        None => Captured::Unsupported,
    }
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
    fn a_key_that_cannot_be_a_shortcut_is_told_apart_from_a_missing_modifier() {
        use egui::{Key, Modifiers};
        for key in [
            Key::Semicolon,
            Key::Quote,
            Key::Home,
            Key::Delete,
            Key::PageDown,
        ] {
            assert_eq!(
                capture(key, Modifiers::CTRL),
                Captured::Unsupported,
                "{key:?}"
            );
        }
        assert_eq!(capture(Key::E, Modifiers::NONE), Captured::NeedsModifier);
        assert_eq!(capture(Key::E, Modifiers::SHIFT), Captured::NeedsModifier);
        assert_eq!(
            capture(Key::E, Modifiers::CTRL),
            Captured::Combo("Ctrl+E".into())
        );
    }

    #[test]
    fn a_shortcut_written_by_hand_in_lowercase_is_still_safe() {
        assert!(is_safe("ctrl+e") && is_safe("win+e") && is_safe("f8"));
        assert!(!is_safe("shift+e") && !is_safe("e") && !is_safe("ctrl+nada"));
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

    #[test]
    fn a_shortcut_that_would_eat_an_altgr_symbol_is_refused() {
        let altgr = egui::Modifiers {
            ctrl: true,
            alt: true,
            ..Default::default()
        };
        assert_eq!(capture(egui::Key::Num2, altgr), Captured::AltGr);
        assert_eq!(capture(egui::Key::E, altgr), Captured::AltGr);
        assert!(matches!(capture(egui::Key::K, altgr), Captured::Combo(_)));
        assert!(matches!(capture(egui::Key::F5, altgr), Captured::Combo(_)));
        assert!(matches!(
            capture(egui::Key::Num2, egui::Modifiers::CTRL),
            Captured::Combo(_)
        ));
    }
}
