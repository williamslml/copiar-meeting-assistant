//! Decide cuándo la pantalla aporta valor y envía fotogramas a la sesión en vivo.
//!
//! La respuesta se basa siempre en lo que se escucha; la pantalla se añade solo cuando ayuda:
//! - **Auto:** un primer fotograma al empezar, otro cuando la pantalla cambia de forma notable
//!   (diapositiva, código, documento) y otro cuando lo que se oye hace referencia a algo visible.
//! - **Siempre:** fotogramas con más frecuencia, siempre que haya cambios.
//! - **Nunca:** no se envía nada (salvo que el usuario pulse el botón de pantalla).
use crate::i18n::Lang;
use crate::{
    events::{Cmd, Emitter, Ev},
    heard::SharedHeard,
    screen,
};
use image::DynamicImage;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;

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
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::Auto => lang.tr("Auto"),
            Self::Always => lang.tr("Always"),
            Self::Never => lang.tr("Never"),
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
const CUES: [&str; 41] = [
    // español
    "pantalla",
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
        // «mira» como palabra entera: con puntuación cuenta, dentro de «admira» no.
        || t.split(|c: char| !c.is_alphabetic())
            .any(|w| matches!(w, "mira" | "mirá" | "miren"))
}

/// ¿Una petición del usuario (texto, botón rápido o botón de pantalla) debe llevar la pantalla?
/// - El botón de pantalla siempre la lleva. - Siempre/Nunca obedecen al ajuste.
/// - Auto: solo si lo escrito o lo que se acaba de oír hace referencia a algo visible.
///
/// `typed` es lo que escribió la persona. En los botones rápidos va vacío: su instrucción fija
/// nombra la pantalla y, si se buscara en ella, se enviaría en cada clic.
pub fn wants_screen(mode: ScreenMode, force: bool, typed: &str, recent_heard: &str) -> bool {
    force
        || match mode {
            ScreenMode::Always => true,
            ScreenMode::Never => false,
            ScreenMode::Auto => has_screen_cue(typed) || has_screen_cue(recent_heard),
        }
}

#[derive(Default, Clone)]
pub struct FrameState {
    pub last_print: Option<screen::Print>,
    pub last_sent: Option<Instant>,
}

impl FrameState {
    pub fn mark_sent(&mut self, print: screen::Print, now: Instant) {
        self.last_print = Some(print);
        self.last_sent = Some(now);
    }

