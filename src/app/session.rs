//! Empezar y terminar una sesión, y lo que de ella queda en el historial.
use super::{connection::spares, *};
use crate::{
    events::next_id,
    gemini::{self, SessionParams},
    prompts, vision,
};
use std::sync::atomic::Ordering;

impl App {
    pub fn start_session(&mut self) {
        if self.creds.api_key.trim().is_empty() {
            self.warn_missing_key();
            self.view = View::Connection;
            return;
        }
        if self.config.gemini_live_model.is_empty() {
            self.view = View::Connection; // aún no se ha cargado la lista de modelos
            return;
        }
        self.save_creds();
        self.end_session();
        self.forget_evaluation(); // las pruebas de modelos gastarían la cuota que necesita la reunión
        self.stop_audio_test();
        let em = self.session_emitter();
        self.meeting = Meeting {
            status: Status::Connecting,
            record: Some(history::Session::new(
                &self.prefs.selected_profile,
                &self.prefs.custom_prompt,
            )),
            ..Default::default()
        };
        let session = Session::start(
            self.rt.handle(),
            em.clone(),
            self.session_params(),
            self.prefs.realtime,
            self.meeting.heard_log.clone(),
        );
        let capture = (self.system.listen)(session.sender(), self.prefs.reply_delay_ms);
        self.watch_screen(&session, &capture, em);
        self.record(|_| {});
        self.live = Some(Live {
            session,
            capture,
            started: Instant::now(),
            audio_checked: false,
        });
        self.view = View::Assistant;
        self.register_hotkeys();
    }

    /// Avisa, una vez, de que la salida de audio no se pudo abrir.
    pub(super) fn watch_audio(&mut self) {
        let Some(live) = self.live.as_mut().filter(|live| !live.audio_checked) else {
            return;
        };
        let Some(opened) = live.capture.opened() else {
            return;
        };
        live.audio_checked = true;
        if !opened {
            self.show_toast(self.lang.tr("Could not open the audio output; retrying"));
        }
    }

    fn session_params(&self) -> SessionParams {
        let key = self.creds.api_key.trim();
        let model = &self.config.gemini_live_model;
        SessionParams {
            base_url: self.system.google.live.clone(),
            saving: self.prefs.saving_mode,
            response_timeout: gemini::RESPONSE_TIMEOUT,
            min_rotate: gemini::MIN_ROTATE,
            spares: spares(&self.creds.extra, key, model, self.lang),
            api_key: key.to_string(),
            model: model.clone(),
            system_prompt: self.system_prompt(self.prefs.google_search_enabled),
            other_side: prompts::other_side(&self.prefs.selected_profile),
            language: self.prefs.selected_language.clone(),
            google_search: self.prefs.google_search_enabled,
            silence_ms: self.prefs.reply_delay_ms,
        }
    }

    /// Vigila la pantalla y envía fotogramas a la sesión cuando conviene (según el modo elegido).
    fn watch_screen(&self, session: &Session, capture: &Capture, em: Emitter) {
        self.screen_mode.store(
            ScreenMode::from_pref(&self.prefs.screen_mode).to_u8(),
            Ordering::Relaxed,
        );
        self.rt.spawn(vision::run(vision::Watch {
            tx: session.sender(),
            heard: self.meeting.heard_log.clone(),
            mode: self.screen_mode.clone(),
            paused: capture.paused_handle(),
            ready: session.ready_handle(),
            connections: session.connections_handle(),
            em,
            saving: self.prefs.saving_mode,
            grab: self.system.grab,
        }));
    }

