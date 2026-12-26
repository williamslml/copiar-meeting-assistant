//! Atajos: verlos y cambiarlos.
use crate::{
    app::App,
    keys::{self, Captured},
    shortcuts::{self, Shortcut},
    ui::*,
};
use eframe::egui::{self, Align2, Event, FontId, Key, Pos2, Sense, Vec2};

impl App {
    pub(super) fn shortcuts_ui(&mut self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        self.capture_shortcut(ui.ctx());
        let about = lang.tr("Click a shortcut to change it. Esc cancels.");
        self.page_title(ui, lang.tr("Shortcuts"), Some(about));
        scroll_flush(ui, self.win_right, "help_scroll", |ui| {
            card(ui, &pal, |ui| {
                for (i, shortcut) in shortcuts::ALL.iter().enumerate() {
                    if i > 0 {
                        divider(ui, &pal);
                    }
                    if self.shortcut_row(ui, shortcut) {
                        self.capturing_keybind = Some(shortcut.key.to_string());
                    }
                }
            });
            ui.add_space(10.0);
            if button(ui, &pal, None, lang.tr("Reset to defaults"), false, None).clicked() {
                self.reset_shortcuts();
            }
            ui.add_space(16.0);
        });
    }

    fn shortcut_row(&self, ui: &mut egui::Ui, shortcut: &Shortcut) -> bool {
        let (pal, lang) = (self.pal, self.lang);
        let size = Vec2::new(ui.available_width(), 42.0);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        let around = rect.expand2(Vec2::new(8.0, 0.0));
        focus_ring(ui, &pal, &resp, around, CONTROL_RADIUS);
        let capturing = self.capturing_keybind.as_deref() == Some(shortcut.key);
        if resp.hovered() || capturing {
            let fill = pal.hover.gamma_multiply(0.6);
            ui.painter().rect_filled(around, CONTROL_RADIUS, fill);
        }
        let middle = rect.center().y;
        ui.painter().text(
            Pos2::new(rect.min.x, middle),
            Align2::LEFT_CENTER,
            lang.tr(shortcut.label),
            FontId::proportional(14.0),
            pal.text,
        );
        if capturing {
            ui.painter().text(
                Pos2::new(rect.max.x, middle),
                Align2::RIGHT_CENTER,
                lang.tr("Press keys..."),
                FontId::proportional(13.0),
                pal.accent,
            );
        } else if let Some(combo) = self.keybinds.get(shortcut.key) {
            paint_keycaps(ui, &pal, rect.max.x, middle, combo);
        }
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    }

    /// Mientras se cambia un atajo, la siguiente combinación pulsada es la nueva.
    fn capture_shortcut(&mut self, ctx: &egui::Context) {
        let Some(name) = self.capturing_keybind.clone() else {
            return;
        };
        let captured = match pressed(ctx) {
            None => return,
            Some(Pressed::Key(Key::Escape, _)) => {
                self.capturing_keybind = None;
                return;
            }
            Some(Pressed::Key(key, modifiers)) => keys::capture(key, modifiers),
            Some(Pressed::Clipboard) => Captured::Unsupported,
        };
        let lang = self.lang;
        let problem = match captured {
            Captured::Combo(combo) => {
                if self.set_shortcut(&name, combo) {
                    self.capturing_keybind = None;
                    return;
                }
                lang.tr("That shortcut is already in use")
            }
            Captured::NeedsModifier => lang.tr("Add Ctrl or Alt to the key"),
            Captured::AltGr => lang.tr("AltGr sends Ctrl+Alt, so this shortcut would stop you from typing symbols like @. Use another one."),
            Captured::Unsupported => lang.tr("That key cannot be used"),
        };
        self.show_toast(problem);
    }
}

enum Pressed {
    Key(Key, egui::Modifiers),
    /// Ctrl+C, Ctrl+X y Ctrl+V no llegan como tecla, sino como estas órdenes.
    Clipboard,
}

fn pressed(ctx: &egui::Context) -> Option<Pressed> {
    ctx.input(|i| {
        i.events.iter().find_map(|event| match event {
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => Some(Pressed::Key(*key, *modifiers)),
            Event::Copy | Event::Cut | Event::Paste(_) => Some(Pressed::Clipboard),
            _ => None,
        })
    })
}
