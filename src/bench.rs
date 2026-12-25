//! Evaluación de modelos: cada modelo en vivo que ofrece Google se prueba con la misma conexión
//! que usa una sesión real, y la recomendación sale de los resultados (no de su nombre).
//!
//! Cuatro pruebas por modelo: seguir una instrucción, razonar sobre un texto, ver la pantalla
//! (una imagen) y oír (un audio hablado). Se mide además el tiempo hasta la primera palabra.
use crate::gemini::{self, SessionParams};
use crate::store;
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use tokio_tungstenite::tungstenite::Message;

/// Se sube cuando cambian las pruebas: los resultados anteriores dejan de valer.
pub const TEST_VERSION: u32 = 4;
/// Modelos que se prueban a la vez.
pub const PARALLEL: usize = 3;
/// Pregunta hablada en español: "¿Cuánto es doce más treinta?" (voz de Windows).
const QUESTION_WAV: &[u8] = include_bytes!("../assets/bench-question.wav");
const FILE: &str = "model-tests.json";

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

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Eval {
    pub model: String,
    pub version: u32,
    /// Conectó con nuestra configuración y contestó al menos una prueba.
    pub compatible: bool,
    pub correct: u32,
    pub total: u32,
    pub hears: bool,
    pub sees: bool,
    /// Mediana del tiempo hasta la primera palabra.
    pub latency_ms: u32,
    pub error: String,
    /// Lo que contestó en cada prueba (para saber por qué falló).
    pub replies: Vec<String>,
}

impl Eval {
    /// Orden de mejor a peor: que oiga, que acierte, que vea, y a igualdad, que sea más rápido.
    fn score(&self) -> (bool, u32, bool, std::cmp::Reverse<u32>) {
        (
            self.hears,
            self.correct,
            self.sees,
            std::cmp::Reverse(self.latency_ms),
        )
    }
}

/// Los modelos que sirven para la app completa (conectan, oyen y ven), del mejor al peor según las pruebas.
pub fn usable(evals: &[Eval], available: &[String]) -> Vec<String> {
    let mut good: Vec<&Eval> = evals
        .iter()
        .filter(|e| {
            e.version == TEST_VERSION
                && e.compatible
                && e.hears
                && e.sees
                && available.contains(&e.model)
        })
        .collect();
    good.sort_by(|a, b| {
        b.score()
            .cmp(&a.score())
            .then_with(|| a.model.cmp(&b.model))
    });
    good.into_iter().map(|e| e.model.clone()).collect()
}

/// El recomendado: el primero de los que sirven.
pub fn best(evals: &[Eval], available: &[String]) -> Option<String> {
    usable(evals, available).into_iter().next()
}

/// Modelos de la lista que todavía no tienen un resultado válido.
pub fn pending(evals: &[Eval], available: &[String]) -> Vec<String> {
    available
        .iter()
        .filter(|m| {
            !evals
                .iter()
                .any(|e| e.version == TEST_VERSION && &e.model == *m)
        })
        .cloned()
        .collect()
}

pub fn load() -> Vec<Eval> {
    let mut evals: Vec<Eval> = store::read_json(FILE);
    evals.retain(|e| !inconclusive(&e.error)); // un fallo pasajero no descarta un modelo para siempre
    evals
}

pub fn save(evals: &[Eval]) {
    if crate::dev_var("COPIAR_DEMO").is_some() {
        return;
    }
    crate::secure::save_json(&store::config_dir().join(FILE), evals, false);
}

/// Fallos pasajeros (cuota, red): no dicen nada del modelo y no se guardan.
pub fn is_transient(error: &str) -> bool {
    gemini::is_transient(error)
}

/// Marca de un modelo que no está en una cuenta de repuesto (en minúsculas, como se compara).
const NOT_IN_SPARE_KEY: &str = "sin este modelo la clave de repuesto";

