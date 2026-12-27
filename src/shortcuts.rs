//! Los atajos globales: qué hace cada uno, su combinación de fábrica y los que eligió la persona.
use crate::{keys, secure, store};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    MoveUp,
    MoveDown,
    MoveLeft,
    MoveRight,
    ToggleVisibility,
    ToggleClickThrough,
    ToggleMicrophone,
    NextStep,
    PreviousResponse,
    NextResponse,
    ScrollUp,
    ScrollDown,
    EmergencyErase,
}

/// Una acción: su nombre en el archivo, su combinación de fábrica y cómo se llama en pantalla.
pub struct Shortcut {
    pub action: Action,
    pub key: &'static str,
    combo: &'static str,
    pub label: &'static str,
}

const fn shortcut(
    action: Action,
    key: &'static str,
    combo: &'static str,
    label: &'static str,
) -> Shortcut {
    Shortcut {
        action,
        key,
        combo,
        label,
    }
}

/// Todos los atajos, en el orden en que se muestran.
pub const ALL: [Shortcut; 13] = [
    shortcut(Action::MoveUp, "moveUp", "Ctrl+Up", "Move window up"),
    shortcut(
        Action::MoveDown,
        "moveDown",
        "Ctrl+Down",
        "Move window down",
    ),
    shortcut(
        Action::MoveLeft,
        "moveLeft",
        "Ctrl+Left",
        "Move window left",
    ),
    shortcut(
        Action::MoveRight,
        "moveRight",
        "Ctrl+Right",
        "Move window right",
    ),
    shortcut(
        Action::ToggleVisibility,
        "toggleVisibility",
        "Ctrl+\\",
        "Show or hide",
    ),
    shortcut(
        Action::ToggleClickThrough,
        "toggleClickThrough",
        "Ctrl+M",
        "Toggle click-through",
    ),
    // Ctrl+Shift+M apaga el micrófono en Teams: aquí no se puede usar.
    shortcut(
        Action::ToggleMicrophone,
        "toggleMicrophone",
        "Ctrl+Alt+M",
        "Turn the microphone on or off",
    ),
    shortcut(
        Action::NextStep,
        "nextStep",
        "Ctrl+Enter",
        "Ask for the next step",
    ),
    shortcut(
        Action::PreviousResponse,
        "previousResponse",
        "Ctrl+[",
        "Previous response",
    ),
    shortcut(
        Action::NextResponse,
        "nextResponse",
        "Ctrl+]",
        "Next response",
    ),
    shortcut(
        Action::ScrollUp,
        "scrollUp",
        "Ctrl+Shift+Up",
        "Scroll response up",
    ),
    shortcut(
        Action::ScrollDown,
        "scrollDown",
        "Ctrl+Shift+Down",
        "Scroll response down",
    ),
    shortcut(
        Action::EmergencyErase,
        "emergencyErase",
        "Ctrl+Shift+E",
        "Emergency erase",
    ),
];

impl Action {
    /// ¿Hace algo en una práctica? Las demás son de las respuestas y de la pantalla, que allí no hay.
    pub fn in_practice(self) -> bool {
        use Action::*;
        matches!(
            self,
            MoveUp
                | MoveDown
                | MoveLeft
                | MoveRight
                | ToggleVisibility
                | ToggleMicrophone
                | EmergencyErase
        )
    }

    pub fn from_key(key: &str) -> Option<Self> {
        ALL.iter().find(|s| s.key == key).map(|s| s.action)
    }
}

pub fn default_keybinds() -> Keybinds {
    ALL.iter()
        .map(|s| (s.key.to_string(), s.combo.to_string()))
        .collect()
}

/// Identificador de la combinación, si sirve como atajo global.
fn global_key(combo: &str) -> Option<u32> {
    keys::parse(combo)
        .filter(|_| keys::is_safe(combo))
        .map(|key| key.id())
}

pub type Keybinds = HashMap<String, String>;

pub fn load_keybinds() -> Keybinds {
    let saved: Option<Keybinds> = secure::load_json(&store::config_dir().join("keybinds.json"));
    merged_keybinds(saved.unwrap_or_default())
}

/// El archivo puede venir editado a mano: solo valen combinaciones que no dejen a otras aplicaciones
/// sin una tecla y que no se repitan; si no, la de fábrica. El borrado de emergencia elige primero.
fn merged_keybinds(saved: Keybinds) -> Keybinds {
    let defaults = default_keybinds();
    let mut taken = Vec::new();
    let mut out = Keybinds::new();
    let first = std::iter::once("emergencyErase");
    for action in first.chain(ALL.iter().map(|s| s.key).filter(|a| *a != "emergencyErase")) {
        let combo = [saved.get(action), defaults.get(action)]
            .into_iter()
            .flatten()
            .find(|c| global_key(c).is_some_and(|id| !taken.contains(&id)));
        taken.extend(combo.and_then(|c| global_key(c)));
        out.insert(action.to_string(), combo.cloned().unwrap_or_default());
    }
    out
}

pub fn save_keybinds(k: &Keybinds) {
    store::write_json("keybinds.json", k);
}

pub fn reset_keybinds() {
    if !store::remove_retrying(&store::config_dir().join("keybinds.json")) {
        save_keybinds(&default_keybinds()); // si tampoco se puede escribir, se avisa
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restored_shortcuts_stay_restored_after_reopening() {
        let _data = crate::testing::app_data();
        let changed = HashMap::from([("moveUp".to_string(), "Alt+K".to_string())]);
        save_keybinds(&changed);
        assert_eq!(load_keybinds()["moveUp"], "Alt+K");
        reset_keybinds();
        assert_eq!(load_keybinds(), default_keybinds());
    }

    #[test]
    fn shortcuts_edited_by_hand_cannot_steal_single_keys_or_repeat() {
        let saved = |list: &[(&str, &str)]| {
            merged_keybinds(
                list.iter()
                    .map(|(a, c)| (a.to_string(), c.to_string()))
                    .collect(),
            )
        };
        let k = saved(&[
            ("emergencyErase", "E"),
            ("nextStep", "nada"),
            ("scrollUp", "Shift+A"),
            ("moveUp", "ctrl+e"),
            ("moveDown", "F8"),
            ("moveLeft", "Alt+K"),
            ("moveRight", "Alt+K"),
            ("previousResponse", "Ctrl+Shift+E"),
        ]);
        let defaults = default_keybinds();
        for action in ["emergencyErase", "nextStep", "scrollUp", "previousResponse"] {
            assert_eq!(k[action], defaults[action], "{action}");
        }
        assert_eq!(k["moveUp"], "ctrl+e");
        assert_eq!(k["moveDown"], "F8");
        assert_eq!(k["moveLeft"], "Alt+K");
        assert_eq!(k["moveRight"], defaults["moveRight"], "repetido");
        // Si la de fábrica ya está ocupada, la acción queda sin atajo en vez de chocar.
        assert_eq!(saved(&[("moveUp", "Ctrl+Enter")])["nextStep"], "");
        assert_eq!(k.len(), defaults.len());
    }

    #[test]
    fn default_keybinds_cover_every_action() {
        let d = default_keybinds();
        for a in ALL.map(|s| s.key) {
            assert!(d.contains_key(a), "falta {a}");
        }
        assert_eq!(d.len(), ALL.len());
    }

    #[test]
    fn every_default_keybind_can_be_a_global_shortcut() {
        for s in &ALL {
            assert!(global_key(s.combo).is_some(), "{}: {}", s.key, s.combo);
        }
    }
}
