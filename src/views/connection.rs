//! Conexión: la clave principal, el modelo y cómo conseguir una clave.
use crate::{
    app::{App, TestState, View},
    evals,
    ui::*,
};
use eframe::egui::{self, Align2, Sense, Stroke, StrokeKind, Vec2};

const KEYS_PAGE: &str = "https://aistudio.google.com/apikey";

impl App {
    pub(super) fn connection_ui(&mut self, ui: &mut egui::Ui) {
        self.page_title(
            ui,
            self.lang.tr("Connection"),
            Some(
                self.lang
                    .tr("Your key stays on this computer and is only sent to Google."),
            ),
        );
        scroll_flush(ui, self.win_right, "connection_scroll", |ui| {
            self.connection_card(ui);
            if self.test != TestState::Ok {
                ui.add_space(12.0);
                self.connection_help_card(ui);
            }
            ui.add_space(12.0);
            self.extra_keys_card(ui);
            ui.add_space(16.0);
        });
    }

    fn connection_card(&mut self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        card(ui, &pal, |ui| {
            caption(ui, &pal, lang.tr("Gemini API key"));
            ui.add_space(4.0);
            self.key_field(ui);
            if self.keys.missing_until.is_some() {
                // El borde rojo solo no dice qué falta.
                say(ui, lang.tr("Paste your key first."), 12.0, pal.red);
            }
            ui.add_space(8.0);
            let connected = self.test == TestState::Ok;
            let busy = self.test == TestState::Testing;
            let label = if busy {
                lang.tr("Testing...")
            } else {
                lang.tr("Test connection")
            };
            let width = Some(ui.available_width());
            if button(ui, &pal, None, label, !connected, width).clicked() && !busy {
                self.test_key();
            }
            if let TestState::Err(e) = &self.test {
                let short: String = e.chars().take(110).collect();
                ui.add_space(4.0);
                say(ui, short, 12.0, pal.red);
            }
            if self.test == TestState::Ok {
                self.model_picker(ui);
                self.preparation_status(ui);
                ui.add_space(14.0);
                if button(ui, &pal, None, lang.tr("Continue"), true, width).clicked() {
                    self.view = View::Home;
                }
            }
        });
    }

    /// La clave principal, con el botón de mostrarla dentro del campo.
    fn key_field(&mut self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        let width = ui.available_width();
        // El texto termina antes del botón: una clave larga no queda debajo.
        let margin = egui::Margin {
            right: 44,
            ..field_margin()
        };
        let edit = ui.add(
            egui::TextEdit::singleline(&mut self.creds.api_key)
                .password(!self.keys.show)
                .hint_text(lang.tr("Paste your key here"))
                .margin(margin)
                .desired_width(width),
        );
        if self.keys.missing_until.is_some() {
            ui.painter().rect_stroke(
                edit.rect.expand(1.0),
                9.0,
                Stroke::new(1.5, pal.red),
                StrokeKind::Outside,
            );
        }
        if edit.changed() {
            self.main_key_typed(ui.ctx());
        }
        let (icon, tip) = if self.keys.show {
            (ICON_HIDE, lang.tr("Hide key"))
        } else {
            (ICON_VIEW, lang.tr("Show key"))
        };
        let eye = IconAt {
            id: "show_key",
            icon,
            tip,
            color: pal.text,
            enabled: true,
        };
        let center = edit.rect.right_center() - Vec2::new(22.0, 0.0);
        let rect = egui::Rect::from_center_size(center, Vec2::splat(30.0));
        if eye.show(ui, &pal, rect).clicked() {
            self.keys.show = !self.keys.show;
        }
    }

    /// Lista para elegir: solo los modelos que sirven para la app, con el recomendado marcado.
    fn model_picker(&mut self, ui: &mut egui::Ui) {
        let usable = evals::usable(&self.evals.results, &self.models);
        if usable.is_empty() {
            return;
        }
        let current = &self.config.gemini_live_model;
        let options: Vec<(bool, String)> =
            usable.iter().map(|m| (m == current, m.clone())).collect();
        ui.add_space(10.0);
        caption(ui, &self.pal, self.lang.tr("Model"));
        // El primero de la lista es el recomendado.
        let tag = Some((0, self.lang.tr("Recommended")));
        let width = ui.available_width();
        if let Some(i) = combo_tagged(ui, &self.pal, "model", current, width, &options, tag) {
            self.choose_model(usable[i].clone(), true);
        }
    }

    /// Estado sencillo mientras la app prueba los modelos y elige uno (sin detalles técnicos).
    fn preparation_status(&self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        ui.add_space(8.0);
        let evals = &self.evals;
        // El aviso solo aparece mientras no hay ningún modelo listo (la primera vez); después se prueba en silencio.
        let first_time = evals::usable(&evals.results, &self.models).is_empty();
        if let Some((done, total)) = evals.progress.filter(|_| first_time) {
            let text = lang.tr("Getting the assistant ready... you can continue meanwhile.");
            caption(ui, &pal, text);
            ui.add_space(4.0);
            let size = Vec2::new(ui.available_width(), 6.0);
            progress_bar(ui, &pal, size, done as f32 / total.max(1) as f32);
        } else if preparation_failed(&evals.note, !first_time) {
            let text = lang.tr("The assistant could not finish getting ready. Try again later.");
            say(ui, text, 12.5, pal.amber);
        } else if !evals.results.is_empty() && evals::best(&evals.results, &self.models).is_none() {
            let text = lang.tr("Your key has no option that works with this app.");
            say(ui, text, 12.5, pal.amber);
        }
    }

    fn connection_help_card(&mut self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        card(ui, &pal, |ui| {
            card_title(ui, &pal, lang.tr("How to connect"));
            let steps = [
                lang.tr("Get a free key from Google AI Studio."),
                lang.tr("Paste it and press Test connection."),
                lang.tr("The app picks the best option for you."),
            ];
            for (i, step) in steps.into_iter().enumerate() {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 12.0, pal.hover);
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        i + 1,
                        semibold(12.0),
                        pal.text,
                    );
                    say(ui, step, 13.5, pal.text);
                });
                ui.add_space(4.0);
            }
            ui.add_space(6.0);
            let width = Some(ui.available_width());
            let label = lang.tr("Open Google AI Studio");
            let clicked = button(ui, &pal, None, label, false, width).clicked();
            if clicked && webbrowser::open(KEYS_PAGE).is_err() {
                self.show_toast(KEYS_PAGE); // sin navegador que la abra, al menos se ve la dirección
            }
        });
    }
}

/// El aviso de preparación fallida solo tiene sentido si no quedó ningún modelo utilizable.
fn preparation_failed(note: &str, ready: bool) -> bool {
    !note.is_empty() && !ready
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_slow_model_is_not_a_failed_preparation() {
        assert!(
            !preparation_failed("tiempo agotado", true),
            "ya hay con qué responder"
        );
        assert!(preparation_failed("tiempo agotado", false));
        assert!(!preparation_failed("", false));
    }
}
