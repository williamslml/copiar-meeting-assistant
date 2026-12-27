//! El micrófono de la sesión: abrirlo, cerrarlo y contar en qué está.
use super::*;
use crate::{
    audio::Device,
    gemini::{Transcriber, TranscriberParams},
};

/// El micrófono abierto: lo que oye y quien lo pasa a texto.
pub struct Microphone {
    capture: Capture,
    /// Nadie, en una práctica: la IA oye el micrófono directamente.
    transcriber: Option<Transcriber>,
    /// El último problema del que se avisó, para no repetirlo.
    warned: Device,
}

impl Microphone {
    /// Lo suelta ya. La última frase, si la hay, todavía llega.
    fn stop(self) {
        self.capture.stop();
    }

    /// Lo suelta sin esperar nada más: la sesión terminó.
    pub(super) fn close(self) {
        self.capture.stop();
        if let Some(transcriber) = self.transcriber {
            transcriber.close();
        }
    }
}

/// En qué está el micrófono, tal como se ve durante la sesión.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MicrophoneState {
    Off,
    Opening,
    Open,
    Paused,
    Missing,
    Denied,
}

impl App {
    /// Al empezar una sesión: solo si la persona lo activó.
    pub(super) fn start_microphone(&mut self) {
        if self.prefs.microphone {
            self.open_microphone();
        }
    }

    pub(super) fn open_microphone(&mut self) {
        if let Some(live) = self.live.as_mut().filter(|live| live.call.is_some()) {
            if live.session.is_over() {
                return; // en la pantalla ya se lee que se detuvo
            }
            let (tx, wait) = (live.session.sender(), self.prefs.reply_delay_ms);
            live.microphone = Some(Microphone {
                capture: (self.system.microphone)(tx, &live.capture, wait),
                transcriber: None,
                warned: Device::Opening,
            });
            return;
        }
        let Some(model) = self.transcription_model.clone() else {
            self.show_toast(self.lang.tr(
                "Your key has no model that transcribes the microphone; the session goes on without it.",
            ));
            return;
        };
        let em = self.session_emitter();
        let Some(live) = self.live.as_mut() else {
            return;
        };
        if live.session.is_over() {
            self.show_toast(
                self.lang
                    .tr("The session has ended. Start it again to use the microphone."),
            );
            return;
        }
        let params = TranscriberParams {
            base_url: self.system.google.live.clone(),
            model,
            key: live.session.key_handle(),
            session: live.session.sender(),
        };
        let (transcriber, tx) = Transcriber::start(self.rt.handle(), em, params);
        let capture = (self.system.microphone)(tx, &live.capture, self.prefs.reply_delay_ms);
        live.microphone = Some(Microphone {
            capture,
            transcriber: Some(transcriber),
            warned: Device::Opening,
        });
    }

    /// Apaga o enciende el micrófono durante la sesión. El ajuste no cambia.
    pub fn toggle_microphone(&mut self) {
        if !self.prefs.microphone && self.call().is_none() {
            self.show_toast(
                self.lang
                    .tr("The microphone is not activated. Turn it on in Settings."),
            );
            return;
        }
        let Some(live) = self.live.as_mut() else {
            return;
        };
        if let Some(microphone) = live.microphone.take() {
            microphone.stop();
            self.show_toast(self.lang.tr("Microphone off"));
            return;
        }
        self.open_microphone();
        if self.microphone().is_some() {
            self.show_toast(self.lang.tr("Microphone on"));
        }
    }

    fn microphone(&self) -> Option<&Microphone> {
        self.live.as_ref()?.microphone.as_ref()
    }

    pub(super) fn microphone_level(&self) -> Option<f32> {
        Some(self.microphone()?.capture.level())
    }

    pub fn microphone_state(&self) -> MicrophoneState {
        let Some(microphone) = self.microphone() else {
            return MicrophoneState::Off;
        };
        match microphone.capture.device() {
            Device::Denied => MicrophoneState::Denied,
            Device::Missing => MicrophoneState::Missing,
            Device::Opening => MicrophoneState::Opening,
            Device::Open if microphone.capture.is_paused() => MicrophoneState::Paused,
            Device::Open => MicrophoneState::Open,
        }
    }

    /// Avisa, una vez, de cada problema con el micrófono. La sesión sigue y él se vuelve a intentar solo.
    /// Si la sesión terminó sola, se suelta: ya no hay a quién contarle lo que se diga.
    pub(super) fn watch_microphone(&mut self) {
        let Some(live) = self.live.as_mut() else {
            return;
        };
        if live.session.is_over() {
            if let Some(microphone) = live.microphone.take() {
                microphone.close();
            }
            return;
        }
        let Some(microphone) = live.microphone.as_mut() else {
            return;
        };
        let device = microphone.capture.device();
        if std::mem::replace(&mut microphone.warned, device) == device {
            return;
        }
        let text = match device {
            Device::Denied => "Windows is blocking the microphone. Allow it in Windows Settings > Privacy > Microphone, for desktop apps too.",
            Device::Missing => "No microphone available. The session goes on; connect one and it will be used.",
            Device::Opening | Device::Open => return,
        };
        self.show_toast(self.lang.tr(text));
    }

    /// No se puede transcribir: se cierra, para no escuchar en balde, y se dice por qué.
    pub(super) fn on_microphone_failed(&mut self, advice: &str) {
        let Some(live) = self.live.as_mut() else {
            return;
        };
        if let Some(microphone) = live.microphone.take() {
            microphone.close();
            let off = self.lang.tr("Microphone off");
            self.show_toast(&format!("{off}. {}", self.lang.tr(advice)));
        }
    }

    /// Activa el micrófono para las sesiones, una vez leído el aviso.
    pub fn activate_microphone(&mut self) {
        self.confirm_microphone = false;
        self.prefs.microphone = true;
        self.save_prefs();
    }

    pub fn deactivate_microphone(&mut self) {
        self.confirm_microphone = false;
        self.prefs.microphone = false;
        self.save_prefs();
    }
}
