//! Una sesión en vivo: se conecta, vuelve a conectar tras un corte y cambia de clave si hace falta.
use super::connection::{serve, Outcome};
use super::keyring::{Keys, Spare, QUOTA_PAUSE, REFUSED_PAUSE};
use super::protocol::Exchange;
use super::waiting::Waiting;
use crate::audio::Speech;
use crate::events::{Cmd, Emitter, Ev, SessionEnd};
use crate::heard::SharedHeard;
use crate::service_errors::{error_advice, is_quota_error, is_refused, is_search_error};
use crate::status::Status;
use crate::turns::{should_show, Turns};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

pub const MAX_RECONNECTS: u32 = 3;
/// Frases de la persona que se recuerdan sin que haya habido ninguna respuesta entre medias.
pub const OWN_KEPT: usize = 20;
const RETRY_PAUSE: Duration = Duration::from_secs(2);
/// Una conexión que aguantó esto se considera buena: el siguiente corte vuelve a tener todos los reintentos.
const STABLE_AFTER: Duration = Duration::from_secs(60);
/// Un aviso de cierre antes de esto no es la rotación normal de Google: cuenta como un corte.
pub const MIN_ROTATE: Duration = Duration::from_secs(10);

/// Una práctica: la IA hace de la otra persona. Oye el micrófono y contesta con esta voz.
#[derive(Clone)]
pub struct Voice {
    /// El nombre de la voz de Gemini.
    pub name: &'static str,
    pub speech: Speech,
    /// Cuánto puede callar la persona antes de que la IA lo note (`PERSON_WAIT`).
    pub wait: Duration,
}

#[derive(Clone)]
pub struct SessionParams {
    /// Dirección del servicio (la de Google; las pruebas usan un servidor local).
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub system_prompt: String,
    /// Quién habla al otro lado, según el perfil con el que se empezó; `None`, sin nombre propio.
    pub other_side: Option<&'static str>,
    pub language: String,
    pub google_search: bool,
    /// Silencio (ms) que se espera tras la voz antes de responder.
    pub silence_ms: u32,
    /// Modo ahorro: limita la memoria de la conversación.
    pub saving: bool,
    /// Tiempo máximo sin que el servidor conteste una petición o acepte datos.
    pub response_timeout: Duration,
    /// Lo mínimo que dura una conexión para renovarla sin contar un corte (`MIN_ROTATE`).
    pub min_rotate: Duration,
    /// Otras claves, por orden, para cuando la cuota de la actual se agote.
    pub spares: Vec<Spare>,
    /// Con quién se practica; nada en una reunión.
    pub voice: Option<Voice>,
}

#[derive(Clone)]
pub struct Session {
    key: Arc<Mutex<String>>,
    tx: UnboundedSender<Cmd>,
    realtime: Arc<AtomicBool>,
    ready: Arc<AtomicBool>,
    connections: Arc<AtomicU64>,
    task: tokio::task::AbortHandle,
}

/// Reintentos ya gastados antes de decidir sobre un corte. Google cierra las conexiones largas cada pocos
/// minutos, así que solo cuentan los cortes seguidos; si no, una reunión larga acabaría cerrándose.
fn attempts_after(attempts: u32, was_ready: bool, lasted: Duration) -> u32 {
    if was_ready && lasted >= STABLE_AFTER {
        0
    } else {
        attempts
    }
}

/// ¿Se abre otra conexión al momento, sin pausa ni gastar un reintento?
fn rotates(was_ready: bool, lasted: Duration, least: Duration) -> bool {
    was_ready && lasted >= least
}