/// Resultados que no dicen nada del modelo: no se guardan y se vuelve a probar.
pub fn inconclusive(error: &str) -> bool {
    let e = error.to_lowercase();
    // La clave, un fallo interno o un cierre sin motivo hablan de la cuenta o del servicio.
    is_transient(&e)
        || is_key_error(&e)
        || [
            "permission",
            "internal",
            "cerró la conexión",
            NOT_IN_SPARE_KEY,
        ]
        .iter()
        .any(|w| e.contains(w))
}

fn is_key_error(error: &str) -> bool {
    let e = error.to_lowercase();
    [
        "api key",
        "api_key",
        "unauthenticated",
        "invalid uri character",
    ]
    .iter()
    .any(|w| e.contains(w))
}

/// ¿Fallaría igual con los demás modelos? Entonces no se empiezan más pruebas.
pub fn stops_batch(error: &str) -> bool {
    gemini::stops_model_tests(error) || is_key_error(error)
}

fn normalize(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            other => other,
        })
        .collect()
}

fn answered(reply: &str, accepted: &[&str]) -> bool {
    let reply = normalize(reply);
    accepted.iter().any(|a| reply.contains(a))
}

/// Imagen de prueba: un cuadrado rojo.
fn red_jpeg() -> String {
    let img = image::RgbImage::from_pixel(320, 240, image::Rgb([220, 20, 20]));
    let mut out = std::io::Cursor::new(Vec::new());
    let _ = img.write_to(&mut out, image::ImageFormat::Jpeg);
    base64::engine::general_purpose::STANDARD.encode(out.into_inner())
}

/// Muestras PCM del WAV (salta la cabecera hasta el bloque "data").
fn pcm() -> &'static [u8] {
    QUESTION_WAV
        .windows(4)
        .position(|w| w == b"data")
        .map_or(&[], |i| &QUESTION_WAV[i + 8..])
}

enum Probe {
    Text {
        prompt: &'static str,
        image: bool,
        accepted: &'static [&'static str],
    },
    Audio {
        accepted: &'static [&'static str],
    },
}

