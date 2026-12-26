//! Qué significan los errores de Google: si pasan solos, si son de la clave o del modelo y qué se le dice a la persona.
use serde_json::Value;

/// ¿El fallo se debe a la búsqueda de Google (sin cuota o sin permiso) y no a la red o a la clave?
pub fn is_search_error(error: &str) -> bool {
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

/// Ante este error del respaldo por HTTP, ¿merece la pena probar con el siguiente modelo?
pub fn try_next_model(error: &str) -> bool {
    // 404: ese modelo ya no existe, pero los demás pueden servir.
    is_transient(error) || error.starts_with("404")
}

/// Qué falló, visto por la persona.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Failure {
    Quota,
    Key,
    Model,
    Empty,
    Busy,
    Network,
    Other,
}

/// El error en minúsculas y con el estado al principio: al abrir el WebSocket llega con un prefijo.
fn normalized(error: &str) -> String {
    let e = error.to_lowercase();
    e.strip_prefix("http error: ").map_or(e.clone(), Into::into)
}

fn failure(error: &str) -> Failure {
    let e = normalized(error);
    let has = |words: &[&str]| words.iter().any(|w| e.contains(w));
    let status = |codes: &[&str]| codes.iter().any(|c| e.starts_with(c));
    if is_quota_error(&e) {
        Failure::Quota
    } else if status(&["401", "403"])
        || has(&[
            "api key",
            "api_key",
            "unauthenticated",
            "permission denied",
            "builder error",
            // Una clave con comillas o espacios: la dirección no se puede ni formar.
            "invalid uri character",
        ])
    {
        Failure::Key
    } else if status(&["404"]) || has(&["not found", "is not supported"]) {
        Failure::Model
    } else if has(&["llegó vacía"]) {
        Failure::Empty
    } else if status(&["500", "502", "503", "504"])
        || has(&["overloaded", "unavailable", "high demand", "internal error"])
    {
        Failure::Busy
    } else if is_transient(&e) || has(&["connection", "no responde", "cerró la conexión"]) {
        Failure::Network
    } else {
        Failure::Other
    }
}

/// Qué pasó y qué hacer, en una frase para la persona (clave de texto en inglés para `i18n`).
pub fn error_advice(error: &str) -> &'static str {
    match failure(error) {
        Failure::Quota => "Quota exhausted. Try again later or choose another model.",
        Failure::Key => "The key was rejected. Check it in Connection.",
        Failure::Model => {
            "That model is no longer available. Test the connection and choose another one."
        }
        Failure::Empty => "The answer came back empty. Ask again.",
        Failure::Busy => "Google is busy right now. Try again in a moment.",
        Failure::Network => "Could not reach Google. Check your connection and try again.",
        Failure::Other => "Something went wrong. Try again.",
    }
}

/// ¿Google no acepta esta clave o su modelo? Con otra puede funcionar.
pub fn is_refused(error: &str) -> bool {
    matches!(failure(error), Failure::Key | Failure::Model)
}

/// ¿Google no acepta esta clave?
pub fn is_key_refused(error: &str) -> bool {
    failure(error) == Failure::Key
}

/// Fallo pasajero (cuota, saturación o red): no dice nada malo de la clave ni del modelo.
pub fn is_transient(error: &str) -> bool {
    let e = normalized(error);
    // Estos estados solo cuentan al principio: dentro de un mensaje esos números no dicen nada.
    let status = ["408", "500", "502", "503", "504"];
    is_quota_error(&e)
        || status.iter().any(|s| e.starts_with(s))
        || [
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
            "respuesta inesperada",
            "error decoding response body",
        ]
        .iter()
        .any(|w| e.contains(w))
}

/// Quita la clave de los mensajes de error antes de mostrarlos.
pub fn scrub(msg: &str, key: &str) -> String {
    if key.is_empty() {
        msg.to_string()
    } else {
        msg.replace(key, "***")
    }
}

/// Error de una respuesta HTTP fallida: el estado al principio y el motivo que dé el servicio.
pub fn http_error(status: reqwest::StatusCode, body: &str, api_key: &str) -> String {
    let message = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| {
            v.pointer("/error/message")
                .and_then(Value::as_str)
                .map(String::from)
        })
        .unwrap_or_else(|| scrub(body.trim(), api_key).chars().take(200).collect());
    format!("{status}: {}", scrub(&message, api_key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_retired_or_busy_model_gives_way_to_the_next_one() {
        assert!(try_next_model("404 Not Found: models/x is not found"));
        assert!(try_next_model("503 Service Unavailable: x"));
        assert!(!try_next_model("400 Bad Request: API key not valid"));
    }

    #[test]
    fn every_error_says_what_happened_and_what_to_do() {
        for (raw, word) in [
            (
                "400 Bad Request: API key not valid. Please pass a valid API key.",
                "key",
            ),
            ("403 Forbidden: Permission denied", "key"),
            ("builder error", "key"),
            (
                "429 Too Many Requests: Quota exceeded for this API key",
                "Quota",
            ),
            ("error sending request for url (https://x)", "connection"),
            ("tiempo de espera agotado al conectar", "connection"),
            ("respuesta inesperada del servidor", "connection"),
            ("503 Service Unavailable: high demand", "busy"),
            (
                "404 Not Found: models/x is not found",
                "no longer available",
            ),
            ("la respuesta llegó vacía", "empty"),
            ("algo raro", "Try again"),
        ] {
            assert!(
                error_advice(raw).contains(word),
                "{raw} -> {}",
                error_advice(raw)
            );
        }
    }

    #[test]
    fn a_key_cut_by_the_length_limit_does_not_show_in_part() {
        let body = format!("{}SECRET-KEY-123456", "x".repeat(190));
        let shown = http_error(reqwest::StatusCode::BAD_GATEWAY, &body, "SECRET-KEY-123456");
        assert!(!shown.contains("SECRET"), "{shown}");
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
    fn a_key_rejected_while_the_socket_opens_is_recognised() {
        assert!(is_refused("HTTP error: 403 Forbidden"));
        assert!(is_refused("HTTP error: 401 Unauthorized"));
        assert!(!is_refused("HTTP error: 502 Bad Gateway"));
        assert!(error_advice("HTTP error: 403 Forbidden").contains("key"));
        assert!(is_transient("HTTP error: 503 Service Unavailable"));
        assert!(!is_transient("400 Bad Request: at most 1500 tokens"));
    }

    #[test]
    fn a_passing_failure_is_told_apart_from_a_rejected_request() {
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
}
