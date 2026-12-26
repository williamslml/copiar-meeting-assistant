//! Guardar y borrar los perfiles propios.
use super::*;
use crate::{clock, profiles::CustomProfile, prompts};

impl App {
    pub fn delete_profile(&mut self, i: usize) {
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

    /// Guarda el formulario; si algo no vale, sigue abierto y dice qué.
    pub fn save_profile(&mut self, form: ProfileForm) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{gemini::Endpoint, testing::app_data};

    fn form(id: Option<String>, name: &str) -> ProfileForm {
        ProfileForm {
            id,
            name: name.into(),
            instructions: " Responde breve. ".into(),
        }
    }

    #[test]
    fn own_profiles_are_saved_edited_and_deleted() {
        let _data = app_data();
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, |_, _, _, _| System::fake(Endpoint::google())).unwrap();
        app.save_profile(form(None, "  "));
        assert!(app.profile.error.is_some() && app.profile.form.is_some());

        app.save_profile(form(None, " Soporte "));
        assert!(app.profile.error.is_none());
        let id = app.profiles[0].id.clone();
        app.save_profile(form(Some(id.clone()), "Ayuda"));
        let saved = profiles::load();
        assert_eq!(saved.len(), 1);
        assert_eq!(
            (saved[0].name.as_str(), saved[0].instructions.as_str()),
            ("Ayuda", "Responde breve.")
        );

        // Borrar el elegido vuelve al primero de los incluidos y cierra su formulario.
        app.prefs.selected_profile = profiles::key_of(&app.profiles[0]);
        app.profile.form = Some(form(Some(id), "Ayuda"));
        app.delete_profile(0);
        assert!(profiles::load().is_empty() && app.profile.form.is_none());
        assert_eq!(
            settings::load_prefs().selected_profile,
            prompts::PROFILES[0].key
        );
    }
}
