//! Evaluación de modelos: cada modelo en vivo que ofrece Google se prueba con la misma conexión
//! que usa una sesión real, y la recomendación sale de los resultados (no de su nombre).
//!
//! Cuatro pruebas por modelo: seguir una instrucción, razonar sobre un texto, ver la pantalla
//! (una imagen) y oír (un audio hablado). Se mide además el tiempo hasta la primera palabra.
mod probes;
#[cfg(test)]
mod tests;

use self::probes::{Probe, PROBES};
use crate::gemini::{self, SessionParams};
use crate::{
    evals::{inconclusive, Eval, NOT_IN_SPARE_KEY, TEST_VERSION},
    service_errors,
};
use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use tokio_tungstenite::tungstenite::Message;

/// Modelos que se prueban a la vez.
pub const PARALLEL: usize = 3;
pub struct Timeouts {
    pub setup: Duration,
    pub answer: Duration,
    /// Pausa entre bloques de audio de 100 ms (en una sesión real llegan a ese ritmo).
    pub chunk_pace: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            setup: Duration::from_secs(10),
            answer: Duration::from_secs(12),
            chunk_pace: Duration::from_millis(100),
        }
    }
}

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn send(ws: &mut Ws, value: Value) -> Result<(), String> {
    ws.send(Message::text(value.to_string()))
        .await
        .map_err(|e| e.to_string())
}

/// Siguiente mensaje JSON del servidor antes de la hora límite.
async fn next_json(ws: &mut Ws, deadline: tokio::time::Instant) -> Result<Value, String> {
    loop {
        let msg = tokio::time::timeout_at(deadline, ws.next())
            .await
            .map_err(|_| "tiempo de espera agotado".to_string())?;
        let text = match msg {
            None => return Err("el servidor cerró la conexión".into()),
            Some(Err(e)) => return Err(e.to_string()),
            Some(Ok(Message::Text(t))) => t.to_string(),
            Some(Ok(Message::Binary(b))) => String::from_utf8_lossy(&b).to_string(),
            Some(Ok(Message::Close(frame))) => {
                // Sin motivo no dice nada del modelo: se cuenta como un corte.
                return Err(frame
                    .map(|f| f.reason.to_string())
                    .filter(|reason| !reason.is_empty())
                    .unwrap_or_else(|| "el servidor cerró la conexión".into()));
            }
            Some(Ok(_)) => continue,
        };
        if let Ok(v) = serde_json::from_str::<Value>(&text) {
            if let Some(err) = v.get("error") {
                return Err(err
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("error del servidor")
                    .to_string());
            }
            return Ok(v);
        }
    }
}

struct Reply {
    said: String,
    heard: bool,
    first_word: Option<Duration>,
}

/// Lee hasta que el modelo cierra su turno.
async fn collect(ws: &mut Ws, started: Instant, timeout: Duration) -> Result<Reply, String> {
    let deadline = tokio::time::Instant::now() + timeout;
    let mut reply = Reply {
        said: String::new(),
        heard: false,
        first_word: None,
    };
    loop {
        let v = match next_json(ws, deadline).await {
            Ok(v) => v,
            // Si ya contestó algo, vale aunque no llegue el fin de turno.
            Err(_) if !reply.said.is_empty() => return Ok(reply),
            Err(e) => return Err(e),
        };
        let Some(sc) = v.get("serverContent") else {
            continue;
        };
        if sc
            .pointer("/inputTranscription/text")
            .and_then(Value::as_str)
            .is_some_and(|t| !t.trim().is_empty())
        {
            reply.heard = true;
        }
        if let Some(t) = sc
            .pointer("/outputTranscription/text")
            .and_then(Value::as_str)
        {
            reply.first_word.get_or_insert_with(|| started.elapsed());
            reply.said.push_str(t);
        }
        if sc
            .get("turnComplete")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            && !reply.said.is_empty()
        {
            return Ok(reply);
        }
    }
}

/// Prueba un modelo y, si la clave en uso se quedó sin cuota, lo repite con la siguiente.
/// `current` es la clave en uso, compartida por las pruebas que van a la vez.
pub async fn probe_any(
    base: &str,
    keys: &[String],
    current: &AtomicUsize,
    model: &str,
    t: &Timeouts,
) -> Eval {
    loop {
        let used = current.load(Ordering::SeqCst);
        let result = probe(base, &keys[used], model, t).await;
        // También se salta una clave de repuesto que Google no acepta o que no tiene este modelo.
        let e = result.error.to_lowercase();
        let missing = used > 0 && (e.contains("is not found") || e.contains("is not supported"));
        let next = service_errors::is_quota_error(&e)
            || missing
            || (used > 0 && service_errors::is_key_refused(&e));
        if used + 1 < keys.len() && next {
            // Si otra prueba ya cambió de clave, no se salta una más.
            let _ = current.compare_exchange(used, used + 1, Ordering::SeqCst, Ordering::SeqCst);
            continue;
        }
        if missing {
            // Es cosa de la cuenta de repuesto, no del modelo: no se guarda como veredicto.
            return Eval {
                error: format!("{NOT_IN_SPARE_KEY}: {}", result.error),
                ..result
            };
        }
        return result;
    }
}

