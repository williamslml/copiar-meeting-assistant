//! Borrar del historial.
use super::*;
use crate::clock;

impl App {
    pub fn delete_session(&mut self, i: usize) {
        if history::delete_session(&self.history.list[i].session_id) {
            self.history.list.remove(i);
            self.history.found.removed(i);
        } else {
            self.show_toast(
                self.lang
                    .tr("Could not delete. Close the program using the file."),
            );
        }
    }

    /// Borra una sola reunión de una sesión.
    pub fn delete_from_session(&mut self, i: usize, tab: HistoryTab, k: usize) {
        let session = &mut self.history.list[i];
        match tab {
            HistoryTab::Talk => {
                session.conversation_history.remove(k);
            }
            HistoryTab::Screen => {
                session.screen_analysis_history.remove(k);
            }
        }
        session.last_updated = clock::now_ms();
        // Puede que la sesión ya no coincida con lo buscado.
        self.history.found = Default::default();
        // Las sesiones de ejemplo (variable de pruebas) no se escriben en disco.
        if crate::dev::dev_var("COPIAR_DEMO").is_none() {
            history::save_session(session);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{gemini::Endpoint, testing::app_data};

    #[test]
    fn a_meeting_or_its_whole_session_is_deleted_from_disk() {
        let _data = app_data();
        let mut session = history::Session::new("interview", "");
        session.add_turn("uno", "1");
        session.add_turn("dos", "2");
        session.add_screen("Pantalla".into(), "Una tabla", "modelo".into());
        history::save_session(&session);
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, |_, _, _, _| System::fake(Endpoint::google())).unwrap();
        app.history.list = history::load_sessions();

        app.delete_from_session(0, HistoryTab::Talk, 0);
        app.delete_from_session(0, HistoryTab::Screen, 0);
        let saved = &history::load_sessions()[0];
        assert_eq!(saved.conversation_history.len(), 1);
        assert_eq!(saved.conversation_history[0].transcription, "dos");
        assert!(saved.screen_analysis_history.is_empty());

        app.delete_session(0);
        assert!(app.history.list.is_empty() && history::load_sessions().is_empty());
    }
}
