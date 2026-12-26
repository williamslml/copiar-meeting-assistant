//! Bienvenida: el idioma y el botón para empezar.
use crate::{app::App, i18n::Lang, logo::Part, ui::*};
use eframe::egui::{self, Rect, Sense, Vec2};

impl App {
    pub(super) fn onboarding_ui(&mut self, ui: &mut egui::Ui, full: Rect) {
        let (pal, lang) = (self.pal, self.lang);
        // Con la ventana baja se reducen el logo y las separaciones para que todo quepa.
        let short = full.height() < 580.0;
        let gap = |big: f32| if short { big * 0.4 } else { big };
        let size = Vec2::new(
            480.0_f32.min(full.width() - 40.0),
            full.height() - if short { 56.0 } else { 90.0 },
        );
        let body = Rect::from_center_size(full.center() + Vec2::new(0.0, 8.0), size);
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(gap(24.0));
                let width = if short { 120.0 } else { 200.0 };
                let size = Vec2::new(width, self.logo.height(Part::Full, width));
                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                self.logo
                    .paint(ui.painter(), rect.center_top(), width, Part::Full, pal.text);
                ui.add_space(gap(18.0));
                say(ui, lang.tr("Your real-time AI copilot that listens, watches and gives you clarity and instant answers, adapting to any situation."), 15.0, pal.secondary);
                ui.add_space(gap(24.0));
                hint(ui, &pal, "Language / Idioma");
                self.language_choice(ui);
                ui.add_space(gap(22.0));
                if button(ui, &pal, None, lang.tr("Get started"), true, Some(260.0)).clicked() {
                    self.finish_onboarding();
                }
            });
        });
    }

    /// El idioma elegido aquí vale también para la reunión.
    fn language_choice(&mut self, ui: &mut egui::Ui) {
        let mut chosen = self.lang;
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() - 208.0).max(0.0) / 2.0);
            let options = [(Lang::En, "English"), (Lang::Es, "Español")];
            segmented(ui, &self.pal, &mut chosen, &options);
        });
        if chosen != self.lang {
            self.prefs.selected_language = match chosen {
                Lang::Es => "es-US".into(),
                Lang::En => "en-US".into(),
            };
            self.set_lang(chosen);
        }
    }
}
