//! Cliente de Gemini Live (WebSocket) y de generación con imágenes (HTTP). Solo habla con Google.
mod connection;
mod http;
mod keyring;
mod models_api;
mod protocol;
mod session;
#[cfg(test)]
mod session_tests;
mod transcriber;
#[cfg(test)]
mod transcriber_tests;
mod waiting;

pub use http::{analyze, Analysis, ANALYSIS_LIMIT};
pub use keyring::Spare;
pub use models_api::list_models;
pub use protocol::{audio_message, frame_message, live_url, setup_message, text_message};
pub use session::{Session, SessionParams, Voice, MIN_ROTATE};
pub use transcriber::{Transcriber, TranscriberParams};

use std::time::Duration;

const HOST: &str = "generativelanguage.googleapis.com";
pub const RESPONSE_TIMEOUT: Duration = Duration::from_secs(30);
/// Tiempo máximo para conectar y para que el servidor acepte la configuración.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Tiempo máximo sin recibir nada en una petición por HTTP.
const HTTP_IDLE: Duration = Duration::from_secs(25);
/// Pausa tras enviar una imagen: si la pregunta llega a la vez, el modelo responde sin haberla visto.
pub const FRAME_SETTLE: Duration = Duration::from_millis(1000);
/// Cuánto se espera a que el servidor conteste por su cuenta lo que se seguía diciendo al cambiar de clave.
const CARRIED_WAIT: Duration = Duration::from_secs(4);
/// Cuánto puede tardar el servidor en dar señales de lo que oyó. Un mensaje antes cortaría su respuesta.
const REACTION_WAIT: Duration = Duration::from_secs(4);
/// En una práctica, cuánto puede callar la persona antes de que la IA le diga algo.
pub const PERSON_WAIT: Duration = Duration::from_secs(12);
/// Aviso que acompaña a una respuesta que quedó a medias (clave de texto para `i18n`).
pub const CUT_NOTE: &str = "(The answer was cut off: the connection was interrupted. Ask again.)";

/// Direcciones y plazo del servicio (las pruebas usan un servidor local).
#[derive(Clone)]
pub struct Endpoint {
    /// Raíz del servicio en vivo ("wss://…").
    pub live: String,
    /// Raíz del servicio por HTTP ("https://…").
    pub http: String,
    /// Tiempo máximo sin recibir nada por HTTP.
    pub idle: Duration,
}

impl Endpoint {
    pub fn google() -> Self {
        Self {
            live: format!("wss://{HOST}"),
            http: format!("https://{HOST}"),
            idle: HTTP_IDLE,
        }
    }

    /// Un Gemini simulado en este equipo ("127.0.0.1:8765"), para revisar la app sin clave.
    pub fn local(address: String) -> Self {
        Self {
            live: format!("ws://{address}"),
            http: format!("http://{address}"),
            ..Self::google()
        }
    }

    /// Un servidor local en lugar de Google.
    #[cfg(test)]
    pub fn fake(http: String, idle_ms: u64) -> Self {
        Self {
            http,
            idle: Duration::from_millis(idle_ms),
            ..Self::google()
        }
    }
}
