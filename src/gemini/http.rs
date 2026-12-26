//! Respuestas por HTTP, con o sin imagen: el respaldo mientras la sesión en vivo no está conectada.
use super::{Endpoint, CONNECT_TIMEOUT, HTTP_IDLE};
use crate::events::{Emitter, Ev};
use crate::service_errors::{http_error, is_quota_error, is_refused, scrub, try_next_model};
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::time::Duration;

/// Cuántos modelos se prueban antes de rendirse.
const VISION_TRIES: u32 = 3;
/// Pasado este plazo ya no puede llegar ninguna respuesta por HTTP.
pub const ANALYSIS_LIMIT: Duration =
    Duration::from_secs((CONNECT_TIMEOUT.as_secs() + HTTP_IDLE.as_secs()) * VISION_TRIES as u64);

/// Lo que se pide, igual para todas las claves y modelos que se prueben.
#[derive(Default)]
pub struct Analysis {
    /// Número de la petición y de la tarjeta en la que se escribe la respuesta.
    pub id: u64,
    pub prompt: String,
    pub system: Option<String>,
    pub jpeg_b64: Option<String>,
    /// Lo que se añade a una respuesta que quedó a medias.
    pub cut_note: String,
    /// La forma de la respuesta (JSON Schema), si debe ser JSON. No se muestra mientras llega y, a medias,
    /// no sirve.
    pub schema: Option<Value>,
}

/// Pide el análisis probando varios modelos y, si la cuota se agota, las demás claves.
/// `keys` empieza por la principal. Devuelve la respuesta y el modelo que la dio.
pub async fn analyze(
    endpoint: &Endpoint,
    keys: &[String],
    models: &[String],
    request: &Analysis,
    em: &Emitter,
) -> Result<(String, String), String> {
    let mut failure = String::new();
    for (n, key) in keys.iter().enumerate() {
        let mut spent = false;
        for model in models.iter().take(VISION_TRIES as usize) {
            // Sesión detenida o datos borrados: no se envía nada más.
            if !em.is_current() {
                return Err(failure);
            }
            match ask(endpoint, key, model, request, em).await {
                Ok(text) => return Ok((text, model.clone())),
                Err(e) => {
                    let retry = try_next_model(&e);
                    spent |= is_quota_error(&e);
                    failure = e;
                    if !retry {
                        break;
                    }
                }
            }
        }
        // Otra clave solo ayuda si faltó cuota, o si la que Google no acepta no es la que se usaba.
        if !(spent || (n > 0 && is_refused(&failure))) {
            break;
        }
    }
    Err(failure)
}

fn body(request: &Analysis) -> Value {
    let mut parts = Vec::new();
    if let Some(img) = &request.jpeg_b64 {
        parts.push(json!({ "inlineData": { "mimeType": "image/jpeg", "data": img } }));
    }
    parts.push(json!({ "text": request.prompt }));
    let mut body = json!({ "contents": [{ "role": "user", "parts": parts }] });
    if let Some(sys) = &request.system {
        body["systemInstruction"] = json!({ "parts": [{ "text": sys }] });
    }
    if let Some(schema) = &request.schema {
        // `responseSchema` y `responseMimeType` están en desuso: https://aistudio.google.com/docs/structured-output
        let text = json!({ "mimeType": "APPLICATION_JSON", "schema": schema });
        body["generationConfig"] = json!({ "responseFormat": { "text": text } });
    }
    body
}

/// Una petición a un modelo con una clave. Muestra la respuesta según llega.
async fn ask(
    endpoint: &Endpoint,
    api_key: &str,
    model: &str,
    request: &Analysis,
    em: &Emitter,
) -> Result<String, String> {
    let url = format!(
        "{}/v1beta/models/{model}:streamGenerateContent?alt=sse",
        endpoint.http
    );
    let client = reqwest::Client::builder()
        // Plazo sin recibir nada, no total: una respuesta larga puede tardar lo que haga falta.
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(endpoint.idle)
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .post(url)
        .header("x-goog-api-key", api_key)
        .json(&body(request))
        .send()
        .await
        .map_err(|e| scrub(&e.to_string(), api_key))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(http_error(status, &text, api_key));
    }
    let mut stream = resp.bytes_stream();
    // Se juntan los bytes y se interpreta línea a línea: un trozo puede partir una "ó" por la mitad.
    let mut pending = Vec::new();
    let mut answer = Answer {
        text: String::new(),
        request,
        em,
    };
    while let Some(chunk) = stream.next().await {
        match chunk {
            Ok(chunk) => pending.extend_from_slice(&chunk),
            Err(e) => return answer.cut(scrub(&e.to_string(), api_key)),
        }
        while let Some(pos) = pending.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = pending.drain(..=pos).collect();
            match read_line(&line) {
                Ok(text) => answer.push(&text),
                Err(e) => return answer.cut(scrub(&e, api_key)),
            }
        }
    }
    if answer.text.trim().is_empty() {
        return Err("la respuesta llegó vacía".into());
    }
    Ok(answer.text)
}

