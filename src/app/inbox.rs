//! Qué se hace con cada evento de los hilos de fondo.
use super::*;
use crate::{
    events::{next_id, SessionEnd},
    platform,
};

impl App {
    pub(crate) fn handle_event(&mut self, ctx: &egui::Context, ev: Ev) {
        match ev {
            Ev::Status(status) => self.on_status(status),
            Ev::Heard(text) => match self.call_mut() {
                Some(call) => call.said = text,
                None => self.meeting.heard = text,
            },
            Ev::Exchange { said, reply } => self.on_exchange(&said, &reply),
            Ev::UserSaid { at, text } => self.record(|s| s.add_user_words(at, &text)),
            Ev::MicrophoneFailed(advice) => self.on_microphone_failed(advice),
            Ev::Response { id, request, text } => self.on_response(id, request, text),
            Ev::Turn {
                id,
                transcription,
                response,
                heard,
            } => {
                self.meeting.saved(id);
                self.record(|s| {
                    if let Some(at) = heard {
                        s.add_turn(&transcription, &response);
                        s.answered_after(at);
                    } else {
                        s.add_asked(&transcription, &response);
                    }
                });
            }
            Ev::Analysis {
                id,
                with_screen,
                prompt,
                response,
                model,
            } => {
                self.meeting.saved(id);
                models::prefer(&mut self.vision_models, &model);
                self.record(|s| {
                    if with_screen {
                        s.add_screen(prompt, &response, model);
                    } else {
                        s.add_asked(&prompt, &response);
                    }
                });
            }
            Ev::AnalysisDone(id) => {
                self.meeting.release(id);
                self.meeting.saved(id); // un aviso de fallo no es una respuesta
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
            Ev::FilesChosen { erased, paths } => {
                if erased == self.erase_no {
                    self.add_attachment_paths(paths);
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
            Ev::Summary { session, found } => self.on_summary(session, found),
            Ev::Exported { file, error } => self.on_exported(&file, error),
            Ev::Shortcut(action) => self.handle_action(ctx, action),
            Ev::ClickThroughOff => {
                self.click_through = false;
                platform::show_window();
            }
            Ev::NewVersion { erased, version } => {
                if erased == self.erase_no {
                    self.newer = Some(version);
                }
            }
            Ev::Quit => {
                self.close_session();
                self.flush_prefs();
                crate::secure::exit();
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

    fn on_response(&mut self, id: u64, request: Option<u64>, text: String) {
        if let Some(request) = request {
            self.meeting.release(request);
        }
        if self.meeting.record.is_some() && !self.meeting.unsaved.contains(&id) {
            self.meeting.unsaved.push(id);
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
        if self.call().is_some() {
            return self.on_practice_lost(reason);
        }
        self.meeting.pending.take_if(|p| p.live); // la que va por HTTP sí llegará
        let text = self.lang.tr(reason.advice());
        self.meeting
            .answers
            .put(next_id(), &self.meeting.heard, text.to_string());
    }
}
