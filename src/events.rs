//! Lo que se dicen la interfaz y los hilos de fondo: órdenes a la sesión y eventos de vuelta.
use crate::{
    attachments::Attachment, evals::Eval, history, models::ModelList, shortcuts::Action,
    status::Status,
};
use eframe::egui;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;

/// Muestras por segundo del audio del micrófono, el que admite el modelo que lo transcribe.
pub const MICROPHONE_RATE: u32 = 16_000;

pub enum Cmd {
    /// PCM de 16 bits mono: a 24 kHz lo que suena en el equipo, a `MICROPHONE_RATE` el micrófono, también
    /// cuando va directo a la sesión de una práctica.
    Audio(Vec<u8>),
    /// El audio se detuvo (silencio o pausa): avisa al servidor para que cierre el turno.
    AudioEnd,
    /// Lo que acaba de decir la persona por el micrófono, ya en texto: contexto que no se contesta.
    UserSaid(String),
    /// Fotograma de la pantalla (JPEG en base64) como contexto visual de la sesión.
    Frame(String),
    /// Petición escrita o de un botón: `label` es lo que ve el usuario; `text`, lo que se envía al modelo.
    Text {
        id: u64,
        label: String,
        text: String,
        /// Captura que acompaña a la petición (ya enviada como `Frame`): se guarda por si hay que repetirla.
        frame: Option<String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionEnd {
    /// Ninguna clave tiene cuota, o Google no las acepta.
    Quota,
    Network,
}

impl SessionEnd {
    /// Qué pasó y qué hacer (clave de texto para `i18n`).
    pub fn advice(self) -> &'static str {
        match self {
            Self::Quota => "Gemini quota exhausted. Try again later or choose another model.",
            Self::Network => "The connection was lost. Start the session again.",
        }
    }
}

pub enum Ev {
    Status(Status),
    /// Texto de una respuesta: el mismo `id` actualiza la misma tarjeta, uno nuevo agrega otra.
    Response {
        id: u64,
        /// La petición a la que contesta; nada si nadie la pidió (respuesta automática).
        request: Option<u64>,
        text: String,
    },
    /// El usuario pidió recuperar el clic (desde la bandeja).
    ClickThroughOff,
    Turn {
        /// Tarjeta con la respuesta.
        id: u64,
        transcription: String,
        response: String,
        /// Cuándo se oyó la pregunta; nada si `transcription` es solo lo que se pidió.
        heard: Option<u64>,
    },
    /// En una práctica: lo que dijo la persona, si algo, y lo que le dijo la IA, si se llegó a oír.
    Exchange {
        said: String,
        reply: String,
    },
    Analysis {
        /// Tarjeta con la respuesta.
        id: u64,
        /// Se envió una captura: va al historial de pantalla y no al de lo hablado.
        with_screen: bool,
        prompt: String,
        response: String,
        model: String,
    },
    /// Esa petición ya no va a recibir nada más.
    AnalysisDone(u64),
    /// Resultado de probar un modelo.
    Eval(Eval),
    EvalDone,
    Models {
        key: String,
        found: Result<ModelList, String>,
    },
    Heard(String),
    /// Lo que dijo la persona por el micrófono, y su momento en la memoria de lo oído.
    UserSaid {
        at: u64,
        text: String,
    },
    /// El micrófono no se puede transcribir: qué pasó y qué hacer (clave de texto para `i18n`).
    MicrophoneFailed(&'static str),
    /// Se envió un fotograma de la pantalla a la sesión.
    FrameSent,
    /// La sesión terminó sin que la persona lo pidiera.
    ReconnectFailed(SessionEnd),
    Shortcut(Action),
    /// La cuota de una clave se agotó y la sesión sigue con la clave de ese nombre.
    KeySwitched(String),
    /// Resultado de probar una clave de repuesto.
    KeyTested {
        key: String,
        error: Option<String>,
    },
    /// Historial ya leído. `request` descarta una lectura que ya no interesa.
    Sessions {
        request: u64,
        found: Vec<history::Session>,
    },
    /// Hay publicada una versión más nueva que la instalada ("1.2.3"). `erased` descarta la que se
    /// preguntó antes de borrar todo.
    NewVersion {
        erased: u64,
        version: String,
    },
    /// El resumen de esa sesión y el modelo que lo escribió, o por qué no lo hay.
    Summary {
        session: String,
        found: Result<(history::Summary, String), String>,
    },
    /// Se guardó una sesión en el archivo de ese nombre, o por qué no se pudo.
    Exported {
        file: String,
        error: Option<&'static str>,
    },
    /// "Salir" en la bandeja: se guarda lo que quede a medias y se cierra.
    Quit,
    /// Los archivos que se eligieron para adjuntar.
    FilesChosen {
        erased: u64,
        paths: Vec<std::path::PathBuf>,
    },
    /// Archivos adjuntos ya leídos. `erased` descarta los que se pidieron antes de borrar todo.
    Attachments {
        erased: u64,
        found: Vec<Attachment>,
        errors: String,
    },
}

#[derive(Clone)]
pub struct Emitter {
    tx: Sender<Ev>,
    ctx: egui::Context,
    /// Sesión a la que pertenece: lo que llegue de una sesión ya cerrada se descarta.
    scope: Option<(Arc<AtomicU64>, u64)>,
}

/// Identificador único para cada respuesta.
pub fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl Emitter {
    /// Uno suelto, con el sitio donde se leen sus eventos.
    #[cfg(test)]
    pub fn for_test() -> (Self, std::sync::mpsc::Receiver<Ev>) {
        let (tx, rx) = std::sync::mpsc::channel();
        (Self::new(tx, egui::Context::default()), rx)
    }
    pub fn new(tx: Sender<Ev>, ctx: egui::Context) -> Self {
        Self {
            tx,
            ctx,
            scope: None,
        }
    }
    /// Emisor ligado a la sesión número `number`: deja de entregar cuando `current` cambia.
    pub fn for_session(&self, current: Arc<AtomicU64>, number: u64) -> Self {
        Self {
            scope: Some((current, number)),
            ..self.clone()
        }
    }
    /// ¿Sigue abierta su sesión? Se pregunta antes de capturar o enviar algo en su nombre.
    pub fn is_current(&self) -> bool {
        self.scope
            .as_ref()
            .is_none_or(|(current, number)| current.load(Ordering::SeqCst) == *number)
    }
    pub fn emit(&self, ev: Ev) {
        if !self.is_current() {
            return;
        }
        let _ = self.tx.send(ev);
        self.ctx.request_repaint();
    }
    pub fn status(&self, status: Status) {
        self.emit(Ev::Status(status));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_of_a_closed_session_are_dropped() {
        let (em, rx) = Emitter::for_test();
        let current = Arc::new(AtomicU64::new(1));
        let em = em.for_session(current.clone(), 1);
        em.status(Status::Listening);
        assert!(em.is_current());
        current.store(2, Ordering::SeqCst);
        assert!(
            !em.is_current(),
            "ya no se debe capturar ni enviar en su nombre"
        );
        em.status(Status::Closed);
        assert_eq!(rx.try_iter().count(), 1);
    }
}
