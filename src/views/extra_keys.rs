//! Claves de otras cuentas: cuando la cuota de una se agota, la sesión sigue con la siguiente.
//! Cada una es una fila plegada, para que cinco claves no llenen la pantalla.
use crate::{
    app::{forget_typed_text, App, TestState},
    evals, settings,
    settings::ExtraKey,
    ui::*,
};
use eframe::egui::{self, RichText, Sense};

/// Lo que se hizo con una de las claves.
enum KeyAction {
    Typed,
    ChoseModel,
    Test,
    Up,
    Remove,
}

impl App {
    pub(super) fn extra_keys_card(&mut self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        let mut keys = std::mem::take(&mut self.creds.extra);
        let mut done = None;
        let mut add = false;
        card(ui, &pal, |ui| {
            card_title(ui, &pal, lang.tr("More keys (one per account)"));
            hint(
                ui,
                &pal,
                lang.tr(
                    "When a key runs out of free quota, the session continues with the next one.",
                ),
            );
            for (i, key) in keys.iter_mut().enumerate() {
                ui.push_id(("extra_key", i), |ui| {
                    if let Some(action) = self.extra_key(ui, i, key) {
                        done = Some((i, action));
                    }
                });
            }
            ui.add_space(10.0);
            if keys.len() < settings::MAX_KEYS - 1 {
                let width = Some(ui.available_width());
                add = button(ui, &pal, None, lang.tr("Add key"), false, width).clicked();
            }
        });
        self.creds.extra = keys;
        if let Some((i, action)) = done {
            self.apply_key_action(ui.ctx(), i, action);
        }
        if add {
            self.creds.extra.push(ExtraKey::default());
            self.keys.open = Some(self.creds.extra.len() - 1);
            self.keys.reveal = true;
            ui.ctx().request_repaint();
            settings::save_credentials(&self.creds);
        }
    }

    fn apply_key_action(&mut self, ctx: &egui::Context, i: usize, action: KeyAction) {
        match action {
            KeyAction::Typed => return self.creds_typed(ctx),
            KeyAction::Test => {
                let key = self.creds.extra[i].api_key.clone();
                return self.test_extra_key(&key);
            }
            KeyAction::ChoseModel => {}
            KeyAction::Up => self.creds.extra.swap(i, i - 1),
            KeyAction::Remove => {
                self.creds.extra.remove(i);
            }
        }
        // Las posiciones cambiaron: nada queda abierto sobre otra clave.
        if matches!(action, KeyAction::Up | KeyAction::Remove) {
            self.keys.open = None;
            forget_typed_text(ctx);
        }
        settings::save_credentials(&self.creds);
    }

    fn extra_key(&mut self, ui: &mut egui::Ui, i: usize, key: &mut ExtraKey) -> Option<KeyAction> {
        ui.add_space(6.0);
        divider(ui, &self.pal);
        ui.add_space(4.0);
        let open = self.keys.open == Some(i);
        let mut action = self.extra_key_header(ui, i, &key.title(i, self.lang), open);
        if open {
            action = self.extra_key_fields(ui, key).or(action);
            ui.add_space(6.0);
            if std::mem::take(&mut self.keys.reveal) {
                ui.scroll_to_rect(ui.min_rect(), None);
            }
        }
        action
    }

    fn extra_key_header(
        &mut self,
        ui: &mut egui::Ui,
        i: usize,
        title: &str,
        open: bool,
    ) -> Option<KeyAction> {
        let (pal, lang) = (self.pal, self.lang);
        let mut action = None;
        ui.horizontal(|ui| {
            let chevron = if open { ICON_CHEVRON } else { ICON_RIGHT };
            let arrow =
                icon_button(ui, &pal, chevron, 32.0).on_hover_text(lang.tr("Show or hide details"));
            let label = ui.add(
                egui::Label::new(RichText::new(title).size(14.0))
                    .selectable(false)
                    // Solo para el ratón: con el teclado se abre con la flecha, que muestra el foco.
                    .sense(Sense::CLICK),
            );
            if arrow.clicked() || label.clicked() {
                self.keys.open = (!open).then_some(i);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button(ui, &pal, ICON_DELETE, 32.0)
                    .on_hover_text(lang.tr("Remove key"))
                    .clicked()
                {
                    action = Some(KeyAction::Remove);
                }
                // La primera no puede subir: no se enseña una flecha muerta.
                if i > 0
                    && icon_button(ui, &pal, ICON_UP, 32.0)
                        .on_hover_text(lang.tr("Move up"))
                        .clicked()
                {
                    action = Some(KeyAction::Up);
                }
            });
        });
        action
    }

    fn extra_key_fields(&self, ui: &mut egui::Ui, key: &mut ExtraKey) -> Option<KeyAction> {
        let (pal, lang) = (self.pal, self.lang);
        let mut action = None;
        let field_name = |ui: &mut egui::Ui, text: &str| {
            ui.add_space(8.0);
            caption(ui, &pal, text);
        };
        field_name(ui, lang.tr("Name"));
        let name = egui::TextEdit::singleline(&mut key.name)
            .hint_text(lang.tr("For example, the account email"))
            .char_limit(30);
        let width = ui.available_width();
        if field(ui, name, width).changed() {
            action = Some(KeyAction::Typed);
        }
        let state = self.keys.tests.get(key.api_key.trim());
        field_name(ui, lang.tr("Gemini API key"));
        ui.horizontal(|ui| {
            let edit = egui::TextEdit::singleline(&mut key.api_key)
                .password(true)
                .hint_text(lang.tr("Paste your key here"));
            let width = ui.available_width() - 108.0;
            if field(ui, edit, width).changed() {
                action = Some(KeyAction::Typed);
            }
            let busy = state == Some(&TestState::Testing);
            let text = if busy {
                lang.tr("Testing...")
            } else {
                lang.tr("Test")
            };
            if button(ui, &pal, None, text, false, Some(96.0)).clicked() && !busy {
                action = Some(KeyAction::Test);
            }
        });
        match state {
            Some(TestState::Ok) => {
                say(ui, lang.tr("Connected"), 12.0, pal.green);
            }
            Some(TestState::Err(e)) => {
                say(ui, e, 12.0, pal.red);
            }
            _ => {}
        }
        let usable = evals::usable(&self.evals.results, &self.models);
        if !usable.is_empty() {
            field_name(ui, lang.tr("Model"));
            if self.spare_model(ui, key, &usable) {
                action = Some(KeyAction::ChoseModel);
            }
        }
        action
    }

    /// El modelo con el que se usa una clave: el de la principal u otro. Devuelve si cambió.
    fn spare_model(&self, ui: &mut egui::Ui, key: &mut ExtraKey, usable: &[String]) -> bool {
        let same = self.lang.tr("Same model as the main key");
        let mut options = vec![(key.model.is_empty(), same.to_string())];
        options.extend(usable.iter().map(|m| (*m == key.model, m.clone())));
        let shown = match key.model.as_str() {
            "" => same,
            model => model,
        };
        let width = ui.available_width();
        let Some(chosen) = combo(ui, &self.pal, "model", shown, width, &options) else {
            return false;
        };
        key.model = chosen
            .checked_sub(1)
            .map(|n| usable[n].clone())
            .unwrap_or_default();
        true
    }
}
