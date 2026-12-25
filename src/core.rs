//! Tipos compartidos entre la interfaz y los hilos de fondo.
use eframe::egui;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    MoveUp,
    MoveDown,
    MoveLeft,
    MoveRight,
    ToggleVisibility,
    ToggleClickThrough,
    NextStep,
    PreviousResponse,
    NextResponse,
    ScrollUp,
    ScrollDown,
    EmergencyErase,
}

impl Action {
    pub fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "moveUp" => Self::MoveUp,
            "moveDown" => Self::MoveDown,
            "moveLeft" => Self::MoveLeft,
            "moveRight" => Self::MoveRight,
            "toggleVisibility" => Self::ToggleVisibility,
            "toggleClickThrough" => Self::ToggleClickThrough,
            "nextStep" => Self::NextStep,
            "previousResponse" => Self::PreviousResponse,
            "nextResponse" => Self::NextResponse,
            "scrollUp" => Self::ScrollUp,
            "scrollDown" => Self::ScrollDown,
            "emergencyErase" => Self::EmergencyErase,
            _ => return None,
        })
    }
}

pub enum Ev {
    Status(String),
    /// Texto de una respuesta: el mismo `id` actualiza la misma tarjeta, uno nuevo agrega otra.
    Response {
        id: u64,
        text: String,
    },
    /// El usuario pidió recuperar el clic (desde la bandeja).
    ClickThroughOff,
    Turn {
        transcription: String,
        response: String,
    },
    ScreenAnalysis {
        prompt: String,
        response: String,
        model: String,
    },
    AnalysisDone,
    /// Resultado de probar un modelo.
    Eval(crate::bench::Eval),
    EvalDone,
    Models {
        key: String,
        found: Result<crate::gemini::ModelList, String>,
    },
    Heard(String),
    /// Se envió un fotograma de la pantalla a la sesión.
    FrameSent,
    ReconnectFailed(String),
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
        found: Vec<crate::store::Session>,
    },
    /// "Salir" en la bandeja: se guarda lo que quede a medias y se cierra.
    Quit,
    /// Archivos adjuntos ya leídos. `erased` descarta los que se pidieron antes de borrar todo.
    Attachments {
        erased: u64,
        found: Vec<crate::attachments::Attachment>,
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
    pub fn status(&self, s: impl Into<String>) {
        self.emit(Ev::Status(s.into()));
    }
}

/// Memoria de lo que se ha oído en la reunión (transcripción), compartida entre la sesión y el resto de la app.
#[derive(Default)]
pub struct Heard {
    turns: VecDeque<(Instant, String)>,
    current: String,
}

pub type SharedHeard = Arc<Mutex<Heard>>;

impl Heard {
    /// Texto del turno que se está oyendo ahora (se reemplaza en cada actualización).
    pub fn set_current(&mut self, text: &str) {
        self.current = text.trim().to_string();
    }

    /// Cierra el turno actual y lo guarda en la memoria.
    pub fn finish_turn(&mut self) {
        let text = std::mem::take(&mut self.current);
        if !text.trim().is_empty() {
            self.turns.push_back((Instant::now(), text));
            while self.turns.len() > 60 {
                self.turns.pop_front();
            }
        }
    }

    /// Lo oído en los últimos `secs` segundos (incluye lo que se está oyendo ahora).
    pub fn recent(&self, secs: u64) -> String {
        let limit = Duration::from_secs(secs);
        let mut parts: Vec<&str> = self
            .turns
            .iter()
            .filter(|(t, _)| t.elapsed() <= limit)
            .map(|(_, s)| s.as_str())
            .collect();
        if !self.current.is_empty() {
            parts.push(&self.current);
        }
        parts.join(" ")
    }

    /// Transcripción reciente para incluir en un prompt (lo más nuevo al final, máximo `max_chars`).
    pub fn transcript(&self, max_chars: usize) -> String {
        let mut lines: Vec<&str> = self.turns.iter().map(|(_, s)| s.as_str()).collect();
        if !self.current.is_empty() {
            lines.push(&self.current);
        }
        let mut out: Vec<&str> = Vec::new();
        let mut used = 0usize;
        for l in lines.iter().rev() {
            let n = l.chars().count() + 1;
            if used + n > max_chars && !out.is_empty() {
                break;
            }
            used += n;
            out.push(l);
        }
        out.reverse();
        out.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_of_a_closed_session_are_dropped() {
        let (tx, rx) = std::sync::mpsc::channel();
        let current = Arc::new(AtomicU64::new(1));
        let em = Emitter::new(tx, egui::Context::default()).for_session(current.clone(), 1);
        em.status("a");
        assert!(em.is_current());
        current.store(2, Ordering::SeqCst);
        assert!(
            !em.is_current(),
            "ya no se debe capturar ni enviar en su nombre"
        );
        em.status("tarde");
        assert_eq!(rx.try_iter().count(), 1);
    }

    #[test]
    fn keeps_turns_and_the_one_in_progress() {
        let mut h = Heard::default();
        h.set_current("¿Cuál es tu experiencia?");
        h.finish_turn();
        h.set_current("Y cuéntame de tu último proyecto");
        let r = h.recent(60);
        assert!(r.contains("experiencia") && r.contains("último proyecto"));
        // un turno vacío no se guarda
        h.set_current("   ");
        h.finish_turn();
        assert_eq!(h.transcript(1000).lines().count(), 1);
    }

    #[test]
    fn transcript_respects_the_limit_and_keeps_the_newest() {
        let mut h = Heard::default();
        for i in 0..10 {
            h.set_current(&format!("frase número {i}"));
            h.finish_turn();
        }
        let t = h.transcript(40);
        assert!(t.contains("número 9") && !t.contains("número 0"));
        assert!(t.chars().count() <= 60);
    }
}
