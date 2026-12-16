//! Cliente de Gemini Live (WebSocket) y de generación con imágenes (HTTP). Solo habla con Google.
use crate::core::{Emitter, Ev, SharedHeard};
use crate::turns::{Out, Turns};
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio_tungstenite::tungstenite::Message;

const HOST: &str = "generativelanguage.googleapis.com";
const MAX_RECONNECTS: u32 = 3;
/// Una conexión que aguantó esto se considera buena: el siguiente corte vuelve a tener todos los reintentos.
const STABLE_AFTER: Duration = Duration::from_secs(60);

/// Reintentos ya gastados antes de decidir sobre un corte. Google cierra las conexiones largas cada pocos
/// minutos, así que solo cuentan los cortes seguidos; si no, una reunión larga acabaría cerrándose.
fn attempts_after(attempts: u32, was_ready: bool, lasted: Duration) -> u32 {
    if was_ready && lasted >= STABLE_AFTER {
        0
    } else {
        attempts
    }
}
/// Cada respuesta vuelve a cobrar toda la memoria de la conversación: al llegar a TRIGGER se recorta a TARGET.
const SAVING_TRIGGER_TOKENS: u32 = 16_000;
const SAVING_TARGET_TOKENS: u32 = 8_000;
/// Turnos que se recuerdan al modelo tras reconectar (ahorrando y sin ahorrar).
const RESUME_TURNS: (usize, usize) = (6, 20);
/// Pausa tras enviar una imagen: si la pregunta llega a la vez, el modelo responde sin haberla visto.
pub(crate) const FRAME_SETTLE: Duration = Duration::from_millis(1000);

pub enum Cmd {
    Audio(Vec<u8>),
    /// El audio se detuvo (silencio o pausa): avisa al servidor para que cierre el turno.
    AudioEnd,
    /// Fotograma de la pantalla (JPEG en base64) como contexto visual de la sesión.
    Frame(String),
    /// Petición escrita o de un botón: `label` es lo que ve el usuario; `text`, lo que se envía al modelo.
    Text {
        label: String,
        text: String,
    },
    Close,
}

#[derive(Clone)]
pub struct SessionParams {
    /// Dirección del servicio (la de Google; las pruebas usan un servidor local).
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub system_prompt: String,
    pub language: String,
    pub google_search: bool,
    /// Silencio (ms) que se espera tras la voz antes de responder.
    pub silence_ms: u32,
    /// Modo ahorro: limita la memoria de la conversación.
    pub saving: bool,
}