impl Session {
    pub fn start(
        rt: &tokio::runtime::Handle,
        em: Emitter,
        params: SessionParams,
        realtime: bool,
        heard: SharedHeard,
    ) -> Self {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let state = State {
            keys: Keys::new(&params),
            key: Arc::new(Mutex::new(params.api_key.clone())),
            params,
            em,
            realtime: Arc::new(AtomicBool::new(realtime)),
            ready: Arc::default(),
            connections: Arc::default(),
            heard,
            history: Vec::new(),
            own: Vec::new(),
            waiting: Waiting::default(),
            unread: Vec::new(),
            reconnecting: false,
            attempts: 0,
        };
        Self {
            key: state.key.clone(),
            tx,
            realtime: state.realtime.clone(),
            ready: state.ready.clone(),
            connections: state.connections.clone(),
            task: rt.spawn(state.run(rx)).abort_handle(),
        }
    }
    /// ¿La sesión está conectada y lista para recibir audio, imágenes y mensajes?
    pub fn is_ready(&self) -> bool {
        self.ready.load(Ordering::Relaxed)
    }
    /// Activa o desactiva las respuestas automáticas (sin escribir ni pulsar botones).
    pub fn set_realtime(&self, on: bool) {
        self.realtime.store(on, Ordering::Relaxed);
    }
    /// La clave con la que está conectada o conectando la sesión.
    pub fn active_key(&self) -> String {
        self.key.lock().map(|k| k.clone()).unwrap_or_default()
    }
    /// La misma clave, para quien abre otra conexión de esta sesión.
    pub fn key_handle(&self) -> Arc<Mutex<String>> {
        self.key.clone()
    }
    /// El mismo indicador de `is_ready`, para quien vigila en segundo plano.
    pub fn ready_handle(&self) -> Arc<AtomicBool> {
        self.ready.clone()
    }
    /// Cuántas conexiones se han abierto: una nueva no ha visto nada de lo enviado a la anterior.
    pub fn connections_handle(&self) -> Arc<AtomicU64> {
        self.connections.clone()
    }
    pub fn sender(&self) -> UnboundedSender<Cmd> {
        self.tx.clone()
    }
    /// ¿Terminó, sola o porque se cerró? Ya nadie recibe lo que se le envíe.
    pub fn is_over(&self) -> bool {
        self.tx.is_closed()
    }
    /// Cierra ya: aunque esté conectando o esperando para reintentar.
    pub fn close(&self) {
        self.task.abort();
    }
}

/// Lo que dura toda la sesión, conexión tras conexión.
pub struct State {
    pub params: SessionParams,
    pub em: Emitter,
    pub realtime: Arc<AtomicBool>,
    pub ready: Arc<AtomicBool>,
    pub connections: Arc<AtomicU64>,
    pub heard: SharedHeard,
    /// Preguntas y respuestas terminadas, para contárselas a la conexión siguiente.
    pub history: Vec<Exchange>,
    /// Lo que dijo la persona desde el último turno terminado.
    pub own: Vec<String>,
    pub waiting: Waiting,
    /// Lo que llegó sin conexión, en su orden. Hasta que se conecte no se sabe qué vale: un cambio de clave
    /// necesita el audio que un corte descarta.
    pub unread: Vec<Cmd>,
    pub reconnecting: bool,
    keys: Keys,
    /// La clave en uso, a la vista de la app.
    key: Arc<Mutex<String>>,
    /// Reintentos gastados en los cortes seguidos.
    attempts: u32,
}

/// Qué se hace después de una conexión que terminó.
enum Next {
    Connect,
    /// Otra conexión, tras una pausa.
    Retry,
    /// La sesión termina: por qué, si es que ya no se puede seguir, y el estado que queda a la vista.
    End(Option<SessionEnd>, Status),
}

impl State {
    async fn run(mut self, mut rx: UnboundedReceiver<Cmd>) {
        loop {
            let started = tokio::time::Instant::now();
            let mut turns = Turns::new(self.params.voice.is_some());
            let outcome = serve(&mut self, &mut rx, &mut turns).await;
            self.break_off(&mut turns);
            // Si se cortó a media respuesta, lo que ya se vio se guarda.
            let before = turns.pending_speech();
            let out = turns.interrupted();
            self.close_turn(&before, &turns.pending_speech(), out, false);
            // Y lo que se estaba oyendo pasa a la memoria: la conexión siguiente lo pisaría.
            if let Ok(mut h) = self.heard.lock() {
                h.finish_turn();
            }
            self.reclaim_asked_in_writing(&mut turns);
            // Antes de colocar lo que dijo la persona hay que saber si la pregunta pasa a otra clave.
            let next = self.after(outcome, &turns, started.elapsed());
            if self.waiting.carried.is_none() {
                self.keep_unanswered(turns.pending_speech());
            }
            self.settle_own_words();
            self.catch_up(&mut rx); // la sesión puede terminar aquí
            match next {
                Next::Connect => {}
                Next::Retry => {
                    self.meanwhile(&mut rx, tokio::time::sleep(RETRY_PAUSE))
                        .await
                }
                Next::End(why, status) => {
                    self.place_own_words(); // ya nadie va a contestar
                    if let Some(why) = why {
                        self.em.emit(Ev::ReconnectFailed(why));
                    }
                    self.em.status(status);
                    return;
                }
            }
        }
    }

