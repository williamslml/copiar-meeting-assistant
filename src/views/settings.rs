//! Configuración: una tarjeta por tema.
use crate::{
    app::{App, View},
    i18n::Lang,
    settings::Preferences,
    theme::THEMES,
    ui::*,
    vision::ScreenMode,
};
use eframe::egui::{self, RichText};

impl App {
    pub(super) fn settings_ui(&mut self, ui: &mut egui::Ui) {
        self.page_title(ui, self.lang.tr("Settings"), None);
        let cards = [
            Self::capture_card,
            Self::microphone_card,
            Self::answers_card,
            Self::language_card,
            Self::icon_card,
            Self::appearance_card,
            Self::privacy_card,
        ];
        scroll_flush(ui, self.win_right, "settings_scroll", |ui| {
            let pal = self.pal;
            for (i, content) in cards.into_iter().enumerate() {
                if i > 0 {
                    ui.add_space(12.0);
                }
                card(ui, &pal, |ui| content(self, ui));
            }
            ui.add_space(16.0);
        });
    }

    fn capture_card(&mut self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        card_title(ui, &pal, lang.tr("Capture"));
        self.toggle_row(
            ui,
            lang.tr("Hide the window in screenshots"),
            Some(lang.tr("Turn off to be able to take screenshots of the app.")),
            |p| &mut p.content_protection,
        );
        divider(ui, &pal);
        let about = lang.tr("Quality of the screenshots sent for analysis.");
        setting_row(ui, &pal, lang.tr("Image quality"), Some(about), |ui| {
            let options = [
                ("low", lang.tr("Low")),
                ("medium", lang.tr("Medium")),
                ("high", lang.tr("High")),
            ];
            self.pref_select(ui, "quality", &options, |p| &mut p.selected_image_quality);
        });
    }

