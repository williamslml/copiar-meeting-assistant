//! La práctica: empezarla, lo que pasa mientras dura y lo que queda en el historial.
use super::*;
use crate::{
    audio::{Speaker, Speech},
    events::{Cmd, SessionEnd},
    gemini::{self, Voice},
    heard::START,
    persona::Lips,
    practice::{self, Partner},
};

/// La llamada con la persona simulada.
pub struct Call {
    pub partner: &'static Partner,
    pub speech: Speech,
    /// Mientras exista, su voz suena.
    _speaker: Speaker,
    pub lips: Lips,
    /// Lo que va diciendo quien practica y aún no está en el historial.
    pub said: String,
    /// Se acabó sin colgar: por qué (clave de texto para `i18n`).
    pub ended: Option<&'static str>,
    /// Windows pide reducir las animaciones.
    pub reduced: bool,
}

/// En qué está la llamada, tal como se ve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallState {
    Connecting,
    Speaking,
    Listening,
    Reconnecting,
    /// Ya no sigue: por qué.
    Ended(&'static str),
}

impl App {
    /// La persona elegida para practicar.
    pub fn partner(&self) -> &'static Partner {
        practice::partner(&self.prefs.practice_partner)
    }

    pub fn choose_partner(&mut self, partner: &Partner) {
        self.prefs.practice_partner = partner.key.into();
        self.save_prefs();
    }

    /// La persona leyó qué se envía y a quién, y empieza.
    pub fn start_practice(&mut self) {
        if !self.ready_to_start() {
            return;
        }
        let Some(model) = models::conversing(&self.config.gemini_live_model, &self.models) else {
            let why = "None of your models can hold a conversation. Test the connection again.";
            self.show_toast(self.lang.tr(why));
            return;
        };
        self.prefs.practice_notice_read = true;
        self.save_prefs();
        let (partner, speech) = (self.partner(), Speech::default());
        let em = self.session_emitter();
        let language = crate::prompts::answer_language(&self.prefs.selected_language, "auto");
        self.meeting = Meeting {
            status: Status::Connecting,
            record: Some(history::Session {
                language: language.into(),
                practice: Some(partner.name.into()),
                ..history::Session::new(&self.prefs.selected_profile, &self.prefs.custom_prompt)
            }),
            ..Default::default()
        };
        let mut params = self.session_params();
        for spare in &mut params.spares {
            if !models::converses(&spare.model) {
                spare.model.clone_from(&model);
            }
        }
        params.model = model;
        params.system_prompt = practice::instructions(
            partner,
            &self.profiles,
            &self.prefs.selected_profile,
            language,
            &self.background(),
        );
        params.google_search = false;
        params.other_side = Some("User");
        params.voice = Some(Voice {
            name: partner.voice,
            speech: speech.clone(),
            wait: gemini::PERSON_WAIT,
        });
        // Lo dicho va al historial con cada intervención: no hace falta la memoria de lo oído.
        let session = Session::start(self.rt.handle(), em, params, true, SharedHeard::default());
        let _ = session.sender().send(Cmd::Text {
            id: crate::events::next_id(),
            label: START.into(),
            text: START.into(),
            frame: None,
        });
        // Lo que suena no se envía: solo sirve para quitar su eco del micrófono.
        let (unsent, mut sounds) = tokio::sync::mpsc::unbounded_channel();
        self.rt
            .spawn(async move { while sounds.recv().await.is_some() {} });
        let call = Call {
            partner,
            _speaker: (self.system.speak)(speech.clone()),
            speech,
            lips: Lips::default(),
            said: String::new(),
            ended: None,
            reduced: crate::platform::reduced_motion(),
        };
        self.record(|_| {});
        self.live = Some(Live {
            session,
            capture: (self.system.listen)(unsent, self.prefs.reply_delay_ms),
            microphone: None,
            started: Instant::now(),
            audio_checked: false,
            call: Some(call),
        });
        self.open_microphone();
        self.home.practice = false;
        self.view = View::Practice;
        self.register_hotkeys();
    }

    pub fn call(&self) -> Option<&Call> {
        self.live.as_ref()?.call.as_ref()
    }

    pub fn call_mut(&mut self) -> Option<&mut Call> {
        self.live.as_mut()?.call.as_mut()
    }

    pub fn call_state(&self) -> CallState {
        let Some(call) = self.call() else {
            return CallState::Ended("");
        };
        if let Some(why) = call.ended {
            return CallState::Ended(why);
        }
        match self.meeting.status {
            Status::Error(why) => CallState::Ended(why),
            Status::Closed => CallState::Ended("Session closed"),
            _ if call.speech.is_speaking() => CallState::Speaking,
            Status::Connecting => CallState::Connecting,
            Status::Reconnecting { .. } => CallState::Reconnecting,
            _ => CallState::Listening,
        }
    }

    /// ¿Se está oyendo a quien practica? Con altavoces, mientras habla la IA lo que entra es su eco.
    pub fn person_speaks(&self) -> bool {
        const TALKING: f32 = crate::audio::VOICE_RMS;
        let loud = self.microphone_level().is_some_and(|l| l > TALKING);
        loud && self.call_state() != CallState::Speaking
    }

    /// Cuelga: la práctica queda en el historial y su repaso se escribe por detrás.
    pub fn hang_up(&mut self, ctx: &egui::Context) {
        // Lo último que se dijo puede estar aún por leer.
        while let Ok(ev) = self.rx.try_recv() {
            self.handle_event(ctx, ev);
        }
        self.end_session();
        self.show_toast(self.lang.tr("Practice saved in History"));
    }

    /// Una intervención de la IA ya terminada, con lo que se le había dicho.
    pub(super) fn on_exchange(&mut self, said: &str, reply: &str) {
        if let Some(call) = self.call_mut() {
            // Lo que se dijo después sigue pendiente.
            if let Some(rest) = call.said.strip_prefix(said) {
                call.said = rest.trim_start().into();
            }
        }
        self.record(|s| s.add_exchange(said, reply));
    }

    /// Lo que se estaba diciendo al colgar.
    pub(super) fn keep_unfinished(&mut self) {
        let Some(call) = self.call_mut() else { return };
        let (said, reply) = (std::mem::take(&mut call.said), call.speech.untold());
        if !(said.trim().is_empty() && reply.is_empty()) {
            self.record(|s| s.add_exchange(&said, &reply));
        }
    }

    pub(super) fn on_practice_lost(&mut self, reason: SessionEnd) {
        if let Some(call) = self.call_mut() {
            call.ended = Some(reason.advice());
        }
    }
}
