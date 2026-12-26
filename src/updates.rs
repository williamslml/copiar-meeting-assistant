//! ¿Hay una versión publicada más nueva que esta? Solo se le pregunta a GitHub cuál es la última: no se
//! envía ningún dato de la persona ni se descarga nada.
use crate::brand;
use serde_json::Value;
use std::time::Duration;

/// Raíz del servicio de GitHub.
pub const GITHUB: &str = "https://api.github.com";
const REPO: &str = "williamslml/copiar-meeting-assistant";
/// Plazo de toda la consulta: pasado, se deja para la próxima vez que se abra la app.
const TIMEOUT: Duration = Duration::from_secs(5);
/// Tamaño máximo de la respuesta; la real ocupa unos pocos KB.
const MAX_BYTES: usize = 1024 * 1024;

/// La página de esa versión. La dirección se forma aquí, no se toma de la respuesta.
pub fn page(version: &str) -> String {
    format!("https://github.com/{REPO}/releases/tag/v{version}")
}

/// La última versión publicada, solo si es más nueva que `installed`. Cualquier fallo cuenta como que no la hay.
pub async fn newer_than(installed: &str, api: &str) -> Option<String> {
    let client = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .user_agent(brand::SLUG)
        .build()
        .ok()?;
    let mut resp = client
        .get(format!("{api}/repos/{REPO}/releases/latest"))
        .header("accept", "application/vnd.github+json")
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .ok()?;
    if resp.content_length().is_some_and(|n| n > MAX_BYTES as u64) {
        return None;
    }
    let mut body = Vec::new();
    while let Some(chunk) = resp.chunk().await.ok()? {
        if body.len() + chunk.len() > MAX_BYTES {
            return None; // no dice cuánto ocupa, o dice menos
        }
        body.extend_from_slice(&chunk);
    }
    let release: Value = serde_json::from_slice(&body).ok()?;
    let latest = numbers(release.get("tag_name")?.as_str()?)?;
    let [major, minor, patch] = latest;
    (latest > numbers(installed)?).then(|| format!("{major}.{minor}.{patch}"))
}