#[derive(Clone)]
pub struct Session {
    tx: UnboundedSender<Cmd>,
    realtime: Arc<AtomicBool>,
    ready: Arc<AtomicBool>,
    task: tokio::task::AbortHandle,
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
        let realtime = Arc::new(AtomicBool::new(realtime));
        let ready = Arc::new(AtomicBool::new(false));
        let task = rt
            .spawn(run(params, rx, em, realtime.clone(), ready.clone(), heard))
            .abort_handle();
        Self {
            tx,
            realtime,
            ready,
            task,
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
    pub fn sender(&self) -> UnboundedSender<Cmd> {
        self.tx.clone()
    }
    /// Cierra ya: aunque esté conectando o esperando para reintentar.
    pub fn close(&self) {
        let _ = self.tx.send(Cmd::Close);
        self.task.abort();
    }
}

/// Lo pedido que todavía no tiene respuesta: sobrevive a una reconexión.
#[derive(Default)]
struct Waiting {
    /// (nombre visible, texto para el modelo)
    request: Option<(String, String)>,
    frame: Option<String>,
}

impl Waiting {
    /// Guarda lo que llega sin conexión. El audio viejo se descarta; devuelve `false` si hay que cerrar.
    fn keep(&mut self, cmd: Cmd) -> bool {
        match cmd {
            Cmd::Close => return false,
            Cmd::Text { label, text } => self.request = Some((label, text)),
            Cmd::Frame(b64) => self.frame = Some(b64),
            Cmd::Audio(_) | Cmd::AudioEnd => {}
        }
        true
    }
}

enum Outcome {
    UserClosed,
    Dropped(String),
    NeverConnected(String),
    /// Google avisó de que va a cerrar: se abre otra conexión sin contarlo como fallo.
    Rotate,
}

/// Tiempo máximo para conectar y para que el servidor acepte la configuración.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// ¿El fallo se debe a la búsqueda de Google (sin cuota o sin permiso) y no a la red o a la clave?
fn is_search_error(error: &str) -> bool {
    let e = error.to_lowercase();
    ["quota", "search", "grounding", "tool"]
        .iter()
        .any(|w| e.contains(w))
}

/// ¿Se agotó la cuota o el límite de peticiones?
pub fn is_quota_error(error: &str) -> bool {
    let e = error.to_lowercase();
    [
        "quota",
        "429",
        "resource_exhausted",
        "resource exhausted",
        "rate limit",
        "too many requests",
    ]
    .iter()
    .any(|w| e.contains(w))
}

/// ¿El fallo afectaría a todos los modelos (cuota o red)? Un modelo lento no detiene las pruebas.
pub fn stops_model_tests(error: &str) -> bool {
    let e = error.to_lowercase();
    is_transient(&e) && !e.contains("timed out") && !e.contains("tiempo de espera")
}

/// Fallo pasajero (cuota, saturación o red): no dice nada malo de la clave ni del modelo.
pub fn is_transient(error: &str) -> bool {
    let e = error.to_lowercase();
    is_quota_error(&e)
        || [
            "500",
            "503",
            "unavailable",
            "overloaded",
            "high demand",
            "timed out",
            "tiempo de espera",
            "error sending request",
            "dns",
            "network",
            "os error",
            "io error",
            "connection reset",
            "connection refused",
        ]
        .iter()
        .any(|w| e.contains(w))
}

async fn run(
    mut params: SessionParams,
    mut rx: UnboundedReceiver<Cmd>,
    em: Emitter,
    realtime: Arc<AtomicBool>,
    ready: Arc<AtomicBool>,
    heard: SharedHeard,
) {
    let mut history: Vec<(String, String)> = Vec::new();
    let mut waiting = Waiting::default();
    let mut attempts = 0u32;
    let mut reconnecting = false;
    loop {
        let started = tokio::time::Instant::now();
        let mut turns = Turns::default();
        let outcome = serve(
            &params,
            &mut rx,
            &em,
            &mut turns,
            &mut history,
            &mut waiting,
            reconnecting,
            &realtime,
            &ready,
            &heard,
        )
        .await;
        // Si se cortó a media respuesta, lo que ya se vio se guarda.
        emit(&em, &mut history, turns.interrupted());
        let was_ready = ready.swap(false, Ordering::Relaxed);
        attempts = attempts_after(attempts, was_ready, started.elapsed());
        let error = match outcome {
            Outcome::UserClosed => {
                em.status("Session closed");
                return;
            }
            Outcome::Rotate => {
                reconnecting = true;
                continue;
            }
            Outcome::Dropped(e) | Outcome::NeverConnected(e) => e,
        };
        // La búsqueda de Google tiene su propia cuota: sin ella se sigue, en vez de quedarse sin sesión.
        if params.google_search && !was_ready && is_search_error(&error) {
            params.google_search = false;
            params.system_prompt.push_str("\n\nWeb search is NOT available in this session: for recent events, say that your information may be out of date instead of stating it as current.");
            em.status("Google Search is not available for your key; continuing without it");
            continue;
        }
        if is_quota_error(&error) {
            em.emit(Ev::ReconnectFailed("quota".into()));
            em.status("Session closed");
            return;
        }
        if !was_ready && !reconnecting {
            em.status(format!("Error: {error}"));
            return;
        }
        if attempts >= MAX_RECONNECTS {
            em.emit(Ev::ReconnectFailed("network".into()));
            em.status("Session closed");
            return;
        }
        attempts += 1;
        reconnecting = true;
        em.status(format!("Reconnecting... ({attempts}/{MAX_RECONNECTS})"));
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

/// Dirección del servicio en vivo. `base` es "wss://…" (en los tests, un servidor local).
pub(crate) fn live_url(base: &str, api_key: &str) -> String {
    format!("{base}/ws/google.ai.generativelanguage.v1alpha.GenerativeService.BidiGenerateContent?key={api_key}")
}

/// Raíz del servicio en vivo de Google.
pub(crate) fn live_base() -> String {
    format!("wss://{HOST}")
}

pub(crate) fn setup_message(p: &SessionParams) -> Value {
    let mut setup = json!({
        "model": format!("models/{}", p.model),
        "generationConfig": {
            "responseModalities": ["AUDIO"],
            "speechConfig": { "languageCode": p.language }
        },
        "systemInstruction": { "parts": [{ "text": p.system_prompt }] },
        "inputAudioTranscription": {},
        "outputAudioTranscription": {},
        "contextWindowCompression": { "slidingWindow": {} },
        "proactivity": { "proactiveAudio": true },
        // Respeta los silencios: solo cuenta la actividad de voz, espera a que la otra persona termine y no interrumpe.
        "realtimeInputConfig": {
            "automaticActivityDetection": {
                "disabled": false,
                "startOfSpeechSensitivity": "START_SENSITIVITY_LOW",
                "endOfSpeechSensitivity": "END_SENSITIVITY_LOW",
                "prefixPaddingMs": 150,
                "silenceDurationMs": p.silence_ms.clamp(500, 4000)
            },
            // Si vuelven a preguntar mientras el modelo sigue con su turno (su audio dura muchos segundos),
            // se atiende la nueva pregunta; con "no interrumpir" se perdía entera. El texto ya mostrado se queda.
            "activityHandling": "START_OF_ACTIVITY_INTERRUPTS",
            // Toda la entrada cuenta: con "solo actividad" se descartaban las imágenes de la pantalla enviadas
            // en silencio. El audio sin voz ya no se transmite, así que las pausas se respetan igual.
            "turnCoverage": "TURN_INCLUDES_ALL_INPUT"
        }
    });
    if p.saving {
        setup["contextWindowCompression"] = json!({ "triggerTokens": SAVING_TRIGGER_TOKENS.to_string(), "slidingWindow": { "targetTokens": SAVING_TARGET_TOKENS.to_string() } });
    }
    if p.google_search {
        setup["tools"] = json!([{ "googleSearch": {} }]);
    }
    json!({ "setup": setup })
}

type Sink = futures_util::stream::SplitSink<
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
    Message,
>;

async fn send(sink: &mut Sink, value: Value) -> bool {
    sink.send(Message::text(value.to_string())).await.is_ok()
}

fn frame_message(b64: &str) -> Value {
    json!({ "realtimeInput": { "video": { "data": b64, "mimeType": "image/jpeg" } } })
}

#[allow(clippy::too_many_arguments)]
async fn serve(
    p: &SessionParams,
    rx: &mut UnboundedReceiver<Cmd>,
    em: &Emitter,
    turns: &mut Turns,
    history: &mut Vec<(String, String)>,
    waiting: &mut Waiting,
    is_reconnect: bool,
    realtime: &Arc<AtomicBool>,
    ready_flag: &Arc<AtomicBool>,
    heard: &SharedHeard,
) -> Outcome {
    let url = live_url(&p.base_url, &p.api_key);
    let (ws, _) = match tokio::time::timeout(CONNECT_TIMEOUT, tokio_tungstenite::connect_async(url))
        .await
    {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => return Outcome::NeverConnected(scrub(&e.to_string(), &p.api_key)),
        Err(_) => return Outcome::NeverConnected("tiempo de espera agotado al conectar".into()),
    };
    // Lo pedido mientras no había conexión se conserva; el audio acumulado se descarta.
    while let Ok(cmd) = rx.try_recv() {
        if !waiting.keep(cmd) {
            return Outcome::UserClosed;
        }
    }
    let (mut sink, mut stream) = ws.split();
    if !send(&mut sink, setup_message(p)).await {
        return Outcome::NeverConnected("no se pudo enviar la configuración".into());
    }

    let mut ready = false;
    let mut leaving = false;
    let setup_deadline = tokio::time::Instant::now() + CONNECT_TIMEOUT;
    let dropped = |ready: bool, why: String| {
        if ready {
            Outcome::Dropped(why)
        } else {
            Outcome::NeverConnected(why)
        }
    };

    loop {
        let out = tokio::select! {
            _ = tokio::time::sleep_until(setup_deadline), if !ready => return Outcome::NeverConnected("tiempo de espera agotado al configurar".into()),
            cmd = rx.recv() => {
                let Some(cmd) = cmd else { return Outcome::UserClosed };
                if !ready {
                    if !waiting.keep(cmd) { return Outcome::UserClosed; }
                    continue;
                }
                let message = match cmd {
                    Cmd::Close => { let _ = sink.close().await; return Outcome::UserClosed; }
                    Cmd::Audio(bytes) => {
                        let data = base64::engine::general_purpose::STANDARD.encode(bytes);
                        json!({ "realtimeInput": { "audio": { "data": data, "mimeType": "audio/pcm;rate=24000" } } })
                    }
                    Cmd::AudioEnd => json!({ "realtimeInput": { "audioStreamEnd": true } }),
                    Cmd::Frame(b64) => frame_message(&b64),
                    Cmd::Text { label, text } => {
                        turns.request(label.clone()); // en la pantalla y el historial va el nombre, no la instrucción
                        waiting.request = Some((label, text.clone()));
                        json!({ "realtimeInput": { "text": text } })
                    }
                };
                if !send(&mut sink, message).await { return Outcome::Dropped("no se pudo enviar".into()); }
                continue;
            }
            incoming = stream.next() => {
                let text = match incoming {
                    None => return dropped(ready, "el servidor cerró la conexión".into()),
                    Some(Ok(Message::Text(t))) => t.to_string(),
                    Some(Ok(Message::Binary(b))) => String::from_utf8_lossy(&b).to_string(),
                    // Google dice el motivo al cerrar; mostrarlo ayuda a saber qué falla.
                    Some(Ok(Message::Close(frame))) => {
                        let reason = frame.map(|f| f.reason.to_string()).filter(|r| !r.is_empty()).unwrap_or_else(|| "revisa la clave y el modelo".into());
                        return dropped(ready, scrub(&format!("el servidor cerró la conexión: {reason}"), &p.api_key));
                    }
                    Some(Ok(_)) => continue,
                    Some(Err(e)) => return dropped(ready, scrub(&e.to_string(), &p.api_key)),
                };
                let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };

                if v.get("setupComplete").is_some() {
                    ready = true;
                    ready_flag.store(true, Ordering::Relaxed);
                    em.status("Live session connected");
                    if is_reconnect {
                        if let Some(ctx) = context_message(history, if p.saving { RESUME_TURNS.0 } else { RESUME_TURNS.1 }) {
                            send(&mut sink, json!({ "realtimeInput": { "text": ctx } })).await;
                        }
                        em.status("Reconnected! Listening...");
                    }
                    // Lo que se pidió sin conexión se envía ahora.
                    if let Some(b64) = waiting.frame.take() {
                        send(&mut sink, frame_message(&b64)).await;
                        tokio::time::sleep(FRAME_SETTLE).await;
                    }
                    if let Some((label, text)) = waiting.request.clone() {
                        turns.request(label);
                        send(&mut sink, json!({ "realtimeInput": { "text": text } })).await;
                    }
                    continue;
                }
                if let Some(err) = v.get("error") {
                    let message = err.get("message").and_then(Value::as_str).unwrap_or("desconocido");
                    if !ready {
                        return Outcome::NeverConnected(scrub(message, &p.api_key));
                    }
                    em.status(format!("Error: {}", scrub(message, &p.api_key)));
                    continue;
                }
                if v.get("goAway").is_some() {
                    leaving = true;
                }
                let Some(sc) = v.get("serverContent") else {
                    if leaving && turns.idle() && turns.pending_speech().is_empty() { return Outcome::Rotate; }
                    continue;
                };
                let flag = |name: &str| sc.get(name).and_then(Value::as_bool).unwrap_or(false);
                let mut out = Vec::new();
                if let Some(t) = sc.pointer("/inputTranscription/text").and_then(Value::as_str) {
                    out.extend(turns.input(t));
                    if let Ok(mut h) = heard.lock() {
                        h.set_current(&turns.pending_speech());
                    }
                }
                if let Some(t) = sc.pointer("/outputTranscription/text").and_then(Value::as_str) {
                    if waiting.request.as_ref().is_some_and(|(label, _)| turns.answering(label)) {
                        waiting.request = None; // ya está respondiendo
                    }
                    out.extend(turns.output(t, realtime.load(Ordering::Relaxed)));
                }
                let mut closed = false;
                if flag("interrupted") {
                    out.extend(turns.interrupted());
                    closed = true;
                }
                if flag("generationComplete") {
                    out.extend(turns.generation_complete());
                    closed = true;
                }
                if flag("turnComplete") {
                    out.extend(turns.turn_complete());
                    if turns.idle() {
                        waiting.request = None; // el modelo decidió no contestar: no se vuelve a pedir
                    }
                    closed = true;
                    em.status("Listening...");
                }
                if closed {
                    if let Ok(mut h) = heard.lock() {
                        h.finish_turn();
                        h.set_current(&turns.pending_speech());
                    }
                }
                out
            }
        };
        emit(em, history, out);
        if leaving && ready && turns.idle() && turns.pending_speech().is_empty() {
            return Outcome::Rotate;
        }
    }
}

/// Entrega lo que salió de los turnos y recuerda las respuestas terminadas para poder reconectar.
fn emit(em: &Emitter, history: &mut Vec<(String, String)>, out: Vec<Out>) {
    for item in out {
        match item {
            Out::Heard(t) => em.emit(Ev::Heard(t)),
            Out::Show { id, text } => em.emit(Ev::Response { id, text }),
            Out::Done { question, answer } => {
                history.push((question.clone(), answer.clone()));
                let keep = RESUME_TURNS.1;
                if history.len() > keep {
                    history.drain(..history.len() - keep); // no crece sin límite en reuniones largas
                }
                em.emit(Ev::Turn {
                    transcription: question,
                    response: answer,
                });
            }
        }
    }
}

fn context_message(history: &[(String, String)], turns: usize) -> Option<String> {
    let last: Vec<_> = history
        .iter()
        .rev()
        .take(turns)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    if last.is_empty() {
        return None;
    }
    let lines: Vec<String> = last
        .iter()
        .map(|(q, a)| format!("[Interviewer]: {q}\n[Your answer]: {a}"))
        .collect();
    Some(format!(
        "Session reconnected. Here's the conversation so far:\n\n{}\n\nContinue from here.",
        lines.join("\n\n")
    ))
}

/// Quita la clave de los mensajes de error antes de mostrarlos.
fn scrub(msg: &str, key: &str) -> String {
    if key.is_empty() {
        msg.to_string()
    } else {
        msg.replace(key, "***")
    }
}

/// Respuesta por HTTP (en streaming) con texto y, si se da, una captura. Es el respaldo cuando la sesión
/// en vivo no está disponible: incluye lo oído en el prompt. Devuelve el texto final.
pub async fn analyze_image(
    api_key: &str,
    model: &str,
    jpeg_b64: Option<String>,
    system: Option<&str>,
    prompt: &str,
    id: u64,
    em: &Emitter,
) -> Result<String, String> {
    let url = format!("https://{HOST}/v1beta/models/{model}:streamGenerateContent?alt=sse");
    let mut parts = Vec::new();
    if let Some(img) = jpeg_b64 {
        parts.push(json!({ "inlineData": { "mimeType": "image/jpeg", "data": img } }));
    }
    parts.push(json!({ "text": prompt }));
    let mut body = json!({ "contents": [{ "role": "user", "parts": parts }] });
    if let Some(sys) = system {
        body["systemInstruction"] = json!({ "parts": [{ "text": sys }] });
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .post(url)
        .header("x-goog-api-key", api_key)
        .json(&body)
        .send()
        .await
        .map_err(|e| scrub(&e.to_string(), api_key))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(format!("{status}: {}", scrub(&text, api_key)));
    }
    let mut stream = resp.bytes_stream();
    let mut pending = String::new();
    let mut full = String::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| scrub(&e.to_string(), api_key))?;
        pending.push_str(&String::from_utf8_lossy(&chunk));
        while let Some(pos) = pending.find('\n') {
            let line: String = pending.drain(..=pos).collect();
            let Some(data) = line.trim().strip_prefix("data:") else {
                continue;
            };
            let Ok(v) = serde_json::from_str::<Value>(data.trim()) else {
                continue;
            };
            if let Some(parts) = v
                .pointer("/candidates/0/content/parts")
                .and_then(Value::as_array)
            {
                for part in parts {
                    if let Some(t) = part.get("text").and_then(Value::as_str) {
                        full.push_str(t);
                        em.emit(Ev::Response {
                            id,
                            text: full.clone(),
                        });
                    }
                }
            }
        }
    }
    if full.trim().is_empty() {
        return Err("la respuesta llegó vacía".into());
    }
    Ok(full)
}

