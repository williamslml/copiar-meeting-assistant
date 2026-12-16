//! Decide cuándo la pantalla aporta valor y envía fotogramas a la sesión en vivo.
//!
//! La respuesta se basa siempre en lo que se escucha; la pantalla se añade solo cuando ayuda:
//! - **Auto:** un primer fotograma al empezar, otro cuando la pantalla cambia de forma notable
//!   (diapositiva, código, documento) y otro cuando lo que se oye hace referencia a algo visible.
//! - **Siempre:** fotogramas con más frecuencia, siempre que haya cambios.
//! - **Nunca:** no se envía nada (salvo que el usuario pulse el botón de pantalla).
use crate::{
    core::{Emitter, Ev, SharedHeard},
    gemini::Cmd,
    screen,
};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;

/// Bits de diferencia (de 64) a partir de los cuales se considera que la pantalla cambió.
const CHANGE_BITS: u32 = 6;
const TICK: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ScreenMode {
    Auto,
    Always,
    Never,
}

impl ScreenMode {
    pub fn from_pref(s: &str) -> Self {
        match s {
            "always" => Self::Always,
            "never" => Self::Never,
            _ => Self::Auto,
        }
    }
    pub fn as_pref(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Always => "always",
            Self::Never => "never",
        }
    }
    pub fn to_u8(self) -> u8 {
        self as u8
    }
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Always,
            2 => Self::Never,
            _ => Self::Auto,
        }
    }
    /// Siguiente modo al pulsar el botón de vista (Auto → Siempre → Nunca → Auto).
    pub fn next(self) -> Self {
        match self {
            Self::Auto => Self::Always,
            Self::Always => Self::Never,
            Self::Never => Self::Auto,
        }
    }
}

/// Palabras que indican que lo que se dice hace referencia a algo que se ve en pantalla.
const CUES: [&str; 44] = [
    // español
    "pantalla",
    "mira ",
    "mirá",
    "miren",
    "como ves",
    "como ven",
    "como pueden ver",
    "lo que ves",
    "te muestro",
    "les muestro",
    "comparto",
    "compartir",
    "diapositiva",
    "gráfico",
    "grafico",
    "esta imagen",
    "en la imagen",
    "este código",
    "este codigo",
    "el código",
    "el codigo",
    "este ejercicio",
    "este problema",
    "esta tabla",
    "esta ecuación",
    "esta ecuacion",
    "este documento",
    "este formulario",
    "aquí",
    "aqui",
    "esto de acá",
    "como se ve",
    // inglés
    "screen",
    "look at",
    "as you can see",
    "i'm sharing",
    "this slide",
    "this chart",
    "this code",
    "this image",
    "this table",
    "this problem",
    "this document",
    "can you see",
];

/// ¿Lo dicho (o escrito) hace referencia a algo visible?
pub fn has_screen_cue(text: &str) -> bool {
    let t = text.to_lowercase();
    CUES.iter().any(|c| t.contains(c))
}

/// ¿Una petición del usuario (texto, botón rápido o botón de pantalla) debe llevar la pantalla?
/// - El botón de pantalla siempre la lleva. - Siempre/Nunca obedecen al ajuste.
/// - Auto: solo si la petición o lo que se acaba de oír hace referencia a algo visible.
pub fn wants_screen(mode: ScreenMode, force: bool, prompt: &str, recent_heard: &str) -> bool {
    force
        || match mode {
            ScreenMode::Always => true,
            ScreenMode::Never => false,
            ScreenMode::Auto => has_screen_cue(prompt) || has_screen_cue(recent_heard),
        }
}

#[derive(Default, Clone)]
pub struct FrameState {
    pub last_hash: Option<u64>,
    pub last_sent: Option<Instant>,
}

impl FrameState {
    pub fn mark_sent(&mut self, hash: u64, now: Instant) {
        self.last_hash = Some(hash);
        self.last_sent = Some(now);
    }

