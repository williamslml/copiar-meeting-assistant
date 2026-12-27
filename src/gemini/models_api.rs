//! La lista de modelos que Google ofrece a una clave. También sirve para probarla.
use super::Endpoint;
use crate::models::{is_vision_candidate, only_transcribes, ModelList};
use crate::service_errors::{http_error, scrub};
use serde_json::Value;
use std::time::Duration;

/// Con tope: hoy son una o dos páginas, y un servicio que repita el testigo no debe dejar la app pidiendo sin fin.
const MAX_PAGES: usize = 20;

pub async fn list_models(endpoint: &Endpoint, api_key: &str) -> Result<ModelList, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let hide = |e: reqwest::Error| scrub(&e.to_string(), api_key);
    let mut out = ModelList::default();
    let mut token = String::new();
    for _ in 0..MAX_PAGES {
        let mut url = format!("{}/v1beta/models?pageSize=1000", endpoint.http);
        if !token.is_empty() {
            url.push_str(&format!("&pageToken={token}"));
        }
        let request = client.get(url).header("x-goog-api-key", api_key);
        let resp = request.send().await.map_err(hide)?;
        // El estado se mira antes de interpretar: un proxy o un portal contestan con una página, no con JSON.
        let status = resp.status();
        let body = resp.text().await.map_err(hide)?;
        if !status.is_success() {
            return Err(http_error(status, &body, api_key));
        }
        let page: Value =
            serde_json::from_str(&body).map_err(|_| "respuesta inesperada del servidor")?;
        add_page(&mut out, &page);
        match page.get("nextPageToken").and_then(Value::as_str) {
            Some(next) => token = next.to_string(),
            None => break,
        }
    }
    out.live.sort();
    out.vision.sort();
    Ok(out)
}

fn add_page(out: &mut ModelList, page: &Value) {
    let models = page.get("models").and_then(Value::as_array);
    for m in models.into_iter().flatten() {
        let methods = m
            .get("supportedGenerationMethods")
            .and_then(Value::as_array);
        let has = |name: &str| methods.is_some_and(|a| a.iter().any(|x| x == name));
        let Some(name) = m.get("name").and_then(Value::as_str) else {
            continue;
        };
        let name = name.trim_start_matches("models/");
        if has("bidiGenerateContent") {
            let list = if only_transcribes(name) {
                &mut out.transcription
            } else {
                &mut out.live
            };
            list.push(name.to_string());
        }
        if has("generateContent") && is_vision_candidate(name) {
            out.vision.push(name.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::service_errors::is_transient;
    use crate::testing::{http_server as server, plain};
    use std::sync::atomic::Ordering;

    #[tokio::test(flavor = "multi_thread")]
    async fn a_proxy_error_page_keeps_its_status_and_counts_as_passing() {
        let (base, _) = server(|_| plain("502 Bad Gateway", "text/html", "<html>proxy</html>"));
        let error = list_models(&Endpoint::fake(base, 800), "zz")
            .await
            .err()
            .unwrap();
        assert!(error.starts_with("502") && is_transient(&error), "{error}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_web_page_instead_of_the_list_is_a_network_problem_not_a_bad_key() {
        let (base, _) = server(|_| plain("200 OK", "text/html", "<html>portal</html>"));
        let error = list_models(&Endpoint::fake(base, 800), "zz")
            .await
            .err()
            .unwrap();
        assert!(is_transient(&error), "{error}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_rejected_key_says_why_and_is_not_passing() {
        let body = r#"{"error":{"code":400,"message":"API key not valid"}}"#;
        let (base, _) = server(move |_| plain("400 Bad Request", "application/json", body));
        let error = list_models(&Endpoint::fake(base, 800), "zz")
            .await
            .err()
            .unwrap();
        assert_eq!(error, "400 Bad Request: API key not valid");
        assert!(!is_transient(&error));
        assert!(is_transient("504 Gateway Timeout: x") && is_transient("408 Request Timeout: x"));
        assert!(!is_transient("400 Bad Request: at most 504 tokens"));
    }

    #[test]
    fn a_model_that_only_transcribes_is_not_offered_for_the_session() {
        let live = |name: &str| serde_json::json!({ "name": name, "supportedGenerationMethods": ["bidiGenerateContent"] });
        let page = serde_json::json!({ "models": [
            live("models/gemini-live-1"), live("models/gemini-transcribe-live-1"),
        ] });
        let mut list = ModelList::default();
        add_page(&mut list, &page);
        assert_eq!(list.live, ["gemini-live-1"]);
        assert_eq!(list.transcription, ["gemini-transcribe-live-1"]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_model_list_cannot_page_for_ever() {
        let body = r#"{"models":[],"nextPageToken":"a"}"#;
        let (base, count) = server(move |_| plain("200 OK", "application/json", body));
        let list = tokio::time::timeout(
            Duration::from_secs(15),
            list_models(&Endpoint::fake(base, 800), "k"),
        )
        .await;
        assert!(list.expect("debe parar").is_ok());
        assert_eq!(count.load(Ordering::SeqCst), 20);
    }
}
