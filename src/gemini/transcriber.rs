//! Lo que la persona dice por el micrófono, en texto. Va por una conexión propia, con un modelo que solo
//! transcribe: así no hay quien le conteste. Cada frase se le cuenta a la sesión como contexto.
use super::protocol::{audio_at, service_url, transcription_setup};
use super::{CONNECT_TIMEOUT, RESPONSE_TIMEOUT};
use crate::events::{Cmd, Emitter, Ev, MICROPHONE_RATE};
use crate::service_errors::{error_advice, is_quota_error, is_refused, scrub};
use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::Message;

/// Intentos seguidos sin transcribir nada antes de rendirse.
const MAX_FAILURES: u32 = 3;
const RETRY_PAUSE: Duration = Duration::from_secs(2);
/// Lo que se espera a que siga llegando una frase antes de darla por terminada.
const PHRASE_PAUSE: Duration = Duration::from_millis(1500);
/// Sin que la persona hable, la conexión se cierra: no ocupa una de las pocas que da la cuota gratuita.
const IDLE: Duration = Duration::from_secs(60);
/// Al apagar el micrófono, o cuando Google avisa de que va a cerrar, lo que se espera a la última frase.
const LAST_PHRASE: Duration = Duration::from_secs(3);

pub struct TranscriberParams {
    pub base_url: String,
    pub model: String,
    /// La clave con la que va la sesión, que puede cambiar a mitad.
    pub key: Arc<Mutex<String>>,
    /// La sesión a la que se le cuenta lo dicho.
    pub session: UnboundedSender<Cmd>,
}

/// La transcripción del micrófono. Al soltar todos los que envían audio, entrega la última frase y termina;
/// si termina la sesión, para en el acto.
pub struct Transcriber(tokio::task::AbortHandle);

impl Transcriber {
    /// Devuelve también por dónde se le envía el audio.
    pub fn start(
        rt: &tokio::runtime::Handle,
        em: Emitter,
        params: TranscriberParams,
    ) -> (Self, UnboundedSender<Cmd>) {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let session = params.session.clone();
        let task = rt.spawn(async move {
            tokio::select! {
                () = run(params, em, rx) => {}
                () = session.closed() => {} // la sesión terminó sola: ya no hay a quién contárselo
            }
        });
        (Self(task.abort_handle()), tx)
    }

    /// Cierra ya, sin esperar a nada.
    pub fn close(&self) {
        self.0.abort();
    }
}

async fn run(params: TranscriberParams, em: Emitter, mut rx: UnboundedReceiver<Cmd>) {
    let mut failures = 0;
    // La conexión se abre al empezar a hablar; lo que se dice mientras tanto espera en `rx`.
    while let Some(cmd) = rx.recv().await {
        let Cmd::Audio(first) = cmd else { continue };
        let Err(error) = transcribe(&params, &mut rx, &first).await else {
            failures = 0;
            continue;
        };
        if rx.is_closed() {
            return; // se apagó mientras tanto: no hay nada de qué avisar
        }
        failures += 1;
        // Sin cuota, sin permiso o sin ese modelo, insistir no sirve.
        if is_quota_error(&error) || is_refused(&error) || failures >= MAX_FAILURES {
            em.emit(Ev::MicrophoneFailed(error_advice(&error)));
            return;
        }
        tokio::time::sleep(RETRY_PAUSE).await;
    }
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn send(ws: &mut Socket, value: Value) -> Result<(), String> {
    let sending = ws.send(Message::text(value.to_string()));
    match tokio::time::timeout(RESPONSE_TIMEOUT, sending).await {
        Ok(sent) => sent.map_err(|e| e.to_string()),
        Err(_) => Err("tiempo de espera agotado al enviar".into()),
    }
}

/// El JSON del mensaje siguiente, o por qué ya no hay más.
async fn read(ws: &mut Socket) -> Result<Value, String> {
    loop {
        let text = match ws.next().await {
            Some(Ok(Message::Text(text))) => text.to_string(),
            Some(Ok(Message::Binary(bytes))) => String::from_utf8_lossy(&bytes).to_string(),
            Some(Ok(Message::Close(frame))) => {
                let reason = frame.map(|f| f.reason.to_string()).unwrap_or_default();
                return Err(format!("el servidor cerró la conexión: {reason}"));
            }
            Some(Ok(_)) => continue,
            Some(Err(e)) => return Err(e.to_string()),
            None => return Err("el servidor cerró la conexión".into()),
        };
        if let Ok(value) = serde_json::from_str(&text) {
            return Ok(value);
        }
    }
}

/// Un error del servidor en un mensaje, si lo es.
fn told_error(value: &Value) -> Option<String> {
    let message = value.pointer("/error/message")?.as_str()?;
    Some(message.to_string())
}

async fn open(params: &TranscriberParams, key: &str) -> Result<Socket, String> {
    let url = service_url(&params.base_url, "v1beta", key);
    let (mut ws, _) = tokio_tungstenite::connect_async(url)
        .await
        .map_err(|e| e.to_string())?;
    send(&mut ws, transcription_setup(&params.model)).await?;
    loop {
        let value = read(&mut ws).await?;
        if let Some(error) = told_error(&value) {
            return Err(error);
        }
        if value.get("setupComplete").is_some() {
            return Ok(ws);
        }
    }
}

/// Abre una conexión y transcribe hasta que ya no hace falta. Es un error si no llegó a servir.
async fn transcribe(
    params: &TranscriberParams,
    rx: &mut UnboundedReceiver<Cmd>,
    first: &[u8],
) -> Result<(), String> {
    let key = params
        .key
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let opening = tokio::time::timeout(CONNECT_TIMEOUT, open(params, &key)).await;
    let opened = opening.unwrap_or_else(|_| Err("tiempo de espera agotado al conectar".into()));
    let mut ws = opened.map_err(|e| scrub(&e, &key))?;
    let mut phrase = Phrase {
        text: String::new(),
        session: &params.session,
        delivered: false,
    };
    let ended = attend(&mut ws, rx, first, &mut phrase).await;
    phrase.deliver(); // lo que ya se había entendido no se pierde con la conexión
    match ended {
        // Google cierra las conexiones cada pocos minutos: si ya sirvió, no es un fallo.
        Err(error) if !phrase.delivered || is_quota_error(&error) => Err(scrub(&error, &key)),
        _ => Ok(()),
    }
}

/// Lo que se va entendiendo de una frase.
struct Phrase<'a> {
    text: String,
    session: &'a UnboundedSender<Cmd>,
    /// Ya se entregó alguna.
    delivered: bool,
}

