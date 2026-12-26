//! Qué se hace con cada evento de los hilos de fondo.
use super::*;
use crate::{
    events::{next_id, SessionEnd},
    platform,
};

impl App {
    pub(super) fn handle_event(&mut self, ctx: &egui::Context, ev: Ev) {
        match ev {
            Ev::Status(status) => self.on_status(status),
            Ev::Heard(text) => self.meeting.heard = text,
            Ev::Response { id, text } => self.on_response(id, text),
            Ev::Turn {
                transcription,
                response,
            } => {
                self.meeting.unsaved = None;
                self.record(|s| s.add_turn(&transcription, &response));
            }
            Ev::ScreenAnalysis {
                prompt,
                response,
                model,
            } => {
                self.meeting.unsaved = None;
                models::prefer(&mut self.vision_models, &model);
                self.record(|s| s.add_screen(prompt, &response, model));
            }
            Ev::AnalysisDone => {
                self.meeting.analyzing = false;
                self.meeting.unsaved = None; // un aviso de fallo no es una respuesta
            }
            Ev::FrameSent => self.meeting.last_frame = Some(Instant::now()),
            Ev::KeySwitched(name) => self.on_key_switched(name),
            Ev::ReconnectFailed(reason) => self.on_session_lost(reason),
            Ev::Models { key, found } => self.on_models(&key, found),
            Ev::KeyTested { key, error } => self.on_key_tested(key, error),
            Ev::Eval(result) => self.on_eval(result),
            Ev::EvalDone => self.evals.progress = None,
            Ev::Sessions { request, found } => {
                if request == self.history.request {
                    self.history.list = found;
                    self.history.loading = false;
                }
            }
            Ev::Attachments {
                erased,
                found,
                errors,
            } => {
                if erased == self.erase_no {
                    self.on_attachments(found, errors);
                }
            }
            Ev::Shortcut(action) => self.handle_action(ctx, action),
            Ev::ClickThroughOff => {
                self.click_through = false;
                platform::show_window();
            }
            Ev::Quit => {
                self.end_session();
                self.flush_prefs();
                std::process::exit(0);
            }
        }
    }

    fn on_status(&mut self, status: Status) {
        // Este aviso lo taparía enseguida el estado "Escuchando": se muestra también flotando.
        if status == Status::NoSearch {
            self.show_toast(&status.text(self.lang));
        }
        self.meeting.status = status;
    }

    fn on_response(&mut self, id: u64, text: String) {
        self.meeting.analyzing = false;
        if self.meeting.record.is_some() {
            self.meeting.unsaved = Some(id);
        }
        self.meeting.answers.put(id, &self.meeting.heard, text);
    }

    fn on_key_switched(&mut self, name: String) {
        let name = if name.is_empty() {
            self.lang.tr("Main key").to_string()
        } else {
            name
        };
        self.show_toast(&format!("{} {name}", self.lang.tr("Now using:")));
        self.meeting.key_in_use = Some(name);
    }

    /// La sesión se acabó sola: lo que se estaba esperando ya no va a llegar.
    fn on_session_lost(&mut self, reason: SessionEnd) {
        self.meeting.analyzing = false;
        let text = self.lang.tr(match reason {
            SessionEnd::Quota => "Gemini quota exhausted. Try again later or choose another model.",
            SessionEnd::Network => "The connection was lost. Start the session again.",
        });
        self.meeting
            .answers
            .put(next_id(), &self.meeting.heard, text.to_string());
    }
}
