//! Cada modelo simulado se comporta de una manera; se comprueba lo que se concluye de él.
use super::*;
use crate::testing::accept;
use serde_json::json;
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;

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
            let mut ws = accept(&listener).await;
            let mut seen = Seen::default();
            while let Some(Ok(msg)) = ws.next().await {
                let Ok(text) = msg.into_text() else { continue };
                let Ok(v) = serde_json::from_str::<Value>(&text) else {
                    continue;
                };
                if v.get("setup").is_some() && kind == Fake::SilentClose {
                    // Cierra con código pero sin motivo.
                    let _ = ws.close(Some(close_without_reason())).await;
                    continue;
                }
                let answers = if v.get("setup").is_some() {
                    vec![setup_answer(kind)]
                } else {
                    answers(kind, &v["realtimeInput"], &mut seen)
                };
                for answer in answers {
                    let _ = ws.send(Message::text(answer.to_string())).await;
                }
            }
        }
    });
    base
}

fn close_without_reason() -> CloseFrame {
    CloseFrame {
        code: 1000u16.into(),
        reason: "".into(),
    }
}

fn setup_answer(kind: Fake) -> Value {
    let error = match kind {
        Fake::RejectsSetup => "model does not support audio output",
        Fake::NoModel => "models/m is not found for API version v1",
        Fake::BadKey => "API key not valid",
        Fake::NoQuota => "RESOURCE_EXHAUSTED: quota",
        _ => return json!({ "setupComplete": {} }),
    };
    json!({ "error": { "message": error } })
}

/// Lo que ya se le envió al modelo simulado.
#[derive(Default)]
struct Seen {
    image: bool,
    audio: bool,
}

fn answers(kind: Fake, input: &Value, seen: &mut Seen) -> Vec<Value> {
    seen.image |= input.get("video").is_some();
    seen.audio |= input.get("audio").is_some();
    let wrong = kind == Fake::DeafAndWrong;
    let mut out = Vec::new();
    let said = if let Some(question) = input["text"].as_str() {
        if kind == Fake::KeyRevoked && question.contains("reunión") {
            return vec![json!({ "error": { "message": "API key CLAVE-SECRETA not valid" } })];
        }
        match () {
            _ if wrong => "no lo sé",
            _ if question.contains("17 + 26") => "43",
            _ if question.contains("reunión") => "Viernes.",
            _ if seen.image => "Rojo",
            _ => "no veo nada",
        }
    } else if input.get("audioStreamEnd").is_some() {
        assert!(seen.audio, "el audio llega antes de cerrar el turno");
        if kind == Fake::Good {
            let heard = "cuánto es doce más treinta";
            out.push(json!({ "serverContent": { "inputTranscription": { "text": heard } } }));
        }
        if wrong {
            "¿Perdón?"
        } else {
            "Son cuarenta y dos."
        }
    } else {
        return out;
    };
    out.push(json!({ "serverContent": { "outputTranscription": { "text": said } } }));
    out.push(json!({ "serverContent": { "turnComplete": true } }));
    out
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
    assert!(!service_errors::is_transient(&e.error));
}

#[tokio::test]
async fn quota_errors_are_transient_and_the_key_never_appears() {
    let e = probe(&server(Fake::NoQuota).await, "CLAVE-SECRETA", "x", &fast()).await;
    assert!(service_errors::is_transient(&e.error), "{e:?}");
    assert!(!e.error.contains("CLAVE-SECRETA"));
}

#[tokio::test]
async fn a_key_revoked_halfway_says_nothing_about_the_model() {
    let e = probe(&server(Fake::KeyRevoked).await, "zz", "x", &fast()).await;
    assert!(
        inconclusive(&e.error) && crate::evals::stops_batch(&e.error),
        "{e:?}"
    );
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