    fn after(&mut self, outcome: Outcome, turns: &Turns, lasted: Duration) -> Next {
        let was_ready = self.ready.swap(false, Ordering::Relaxed);
        self.keys.connected[self.keys.active] |= was_ready;
        self.attempts = attempts_after(self.attempts, was_ready, lasted);
        let error = match outcome {
            Outcome::UserClosed => {
                return Next::End(None, Status::Closed);
            }
            Outcome::Rotate if rotates(was_ready, lasted, self.params.min_rotate) => {
                self.reconnecting = true;
                // En una práctica le toca hablar a la persona: lo que diga ahora no se puede perder.
                self.waiting.switching |= self.params.voice.is_some();
                return Next::Connect;
            }
            Outcome::Rotate => "el servidor pidió cerrar la conexión nada más abrirla".into(),
            Outcome::Dropped(e) | Outcome::NeverConnected(e) => e,
        };
        // La búsqueda de Google tiene su propia cuota: sin ella se sigue, en vez de quedarse sin sesión.
        if self.params.google_search && !was_ready && is_search_error(&error) {
            self.params.google_search = false;
            self.params.system_prompt.push_str("\n\nWeb search is NOT available in this session: for recent events, say that your information may be out of date instead of stating it as current.");
            self.waiting.no_search = true;
            return Next::Connect;
        }
        // Sin cuota se pasa a la siguiente clave; una de repuesto que no sirve se salta.
        let spare = self.keys.active != 0;
        let spent = is_quota_error(&error);
        let refused = spare && !was_ready && is_refused(&error);
        // La que nunca conectó, agotados los reintentos, tampoco sirve. Se aparta para toda la sesión:
        // con la red caída no se dan vueltas entre claves.
        let exhausted = self.attempts >= MAX_RECONNECTS;
        let mute = spare && !self.keys.connected[self.keys.active] && exhausted;
        if spent || refused || mute {
            let pause = if spent { QUOTA_PAUSE } else { REFUSED_PAUSE };
            if self.switch_key(pause, turns) {
                // En una práctica se ve que la llamada se cortó: mientras tanto, la IA no oye. La que aún no
                // conectó ninguna vez sigue llamando.
                let connected = self.connections.load(Ordering::Relaxed) > 0;
                if connected && self.params.voice.is_some() {
                    let (attempt, max) = (1, MAX_RECONNECTS);
                    self.em.status(Status::Reconnecting { attempt, max });
                }
                return Next::Connect;
            }
            let why = if spent || refused {
                SessionEnd::Quota
            } else {
                SessionEnd::Network
            };
            return Next::End(Some(why), Status::Closed);
        }
        if !was_ready && !self.reconnecting {
            return Next::End(None, Status::Error(error_advice(&error)));
        }
        if exhausted {
            return Next::End(Some(SessionEnd::Network), Status::Closed);
        }
        self.attempts += 1;
        self.reconnecting = true;
        self.call_back();
        let (n, max) = (self.attempts, MAX_RECONNECTS);
        self.em.status(Status::Reconnecting { attempt: n, max });
        Next::Retry
    }

    /// Aparta la clave en uso y sigue con otra; `false` si no queda ninguna.
    fn switch_key(&mut self, pause: Duration, turns: &Turns) -> bool {
        let Some(name) = self.keys.switch(&mut self.params, pause) else {
            return false;
        };
        // Lo que se preguntó de viva voz y quedó sin respuesta pasa a la conexión siguiente.
        let said = turns.pending_speech();
        // Un ruido suelto no es una pregunta: el mismo filtro que las respuestas automáticas.
        if self.waiting.request.is_none()
            && should_show(false, self.realtime.load(Ordering::Relaxed), &said)
        {
            self.waiting.carried = Some(said);
        }
        if let Ok(mut key) = self.key.lock() {
            key.clone_from(&self.params.api_key);
        }
        self.em.emit(Ev::KeySwitched(name));
        self.waiting.no_search = false;
        self.waiting.switching = true;
        self.reconnecting = true;
        self.attempts = 0;
        self.call_back();
        true
    }
}

#[cfg(test)]
impl SessionParams {
    /// Una sesión cualquiera contra `base_url`.
    pub fn sample(base_url: String) -> Self {
        Self {
            base_url,
            api_key: "k-uno".into(),
            model: "m".into(),
            system_prompt: "s".into(),
            other_side: None,
            language: "es-US".into(),
            google_search: false,
            silence_ms: 1200,
            saving: false,
            response_timeout: super::RESPONSE_TIMEOUT,
            min_rotate: MIN_ROTATE,
            spares: Vec::new(),
            voice: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_meeting_does_not_run_out_of_reconnections() {
        // tras una conexión estable, los reintentos vuelven a empezar
        assert_eq!(attempts_after(3, true, Duration::from_secs(600)), 0);
        // cortes seguidos o sin llegar a conectar siguen contando
        assert_eq!(attempts_after(2, true, Duration::from_secs(5)), 2);
        assert_eq!(attempts_after(2, false, Duration::from_secs(600)), 2);
    }

    #[test]
    fn only_a_long_lived_connection_rotates_for_free() {
        assert!(rotates(true, Duration::from_secs(600), MIN_ROTATE));
        assert!(!rotates(true, Duration::from_secs(1), MIN_ROTATE));
        assert!(!rotates(false, Duration::from_secs(600), MIN_ROTATE));
    }
}
