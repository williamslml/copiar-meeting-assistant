//! Los atajos globales: registrarlos y hacer lo que pide cada uno.
use super::*;
use crate::{keys, platform, secure, shortcuts::Action};

/// Cuántas veces se intenta el borrado de emergencia; en cada una se espera un momento a lo que esté en uso.
const ERASE_TRIES: usize = 6;

impl App {
    pub(super) fn register_hotkeys(&mut self) {
        // Los atajos globales solo existen durante una sesión: así no le quitan teclas (p. ej. Ctrl+Enter) a otras aplicaciones.
        let busy = if self.call().is_some() {
            let mut some = self.keybinds.clone();
            some.retain(|name, _| Action::from_key(name).is_some_and(Action::in_practice));
            self.system.set_shortcuts(&some)
        } else if self.live.is_some() {
            self.system.set_shortcuts(&self.keybinds)
        } else {
            self.system.set_shortcuts(&shortcuts::Keybinds::new())
        };
        if !busy.is_empty() {
            self.show_toast(&busy_shortcuts_message(self.lang, &busy));
        }
    }

    /// Cambia un atajo, si no lo usa ya otra acción. Devuelve si se cambió.
    pub fn set_shortcut(&mut self, action: &str, combo: String) -> bool {
        let key = keys::parse(&combo);
        let used = |(name, other): (&String, &String)| name != action && keys::parse(other) == key;
        if self.keybinds.iter().any(used) {
            return false;
        }
        self.keybinds.insert(action.to_string(), combo);
        shortcuts::save_keybinds(&self.keybinds);
        self.register_hotkeys();
        true
    }

    pub fn reset_shortcuts(&mut self) {
        shortcuts::reset_keybinds();
        self.keybinds = shortcuts::default_keybinds();
        self.register_hotkeys();
    }

    pub(super) fn handle_action(&mut self, ctx: &egui::Context, a: Action) {
        match a {
            Action::MoveUp => move_window(ctx, 0.0, -1.0),
            Action::MoveDown => move_window(ctx, 0.0, 1.0),
            Action::MoveLeft => move_window(ctx, -1.0, 0.0),
            Action::MoveRight => move_window(ctx, 1.0, 0.0),
            Action::ToggleVisibility => {} // se resuelve en el hilo de atajos (la ventana puede estar oculta)
            Action::ToggleClickThrough => {
                self.click_through = !self.click_through;
                ctx.request_repaint();
            }
            Action::ToggleMicrophone => self.toggle_microphone(),
            Action::NextStep => {
                if self.is_live() {
                    self.analyze_screen();
                }
            }
            Action::PreviousResponse => self.meeting.answers.previous(),
            Action::NextResponse => self.meeting.answers.next(),
            Action::ScrollUp => self.pending_scroll += 120.0,
            Action::ScrollDown => self.pending_scroll -= 120.0,
            Action::EmergencyErase => {
                platform::hide_window();
                self.close_session();
                // Con la ventana oculta no se puede avisar: si algo sigue en uso, se insiste antes de salir.
                let _ = (0..ERASE_TRIES).any(|_| settings::erase_everything());
                secure::exit(); // nada debe volver a escribir datos
            }
        }
    }
}

/// Mueve la ventana una décima parte de la pantalla, sin sacarla de ella.
fn move_window(ctx: &egui::Context, dx: f32, dy: f32) {
    let (window, monitor, minimized) = ctx.input(|i| {
        let v = i.viewport();
        (v.outer_rect, v.monitor_size, v.minimized)
    });
    let Some(window) = window else { return };
    if minimized == Some(true) {
        return; // minimizada no tiene sitio que mover
    }
    let step = monitor.map_or(80.0, |s| s.x.min(s.y) * 0.1);
    let mut to = (window.min.x + dx * step, window.min.y + dy * step);
    if let Some(area) = platform::work_area(ctx.pixels_per_point()) {
        to = platform::keep_inside(to, window.width(), area);
    }
    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(Pos2::new(to.0, to.1)));
}

/// Aviso de atajos ocupados, diciendo cuáles.
pub fn busy_shortcuts_message(lang: Lang, combos: &[String]) -> String {
    let mut combos: Vec<&str> = combos.iter().map(String::as_str).collect();
    combos.sort_unstable();
    format!(
        "{}: {}",
        lang.tr("Some shortcuts are used by another app"),
        combos.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_shortcut_is_named() {
        let msg = busy_shortcuts_message(Lang::Es, &["Ctrl+Shift+E".into(), "Ctrl+M".into()]);
        assert!(msg.ends_with(": Ctrl+M, Ctrl+Shift+E"), "{msg}");
    }
}