    /// ¿Conviene enviar ahora este fotograma? (lógica pura, sin E/S)
    pub fn should_send(
        &self,
        mode: ScreenMode,
        cue: bool,
        print: screen::Print,
        now: Instant,
        saving: bool,
    ) -> bool {
        let since = self.last_sent.map(|t| now.saturating_duration_since(t));
        let changed = self.last_print.is_none_or(|p| p.differs(print));
        let secs = since.map(|d| d.as_secs());
        match mode {
            ScreenMode::Never => false,
            // Siempre: cada cambio (como mucho cada 3 s). Una pantalla quieta no se repite, salvo que se
            // hable de ella (como en Auto): la huella no ve todos los cambios de texto.
            ScreenMode::Always => match secs {
                None => true,
                Some(s) => (changed && s >= 3) || (cue && s >= 10),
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

/// Modo vigente, o nada si ahora no hay que mirar la pantalla (Nunca o en pausa).
fn watching(mode: &AtomicU8, paused: &AtomicBool) -> Option<ScreenMode> {
    let m = ScreenMode::from_u8(mode.load(Ordering::Relaxed));
    (m != ScreenMode::Never && !paused.load(Ordering::Relaxed)).then_some(m)
}

/// Lo que necesita saber quien vigila la pantalla de una sesión.
pub struct Watch<G> {
    pub tx: UnboundedSender<Cmd>,
    pub heard: SharedHeard,
    pub mode: Arc<AtomicU8>,
    pub paused: Arc<AtomicBool>,
    pub ready: Arc<AtomicBool>,
    /// Cuántas conexiones lleva la sesión.
    pub connections: Arc<AtomicU64>,
    pub em: Emitter,
    pub saving: bool,
    /// La captura (`screen::grab`; las pruebas usan imágenes propias).
    pub grab: G,
}

/// Tarea de fondo: vigila la pantalla y envía fotogramas a la sesión cuando la política lo indica.
pub async fn run<G>(watch: Watch<G>)
where
    G: Fn() -> Result<DynamicImage, String> + Clone + Send + 'static,
{
    let Watch {
        tx,
        heard,
        mode,
        paused,
        ready,
        connections,
        em,
        saving,
        grab,
    } = watch;
    // Sin conexión no se mira: el fotograma se daría por enviado sin llegar y, al conectar, saldría uno
    // de antes aunque ya se hubiera elegido "Nunca" o pausado.
    let looking = || watching(&mode, &paused).filter(|_| ready.load(Ordering::Relaxed));
    let mut state = FrameState::default();
    let mut connection = 0;
    // Espera inicial para no capturar mientras la sesión todavía se está conectando.
    tokio::time::sleep(Duration::from_secs(3)).await;
    loop {
        if tx.is_closed() {
            break;
        }
        if looking().is_some() {
            // Una conexión nueva no ha visto la pantalla: se le envía aunque no haya cambiado.
            let current = connections.load(Ordering::Relaxed);
            if current != connection {
                connection = current;
                state = FrameState::default();
            }
            // Si la captura falla (p. ej. escritorio protegido), se sigue solo con el audio sin molestar.
            let grab = grab.clone();
            let grabbed = tokio::task::spawn_blocking(move || {
                grab().map(|img| (screen::fingerprint(&img), img))
            })
            .await;
            if let Ok(Ok((print, img))) = grabbed {
                let cue = has_screen_cue(&heard.lock().map(|h| h.recent(20)).unwrap_or_default());
                let now = Instant::now();
                if looking().is_some_and(|m| state.should_send(m, cue, print, now, saving)) {
                    // Solo se comprime lo que se va a enviar.
                    let jpeg =
                        tokio::task::spawn_blocking(move || screen::encode(&img, 768, 55)).await;
                    // El modo, la pausa o la conexión pueden haber cambiado mientras se capturaba.
                    if let (Ok(Ok(jpeg)), Some(_)) = (jpeg, looking()) {
                        state.mark_sent(print, now);
                        if tx.send(Cmd::Frame(jpeg)).is_err() {
                            break;
                        }
                        em.emit(Ev::FrameSent);
                    }
                }
            }
        }
        tokio::time::sleep(TICK).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Huella con ese dibujo y siempre el mismo brillo.
    fn p(shape: u64) -> screen::Print {
        screen::Print {
            shape,
            light: 128,
            cells: [0; 2304],
        }
    }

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
    fn quick_buttons_decide_by_what_was_heard_not_by_their_instruction() {
        // Las instrucciones de «Responder» y «Explicar» nombran la pantalla:
        for label in ["Reply", "Explain"] {
            let action = crate::prompts::QUICK_ACTIONS
                .iter()
                .find(|a| a.label == label)
                .unwrap();
            assert!(
                has_screen_cue(action.prompt("es")) && has_screen_cue(action.prompt("en")),
                "{label}"
            );
        }
        // Por eso un botón no pasa nada escrito y decide solo lo oído.
        let auto = ScreenMode::Auto;
        assert!(!wants_screen(auto, false, "", "háblame de tu experiencia"));
        assert!(wants_screen(
            auto,
            false,
            "",
            "como pueden ver en la diapositiva"
        ));
    }

    #[test]
    fn a_cue_word_counts_with_punctuation_but_not_inside_another_word() {
        for t in ["Mira, ¿qué opinas?", "¡Mira!", "Mirá.", "Miren: así queda"] {
            assert!(has_screen_cue(t), "{t}");
        }
        for t in ["Me admira tu trabajo", "Es admirable lo que hacen"] {
            assert!(!has_screen_cue(t), "{t}");
        }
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
        assert!(!s.should_send(ScreenMode::Never, true, p(123), Instant::now(), false));
    }

    #[test]
    fn saving_mode_only_sends_again_when_the_screen_is_mentioned() {
        let t0 = Instant::now();
        let mut s = FrameState::default();
        assert!(
            s.should_send(ScreenMode::Auto, false, p(0xAAAA), t0, true),
            "contexto inicial"
        );
        s.mark_sent(p(0xAAAA), t0);
        assert!(
            !s.should_send(ScreenMode::Auto, false, p(!0xAAAA), at(t0, 120), true),
            "un cambio solo no basta"
        );
        assert!(
            s.should_send(ScreenMode::Auto, true, p(!0xAAAA), at(t0, 5), true),
            "hablan de la pantalla y cambió"
        );
        assert!(
            !s.should_send(ScreenMode::Auto, true, p(0xAAAA), at(t0, 12), true),
            "la misma imagen no se repite tan pronto"
        );
    }

    #[test]
    fn auto_sends_context_first_then_only_on_change_or_cue() {
        let t0 = Instant::now();
        let mut s = FrameState::default();
        assert!(
            s.should_send(ScreenMode::Auto, false, p(0xAAAA), t0, false),
            "contexto inicial"
        );
        s.mark_sent(p(0xAAAA), t0);
        // pantalla igual y sin referencias: no envía, ni siquiera pasado el tiempo
        assert!(!s.should_send(ScreenMode::Auto, false, p(0xAAAA), at(t0, 30), false));
        // cambio grande pero demasiado pronto
        assert!(!s.should_send(ScreenMode::Auto, false, p(!0xAAAA), at(t0, 3), false));
        // cambio grande con tiempo suficiente
        assert!(s.should_send(ScreenMode::Auto, false, p(!0xAAAA), at(t0, 7), false));
        // pequeño ruido: no es un cambio
        assert!(!s.should_send(ScreenMode::Auto, false, p(0xAAAA ^ 0b11), at(t0, 30), false));
        // referencia a algo visible y pantalla distinta: envía enseguida
        assert!(s.should_send(ScreenMode::Auto, true, p(!0xAAAA), at(t0, 2), false));
        // referencia con la misma pantalla: refresca solo si el fotograma es viejo
        assert!(!s.should_send(ScreenMode::Auto, true, p(0xAAAA), at(t0, 5), false));
        assert!(s.should_send(ScreenMode::Auto, true, p(0xAAAA), at(t0, 11), false));
    }

    #[test]
    // Antes reenviaba una pantalla quieta cada 20 s; la especificación pide enviar solo
    // «mientras haya cambios», así que ahora comprueba que no se repite.
    fn always_follows_changes_and_never_repeats_a_still_screen() {
        let t0 = Instant::now();
        let mut s = FrameState::default();
        assert!(s.should_send(ScreenMode::Always, false, p(1), t0, false));
        s.mark_sent(p(0), t0);
        assert!(!s.should_send(ScreenMode::Always, false, p(!0), at(t0, 1), false));
        assert!(s.should_send(ScreenMode::Always, false, p(!0), at(t0, 3), false));
        assert!(!s.should_send(ScreenMode::Always, false, p(0), at(t0, 10), false));
        assert!(!s.should_send(ScreenMode::Always, false, p(0), at(t0, 20), false));
        assert!(!s.should_send(ScreenMode::Always, false, p(0), at(t0, 3600), false));
    }

    #[test]
    fn nothing_is_watched_on_never_or_while_paused() {
        let mode = AtomicU8::new(ScreenMode::Always.to_u8());
        let paused = AtomicBool::new(false);
        assert_eq!(watching(&mode, &paused), Some(ScreenMode::Always));
        paused.store(true, Ordering::Relaxed);
        assert_eq!(watching(&mode, &paused), None);
        paused.store(false, Ordering::Relaxed);
        mode.store(ScreenMode::Never.to_u8(), Ordering::Relaxed);
        assert_eq!(watching(&mode, &paused), None);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn nothing_is_captured_or_queued_while_the_session_is_not_connected() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let (em, ev_rx) = Emitter::for_test();
        let mode = Arc::new(AtomicU8::new(ScreenMode::Always.to_u8()));
        let ready = Arc::new(AtomicBool::new(false));
        let task = tokio::spawn(run(Watch {
            tx,
            heard: SharedHeard::default(),
            mode,
            paused: Arc::default(),
            ready: ready.clone(),
            connections: Arc::default(),
            em,
            saving: false,
            grab: || Ok(DynamicImage::new_rgb8(64, 64)),
        }));
        tokio::time::sleep(Duration::from_millis(3600)).await;
        assert!(rx.try_recv().is_err(), "sin conexión no sale nada");
        assert_eq!(ev_rx.try_iter().count(), 0, "ni se enciende la cámara");
        ready.store(true, Ordering::Relaxed);
        // Al conectar sale el fotograma inicial: no quedó dado por enviado.
        let sent = tokio::time::timeout(Duration::from_secs(5), rx.recv()).await;
        assert!(matches!(sent, Ok(Some(Cmd::Frame(_)))));
        task.abort();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_new_connection_gets_the_screen_again_even_if_it_did_not_change() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let (em, _events) = Emitter::for_test();
        let connections = Arc::new(AtomicU64::new(1));
        let task = tokio::spawn(run(Watch {
            tx,
            heard: SharedHeard::default(),
            mode: Arc::new(AtomicU8::new(ScreenMode::Auto.to_u8())),
            paused: Arc::default(),
            ready: Arc::new(AtomicBool::new(true)),
            connections: connections.clone(),
            em,
            saving: true,
            grab: || Ok(DynamicImage::new_rgb8(64, 64)),
        }));
        let mut next = async |within: u64| {
            tokio::time::timeout(Duration::from_millis(within), rx.recv()).await
        };
        assert!(matches!(next(8000).await, Ok(Some(Cmd::Frame(_)))));
        assert!(
            next(4500).await.is_err(),
            "una pantalla quieta no se repite"
        );
        connections.store(2, Ordering::Relaxed);
        assert!(matches!(next(8000).await, Ok(Some(Cmd::Frame(_)))));
        task.abort();
    }

    #[test]
    fn always_refreshes_a_screen_that_is_mentioned_like_auto_does() {
        // La huella no ve todos los cambios de texto: si se habla de la pantalla, se vuelve a enviar.
        let t0 = Instant::now();
        let mut s = FrameState::default();
        s.mark_sent(p(0), t0);
        for mode in [ScreenMode::Auto, ScreenMode::Always] {
            assert!(
                !s.should_send(mode, true, p(0), at(t0, 9), false),
                "{mode:?}"
            );
            assert!(
                s.should_send(mode, true, p(0), at(t0, 10), false),
                "{mode:?}"
            );
        }
        assert!(!s.should_send(ScreenMode::Always, false, p(0), at(t0, 3600), false));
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