/// Modelos disponibles para la clave: los que admiten Gemini Live (bidiGenerateContent) y los que sirven para analizar imágenes.
#[derive(serde::Serialize, serde::Deserialize, Default, Clone)]
pub struct ModelList {
    pub live: Vec<String>,
    pub vision: Vec<String>,
}

/// Consulta a Google los modelos disponibles. También sirve para probar la clave.
pub async fn list_models(api_key: &str) -> Result<ModelList, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let mut out = ModelList {
        live: Vec::new(),
        vision: Vec::new(),
    };
    let mut token: Option<String> = None;
    loop {
        let mut url = format!("https://{HOST}/v1beta/models?pageSize=1000");
        if let Some(t) = &token {
            url.push_str(&format!("&pageToken={t}"));
        }
        let resp = client
            .get(url)
            .header("x-goog-api-key", api_key)
            .send()
            .await
            .map_err(|e| scrub(&e.to_string(), api_key))?;
        let status = resp.status();
        let v: Value = resp.json().await.map_err(|e| e.to_string())?;
        if !status.is_success() {
            let msg = v
                .pointer("/error/message")
                .and_then(Value::as_str)
                .unwrap_or("error");
            return Err(format!("{status}: {}", scrub(msg, api_key)));
        }
        for m in v
            .get("models")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let methods = m
                .get("supportedGenerationMethods")
                .and_then(Value::as_array);
            let has = |name: &str| methods.is_some_and(|a| a.iter().any(|x| x == name));
            let Some(n) = m
                .get("name")
                .and_then(Value::as_str)
                .map(|n| n.trim_start_matches("models/").to_string())
            else {
                continue;
            };
            if has("bidiGenerateContent") {
                out.live.push(n.clone());
            }
            if has("generateContent") && is_vision_candidate(&n) {
                out.vision.push(n);
            }
        }
        token = v
            .get("nextPageToken")
            .and_then(Value::as_str)
            .map(String::from);
        if token.is_none() {
            break;
        }
    }
    out.live.sort();
    out.vision.sort();
    Ok(out)
}