impl Phrase<'_> {
    fn add(&mut self, text: &str) {
        if self.text.ends_with(['.', '?', '!', '…']) {
            self.text.push(' '); // dos frases seguidas llegan sin separar
        }
        self.text.push_str(text);
    }

    fn deliver(&mut self) {
        let text = std::mem::take(&mut self.text);
        if text.chars().any(char::is_alphanumeric) {
            self.delivered = true;
            let _ = self.session.send(Cmd::UserSaid(text.trim().to_string()));
        }
    }
}

async fn attend(
    ws: &mut Socket,
    rx: &mut UnboundedReceiver<Cmd>,
    first: &[u8],
    phrase: &mut Phrase<'_>,
) -> Result<(), String> {
    let audio = |pcm: Option<&[u8]>| audio_at(pcm, MICROPHONE_RATE);
    send(ws, audio(Some(first))).await?;
    let mut last = Instant::now(); // lo último que se envió o se entendió
    let mut pending = true; // se envió audio que aún no está en texto
    let mut leaving = false;
    // Con el micrófono apagado, hasta cuándo se espera a la última frase.
    let mut closing: Option<Instant> = None;
    loop {
        let quiet = match (phrase.text.is_empty(), leaving) {
            (false, _) => PHRASE_PAUSE,
            (true, true) => LAST_PHRASE,
            (true, false) => IDLE,
        };
        let until = closing.unwrap_or(last + quiet).min(last + quiet);
        tokio::select! {
            cmd = rx.recv(), if closing.is_none() => {
                match cmd {
                    Some(Cmd::Audio(pcm)) => {
                        pending = true;
                        send(ws, audio(Some(&pcm))).await?;
                    }
                    Some(Cmd::AudioEnd) => send(ws, audio(None)).await?,
                    Some(_) => continue,
                    None => {
                        closing = Some(Instant::now() + LAST_PHRASE);
                        send(ws, audio(None)).await?;
                    }
                }
                if phrase.text.is_empty() {
                    last = Instant::now();
                }
            }
            value = read(ws) => {
                let value = value?;
                if let Some(error) = told_error(&value) {
                    return Err(error);
                }
                leaving |= value.get("goAway").is_some();
                let content = |path: &str| value.pointer(&format!("/serverContent/{path}"));
                if let Some(text) = content("inputTranscription/text").and_then(Value::as_str) {
                    phrase.add(text);
                    last = Instant::now();
                }
                let ended = |name| content(name).and_then(Value::as_bool).unwrap_or(false);
                if ended("generationComplete") || ended("turnComplete") {
                    phrase.deliver();
                    pending = false;
                    if closing.is_some() {
                        return Ok(());
                    }
                }
            }
            () = tokio::time::sleep_until(until) => {
                if phrase.text.is_empty() || closing.is_some() {
                    return Ok(()); // nadie habla, o ya no va a llegar nada más
                }
                phrase.deliver();
                pending = false;
            }
        }
        if leaving && !pending {
            return Ok(());
        }
    }
}