/// "v1.10.0" -> [1, 10, 0]. Con cualquier otra forma, nada.
fn numbers(tag: &str) -> Option<[u64; 3]> {
    let parts: Option<Vec<u64>> = tag
        .strip_prefix('v')
        .unwrap_or(tag)
        .split('.')
        .map(|n| {
            let digits = n.bytes().all(|b| b.is_ascii_digit()); // `parse` admite también "+1"
            n.parse().ok().filter(|_| digits)
        })
        .collect();
    parts?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{http_server, http_server_logged, plain, Script};

    fn release(tag: &str) -> Script {
        let body = format!(r#"{{"tag_name":"{tag}","html_url":"https://otro.sitio/"}}"#);
        plain("200 OK", "application/json", &body)
    }

    async fn answer(script: impl Fn(usize) -> Script + Send + 'static) -> Option<String> {
        newer_than("0.9.0", &http_server(script).0).await
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn versions_are_compared_as_numbers() {
        for (tag, expected) in [
            ("v0.10.0", Some("0.10.0")),
            ("0.9.1", Some("0.9.1")),
            ("v1.0.0", Some("1.0.0")),
            ("v0.9.0", None),
            ("v0.8.99", None),
        ] {
            let found = answer(move |_| release(tag)).await;
            assert_eq!(found.as_deref(), expected, "{tag}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_tag_with_another_shape_is_not_a_version() {
        for tag in [
            "",
            "v",
            "latest",
            "v2",
            "v2.0",
            "v2.0.0.0",
            "v2.0.0-beta",
            "v2..0",
            "v+2.0.0",
            "vv2.0.0",
            "v2.0.0/../..",
            "v99999999999999999999.0.0",
        ] {
            assert_eq!(answer(move |_| release(tag)).await, None, "{tag}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_error_or_an_unexpected_answer_is_not_a_new_version() {
        // Los errores llevan una versión nueva en el cuerpo: lo que manda es el estado.
        let valid = r#"{"tag_name":"v2.0.0"}"#;
        for (status, body) in [
            ("403 Forbidden", valid),
            ("429 Too Many Requests", valid),
            ("404 Not Found", valid),
            ("500 Internal Server Error", valid),
            ("200 OK", ""),
            ("200 OK", "<html>portal</html>"),
            ("200 OK", "[]"),
            ("200 OK", "null"),
            ("200 OK", "{}"),
            ("200 OK", r#"{"tag_name":2}"#),
            ("200 OK", r#"{"tag_name":"v2.0.0""#),
        ] {
            let found = answer(move |_| plain(status, "application/json", body)).await;
            assert_eq!(found, None, "{status} {body}");
        }
        // Se cierra sin contestar, y no hay nadie al otro lado.
        assert_eq!(answer(|_| Vec::new()).await, None);
        assert_eq!(newer_than("0.9.0", "http://127.0.0.1:1").await, None);
    }

    /// Una respuesta válida, con una versión nueva, que ocupa `bytes` en total.
    fn padded(bytes: usize) -> String {
        let (start, end) = (r#"{"tag_name":"v2.0.0","body":""#, r#""}"#);
        format!(
            "{start}{}{end}",
            "a".repeat(bytes - start.len() - end.len())
        )
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_answer_over_the_size_limit_is_dropped() {
        let fits = answer(|_| plain("200 OK", "application/json", &padded(MAX_BYTES))).await;
        assert_eq!(fits.as_deref(), Some("2.0.0"));
        let declared = answer(|_| plain("200 OK", "application/json", &padded(MAX_BYTES + 1)));
        assert_eq!(declared.await, None);
        // Sin decir cuánto ocupa: se nota al leerla.
        let undeclared = answer(|_| {
            let head =
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n";
            vec![(
                [head.as_bytes(), padded(MAX_BYTES + 1).as_bytes()].concat(),
                0,
            )]
        });
        assert_eq!(undeclared.await, None);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_answer_that_declares_too_much_is_dropped_without_reading_it() {
        let pause = 2000;
        let started = std::time::Instant::now();
        let found = answer(move |_| {
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                MAX_BYTES + 1
            );
            vec![
                (head.into_bytes(), 0),
                (padded(MAX_BYTES + 1).into_bytes(), pause),
            ]
        });
        assert_eq!(found.await, None);
        assert!(started.elapsed() < Duration::from_millis(pause));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_slow_answer_is_given_up() {
        let late = TIMEOUT.as_millis() as u64 + 3000;
        let silent = move |_| vec![(release("v2.0.0").remove(0).0, late)];
        // Empieza a contestar y se queda a medias: el plazo es de toda la consulta.
        let halfway = move |_| {
            let mut whole = release("v2.0.0").remove(0).0;
            let rest = whole.split_off(whole.len() - 5);
            vec![(whole, 0), (rest, late)]
        };
        let started = std::time::Instant::now();
        assert_eq!(tokio::join!(answer(silent), answer(halfway)), (None, None));
        assert!(started.elapsed() < Duration::from_millis(late));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn github_is_asked_once_and_told_nothing_about_the_person() {
        let (base, _, log) = http_server_logged(|_| release("v2.0.0"));
        assert!(newer_than("0.9.0", &base).await.is_some());
        let host = base.trim_start_matches("http://");
        let mut lines: Vec<String> = log
            .lock()
            .unwrap()
            .concat()
            .lines()
            .map(Into::into)
            .collect();
        lines.retain(|l| !l.is_empty());
        lines[1..].sort();
        assert_eq!(
            lines,
            [
                "get /repos/williamslml/copiar-meeting-assistant/releases/latest http/1.1",
                "accept: application/vnd.github+json",
                &format!("host: {host}"),
                "user-agent: copiar",
            ]
        );
    }
}