    /// Modo de simulación: muestra la ventana de sesión con datos de ejemplo, sin clave ni conexión.
    pub fn start_simulation(&mut self) {
        let (question, answer) = match self.lang {
            Lang::Es => (
                "Cuéntame sobre tu experiencia con proyectos en la nube.",
                "**Resumen breve**\n\n- Trabajé 4 años migrando aplicaciones a la nube\n- Reduje los costos de infraestructura en un **30 %**\n- Lideré un equipo de 5 personas\n\nPuedo dar un ejemplo concreto si lo desean.",
            ),
            Lang::En => (
                "Tell me about your experience with cloud projects.",
                "**Short answer**\n\n- I spent 4 years migrating applications to the cloud\n- I cut infrastructure costs by **30%**\n- I led a team of 5 people\n\nI can give a concrete example if you like.",
            ),
        };
        self.meeting = Meeting {
            simulated: Some(Instant::now()),
            ..Default::default()
        };
        self.meeting.answers.put(next_id(), question, answer.into());
        self.view = View::Assistant;
    }

    pub(super) fn simulated_reply(&mut self, what: &str) {
        let text = match self.lang {
            Lang::Es => {
                format!("**Respuesta simulada**\n\nAquí aparecería la respuesta a «{what}».")
            }
            Lang::En => {
                format!("**Simulated reply**\n\nThe answer to “{what}” would appear here.")
            }
        };
        self.meeting.answers.put(next_id(), what, text);
        self.meeting.answers.last();
    }

    pub fn end_session(&mut self) {
        self.session_no.fetch_add(1, Ordering::SeqCst);
        self.click_through = false;
        let unsaved = self.meeting.unsaved_answers();
        if !unsaved.is_empty() {
            self.record(|s| unsaved.iter().for_each(|(q, a)| s.add_turn(q, a)));
        }
        // Quien sale, borra o abre el historial después cuenta con que ya está todo en su archivo.
        if let Some(saving) = self.meeting.saving.take() {
            let _ = saving.join();
        }
        self.meeting = Meeting::default();
        if let Some(live) = self.live.take() {
            live.capture.stop();
            live.session.close();
        }
        self.view = View::Home;
        self.register_hotkeys();
    }

    /// Anota algo en la sesión en curso y la guarda por detrás: una larga detendría la ventana.
    pub(super) fn record(&mut self, note: impl FnOnce(&mut history::Session)) {
        if let Some(session) = &mut self.meeting.record {
            note(session);
            let previous = self.meeting.saving.take();
            self.meeting.saving = Some(save_after(previous, session.clone()));
        }
    }

    /// Respuestas automáticas: sin escribir ni pulsar botones, responde cuando la otra persona termina de hablar.
    pub fn toggle_realtime(&mut self) {
        self.prefs.realtime = !self.prefs.realtime;
        settings::save_prefs(&self.prefs);
        if let Some(live) = &self.live {
            live.session.set_realtime(self.prefs.realtime);
        }
        let msg = if self.prefs.realtime {
            self.lang.tr("Automatic answers on")
        } else {
            self.lang.tr("Automatic answers off")
        };
        self.show_toast(msg);
    }

    /// Cambia el modo de pantalla (Auto → Siempre → Nunca) durante la sesión.
    pub fn cycle_screen_mode(&mut self) {
        let next = ScreenMode::from_pref(&self.prefs.screen_mode).next();
        self.set_screen_mode(next);
        let name = next.label(self.lang);
        self.show_toast(&format!("{}: {name}", self.lang.tr("Screen context")));
    }

    pub fn set_screen_mode(&mut self, mode: ScreenMode) {
        self.prefs.screen_mode = mode.as_pref().to_string();
        settings::save_prefs(&self.prefs);
        self.screen_mode
            .store(mode.to_u8(), std::sync::atomic::Ordering::Relaxed);
    }

    /// Reglas de estilo elegidas en el paso 1 (tipo, idioma, tono y nivel).
    pub(super) fn style_rules(&self) -> String {
        prompts::style_rules(
            &self.prefs.reply_length,
            prompts::answer_language(&self.prefs.selected_language, &self.prefs.answer_language),
            &self.prefs.tone,
            &self.prefs.level,
        )
    }

