//! Guardar lo escrito y borrarlo todo.
use super::*;

/// Silencio al teclado tras el que se guarda lo escrito (cifrar en cada tecla traba la interfaz).
const TYPING_PAUSE: Duration = Duration::from_millis(600);

impl App {
    pub fn save_prefs(&self) {
        settings::save_prefs(&self.prefs);
    }

    /// Se escribió en un campo de las preferencias o de las claves: se guarda tras una pausa.
    pub fn prefs_typed(&mut self, ctx: &egui::Context) {
        self.prefs_dirty = Some(Instant::now());
        ctx.request_repaint_after(TYPING_PAUSE);
    }

    pub fn creds_typed(&mut self, ctx: &egui::Context) {
        self.creds_dirty = Some(Instant::now());
        ctx.request_repaint_after(TYPING_PAUSE);
    }

    /// Guarda ya las claves.
    pub fn save_creds(&mut self) {
        self.creds_dirty = None;
        settings::save_credentials(&self.creds);
    }

    /// Vuelven los ajustes y los atajos de fábrica.
    pub fn restore_settings(&mut self, ctx: &egui::Context) {
        self.prefs = settings::restored_prefs(&self.prefs);
        self.save_prefs();
        self.reset_shortcuts();
        self.apply_theme(ctx);
        self.apply_icons(ctx);
        self.settings_msg = self.lang.tr("Settings restored").to_string();
    }

    /// Guarda ya lo que estaba esperando a que se dejara de escribir.
    pub(super) fn flush_prefs(&mut self) {
        if self.prefs_dirty.take().is_some() {
            settings::save_prefs(&self.prefs);
        }
        if self.creds_dirty.is_some() {
            self.save_creds();
        }
    }

    pub(super) fn save_after_typing(&mut self) {
        if typing_paused([self.prefs_dirty, self.creds_dirty], Instant::now()) {
            self.flush_prefs();
        }
    }

    /// Borra los datos del disco y también todo lo que había en memoria, para que nada se vuelva a escribir.
    pub fn erase_all(&mut self, ctx: &egui::Context) {
        self.forget_evaluation();
        self.prefs_dirty = None;
        self.creds_dirty = None;
        self.erase_no += 1;
        self.meeting.record = None; // nada se vuelve a guardar
        self.close_session();
        self.forget_summaries();
        forget_typed_text(ctx);
        if !settings::erase_everything() {
            self.show_toast(
                self.lang
                    .tr("Some files are in use and could not be deleted"),
            );
        }
        self.config = settings::load_config();
        self.creds = settings::load_credentials();
        self.prefs = settings::load_prefs();
        self.keybinds = shortcuts::load_keybinds();
        self.lang = Lang::from_key(&self.prefs.ui_language);
        self.profiles.clear();
        self.attachments.clear();
        self.models.clear();
        self.vision_models.clear();
        self.transcription_model = None;
        self.test = TestState::Idle;
        self.evals = Evaluation::default();
        self.keys = KeysScreen::default();
        self.files = FilesCard::default();
        self.profile = ProfilesScreen::default();
        self.history = HistoryScreen {
            request: self.history.request + 1, // una lectura en curso ya no vale
            ..Default::default()
        };
        self.home.step = 0;
        self.home.practice = false;
        self.text_input.clear();
        self.settings_msg.clear();
        self.newer = None;
        self.confirm_delete_all = false;
        self.confirm_microphone = false;
        self.window.icons_dirty = true;
        self.register_hotkeys();
        self.apply_theme(ctx);
    }
}

/// ¿Hay algo escrito sin guardar y ya se dejó de teclear?
fn typing_paused(pending: [Option<Instant>; 2], now: Instant) -> bool {
    pending
        .into_iter()
        .flatten()
        .any(|t| now.saturating_duration_since(t) >= TYPING_PAUSE)
}

/// Lo escrito en los campos queda en la memoria de egui (Ctrl+Z): al borrar todo, se olvida.
pub fn forget_typed_text(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove_by_type::<egui::widgets::text_edit::TextEditState>());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_text_is_saved_only_after_a_pause() {
        let now = Instant::now();
        let paused = now + TYPING_PAUSE;
        assert!(!typing_paused([None, None], paused));
        assert!(!typing_paused([None, Some(now)], now));
        // Preferencias y claves esperan igual.
        assert!(typing_paused([None, Some(now)], paused));
        assert!(typing_paused([Some(now), None], paused));
    }

    #[test]
    fn erasing_everything_forgets_the_undo_history_of_the_fields() {
        use egui::widgets::text_edit::TextEditState;
        let ctx = egui::Context::default();
        let id = egui::Id::unique("api_key");
        TextEditState::default().store(&ctx, id);
        forget_typed_text(&ctx);
        assert!(TextEditState::load(&ctx, id).is_none());
    }
}