    /// ¿Conviene enviar ahora este fotograma? (lógica pura, sin E/S)
    pub fn should_send(
        &self,
        mode: ScreenMode,
        cue: bool,
        hash: u64,
        now: Instant,
        saving: bool,
    ) -> bool {
        let since = self.last_sent.map(|t| now.saturating_duration_since(t));
        let changed = self
            .last_hash
            .is_none_or(|h| screen::hamming(h, hash) >= CHANGE_BITS);
        let secs = since.map(|d| d.as_secs());
        match mode {
            ScreenMode::Never => false,
            // Siempre: cada cambio (como mucho cada 3 s) y, aunque no cambie, uno de refresco cada 20 s.
            ScreenMode::Always => match secs {
                None => true,
                Some(s) => (changed && s >= 3) || s >= 20,
            },
            ScreenMode::Auto => match secs {
                None => true, // contexto inicial
                // Ahorrando, los cambios de pantalla por sí solos no se envían: solo si se habla de ella.
                Some(s) if saving => cue && (changed || s >= 30),
                Some(s) => (cue && (changed || s >= 10)) || (changed && s >= 6),
            },
        }
    }
}

/// Tarea de fondo: vigila la pantalla y envía fotogramas a la sesión cuando la política lo indica.
pub async fn run(
    tx: UnboundedSender<Cmd>,
    heard: SharedHeard,
    mode: Arc<AtomicU8>,
    paused: Arc<AtomicBool>,
    em: Emitter,
    saving: bool,
) {
    let mut state = FrameState::default();
    // Espera inicial para no capturar mientras la sesión todavía se está conectando.
    tokio::time::sleep(Duration::from_secs(3)).await;
    loop {
        if tx.is_closed() {
            break;
        }
        let m = ScreenMode::from_u8(mode.load(Ordering::Relaxed));
        if m != ScreenMode::Never && !paused.load(Ordering::Relaxed) {
            if let Ok(Ok(shot)) = tokio::task::spawn_blocking(|| screen::capture(768, 55)).await {
                let cue = has_screen_cue(&heard.lock().map(|h| h.recent(20)).unwrap_or_default());
                let now = Instant::now();
                if state.should_send(m, cue, shot.hash, now, saving) {
                    state.mark_sent(shot.hash, now);
                    if tx.send(Cmd::Frame(shot.jpeg_b64)).is_err() {
                        break;
                    }
                    em.emit(Ev::FrameSent);
                }
            }
            // Si la captura falla (p. ej. escritorio protegido), se sigue solo con el audio sin molestar.
        }
        tokio::time::sleep(TICK).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(base: Instant, secs: u64) -> Instant {
        base + Duration::from_secs(secs)
    }

    #[test]
    fn detects_references_to_the_screen_in_both_languages() {
        assert!(has_screen_cue("Mira esto, ¿qué opinas?"));
        assert!(has_screen_cue("como pueden ver en la diapositiva"));
        assert!(has_screen_cue("Can you see my screen?"));
        assert!(has_screen_cue("este código tiene un error"));
        assert!(!has_screen_cue("Cuéntame sobre tu experiencia en ventas"));
        assert!(!has_screen_cue(""));
    }

    #[test]
    fn requests_include_the_screen_only_when_it_helps() {
        // texto o botón sin referencias visibles: solo audio
        assert!(!wants_screen(
            ScreenMode::Auto,
            false,
            "Resume la conversación",
            "háblame de tu experiencia"
        ));
        // el usuario escribe algo sobre lo que ve
        assert!(wants_screen(
            ScreenMode::Auto,
            false,
            "¿qué dice este código?",
            ""
        ));
        // lo que se acaba de oír hace referencia a la pantalla
        assert!(wants_screen(
            ScreenMode::Auto,
            false,
            "Explicar",
            "como pueden ver en la diapositiva"
        ));
        // el botón de pantalla siempre la usa, incluso en modo Nunca
        assert!(wants_screen(ScreenMode::Never, true, "x", ""));
        // los ajustes fijos mandan sobre las pistas
        assert!(wants_screen(ScreenMode::Always, false, "hola", ""));
        assert!(!wants_screen(
            ScreenMode::Never,
            false,
            "mira esto",
            "mira la pantalla"
        ));
    }

    #[test]
    fn never_sends_nothing() {
        let s = FrameState::default();
        assert!(!s.should_send(ScreenMode::Never, true, 123, Instant::now(), false));
    }

    #[test]
    fn saving_mode_only_sends_again_when_the_screen_is_mentioned() {
        let t0 = Instant::now();
        let mut s = FrameState::default();
        assert!(
            s.should_send(ScreenMode::Auto, false, 0xAAAA, t0, true),
            "contexto inicial"
        );
        s.mark_sent(0xAAAA, t0);
        assert!(
            !s.should_send(ScreenMode::Auto, false, !0xAAAA, at(t0, 120), true),
            "un cambio solo no basta"
        );
        assert!(
            s.should_send(ScreenMode::Auto, true, !0xAAAA, at(t0, 5), true),
            "hablan de la pantalla y cambió"
        );
        assert!(
            !s.should_send(ScreenMode::Auto, true, 0xAAAA, at(t0, 12), true),
            "la misma imagen no se repite tan pronto"
        );
    }

    #[test]
    fn auto_sends_context_first_then_only_on_change_or_cue() {
        let t0 = Instant::now();
        let mut s = FrameState::default();
        assert!(
            s.should_send(ScreenMode::Auto, false, 0xAAAA, t0, false),
            "contexto inicial"
        );
        s.mark_sent(0xAAAA, t0);
        // pantalla igual y sin referencias: no envía, ni siquiera pasado el tiempo
        assert!(!s.should_send(ScreenMode::Auto, false, 0xAAAA, at(t0, 30), false));
        // cambio grande pero demasiado pronto
        assert!(!s.should_send(ScreenMode::Auto, false, !0xAAAA, at(t0, 3), false));
        // cambio grande con tiempo suficiente
        assert!(s.should_send(ScreenMode::Auto, false, !0xAAAA, at(t0, 7), false));
        // pequeño ruido: no es un cambio
        assert!(!s.should_send(ScreenMode::Auto, false, 0xAAAA ^ 0b11, at(t0, 30), false));
        // referencia a algo visible y pantalla distinta: envía enseguida
        assert!(s.should_send(ScreenMode::Auto, true, !0xAAAA, at(t0, 2), false));
        // referencia con la misma pantalla: refresca solo si el fotograma es viejo
        assert!(!s.should_send(ScreenMode::Auto, true, 0xAAAA, at(t0, 5), false));
        assert!(s.should_send(ScreenMode::Auto, true, 0xAAAA, at(t0, 11), false));
    }

    #[test]
    fn always_follows_changes_and_refreshes_periodically() {
        let t0 = Instant::now();
        let mut s = FrameState::default();
        assert!(s.should_send(ScreenMode::Always, false, 1, t0, false));
        s.mark_sent(0, t0);
        assert!(!s.should_send(ScreenMode::Always, false, !0, at(t0, 1), false));
        assert!(s.should_send(ScreenMode::Always, false, !0, at(t0, 3), false));
        assert!(!s.should_send(ScreenMode::Always, false, 0, at(t0, 10), false));
        assert!(s.should_send(ScreenMode::Always, false, 0, at(t0, 20), false));
    }

    #[test]
    fn mode_round_trips() {
        for m in [ScreenMode::Auto, ScreenMode::Always, ScreenMode::Never] {
            assert_eq!(ScreenMode::from_u8(m.to_u8()), m);
            assert_eq!(ScreenMode::from_pref(m.as_pref()), m);
            assert_ne!(m.next(), m);
        }
        assert_eq!(ScreenMode::from_pref("lo que sea"), ScreenMode::Auto);
    }
}