    /// Instrucciones completas para el modelo: perfil, contexto del usuario, adjuntos, ahorro y estilo.
    pub(super) fn system_prompt(&self, search: bool) -> String {
        let context = format!(
            "{}{}",
            self.prefs.custom_prompt,
            attachments::prompt_section(&self.attachments)
        );
        let mut prompt = profiles::system_prompt(
            &self.profiles,
            &self.prefs.selected_profile,
            &context,
            search,
        );
        if self.prefs.saving_mode {
            prompt = prompts::without_examples(&prompt);
        }
        prompt.push_str(&self.style_rules());
        prompt
    }

    pub(super) fn session_emitter(&self) -> Emitter {
        self.em.for_session(
            self.session_no.clone(),
            self.session_no.load(Ordering::SeqCst),
        )
    }
}

/// Guarda la sesión cuando termine el guardado anterior: el archivo se queda con lo último.
fn save_after(
    previous: Option<std::thread::JoinHandle<()>>,
    session: history::Session,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        if let Some(previous) = previous {
            let _ = previous.join();
        }
        history::save_session(&session);
    })
}

/// Una petición que espera respuesta.
pub(super) struct Pending {
    pub id: u64,
    pub since: Instant,
    /// Va por la sesión en vivo: si esta se pierde, la respuesta no llega.
    pub live: bool,
}

impl Meeting {
    /// Las respuestas que se estaban escribiendo: pregunta y texto hasta ahora.
    fn unsaved_answers(&self) -> Vec<(String, String)> {
        let shown = self.unsaved.iter().filter_map(|id| self.answers.get(*id));
        shown
            .map(|a| (a.question.clone(), a.text.clone()))
            .collect()
    }

    /// ¿Hay una petición esperando su respuesta?
    pub fn analyzing(&self) -> bool {
        self.pending.is_some()
    }

    /// Llegó algo de la petición `id`: ni ella ni las anteriores, que quedan sustituidas, se esperan más.
    pub(super) fn release(&mut self, id: u64) {
        self.pending.take_if(|waiting| waiting.id <= id);
    }

    pub(super) fn saved(&mut self, id: u64) {
        self.unsaved.retain(|unsaved| *unsaved != id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_being_written_is_kept_when_the_session_ends() {
        let mut meeting = Meeting::default();
        meeting.answers.put(7, "¿Qué?", "Es que…".into());
        assert!(meeting.unsaved_answers().is_empty(), "ya guardada");
        meeting.unsaved = vec![7];
        assert_eq!(
            meeting.unsaved_answers(),
            [("¿Qué?".into(), "Es que…".into())]
        );
        // Guardar otra no la da por guardada.
        meeting.saved(8);
        assert_eq!(meeting.unsaved_answers().len(), 1);
        meeting.saved(7);
        assert!(meeting.unsaved_answers().is_empty());
    }

    #[test]
    fn saves_go_one_after_another_without_stopping_the_window() {
        let _data = crate::testing::app_data();
        let (release, wait) = std::sync::mpsc::channel::<()>();
        let slow = std::thread::spawn(move || {
            let _ = wait.recv_timeout(Duration::from_secs(5));
        });
        let saving = save_after(Some(slow), history::Session::new("interview", ""));
        assert!(history::load_sessions().is_empty(), "no esperó al anterior");
        release.send(()).unwrap();
        saving.join().unwrap();
        assert_eq!(history::load_sessions().len(), 1);
    }

    fn waiting(id: u64) -> Pending {
        Pending {
            id,
            since: Instant::now(),
            live: true,
        }
    }

    #[test]
    fn only_its_own_answer_or_a_later_one_ends_the_wait() {
        let mut meeting = Meeting {
            pending: Some(waiting(5)),
            ..Default::default()
        };
        meeting.release(4);
        assert!(meeting.analyzing());
        meeting.release(5);
        assert!(!meeting.analyzing());
        meeting.pending = Some(waiting(5));
        meeting.release(6);
        assert!(!meeting.analyzing());
    }
}
