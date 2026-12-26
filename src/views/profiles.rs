//! Perfiles: los propios, con su formulario, y los incluidos.
use crate::{
    app::{App, ProfileForm},
    clock,
    profiles::{self, CustomProfile},
    prompts,
    ui::*,
};
use eframe::egui::{self, RichText, Vec2};

const ROW_H: f32 = 44.0;

enum ProfileAction {
    Edit,
    AskDelete,
    Answer(Confirm),
}

impl App {
    pub(super) fn profiles_ui(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        let about = lang.tr("Create your own and choose it in Get Started.");
        self.page_title(ui, lang.tr("Profiles"), Some(about));
        scroll_flush(ui, self.win_right, "profiles_scroll", |ui| {
            if let Some(form) = self.profile.form.take() {
                self.profile_form(ui, form);
                ui.add_space(12.0);
            }
            self.own_profiles_card(ui);
            ui.add_space(12.0);
            self.included_profiles_card(ui);
            ui.add_space(16.0);
        });
    }

    fn own_profiles_card(&mut self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        card(ui, &pal, |ui| {
            ui.horizontal(|ui| {
                card_title(ui, &pal, lang.tr("My profiles"));
                if self.profile.form.is_some() {
                    return;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = lang.tr("New profile");
                    if button(ui, &pal, None, label, true, Some(150.0)).clicked() {
                        self.edit_profile(ProfileForm::default());
                        self.profile.confirm_delete = None;
                    }
                });
            });
            ui.add_space(4.0);
            if self.profiles.is_empty() {
                let text = lang.tr("You have not created any profile yet.");
                ui.label(RichText::new(text).color(pal.muted));
            }
            // La acción se aplica al terminar de pintar la lista.
            let mut done = None;
            for (i, profile) in self.profiles.iter().enumerate() {
                if i > 0 {
                    divider(ui, &pal);
                }
                if let Some(action) = self.own_profile_row(ui, profile) {
                    done = Some((i, action));
                }
            }
            if let Some((i, action)) = done {
                self.apply_profile_action(i, action);
            }
        });
    }

    fn own_profile_row(&self, ui: &mut egui::Ui, p: &CustomProfile) -> Option<ProfileAction> {
        let (pal, lang) = (self.pal, self.lang);
        let size = Vec2::new(ui.available_width(), ROW_H);
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        ui.allocate_ui_with_layout(size, layout, |ui| {
            let action = if self.profile.confirm_delete.as_ref() == Some(&p.id) {
                confirm_delete(ui, &pal, lang, 14.0).map(ProfileAction::Answer)
            } else {
                let delete =
                    icon_button(ui, &pal, ICON_DELETE, 32.0).on_hover_text(lang.tr("Delete"));
                let edit = icon_button(ui, &pal, ICON_EDIT, 32.0).on_hover_text(lang.tr("Edit"));
                if delete.clicked() {
                    Some(ProfileAction::AskDelete)
                } else {
                    edit.clicked().then_some(ProfileAction::Edit)
                }
            };
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let first_line = p.instructions.lines().next().unwrap_or_default();
                name_and_about(ui, &pal, &p.name, 14.0, first_line);
            });
            action
        })
        .inner
    }

    fn apply_profile_action(&mut self, i: usize, action: ProfileAction) {
        match action {
            ProfileAction::AskDelete => {
                self.profile.confirm_delete = Some(self.profiles[i].id.clone());
            }
            ProfileAction::Edit => {
                let p = self.profiles[i].clone();
                self.edit_profile(ProfileForm {
                    id: Some(p.id),
                    name: p.name,
                    instructions: p.instructions,
                });
            }
            ProfileAction::Answer(answer) => {
                if answer == Confirm::Delete {
                    self.delete_profile(i);
                }
                self.profile.confirm_delete = None;
            }
        }
    }

    fn edit_profile(&mut self, form: ProfileForm) {
        self.profile.form = Some(form);
        self.profile.error = None;
    }

    fn delete_profile(&mut self, i: usize) {
        let removed = self.profiles.remove(i);
        profiles::save(&self.profiles);
        // Si era el elegido, se vuelve al primero de los incluidos.
        if self.prefs.selected_profile == profiles::key_of(&removed) {
            self.prefs.selected_profile = prompts::PROFILES[0].key.to_string();
            self.save_prefs();
        }
        let editing = self.profile.form.as_ref().and_then(|f| f.id.as_ref());
        if editing == Some(&removed.id) {
            self.profile.form = None;
        }
    }

    fn included_profiles_card(&self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        card(ui, &pal, |ui| {
            card_title(ui, &pal, lang.tr("Included"));
            ui.add_space(4.0);
            for (i, p) in prompts::PROFILES.iter().enumerate() {
                if i > 0 {
                    divider(ui, &pal);
                }
                let size = Vec2::new(ui.available_width(), ROW_H);
                let layout = egui::Layout::left_to_right(egui::Align::Center);
                ui.allocate_ui_with_layout(size, layout, |ui| {
                    name_and_about(ui, &pal, lang.tr(p.label), 14.0, lang.tr(p.about));
                });
            }
        });
    }

    /// Formulario para crear o editar un perfil. Sigue abierto hasta guardar o cancelar.
    fn profile_form(&mut self, ui: &mut egui::Ui, mut form: ProfileForm) {
        let (pal, lang) = (self.pal, self.lang);
        let (mut save, mut cancel) = (false, false);
        card(ui, &pal, |ui| {
            let title = if form.id.is_some() {
                lang.tr("Edit profile")
            } else {
                lang.tr("New profile")
            };
            card_title(ui, &pal, title);
            caption(ui, &pal, lang.tr("Name"));
            ui.add(
                egui::TextEdit::singleline(&mut form.name)
                    .char_limit(profiles::NAME_MAX)
                    .margin(field_margin())
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(8.0);
            caption(ui, &pal, lang.tr("Instructions"));
            ui.add(
                egui::TextEdit::multiline(&mut form.instructions)
                    .hint_text(lang.tr("How it should answer: role, tone and goal."))
                    .desired_rows(5)
                    .margin(field_margin())
                    .desired_width(f32::INFINITY),
            );
            if let Some(e) = self.profile.error {
                ui.add_space(4.0);
                say(ui, lang.tr(e), 12.5, pal.red);
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                save = button(ui, &pal, None, lang.tr("Save"), true, Some(130.0)).clicked();
                cancel = button(ui, &pal, None, lang.tr("Cancel"), false, Some(130.0)).clicked();
            });
        });
        if cancel {
            self.profile.error = None;
        } else if save {
            self.save_profile(form);
        } else {
            self.profile.form = Some(form);
        }
    }

    fn save_profile(&mut self, form: ProfileForm) {
        let editing = form.id.as_deref();
        self.profile.error =
            profiles::validate(&self.profiles, editing, &form.name, &form.instructions).err();
        if self.profile.error.is_some() {
            self.profile.form = Some(form);
            return;
        }
        let profile = CustomProfile {
            id: form.id.unwrap_or_else(|| clock::now_ms().to_string()),
            name: form.name.trim().to_string(),
            instructions: form.instructions.trim().to_string(),
        };
        match self.profiles.iter_mut().find(|p| p.id == profile.id) {
            Some(saved) => *saved = profile,
            None => self.profiles.push(profile),
        }
        profiles::save(&self.profiles);
        self.show_toast(self.lang.tr("Profile saved"));
    }
}