/// Modelos de texto/visión generales (descarta audio, imágenes generadas, embeddings, etc.).
fn is_vision_candidate(name: &str) -> bool {
    name.starts_with("gemini-")
        && name.contains("flash")
        && ![
            "live",
            "tts",
            "image",
            "audio",
            "embedding",
            "native",
            "robotics",
            "computer",
        ]
        .iter()
        .any(|w| name.contains(w))
}

/// Versión que aparece en el nombre ("gemini-3.1-flash-…" → 310). Sin número, 0.
fn version_of(name: &str) -> u32 {
    name.split('-')
        .find_map(|part| part.parse::<f32>().ok())
        .map_or(0, |v| (v * 100.0) as u32)
}

fn is_stable(name: &str) -> bool {
    !name.contains("preview") && !name.contains("exp")
}

/// Modelo para analizar capturas, elegido de la lista de Google: completo (no "lite"), estable y lo más nuevo posible.
pub fn pick_vision_model(vision: &[String]) -> Option<String> {
    vision_candidates(vision).into_iter().next()
}

/// Los modelos para capturas, del preferido al último recurso.
pub fn vision_candidates(vision: &[String]) -> Vec<String> {
    let mut list = vision.to_vec();
    list.sort_by(|a, b| {
        (!b.contains("lite"), is_stable(b), version_of(b), b.as_str()).cmp(&(
            !a.contains("lite"),
            is_stable(a),
            version_of(a),
            a.as_str(),
        ))
    });
    list
}

