//! Lo pedido y lo oído que espera a que vuelva la conexión.
use crate::events::Cmd;

/// Audio que se guarda mientras se cambia de clave: 10 s de PCM de 16 bits a 24 kHz.
const HELD_AUDIO: usize = 480_000;

/// Lo pedido que todavía no tiene respuesta: sobrevive a una reconexión.
#[derive(Default)]
pub struct Waiting {
    pub request: Option<Request>,
    /// Captura llegada antes de la primera conexión (la vigilancia automática ya espera a estar conectada).
    pub frame: Option<String>,
    /// Se está cambiando de clave: el audio no se descarta, se envía al reconectar.
    pub switching: bool,
    /// Trozos de audio; `None`, el aviso de que se detuvo.
    pub held: std::collections::VecDeque<Option<Vec<u8>>>,
    /// Lo dicho de viva voz que la clave anterior dejó sin responder.
    pub carried: Option<String>,
    /// Lo que dijo la persona por el micrófono y aún no se le ha contado a esta conexión.
    pub untold: Vec<String>,
    /// Se quitó la búsqueda de Google: se avisa solo si así se logra conectar.
    pub no_search: bool,
}

#[derive(Clone)]
pub struct Request {
    pub id: u64,
    /// Nombre visible.
    pub label: String,
    /// Texto para el modelo.
    pub text: String,
    pub frame: Option<String>,
    /// Es lo que dijo la otra persona, preguntado por escrito.
    pub spoken: bool,
}

impl Waiting {
    /// Guarda lo que llega sin conexión. El audio viejo se descarta.
    /// Al reconectar tampoco valen las capturas automáticas: el modo puede haber cambiado a "Nunca" o estar en pausa.
    pub fn keep(&mut self, cmd: Cmd, reconnecting: bool) {
        match cmd {
            Cmd::Text {
                id,
                label,
                text,
                frame,
            } => {
                self.request = Some(Request {
                    id,
                    label,
                    text,
                    frame,
                    spoken: false,
                })
            }
            Cmd::Frame(b64) if !reconnecting => self.frame = Some(b64),
            Cmd::Frame(_) => {}
            Cmd::Audio(bytes) => self.hold(Some(bytes)),
            Cmd::AudioEnd => self.hold(None),
            Cmd::UserSaid(text) => self.untold.push(text),
        }
    }

    /// Durante un cambio de clave el audio se guarda; si tarda demasiado, se pierde lo más antiguo.
    fn hold(&mut self, audio: Option<Vec<u8>>) {
        if !self.switching {
            return;
        }
        self.held.push_back(audio);
        let size = |audio: &Option<Vec<u8>>| audio.as_ref().map_or(0, Vec::len);
        let mut total: usize = self.held.iter().map(size).sum();
        while total > HELD_AUDIO {
            total -= self.held.pop_front().as_ref().map_or(0, size);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_held_while_switching_keys_is_limited_to_the_newest() {
        let mut waiting = Waiting {
            switching: true,
            ..Default::default()
        };
        for n in 0..30u8 {
            waiting.keep(Cmd::Audio(vec![n; 48_000]), true);
        }
        assert_eq!(waiting.held.len(), 10);
        assert!(matches!(&waiting.held[0], Some(bytes) if bytes[0] == 20));
    }
}
