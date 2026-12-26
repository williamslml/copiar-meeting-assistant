//! El resumen de una sesión: se pide por detrás al terminarla, o con un botón desde su detalle.
use super::{connection::start_with_key, *};
use crate::{history::Session as Saved, prompts, service_errors::error_advice, summary};

/// Un resumen que aún no está en la sesión.
pub enum Summarizing {
    Asking(tokio::task::AbortHandle),
    /// Por qué no se pudo (en inglés, para traducirlo al mostrarlo).
    Failed(&'static str),
}

/// Una sesión recién terminada en la que se oyó algo.
pub(super) struct Ended {
    pub session: Saved,
    /// La clave con la que iba: las anteriores ya se quedaron sin cuota.
    pub key: Option<String>,
}

impl App {
    /// Resume la sesión `i` del historial.
    pub fn summarize(&mut self, i: usize) {
        let mut session = self.history.list[i].clone();
        if session.language.is_empty() {
            session.language = self.answer_language().into(); // la guardó una versión anterior
        }
        self.ask_summary(Ended { session, key: None });
    }

    pub(super) fn answer_language(&self) -> &'static str {
        prompts::answer_language(&self.prefs.selected_language, &self.prefs.answer_language)
    }

    pub(super) fn ask_summary(&mut self, ended: Ended) {
        let Ended { session, key } = ended;
        let id = session.session_id.clone();
        if let Some(Summarizing::Asking(_)) = self.summaries.get(&id) {
            return;
        }
        let (mut keys, models) = (self.all_keys(), self.vision_models.clone());
        if keys.is_empty() || models.is_empty() {
            let why = "No model available. Test the connection again.";
            self.summaries.insert(id, Summarizing::Failed(why));
            return;
        }
        if let Some(key) = key {
            start_with_key(&mut keys, &key);
        }
        let (em, google) = (self.em.clone(), self.system.google.clone());
        let task = self.rt.spawn(async move {
            let found = summary::ask(&google, &keys, &models, &session, &em).await;
            let session = session.session_id;
            em.emit(Ev::Summary { session, found });
        });
        let asking = Summarizing::Asking(task.abort_handle());
        self.summaries.insert(id, asking);
    }

    pub(super) fn on_summary(
        &mut self,
        id: String,
        found: Result<(history::Summary, String), String>,
    ) {
        // Se borró la sesión, o todo, mientras se escribía.
        let Some(Summarizing::Asking(_)) = self.summaries.remove(&id) else {
            return;
        };
        match found {
            Ok((summary, model)) => {
                models::prefer(&mut self.vision_models, &model);
                self.keep_summary(&id, summary);
            }
            Err(e) => {
                let why = Summarizing::Failed(error_advice(&e));
                self.summaries.insert(id, why);
            }
        }
    }

    /// Parte siempre del disco: la lista pudo leer la sesión cuando aún estaba en curso.
    fn keep_summary(&mut self, id: &str, summary: history::Summary) {
        let Some(mut session) = history::load_session(id) else {
            let why = "The file could not be read. Close the program using it and try again.";
            let failed = Summarizing::Failed(why);
            self.summaries.insert(id.into(), failed);
            return;
        };
        let list = &mut self.history.list;
        if let Some(i) = list.iter().position(|s| s.session_id == id) {
            list[i] = session;
            history::set_summary(list, i, summary);
            keep(&list[i]);
            self.history.found = Default::default(); // puede que ahora coincida con lo buscado
        } else {
            session.summary = Some(summary);
            keep(&session);
        }
        if self.history.loading {
            self.open_history(); // la lectura en marcha pudo leerla sin el resumen
        }
    }

    /// Deja de esperar el resumen de una sesión que se borra.
    pub(super) fn forget_summary(&mut self, id: &str) {
        if let Some(Summarizing::Asking(task)) = self.summaries.remove(id) {
            task.abort();
        }
    }

    /// Nada de lo que se estaba resumiendo se envía ni se guarda ya.
    pub(super) fn forget_summaries(&mut self) {
        for (_, summary) in self.summaries.drain() {
            if let Summarizing::Asking(task) = summary {
                task.abort();
            }
        }
    }
}

/// Las sesiones de ejemplo (variable de pruebas) no se escriben en disco.
pub(super) fn keep(session: &Saved) {
    if crate::dev::dev_var("COPIAR_DEMO").is_none() {
        history::save_session(session);
    }
}