const PROBES: [Probe; 4] = [
    Probe::Text { prompt: "Responde solo con el número: ¿cuánto es 17 + 26?", image: false, accepted: &["43", "cuarenta y tres"] },
    Probe::Text { prompt: "Texto: 'La reunión pasó del martes al viernes a las 3'. ¿Qué día es ahora la reunión? Responde con una palabra.", image: false, accepted: &["viernes"] },
    Probe::Text { prompt: "¿De qué color es la imagen que ves? Responde con una palabra.", image: true, accepted: &["rojo", "roja", "red"] },
    Probe::Audio { accepted: &["42", "cuarenta y dos"] },
];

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
        let next = gemini::is_quota_error(&e) || missing || (used > 0 && is_key_error(&e));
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
    let url = gemini::live_url(base, api_key);
    let (mut ws, _) = tokio::time::timeout(t.setup, tokio_tungstenite::connect_async(url))
        .await
        .map_err(|_| "tiempo de espera agotado".to_string())?
        .map_err(|e| e.to_string())?;
    let params = SessionParams {
        base_url: base.to_string(),
        api_key: api_key.to_string(),
        model: model.to_string(),
        system_prompt: "Responde siempre en español, muy breve y directo.".into(),
        language: "es-US".into(),
        google_search: false,
        silence_ms: 800,
        saving: true,
        response_timeout: gemini::RESPONSE_TIMEOUT,
        spares: Vec::new(),
    };
    send(&mut ws, gemini::setup_message(&params)).await?;
    let deadline = tokio::time::Instant::now() + t.setup;
    while next_json(&mut ws, deadline)
        .await?
        .get("setupComplete")
        .is_none()
    {}

    let mut latencies = Vec::new();
    let mut last_error = String::new();
    for (index, probe) in PROBES.iter().enumerate() {
        let accepted = match probe {
            Probe::Text {
                prompt,
                image,
                accepted,
            } => {
                if *image {
                    send(&mut ws, json!({ "realtimeInput": { "video": { "data": red_jpeg(), "mimeType": "image/jpeg" } } })).await?;
                    tokio::time::sleep(gemini::FRAME_SETTLE).await;
                }
                send(&mut ws, json!({ "realtimeInput": { "text": prompt } })).await?;
                accepted
            }
            Probe::Audio { accepted } => {
                // El audio va en bloques de 100 ms, seguido de silencio para que el modelo note el fin.
                let silence = vec![0u8; 4800];
                for chunk in pcm()
                    .chunks(4800)
                    .chain(std::iter::repeat_n(silence.as_slice(), 12))
                {
                    let data = base64::engine::general_purpose::STANDARD.encode(chunk);
                    send(&mut ws, json!({ "realtimeInput": { "audio": { "data": data, "mimeType": "audio/pcm;rate=24000" } } })).await?;
                    tokio::time::sleep(t.chunk_pace).await;
                }
                send(
                    &mut ws,
                    json!({ "realtimeInput": { "audioStreamEnd": true } }),
                )
                .await?;
                accepted
            }
        };
        match collect(&mut ws, Instant::now(), t.answer).await {
            Ok(reply) => {
                eval.compatible = true;
                if let Some(d) = reply.first_word {
                    latencies.push(d.as_millis() as u32);
                }
                let right = answered(&reply.said, accepted);
                eval.replies.push(format!(
                    "{}: {}",
                    if right { "ok" } else { "mal" },
                    reply.said.trim().chars().take(120).collect::<String>()
                ));
                eval.correct += right as u32;
                match probe {
                    // Para "oír" hace falta que transcriba lo que escuchó o que acierte la pregunta hablada.
                    Probe::Audio { .. } => eval.hears = reply.heard || right,
                    Probe::Text { image: true, .. } => eval.sees = right,
                    _ => {}
                }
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
    let _ = ws.close(None).await;
    if !eval.compatible || inconclusive(&last_error) {
        return Err(last_error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    /// Cómo se comporta el modelo simulado.
    #[derive(Clone, Copy, PartialEq)]
    enum Fake {
        Good,
        DeafAndWrong,
        RejectsSetup,
        NoQuota,
        BadKey,
        NoModel,
        SilentClose,
        KeyRevoked,
    }

    async fn server(kind: Fake) -> String {
        server_seq(vec![kind]).await
    }

    /// Una conexión por cada elemento, en orden.
    async fn server_seq(kinds: Vec<Fake>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("ws://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            for kind in kinds {
                let (tcp, _) = listener.accept().await.unwrap();
                let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
                let mut image = false;
                let mut audio = false;
                while let Some(Ok(msg)) = ws.next().await {
                    let Ok(text) = msg.into_text() else { continue };
                    let Ok(v) = serde_json::from_str::<Value>(&text) else {
                        continue;
                    };
                    if v.get("setup").is_some() {
                        if kind == Fake::SilentClose {
                            // Cierra con código pero sin motivo.
                            let frame = tokio_tungstenite::tungstenite::protocol::CloseFrame {
                                code: 1000u16.into(),
                                reason: "".into(),
                            };
                            let _ = ws.close(Some(frame)).await;
                            continue;
                        }
                        let answer = match kind {
                            Fake::RejectsSetup => {
                                json!({ "error": { "message": "model does not support audio output" } })
                            }
                            Fake::NoModel => {
                                json!({ "error": { "message": "models/m is not found for API version v1" } })
                            }
                            Fake::BadKey => {
                                json!({ "error": { "message": "API key not valid" } })
                            }
                            Fake::NoQuota => {
                                json!({ "error": { "message": "RESOURCE_EXHAUSTED: quota" } })
                            }
                            _ => json!({ "setupComplete": {} }),
                        };
                        let _ = ws.send(Message::text(answer.to_string())).await;
                        continue;
                    }
                    let input = &v["realtimeInput"];
                    if kind == Fake::KeyRevoked
                        && input["text"]
                            .as_str()
                            .is_some_and(|q| q.contains("reunión"))
                    {
                        let error =
                            json!({ "error": { "message": "API key CLAVE-SECRETA not valid" } });
                        let _ = ws.send(Message::text(error.to_string())).await;
                        continue;
                    }
                    image |= input.get("video").is_some();
                    audio |= input.get("audio").is_some();
                    let said = if let Some(q) = input.get("text").and_then(Value::as_str) {
                        Some(match () {
                            _ if kind == Fake::DeafAndWrong => "no lo sé",
                            _ if q.contains("17 + 26") => "43",
                            _ if q.contains("reunión") => "Viernes.",
                            _ if image => "Rojo",
                            _ => "no veo nada",
                        })
                    } else if input.get("audioStreamEnd").is_some() {
                        assert!(audio, "el audio llega antes de cerrar el turno");
                        Some(if kind == Fake::DeafAndWrong {
                            "¿Perdón?"
                        } else {
                            "Son cuarenta y dos."
                        })
                    } else {
                        None
                    };
                    let Some(said) = said else { continue };
                    if audio && kind == Fake::Good && input.get("audioStreamEnd").is_some() {
                        let _ = ws.send(Message::text(json!({ "serverContent": { "inputTranscription": { "text": "cuánto es doce más treinta" } } }).to_string())).await;
                    }
                    let _ = ws
                        .send(Message::text(
                            json!({ "serverContent": { "outputTranscription": { "text": said } } })
                                .to_string(),
                        ))
                        .await;
                    let _ = ws
                        .send(Message::text(
                            json!({ "serverContent": { "turnComplete": true } }).to_string(),
                        ))
                        .await;
                }
            }
        });
        base
    }

    fn fast() -> Timeouts {
        Timeouts {
            setup: Duration::from_secs(5),
            answer: Duration::from_secs(5),
            chunk_pace: Duration::from_millis(1),
        }
    }

    #[tokio::test]
    async fn a_model_test_without_quota_is_repeated_with_the_next_key() {
        let base = server_seq(vec![Fake::NoQuota, Fake::Good]).await;
        let keys = ["a".to_string(), "b".to_string()];
        let current = AtomicUsize::new(0);
        let eval = probe_any(&base, &keys, &current, "m", &fast()).await;
        assert!(eval.compatible, "{}", eval.error);
        assert_eq!(current.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn a_rejected_spare_key_is_skipped_by_the_model_tests() {
        let base = server_seq(vec![Fake::NoQuota, Fake::BadKey, Fake::Good]).await;
        let keys = ["a".to_string(), "b".to_string(), "c".to_string()];
        let current = AtomicUsize::new(0);
        let eval = probe_any(&base, &keys, &current, "m", &fast()).await;
        assert!(eval.compatible, "{}", eval.error);
        assert_eq!(current.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn a_spare_key_without_the_model_does_not_discard_it() {
        let keys = ["a".to_string(), "b".to_string(), "c".to_string()];
        let base = server_seq(vec![Fake::NoQuota, Fake::NoModel, Fake::Good]).await;
        let eval = probe_any(&base, &keys, &AtomicUsize::new(0), "m", &fast()).await;
        assert!(eval.compatible, "{}", eval.error);

        let base = server_seq(vec![Fake::NoQuota, Fake::NoModel]).await;
        let eval = probe_any(&base, &keys[..2], &AtomicUsize::new(0), "m", &fast()).await;
        assert!(inconclusive(&eval.error), "{}", eval.error);
    }

    #[tokio::test]
    async fn a_close_without_a_reason_does_not_discard_the_model() {
        let base = server(Fake::SilentClose).await;
        let eval = probe(&base, "k", "m", &fast()).await;
        assert!(inconclusive(&eval.error), "{:?}", eval.error);
    }

    #[tokio::test]
    async fn a_good_model_passes_every_probe() {
        let e = probe(&server(Fake::Good).await, "k", "bueno", &fast()).await;
        assert!(e.compatible && e.hears && e.sees, "{e:?}");
        assert_eq!((e.correct, e.total, e.error.as_str()), (4, 4, ""));
    }

    #[tokio::test]
    async fn a_model_that_answers_badly_scores_zero_and_does_not_hear() {
        let e = probe(&server(Fake::DeafAndWrong).await, "k", "malo", &fast()).await;
        assert!(e.compatible && !e.hears && !e.sees, "{e:?}");
        assert_eq!(e.correct, 0);
    }

    #[tokio::test]
    async fn a_model_that_rejects_our_setup_is_incompatible_and_says_why() {
        let e = probe(&server(Fake::RejectsSetup).await, "k", "raro", &fast()).await;
        assert!(
            !e.compatible && e.error.contains("does not support"),
            "{e:?}"
        );
        assert!(!is_transient(&e.error));
    }

    #[tokio::test]
    async fn quota_errors_are_transient_and_the_key_never_appears() {
        let e = probe(&server(Fake::NoQuota).await, "CLAVE-SECRETA", "x", &fast()).await;
        assert!(is_transient(&e.error), "{e:?}");
        assert!(!e.error.contains("CLAVE-SECRETA"));
    }

    #[tokio::test]
    async fn a_key_revoked_halfway_says_nothing_about_the_model() {
        let e = probe(&server(Fake::KeyRevoked).await, "zz", "x", &fast()).await;
        assert!(inconclusive(&e.error) && stops_batch(&e.error), "{e:?}");
    }

    #[tokio::test]
    async fn the_key_never_reaches_the_saved_results() {
        let e = probe(
            &server(Fake::KeyRevoked).await,
            "CLAVE-SECRETA",
            "x",
            &fast(),
        )
        .await;
        assert!(
            !serde_json::to_string(&e).unwrap().contains("CLAVE-SECRETA"),
            "{e:?}"
        );
    }

    #[test]
    fn a_key_that_cannot_go_in_an_address_counts_as_a_bad_key() {
        let error = "HTTP format error: invalid uri character";
        assert!(inconclusive(error) && stops_batch(error));
        assert_eq!(
            crate::gemini::error_advice(error),
            "The key was rejected. Check it in Connection."
        );
    }

    #[test]
    fn only_the_models_own_failures_are_verdicts() {
        for error in [
            "API key not valid. Please pass a valid API key.",
            "Internal error encountered.",
            "el servidor cerró la conexión",
            "Permission denied on resource",
            "429 Too Many Requests",
        ] {
            assert!(inconclusive(error), "{error}");
        }
        assert!(!inconclusive("model does not support audio output"));
        assert!(!stops_batch("Permission denied on resource"));
        assert!(!stops_batch("Internal error encountered."));
    }

    fn eval(model: &str, correct: u32, hears: bool, latency_ms: u32) -> Eval {
        Eval {
            model: model.into(),
            version: TEST_VERSION,
            compatible: true,
            correct,
            total: 4,
            hears,
            sees: true,
            latency_ms,
            error: String::new(),
            replies: Vec::new(),
        }
    }

    #[test]
    fn recommendation_comes_from_results_not_from_names() {
        let available: Vec<String> = ["zeta-9", "alfa-1", "beta-2", "sordo"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let evals = vec![
            eval("zeta-9", 3, true, 500),
            eval("alfa-1", 4, true, 900),
            eval("beta-2", 4, true, 700),
            eval("sordo", 4, false, 100),
            eval("retirado", 4, true, 1),
        ];
        // gana el que acierta todo y es más rápido; el que no oye y el que ya no existe quedan fuera
        assert_eq!(best(&evals, &available).as_deref(), Some("beta-2"));
        assert_eq!(best(&[], &available), None);
        // la lista para elegir solo trae los que sirven, del mejor al peor
        assert_eq!(
            usable(&evals, &available),
            vec!["beta-2".to_string(), "alfa-1".into(), "zeta-9".into()]
        );
    }

    #[test]
    fn only_new_models_or_old_tests_are_evaluated_again() {
        let available: Vec<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
        let mut old = eval("b", 4, true, 1);
        old.version = TEST_VERSION - 1;
        assert_eq!(
            pending(&[eval("a", 4, true, 1), old], &available),
            vec!["b".to_string(), "c".to_string()]
        );
    }

    #[test]
    fn the_spoken_question_has_audio() {
        assert!(pcm().len() > 24_000, "al menos medio segundo de audio");
    }
}