    /// Apagado de fábrica. Al activarlo se lee antes qué implica.
    fn microphone_card(&mut self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        card_title(ui, &pal, lang.tr("Microphone"));
        let just_asked = ui.make_persistent_id("microphone_just_asked");
        let title = lang.tr("Listen to my microphone too");
        let about = lang.tr("So the AI also knows what you said. It is only open during a session, and you can turn it off at any time.");
        setting_row(ui, &pal, title, Some(about), |ui| {
            let mut on = self.prefs.microphone;
            let resp = toggle(ui, &pal, &mut on);
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, true, on, title));
            if resp.changed() {
                if on {
                    self.confirm_microphone = !self.confirm_microphone;
                    ui.data_mut(|d| d.insert_temp(just_asked, true));
                } else {
                    self.deactivate_microphone();
                }
            }
        });
        if !self.confirm_microphone {
            return;
        }
        divider(ui, &pal);
        ui.add_space(6.0);
        for text in [
            "During a session your microphone will be open, and what you say will be sent to Google to turn it into text. Your words, not the audio, are kept in the history.",
            "Anyone near you can be heard. Follow the rules of your meeting and the law on recording conversations.",
            "Use headphones: with speakers, the app discards the other person's voice, but it can miss what you say at the same time.",
        ] {
            ui.label(RichText::new(lang.tr(text)).size(13.0));
            ui.add_space(4.0);
        }
        ui.horizontal_wrapped(|ui| {
            let activate = lang.tr("Activate microphone");
            if button(ui, &pal, Some(ICON_MIC), activate, true, None).clicked() {
                self.activate_microphone();
            }
            let cancel = button(ui, &pal, None, lang.tr("Cancel"), false, None);
            // En la ventana mínima, los botones quedan por debajo de la vista: se baja hasta ellos.
            if ui.data_mut(|d| d.remove_temp::<bool>(just_asked)).is_some() {
                cancel.scroll_to_me(None);
            }
            if cancel.clicked() {
                self.confirm_microphone = false;
            }
        });
    }

    fn answers_card(&mut self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        card_title(ui, &pal, lang.tr("Answers"));
        self.toggle_row(
            ui,
            lang.tr("Automatic answers"),
            Some(lang.tr("Answers on its own when the other person stops talking.")),
            |p| &mut p.realtime,
        );
        divider(ui, &pal);
        self.toggle_row(ui, lang.tr("Use Google Search in answers"), None, |p| {
            &mut p.google_search_enabled
        });
        divider(ui, &pal);
        self.toggle_row(
            ui,
            lang.tr("Save quota"),
            Some(lang.tr("Uses less per conversation so your free quota lasts longer. Applies to the next session.")),
            |p| &mut p.saving_mode,
        );
        divider(ui, &pal);
        self.toggle_row(
            ui,
            lang.tr("Summary when a session ends"),
            Some(lang.tr("Title, decisions, tasks and a follow-up draft, in History. Sends what was said and what you asked to Google and uses one request of your quota.")),
            |p| &mut p.session_summary,
        );
        divider(ui, &pal);
        let about =
            lang.tr("When the assistant looks at your screen. Auto sends it only when it helps.");
        setting_row(ui, &pal, lang.tr("Screen context"), Some(about), |ui| {
            let mut mode = ScreenMode::from_pref(&self.prefs.screen_mode);
            let options = [ScreenMode::Auto, ScreenMode::Always, ScreenMode::Never]
                .map(|mode| (mode, mode.label(lang)));
            if select(ui, &pal, "screen_ctx", &mut mode, &options) {
                self.set_screen_mode(mode);
            }
        });
        divider(ui, &pal);
        let about = lang.tr("Silence to wait before answering. Applies to the next session.");
        setting_row(ui, &pal, lang.tr("Reply delay"), Some(about), |ui| {
            let options = [
                (800, lang.tr("Fast")),
                (1200, lang.tr("Balanced")),
                (2000, lang.tr("Patient")),
            ];
            let mut delay = self.prefs.reply_delay_ms;
            if !options.iter().any(|(ms, _)| *ms == delay) {
                delay = Preferences::default().reply_delay_ms;
            }
            if select(ui, &pal, "reply_delay", &mut delay, &options) {
                self.prefs.reply_delay_ms = delay;
                self.save_prefs();
            }
        });
    }

    fn language_card(&mut self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        card_title(ui, &pal, lang.tr("Language"));
        setting_row(ui, &pal, lang.tr("App language"), None, |ui| {
            let mut chosen = lang;
            let options = [(Lang::En, "English"), (Lang::Es, "Español")];
            if select(ui, &pal, "app_lang", &mut chosen, &options) {
                self.set_lang(chosen);
            }
        });
    }

    fn appearance_card(&mut self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        card_title(ui, &pal, lang.tr("Appearance"));
        setting_row(ui, &pal, lang.tr("Theme"), None, |ui| {
            let options = THEMES.map(|(key, name)| (key, lang.tr(name)));
            if self.pref_select(ui, "theme", &options, |p| &mut p.theme) {
                self.apply_theme(ui.ctx());
            }
        });
        divider(ui, &pal);
        let value = self.prefs.window_solidity.to_string();
        setting_row(ui, &pal, lang.tr("Opacity"), Some(&value), |ui| {
            // Línea para arrastrar, del mismo ancho que los demás controles.
            ui.spacing_mut().slider_width = CONTROL_W;
            let slider =
                egui::Slider::new(&mut self.prefs.window_solidity, 0..=100).show_value(false);
            let r = ui.add_sized([CONTROL_W, 34.0], slider);
            focus_ring(ui, &pal, &r, r.rect, CONTROL_RADIUS);
            if r.drag_stopped() || (r.changed() && !r.dragged()) {
                self.save_prefs();
            }
        });
    }

    fn privacy_card(&mut self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        card_title(ui, &pal, lang.tr("Privacy and data"));
        self.toggle_row(
            ui,
            lang.tr("Announce new versions"),
            Some(
                lang.tr(
                    "On opening, asks GitHub for the latest version. None of your data is sent.",
                ),
            ),
            |p| &mut p.check_updates,
        );
        divider(ui, &pal);
        ui.add_space(6.0);
        // En la ventana mínima los cuatro elementos no caben en una fila.
        ui.horizontal_wrapped(|ui| {
            let restore = lang.tr("Restore all settings");
            if button(ui, &pal, None, restore, false, None).clicked() {
                self.restore_settings(ui.ctx());
            }
            self.delete_all_buttons(ui);
        });
        if !self.settings_msg.is_empty() {
            say(ui, &self.settings_msg, 12.0, pal.secondary);
        }
    }

    fn delete_all_buttons(&mut self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        let just_asked = ui.make_persistent_id("delete_all_just_asked");
        if !self.confirm_delete_all {
            let label = lang.tr("Delete all data");
            if button(ui, &pal, Some(ICON_DELETE), label, false, None).clicked() {
                self.confirm_delete_all = true;
                ui.data_mut(|d| d.insert_temp(just_asked, true));
            }
            return;
        }
        ui.label(RichText::new(lang.tr("This cannot be undone.")).color(pal.red));
        if button(ui, &pal, None, lang.tr("Confirm"), true, None).clicked() {
            self.erase_all(ui.ctx());
            self.view = View::Home;
        }
        let cancel = button(ui, &pal, None, lang.tr("Cancel"), false, None);
        // La pregunta puede añadir una fila por debajo de la vista: se baja hasta ella.
        if ui.data_mut(|d| d.remove_temp::<bool>(just_asked)).is_some() {
            cancel.scroll_to_me(None);
        }
        if cancel.clicked() {
            self.confirm_delete_all = false;
        }
    }
}