/// Elección provisional mientras no hay pruebas (no se muestra como recomendado), sin nombres fijos: de la lista de Google se prefiere la familia Flash
/// (respuesta rápida), no "lite", la versión más alta y, a igual versión, la estable.
pub fn provisional_model(models: &[String]) -> Option<String> {
    models
        .iter()
        .max_by_key(|m| {
            (
                m.contains("flash"),
                !m.contains("lite"),
                version_of(m),
                is_stable(m),
                m.contains("live"),
                m.as_str(),
            )
        })
        .cloned()
}

#[cfg(test)]
mod session_tests {
    //! La sesión entera contra un servidor local que se comporta mal a propósito.
    use super::*;
    use futures_util::{SinkExt, StreamExt};

    type Server = tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>;

    async fn accept(listener: &tokio::net::TcpListener) -> Server {
        let (stream, _) = listener.accept().await.unwrap();
        tokio_tungstenite::accept_async(stream).await.unwrap()
    }

    async fn read(ws: &mut Server) -> Value {
        loop {
            match ws.next().await.expect("mensaje").unwrap() {
                Message::Text(t) => return serde_json::from_str(&t).unwrap(),
                Message::Binary(b) => return serde_json::from_slice(&b).unwrap(),
                _ => {}
            }
        }
    }