/// Prueba un modelo. `base` es la raíz del servicio (Google, o un servidor simulado en los tests).
pub async fn probe(base: &str, api_key: &str, model: &str, t: &Timeouts) -> Eval {
    let mut eval = Eval {
        model: model.to_string(),
        version: TEST_VERSION,
        total: PROBES.len() as u32,
        ..Default::default()
    };
    if let Err(e) = run(base, api_key, model, t, &mut eval).await {
        eval.error = e;
    }
    // La clave no puede acabar en model-tests.json, venga en el error o en una respuesta.
    if !api_key.is_empty() {
        for text in std::iter::once(&mut eval.error).chain(&mut eval.replies) {
            *text = text.replace(api_key, "***");
        }
    }
    eval
}

async fn run(
    base: &str,
    api_key: &str,
    model: &str,
    t: &Timeouts,
    eval: &mut Eval,
) -> Result<(), String> {
    let mut ws = open(base, api_key, model, t).await?;
    let mut latencies = Vec::new();
    let mut last_error = String::new();
    for (index, probe) in PROBES.iter().enumerate() {
        ask(&mut ws, probe, t.chunk_pace).await?;
        match collect(&mut ws, Instant::now(), t.answer).await {
            Ok(reply) => {
                latencies.extend(reply.first_word.map(|d| d.as_millis() as u32));
                note(eval, probe, &reply);
            }
            Err(e) => {
                eval.replies.push(format!("sin respuesta: {e}"));
                last_error = e;
                // Si ni las dos primeras preguntas obtienen respuesta, el modelo no sirve: no se sigue esperando.
                let unresponsive = !eval.compatible && index >= 1;
                if unresponsive || inconclusive(&last_error) {
                    break;
                }
            }
        }
    }
    latencies.sort_unstable();
    eval.latency_ms = latencies.get(latencies.len() / 2).copied().unwrap_or(0);
    let _ = ws.close(None).await; // ya se tiene lo que se quería
    if !eval.compatible || inconclusive(&last_error) {
        return Err(last_error);
    }
    Ok(())
}

/// Conecta y espera a que el modelo acepte la configuración de una sesión real.
async fn open(base: &str, api_key: &str, model: &str, t: &Timeouts) -> Result<Ws, String> {
    let connecting = tokio_tungstenite::connect_async(gemini::live_url(base, api_key));
    let (mut ws, _) = tokio::time::timeout(t.setup, connecting)
        .await
        .map_err(|_| "tiempo de espera agotado".to_string())?
        .map_err(|e| e.to_string())?;
    let params = SessionParams {
        voice: None,
        base_url: base.to_string(),
        api_key: api_key.to_string(),
        model: model.to_string(),
        system_prompt: "Responde siempre en español, muy breve y directo.".into(),
        other_side: None,
        language: "es-US".into(),
        google_search: false,
        silence_ms: 800,
        saving: true,
        response_timeout: gemini::RESPONSE_TIMEOUT,
        min_rotate: gemini::MIN_ROTATE,
        spares: Vec::new(),
    };
    send(&mut ws, gemini::setup_message(&params)).await?;
    let deadline = tokio::time::Instant::now() + t.setup;
    loop {
        let answer = next_json(&mut ws, deadline).await?;
        if answer.get("setupComplete").is_some() {
            return Ok(ws);
        }
    }
}

async fn ask(ws: &mut Ws, probe: &Probe, chunk_pace: Duration) -> Result<(), String> {
    match probe {
        Probe::Text { prompt, image, .. } => {
            if *image {
                send(ws, gemini::frame_message(&probes::red_jpeg())).await?;
                tokio::time::sleep(gemini::FRAME_SETTLE).await;
            }
            send(ws, gemini::text_message(prompt)).await
        }
        Probe::Audio { .. } => {
            // El audio va en bloques de 100 ms, seguido de silencio para que el modelo note el fin.
            let silence = std::iter::repeat_n(&[0u8; 4800][..], 12);
            for chunk in probes::spoken_question().chunks(4800).chain(silence) {
                send(ws, gemini::audio_message(Some(chunk))).await?;
                tokio::time::sleep(chunk_pace).await;
            }
            send(ws, gemini::audio_message(None)).await
        }
    }
}

/// Apunta cómo fue una pregunta contestada.
fn note(eval: &mut Eval, probe: &Probe, reply: &Reply) {
    let (Probe::Text { accepted, .. } | Probe::Audio { accepted }) = probe;
    let right = probes::answered(&reply.said, accepted);
    let mark = if right { "ok" } else { "mal" };
    let said: String = reply.said.trim().chars().take(120).collect();
    eval.compatible = true;
    eval.replies.push(format!("{mark}: {said}"));
    eval.correct += u32::from(right);
    match probe {
        // Para "oír" hace falta que transcriba lo que escuchó o que acierte la pregunta hablada.
        Probe::Audio { .. } => eval.hears = reply.heard || right,
        Probe::Text { image: true, .. } => eval.sees = right,
        Probe::Text { .. } => {}
    }
}