/// La respuesta que se va escribiendo en pantalla.
struct Answer<'a> {
    text: String,
    request: &'a Analysis,
    em: &'a Emitter,
}

impl Answer<'_> {
    fn push(&mut self, more: &str) {
        if more.is_empty() {
            return;
        }
        self.text.push_str(more);
        if self.request.schema.is_some() {
            return;
        }
        self.em.emit(Ev::Response {
            id: self.request.id,
            request: Some(self.request.id),
            text: self.text.clone(),
        });
    }

    /// Lo que ya se vio no se cambia por un error: se conserva y se avisa de que quedó cortado.
    fn cut(mut self, error: String) -> Result<String, String> {
        if self.text.trim().is_empty() || self.request.schema.is_some() {
            return Err(error);
        }
        self.push(&format!("\n\n{}", self.request.cut_note));
        Ok(self.text)
    }
}

/// El texto que trae una línea del flujo (vacío si no trae). Un fallo a mitad de la respuesta llega
/// como un dato más, no como estado HTTP.
fn read_line(line: &[u8]) -> Result<String, String> {
    let line = String::from_utf8_lossy(line);
    let Some(v) = line
        .trim()
        .strip_prefix("data:")
        .and_then(|data| serde_json::from_str::<Value>(data.trim()).ok())
    else {
        return Ok(String::new());
    };
    if let Some(err) = v.get("error") {
        let field = |name: &str| err.get(name).and_then(Value::as_str).unwrap_or("");
        let code = err.get("code").and_then(Value::as_u64).unwrap_or(500);
        return Err(format!("{code} {}: {}", field("status"), field("message")));
    }
    let parts = v
        .pointer("/candidates/0/content/parts")
        .and_then(Value::as_array);
    Ok(parts
        .into_iter()
        .flatten()
        .filter_map(|part| part.get("text").and_then(Value::as_str))
        .collect())
}

#[cfg(test)]
mod tests {
    //! El respaldo por HTTP contra un servidor local que responde a trozos, tarde o mal.
    use super::*;
    use crate::testing::{http_server as server, http_server_logged as server_logged, plain};
    use std::sync::atomic::Ordering;

    const SSE: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n";
    const END: &[u8] = b"0\r\n\r\n";

    fn chunk(bytes: &[u8]) -> Vec<u8> {
        [format!("{:x}\r\n", bytes.len()).as_bytes(), bytes, b"\r\n"].concat()
    }

    fn event(text: &str) -> Vec<u8> {
        let v = json!({ "candidates": [{ "content": { "parts": [{ "text": text }] } }] });
        format!("data: {v}\r\n\r\n").into_bytes()
    }