    async fn say(ws: &mut Server, value: Value) {
        ws.send(Message::text(value.to_string())).await.unwrap();
    }

    fn start(base: String, search: bool) -> (Session, std::sync::mpsc::Receiver<Ev>) {
        let (tx, rx) = std::sync::mpsc::channel();
        let em = Emitter::new(tx, eframe::egui::Context::default());
        let params = SessionParams {
            base_url: base,
            api_key: "x".into(),
            model: "m".into(),
            system_prompt: "s".into(),
            language: "es-ES".into(),
            google_search: search,
            silence_ms: 1200,
            saving: false,
        };
        let session = Session::start(
            &tokio::runtime::Handle::current(),
            em,
            params,
            false,
            SharedHeard::default(),
        );
        (session, rx)
    }

    async fn wait_for(rx: &std::sync::mpsc::Receiver<Ev>, wanted: impl Fn(&Ev) -> bool) -> Ev {
        for _ in 0..400 {
            while let Ok(ev) = rx.try_recv() {
                if wanted(&ev) {
                    return ev;
                }
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("no llegó el evento esperado");
    }

    #[tokio::test]
    async fn a_request_lost_in_a_cut_is_sent_again_and_answered() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (session, rx) = start(format!("ws://{}", listener.local_addr().unwrap()), false);
        let mut first = accept(&listener).await;
        read(&mut first).await; // configuración
        say(&mut first, json!({ "setupComplete": {} })).await;
        wait_for(
            &rx,
            |e| matches!(e, Ev::Status(s) if s == "Live session connected"),
        )
        .await;
        let _ = session.sender().send(Cmd::Text {
            label: "Resumir".into(),
            text: "resume".into(),
        });
        assert_eq!(read(&mut first).await["realtimeInput"]["text"], "resume");
        drop(first); // se cae la red antes de responder

        let mut second = accept(&listener).await;
        read(&mut second).await;
        say(&mut second, json!({ "setupComplete": {} })).await;
        assert_eq!(read(&mut second).await["realtimeInput"]["text"], "resume");
        say(&mut second, json!({ "serverContent": { "outputTranscription": { "text": "hecho" }, "generationComplete": true } })).await;
        assert!(
            matches!(wait_for(&rx, |e| matches!(e, Ev::Response { .. })).await, Ev::Response { text, .. } if text == "hecho")
        );
        assert!(
            matches!(wait_for(&rx, |e| matches!(e, Ev::Turn { .. })).await, Ev::Turn { transcription, .. } if transcription == "Resumir")
        );
        session.close();
    }

    #[tokio::test]
    async fn without_search_quota_the_session_goes_on_without_search() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (session, rx) = start(format!("ws://{}", listener.local_addr().unwrap()), true);
        let mut first = accept(&listener).await;
        assert!(read(&mut first).await["setup"]["tools"].is_array());
        say(
            &mut first,
            json!({ "error": { "message": "You exceeded your current quota" } }),
        )
        .await;
        let mut second = accept(&listener).await;
        assert!(read(&mut second).await["setup"].get("tools").is_none());
        say(&mut second, json!({ "setupComplete": {} })).await;
        wait_for(
            &rx,
            |e| matches!(e, Ev::Status(s) if s == "Live session connected"),
        )
        .await;
        session.close();
    }

