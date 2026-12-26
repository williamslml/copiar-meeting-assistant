//! Paso 1: cómo es la reunión, cómo se quiere la respuesta y la prueba de audio.
use crate::{app::App, audio::AudioCheck, profiles, settings::Preferences, ui::*};
use eframe::egui::{self, Vec2};

impl App {
    pub(super) fn session_card(&mut self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        card(ui, &pal, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0; // siete filas deben caber sin desplazar
            setting_row(ui, &pal, lang.tr("Profile"), None, |ui| {
                self.profile_select(ui);
            });
            let mut row = |ui: &mut egui::Ui, title, salt, options: &[_], field| {
                divider(ui, &pal);
                self.choice_row(ui, title, salt, options, field);
            };
            row(
                ui,
                lang.tr("Meeting language"),
                "meeting_lang",
                &[("en-US", "English"), ("es-US", "Español")],
                |p| &mut p.selected_language,
            );
            row(
                ui,
                lang.tr("Answer language"),
                "answer_language",
                &[
                    ("auto", lang.tr("Auto")),
                    ("es", "Español"),
                    ("en", "English"),
                ],
                |p| &mut p.answer_language,
            );
            row(
                ui,
                lang.tr("Response type"),
                "reply_length",
                &[
                    ("short", lang.tr("Short")),
                    ("medium", lang.tr("Medium")),
                    ("long", lang.tr("Long")),
                ],
                |p| &mut p.reply_length,
            );
            row(
                ui,
                lang.tr("Tone"),
                "tone",
                &[
                    ("default", lang.tr("Standard")),
                    ("formal", lang.tr("Professional")),
                    ("friendly", lang.tr("Friendly")),
                    ("human", lang.tr("Human")),
                    ("direct", lang.tr("Straightforward")),
                ],
                |p| &mut p.tone,
            );
            row(
                ui,
                lang.tr("Level"),
                "level",
                &[
                    ("standard", lang.tr("Standard")),
                    ("simple", lang.tr("Plain")),
                    ("technical", lang.tr("Technical")),
                ],
                |p| &mut p.level,
            );
            divider(ui, &pal);
            self.audio_test_row(ui);
        });
    }

    fn choice_row(
        &mut self,
        ui: &mut egui::Ui,
        title: &str,
        salt: &str,
        options: &[(&'static str, &str)],
        field: fn(&mut Preferences) -> &mut String,
    ) {
        let pal = self.pal;
        setting_row(ui, &pal, title, None, |ui| {
            self.pref_select(ui, salt, options, field);
        });
    }

    fn profile_select(&mut self, ui: &mut egui::Ui) {
        let selected = &self.prefs.selected_profile;
        let shown = profiles::label(&self.profiles, selected, self.lang);
        let all = profiles::all(&self.profiles, self.lang);
        let options: Vec<(bool, String)> = all
            .iter()
            .map(|(key, name)| (key == selected, name.clone()))
            .collect();
        if let Some(i) = combo(ui, &self.pal, "home_profile", &shown, CONTROL_W, &options) {
            self.prefs.selected_profile = all[i].0.clone();
            self.save_prefs();
        }
    }

    /// Comprobar antes de la reunión que la app oye el audio del sistema.
    fn audio_test_row(&mut self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        let running = self.audio_test.as_ref().map(|t| t.capture.level());
        let hint = match (running, self.audio_result) {
            (Some(_), _) => Some(lang.tr("Play something and watch the bar.")),
            (None, Some(result)) => Some(match result {
                AudioCheck::Heard => lang.tr("Audio is heard."),
                AudioCheck::TooQuiet => lang.tr("Too quiet to be picked up. Turn the volume up."),
                AudioCheck::Silent => lang.tr("Nothing was heard. Check your output device."),
                AudioCheck::NoDevice => lang.tr("Could not open the audio output. Check that speakers or headphones are connected and free."),
            }),
            (None, None) => None,
        };
        setting_row(ui, &pal, lang.tr("Test audio"), hint, |ui| {
            let width = Some(CONTROL_W);
            if let Some(level) = running {
                if button(ui, &pal, None, lang.tr("Stop"), false, width).clicked() {
                    self.stop_audio_test();
                }
                progress_bar(ui, &pal, Vec2::new(90.0, 8.0), level * 8.0);
            } else if button(ui, &pal, None, lang.tr("Test"), false, width).clicked() {
                self.start_audio_test();
            }
        });
    }
}