    async fn ask(base: String, idle_ms: u64) -> Result<String, String> {
        let (em, _rx) = Emitter::for_test();
        let endpoint = Endpoint::fake(base, idle_ms);
        let request = Analysis {
            cut_note: "[cortada]".into(),
            ..Default::default()
        };
        super::ask(&endpoint, "k", "m", &request, &em).await
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_spent_quota_over_http_moves_to_the_next_key() {
        // Dos modelos sin cuota con la primera clave; la segunda responde.
        let (base, count, log) = server_logged(|n| {
            if n == 0 {
                plain("429 Too Many Requests", "application/json", "{}")
            } else if n == 1 {
                plain("404 Not Found", "application/json", "{}")
            } else {
                vec![
                    (SSE.to_vec(), 0),
                    (chunk(&event("con la segunda")), 0),
                    (END.to_vec(), 0),
                ]
            }
        });
        let (em, _rx) = Emitter::for_test();
        let endpoint = Endpoint::fake(base, 800);
        let keys = ["a".to_string(), "b".to_string()];
        let models = ["m1".to_string(), "m2".to_string()];
        let out = analyze(&endpoint, &keys, &models, &Analysis::default(), &em).await;
        assert_eq!(out, Ok(("con la segunda".to_string(), "m1".to_string())));
        assert_eq!(count.load(Ordering::SeqCst), 3);
        let log = log.lock().unwrap();
        assert!(log[0].contains("x-goog-api-key: a") && log[2].contains("x-goog-api-key: b"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_long_answer_is_not_cut_while_it_keeps_arriving() {
        let (base, _) = server(|_| {
            let mut s = vec![(SSE.to_vec(), 0)];
            for word in ["uno ", "dos ", "tres ", "cuatro ", "cinco"] {
                s.push((chunk(&event(word)), 250));
            }
            s.push((END.to_vec(), 0));
            s
        });
        assert_eq!(ask(base, 800).await.unwrap(), "uno dos tres cuatro cinco");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn no_error_repeats_the_key_google_echoes_back() {
        // Cada respuesta repite la clave con la que se pidió.
        let (base, _) = server(|n| {
            let (status, key) = if n == 0 {
                ("429 Too Many Requests", "k-uno")
            } else {
                ("400 Bad Request", "k-dos")
            };
            let body = format!(r#"{{"error":{{"message":"API key not valid: {key}"}}}}"#);
            plain(status, "application/json", &body)
        });
        let (em, _rx) = Emitter::for_test();
        let endpoint = Endpoint::fake(base, 800);
        let keys = ["k-uno".to_string(), "k-dos".to_string()];
        let models = ["m1".to_string()];
        let error = analyze(&endpoint, &keys, &models, &Analysis::default(), &em)
            .await
            .unwrap_err();
        assert!(!error.contains("k-"), "{error}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn accents_and_emojis_split_between_packets_survive() {
        let line = event("función añadida 🎉");
        let cut = line.windows(2).position(|w| w == "ó".as_bytes()).unwrap() + 1;
        let (base, _) = server(move |_| {
            vec![
                (SSE.to_vec(), 0),
                (chunk(&line[..cut]), 0),
                (chunk(&line[cut..]), 150),
                (END.to_vec(), 0),
            ]
        });
        assert_eq!(ask(base, 800).await.as_deref(), Ok("función añadida 🎉"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_error_inside_the_stream_is_not_taken_as_an_answer() {
        let error =
            || chunk(b"data: {\"error\":{\"code\":503,\"message\":\"overloaded\"}}\r\n\r\n");
        let (base, _) = server(move |_| vec![(SSE.to_vec(), 0), (error(), 0), (END.to_vec(), 0)]);
        let e = ask(base, 800).await.unwrap_err();
        assert!(e.starts_with("503") && try_next_model(&e), "{e}");
        // Con parte de la respuesta ya en pantalla, se conserva y se avisa de que quedó cortada.
        let (base, _) = server(move |_| {
            vec![
                (SSE.to_vec(), 0),
                (chunk(&event("mitad")), 0),
                (error(), 0),
                (END.to_vec(), 0),
            ]
        });
        assert_eq!(ask(base, 800).await.as_deref(), Ok("mitad\n\n[cortada]"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_answer_with_a_shape_is_asked_as_json_and_never_shown_or_given_in_part() {
        // La primera se corta a la mitad; con el modelo siguiente llega entera.
        let (base, _, log) = server_logged(|n| {
            let error =
                chunk(b"data: {\"error\":{\"code\":503,\"message\":\"overloaded\"}}\r\n\r\n");
            let rest = if n == 0 { error } else { chunk(&event("1}")) };
            vec![
                (SSE.to_vec(), 0),
                (chunk(&event("{\"a\":")), 0),
                (rest, 0),
                (END.to_vec(), 0),
            ]
        });
        let (em, rx) = Emitter::for_test();
        let request = Analysis {
            schema: Some(json!({ "type": "object" })),
            ..Default::default()
        };
        let (keys, models) = (["k".to_string()], ["m1".to_string(), "m2".to_string()]);
        let out = analyze(&Endpoint::fake(base, 800), &keys, &models, &request, &em).await;
        assert_eq!(out, Ok(("{\"a\":1}".to_string(), "m2".to_string())));
        assert!(rx.try_recv().is_err(), "no se muestra");
        // El registro del servidor está en minúsculas.
        let format = r#""responseformat":{"text":{"mimetype":"application_json","schema":{"type":"object"}}}"#;
        assert!(log.lock().unwrap()[1].contains(format));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_connection_cut_halfway_keeps_what_was_already_answered() {
        // Se cierra sin el último trozo: la respuesta queda a medias.
        let (base, _) = server(|_| vec![(SSE.to_vec(), 0), (chunk(&event("mitad")), 0)]);
        assert_eq!(ask(base, 800).await.as_deref(), Ok("mitad\n\n[cortada]"));
    }
}