    #[tokio::test]
    async fn a_go_away_notice_opens_a_new_connection_without_failing() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (session, rx) = start(format!("ws://{}", listener.local_addr().unwrap()), false);
        let mut first = accept(&listener).await;
        read(&mut first).await;
        say(&mut first, json!({ "setupComplete": {} })).await;
        say(&mut first, json!({ "goAway": { "timeLeft": "5s" } })).await;
        let mut second = accept(&listener).await;
        read(&mut second).await;
        say(&mut second, json!({ "setupComplete": {} })).await;
        wait_for(
            &rx,
            |e| matches!(e, Ev::Status(s) if s == "Reconnected! Listening..."),
        )
        .await;
        session.close();
    }

    #[tokio::test]
    async fn a_closed_session_stops_at_once_and_never_reconnects() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (session, _rx) = start(format!("ws://{}", listener.local_addr().unwrap()), false);
        let mut first = accept(&listener).await;
        read(&mut first).await;
        session.close();
        let again = tokio::time::timeout(Duration::from_secs(3), listener.accept()).await;
        assert!(again.is_err(), "no debe volver a conectar");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::turns::should_show;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_long_meeting_does_not_run_out_of_reconnections() {
        // tras una conexión estable, los reintentos vuelven a empezar
        assert_eq!(attempts_after(3, true, Duration::from_secs(600)), 0);
        // cortes seguidos o sin llegar a conectar siguen contando
        assert_eq!(attempts_after(2, true, Duration::from_secs(5)), 2);
        assert_eq!(attempts_after(2, false, Duration::from_secs(600)), 2);
    }

    #[test]
    fn saving_mode_caps_the_conversation_memory() {
        let mut p = SessionParams {
            base_url: live_base(),
            api_key: String::new(),
            model: "m".into(),
            system_prompt: String::new(),
            language: "es-US".into(),
            google_search: false,
            silence_ms: 1200,
            saving: true,
        };
        let saving = setup_message(&p);
        assert_eq!(
            saving
                .pointer("/setup/contextWindowCompression/triggerTokens")
                .unwrap(),
            "16000"
        );
        assert_eq!(
            saving
                .pointer("/setup/contextWindowCompression/slidingWindow/targetTokens")
                .unwrap(),
            "8000"
        );
        p.saving = false;
        assert!(setup_message(&p)
            .pointer("/setup/contextWindowCompression/triggerTokens")
            .is_none());
    }

    #[test]
    fn a_busy_vision_model_is_replaced_by_the_next_one() {
        let list: Vec<String> = [
            "gemini-2.5-flash-lite",
            "gemini-2.5-flash",
            "gemini-3.8-flash",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(
            vision_candidates(&list),
            vec![
                "gemini-3.8-flash".to_string(),
                "gemini-2.5-flash".into(),
                "gemini-2.5-flash-lite".into()
            ]
        );
        assert!(is_transient("503 Service Unavailable: high demand"));
        assert!(
            is_transient("error sending request for url")
                && is_transient("tiempo de espera agotado")
        );
        assert!(
            !is_transient("400 invalid argument")
                && is_search_error("quota exceeded")
                && !is_search_error("dns error")
        );
    }

    #[test]
    fn screen_frames_sent_during_silence_are_part_of_the_turn() {
        let p = SessionParams {
            base_url: live_base(),
            api_key: String::new(),
            model: "m".into(),
            system_prompt: String::new(),
            language: "es-US".into(),
            google_search: false,
            silence_ms: 1200,
            saving: false,
        };
        let setup = setup_message(&p);
        assert_eq!(
            setup
                .pointer("/setup/realtimeInputConfig/turnCoverage")
                .unwrap(),
            "TURN_INCLUDES_ALL_INPUT"
        );
    }

    #[test]
    fn recommends_the_newest_flash_from_the_list() {
        let list = v(&[
            "gemini-2.5-flash-live",
            "gemini-3.1-flash-live-preview",
            "gemini-3.5-pro-live",
            "gemini-3.5-flash-lite-live",
        ]);
        assert_eq!(
            provisional_model(&list).as_deref(),
            Some("gemini-3.1-flash-live-preview")
        );
        assert_eq!(provisional_model(&[]), None);
    }

    #[test]
    fn same_version_prefers_the_stable_one() {
        let list = v(&["gemini-3.0-flash-live-preview", "gemini-3.0-flash-live"]);
        assert_eq!(
            provisional_model(&list).as_deref(),
            Some("gemini-3.0-flash-live")
        );
    }

    #[test]
    fn vision_model_prefers_stable_flash() {
        assert!(is_vision_candidate("gemini-2.5-flash"));
        assert!(!is_vision_candidate("gemini-2.5-flash-live"));
        assert!(!is_vision_candidate("gemini-2.5-flash-image"));
        assert!(!is_vision_candidate("gemini-2.5-flash-preview-tts"));
        assert!(!is_vision_candidate("gemini-2.5-pro"));
        let list = v(&[
            "gemini-2.5-flash",
            "gemini-2.5-flash-lite",
            "gemini-3.0-flash-preview",
        ]);
        assert_eq!(
            pick_vision_model(&list).as_deref(),
            Some("gemini-2.5-flash")
        );
        assert_eq!(
            pick_vision_model(&v(&["gemini-3.0-flash-preview"])).as_deref(),
            Some("gemini-3.0-flash-preview")
        );
    }

    #[test]
    fn setup_message_is_well_formed() {
        let p = SessionParams {
            base_url: live_base(),
            api_key: "k".into(),
            model: "m".into(),
            system_prompt: "sys".into(),
            language: "es-US".into(),
            google_search: false,
            silence_ms: 1200,
            saving: false,
        };
        let m = setup_message(&p);
        assert_eq!(m["setup"]["model"], "models/m");
        assert_eq!(
            m["setup"]["generationConfig"]["speechConfig"]["languageCode"],
            "es-US"
        );
        assert!(m["setup"].get("tools").is_none());
        let with_search = setup_message(&SessionParams {
            google_search: true,
            ..p
        });
        assert!(with_search["setup"]["tools"][0]
            .get("googleSearch")
            .is_some());
    }

    #[test]
    fn setup_respects_silences() {
        let p = SessionParams {
            base_url: live_base(),
            api_key: "k".into(),
            model: "m".into(),
            system_prompt: "s".into(),
            language: "es-US".into(),
            google_search: false,
            silence_ms: 1200,
            saving: false,
        };
        let cfg = &setup_message(&p)["setup"]["realtimeInputConfig"];
        assert_eq!(cfg["automaticActivityDetection"]["silenceDurationMs"], 1200);
        assert_eq!(
            cfg["automaticActivityDetection"]["endOfSpeechSensitivity"],
            "END_SENSITIVITY_LOW"
        );
        assert_eq!(cfg["activityHandling"], "START_OF_ACTIVITY_INTERRUPTS");
        assert_eq!(cfg["turnCoverage"], "TURN_INCLUDES_ALL_INPUT");
        // los valores extremos se limitan
        let low = &setup_message(&SessionParams {
            silence_ms: 10,
            ..p.clone()
        })["setup"]["realtimeInputConfig"];
        assert_eq!(low["automaticActivityDetection"]["silenceDurationMs"], 500);
        let high = &setup_message(&SessionParams {
            silence_ms: 99_999,
            ..p
        })["setup"]["realtimeInputConfig"];
        assert_eq!(
            high["automaticActivityDetection"]["silenceDurationMs"],
            4000
        );
    }

    #[test]
    fn automatic_answers_need_real_speech_and_manual_mode_blocks_them() {
        // modo automático: solo si se oyó algo real
        assert!(should_show(false, true, "¿Cuál es tu experiencia?"));
        assert!(!should_show(false, true, ""));
        assert!(!should_show(false, true, " . , "));
        assert!(!should_show(false, true, "ok"));
        // modo manual: solo lo pedido con botones o mensajes
        assert!(!should_show(false, false, "¿Cuál es tu experiencia?"));
        assert!(should_show(true, false, ""));
        assert!(should_show(true, true, ""));
    }

    #[test]
    fn scrub_hides_the_key() {
        assert_eq!(
            scrub("error con KEY123 en la URL", "KEY123"),
            "error con *** en la URL"
        );
        assert_eq!(scrub("sin clave", ""), "sin clave");
    }

    #[test]
    fn context_message_keeps_last_turns() {
        assert!(context_message(&[], 20).is_none());
        let hist: Vec<(String, String)> = (0..30)
            .map(|i| (format!("q{i}"), format!("a{i}")))
            .collect();
        let m = context_message(&hist, 20).unwrap();
        assert!(m.contains("q29") && m.contains("q10") && !m.contains("[Interviewer]: q9\n"));
    }
}
