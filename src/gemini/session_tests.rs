//! La sesión entera contra un servidor local que se comporta mal a propósito.
mod own_words;
mod rehearsal;
mod switching;

use super::{session::*, *};
use crate::events::{Cmd, Emitter, Ev, SessionEnd};
use crate::heard::SharedHeard;
use crate::status::Status;
use crate::testing::{accept, accept_at, read, refuse, say, Server};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::sync::mpsc::Receiver;
use tokio_tungstenite::tungstenite::Message;

fn start(base: String, search: bool) -> (Session, Receiver<Ev>) {
    start_with(base, search, SharedHeard::default(), RESPONSE_TIMEOUT)
}

async fn wait_for(rx: &Receiver<Ev>, wanted: impl Fn(&Ev) -> bool) -> Ev {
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

fn start_with(
    base: String,
    search: bool,
    heard: SharedHeard,
    response_timeout: Duration,
) -> (Session, Receiver<Ev>) {
    let params = SessionParams {
        google_search: search,
        response_timeout,
        ..SessionParams::sample(base)
    };
    start_params(params, heard)
}

fn start_params(params: SessionParams, heard: SharedHeard) -> (Session, Receiver<Ev>) {
    let (em, rx) = Emitter::for_test();
    let session = Session::start(&tokio::runtime::Handle::current(), em, params, false, heard);
    (session, rx)
}

const SPENT: &str = "You exceeded your current quota";

fn spare(name: &str, key: &str) -> Spare {
    Spare {
        name: name.into(),
        api_key: key.into(),
        model: format!("m-{key}"),
    }
}

fn ask(session: &Session, what: &str) {
    let _ = session.sender().send(Cmd::Text {
        id: 1,
        label: what.into(),
        text: what.into(),
        frame: None,
    });
}

#[tokio::test]
async fn a_request_lost_in_a_cut_is_sent_again_and_answered() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (session, rx) = start(format!("ws://{}", listener.local_addr().unwrap()), false);
    let mut first = accept(&listener).await;
    read(&mut first).await; // configuración
    say(&mut first, json!({ "setupComplete": {} })).await;
    wait_for(&rx, |e| matches!(e, Ev::Status(Status::Connected))).await;
    let _ = session.sender().send(Cmd::Text {
        id: 1,
        label: "Resumir".into(),
        text: "resume".into(),
        frame: None,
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

/// Conecta, acepta la configuración y espera a que la sesión esté lista.
async fn connected(listener: &tokio::net::TcpListener, rx: &Receiver<Ev>) -> Server {
    let mut ws = accept(listener).await;
    read(&mut ws).await;
    say(&mut ws, json!({ "setupComplete": {} })).await;
    wait_for(rx, |e| matches!(e, Ev::Status(Status::Connected))).await;
    ws
}

async fn local() -> (tokio::net::TcpListener, String) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("ws://{}", listener.local_addr().unwrap());
    (listener, base)
}

#[tokio::test]
async fn a_mute_server_does_not_leave_a_request_waiting_for_ever() {
    let (listener, base) = local().await;
    let (session, rx) = start_with(
        base,
        false,
        SharedHeard::default(),
        Duration::from_millis(500),
    );
    let mut first = connected(&listener, &rx).await;
    let _ = session.sender().send(Cmd::Text {
        id: 1,
        label: "Resumir".into(),
        text: "resume".into(),
        frame: None,
    });
    assert_eq!(read(&mut first).await["realtimeInput"]["text"], "resume");
    // calla: ni contesta ni cierra
    let mut second = tokio::time::timeout(Duration::from_secs(6), accept(&listener))
        .await
        .expect("debe reconectar");
    read(&mut second).await;
    say(&mut second, json!({ "setupComplete": {} })).await;
    assert_eq!(read(&mut second).await["realtimeInput"]["text"], "resume");
    session.close();
}

#[tokio::test]
async fn a_server_that_stops_reading_does_not_block_the_session() {
    let (listener, base) = local().await;
    let (session, rx) = start_with(
        base,
        false,
        SharedHeard::default(),
        Duration::from_millis(800),
    );
    let _silent = connected(&listener, &rx).await;
    // Más de lo que cabe en las memorias de la conexión: el envío se queda esperando.
    for _ in 0..8 {
        let _ = session.sender().send(Cmd::Audio(vec![0; 1 << 20]));
    }
    // Un plazo largo solo cuenta si falla: con el equipo cargado, preparar el audio tarda más.
    tokio::time::timeout(Duration::from_secs(60), listener.accept())
        .await
        .expect("debe reconectar")
        .unwrap();
    session.close();
}

/// Cuenta las conexiones que abre el cliente contra un servidor que siempre contesta `replies`.
async fn connections_in_three_seconds(replies: Vec<Value>) -> usize {
    let (listener, base) = local().await;
    let (session, _rx) = start(base, false);
    let end = tokio::time::Instant::now() + Duration::from_secs(3);
    let mut open = Vec::new();
    while let Ok((stream, _)) = tokio::time::timeout_at(end, listener.accept())
        .await
        .map(Result::unwrap)
    {
        let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
        read(&mut ws).await;
        for r in &replies {
            let _ = ws.send(Message::text(r.to_string())).await;
        }
        open.push(ws);
        if open.len() > 10 {
            break;
        }
    }
    session.close();
    open.len()
}

#[tokio::test]
async fn a_server_that_always_says_goodbye_is_not_retried_without_pause() {
    let n = connections_in_three_seconds(vec![
        json!({ "setupComplete": {} }),
        json!({ "goAway": {} }),
    ])
    .await;
    assert!(n <= 3, "{n} conexiones");
    let n = connections_in_three_seconds(vec![json!({ "goAway": {} })]).await;
    assert!(n <= 3, "{n} conexiones antes de estar lista");
}

#[tokio::test]
async fn an_automatic_screenshot_is_not_kept_for_after_a_reconnection() {
    let (listener, base) = local().await;
    let (session, rx) = start(base, false);
    drop(connected(&listener, &rx).await);
    wait_for(&rx, |e| {
        matches!(e, Ev::Status(Status::Reconnecting { .. }))
    })
    .await;
    let _ = session.sender().send(Cmd::Frame("vieja".into()));
    let mut second = accept(&listener).await;
    read(&mut second).await;
    say(&mut second, json!({ "setupComplete": {} })).await;
    wait_for(&rx, |e| matches!(e, Ev::Status(Status::Reconnected))).await;
    let _ = session.sender().send(Cmd::Text {
        id: 1,
        label: "x".into(),
        text: "t".into(),
        frame: None,
    });
    assert_eq!(read(&mut second).await["realtimeInput"]["text"], "t");
    session.close();
}

#[tokio::test]
async fn a_repeated_request_goes_with_its_own_screenshot() {
    let (listener, base) = local().await;
    let (session, rx) = start(base, false);
    let mut first = connected(&listener, &rx).await;
    let _ = session.sender().send(Cmd::Frame("foto".into()));
    let _ = session.sender().send(Cmd::Text {
        id: 1,
        label: "Pantalla".into(),
        text: "mira".into(),
        frame: Some("foto".into()),
    });
    assert_eq!(
        read(&mut first).await["realtimeInput"]["video"]["data"],
        "foto"
    );
    assert_eq!(read(&mut first).await["realtimeInput"]["text"], "mira");
    drop(first); // se cae antes de responder
    let mut second = accept(&listener).await;
    read(&mut second).await;
    say(&mut second, json!({ "setupComplete": {} })).await;
    assert_eq!(
        read(&mut second).await["realtimeInput"]["video"]["data"],
        "foto"
    );
    assert_eq!(read(&mut second).await["realtimeInput"]["text"], "mira");
    session.close();
}

async fn hears(ws: &mut Server, rx: &Receiver<Ev>, text: &'static str) {
    say(
        ws,
        json!({ "serverContent": { "inputTranscription": { "text": text } } }),
    )
    .await;
    wait_for(rx, |e| matches!(e, Ev::Heard(t) if t.ends_with(text))).await;
}

#[tokio::test]
async fn the_next_question_is_remembered_only_once() {
    let (listener, base) = local().await;
    let heard = SharedHeard::default();
    let (session, rx) = start_with(base, false, heard.clone(), RESPONSE_TIMEOUT);
    let mut ws = connected(&listener, &rx).await;
    hears(&mut ws, &rx, "primera").await;
    say(
        &mut ws,
        json!({ "serverContent": { "outputTranscription": { "text": "respuesta" } } }),
    )
    .await;
    hears(&mut ws, &rx, "segunda").await; // ya preguntan otra cosa
    say(
        &mut ws,
        json!({ "serverContent": { "generationComplete": true } }),
    )
    .await;
    say(
        &mut ws,
        json!({ "serverContent": { "turnComplete": true } }),
    )
    .await;
    wait_for(&rx, |e| matches!(e, Ev::Status(Status::Listening))).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(heard.lock().unwrap().transcript(1000), "primera\nsegunda");
    session.close();
}

/// Lo que quedó sin respuesta, tal como irá al historial.
fn unanswered(heard: &SharedHeard) -> Vec<String> {
    let heard = heard.lock().unwrap();
    heard.unanswered().map(|(_, text)| text.into()).collect()
}

#[tokio::test]
async fn what_nobody_answers_is_told_apart_from_what_was_answered() {
    let (listener, base) = local().await;
    let heard = SharedHeard::default();
    let (session, rx) = start_with(base, false, heard.clone(), RESPONSE_TIMEOUT);
    session.set_realtime(true);
    let mut ws = connected(&listener, &rx).await;
    hears(&mut ws, &rx, "Buenos días a todos").await;
    say(
        &mut ws,
        json!({ "serverContent": { "turnComplete": true } }), // el modelo calla
    )
    .await;
    wait_for(&rx, |e| matches!(e, Ev::Status(Status::Listening))).await;
    hears(&mut ws, &rx, "¿Cuánto cuesta?").await;
    say(&mut ws, json!({ "serverContent": { "outputTranscription": { "text": "Diez." }, "generationComplete": true, "turnComplete": true } })).await;
    wait_for(&rx, |e| matches!(e, Ev::Turn { .. })).await;
    // Con las respuestas automáticas apagadas, la respuesta no se muestra ni se guarda.
    session.set_realtime(false);
    hears(&mut ws, &rx, "Lo aprobamos hoy").await;
    say(&mut ws, json!({ "serverContent": { "outputTranscription": { "text": "Bien." }, "generationComplete": true, "turnComplete": true } })).await;
    wait_for(&rx, |e| matches!(e, Ev::Status(Status::Listening))).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(
        unanswered(&heard),
        ["Buenos días a todos", "Lo aprobamos hoy"]
    );
    session.close();
}

#[tokio::test]
async fn a_cut_halfway_through_an_answer_leaves_only_what_was_said_next() {
    let (listener, base) = local().await;
    let heard = SharedHeard::default();
    let (session, rx) = start_with(base, false, heard.clone(), RESPONSE_TIMEOUT);
    session.set_realtime(true);
    let mut ws = connected(&listener, &rx).await;
    hears(&mut ws, &rx, "¿Cuánto cuesta?").await;
    say(
        &mut ws,
        json!({ "serverContent": { "outputTranscription": { "text": "Di" } } }),
    )
    .await;
    hears(&mut ws, &rx, "Y otra cosa").await;
    drop(ws);
    wait_for(&rx, |e| matches!(e, Ev::Turn { .. })).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(unanswered(&heard), ["Y otra cosa"]);
    session.close();
}

#[tokio::test]
async fn what_was_being_said_at_the_cut_is_remembered() {
    let (listener, base) = local().await;
    let heard = SharedHeard::default();
    let (session, rx) = start_with(base, false, heard.clone(), RESPONSE_TIMEOUT);
    let mut first = connected(&listener, &rx).await;
    hears(&mut first, &rx, "antes").await;
    drop(first);
    let mut second = accept(&listener).await;
    read(&mut second).await;
    say(&mut second, json!({ "setupComplete": {} })).await;
    hears(&mut second, &rx, "después").await;
    assert_eq!(heard.lock().unwrap().transcript(1000), "antes\ndespués");
    session.close();
}

#[tokio::test]
async fn after_a_reconnection_the_memory_is_not_a_turn_to_answer() {
    let (listener, base) = local().await;
    let (session, rx) = start(base, false);
    let mut first = connected(&listener, &rx).await;
    let ask = |label: &str, text: &str| Cmd::Text {
        id: 1,
        label: label.into(),
        text: text.into(),
        frame: None,
    };
    let _ = session.sender().send(ask("antes", "a"));
    read(&mut first).await;
    say(&mut first, json!({ "serverContent": { "outputTranscription": { "text": "uno" }, "turnComplete": true } })).await;
    wait_for(&rx, |e| matches!(e, Ev::Turn { .. })).await;
    let _ = session.sender().send(ask("Resumir", "resume"));
    read(&mut first).await;
    drop(first); // se cae antes de responder

    let mut second = accept(&listener).await;
    let setup = read(&mut second).await;
    let instructions = setup["setup"]["systemInstruction"].to_string();
    assert!(
        instructions.contains("[Your answer]: uno"),
        "{instructions}"
    );
    say(&mut second, json!({ "setupComplete": {} })).await;
    // El primer turno que recibe es la petición: nada antes que el modelo pueda contestar.
    assert_eq!(read(&mut second).await["realtimeInput"]["text"], "resume");
    session.close();
}

/// Las instrucciones con las que se abre una conexión.
fn instructions(setup: &Value) -> &str {
    let text = &setup["setup"]["systemInstruction"]["parts"][0]["text"];
    text.as_str().expect("instrucciones")
}

#[tokio::test]
async fn after_a_network_cut_the_context_names_the_other_side() {
    for (other_side, label) in [
        (Some("Prospect"), "[Prospect]"),
        (None, "[Other person]"), // un perfil propio
    ] {
        let (listener, base) = local().await;
        let params = SessionParams {
            other_side,
            ..SessionParams::sample(base)
        };
        let (session, rx) = start_params(params, SharedHeard::default());
        session.set_realtime(true);
        let mut first = connected(&listener, &rx).await;
        hears(&mut first, &rx, "me parece muy caro").await;
        say(&mut first, json!({ "serverContent": { "outputTranscription": { "text": "Hay plazos." }, "generationComplete": true, "turnComplete": true } })).await;
        wait_for(&rx, |e| matches!(e, Ev::Turn { .. })).await;
        drop(first);
        let mut second = accept(&listener).await;
        let setup = read(&mut second).await;
        let instructions = instructions(&setup);
        assert!(
            instructions.contains(&format!(
                "\n\n{label}: me parece muy caro\n[Your answer]: Hay plazos."
            )),
            "{instructions}"
        );
        assert!(!instructions.contains("Interviewer"));
        session.close();
    }
}

#[tokio::test]
async fn a_cut_before_anything_was_said_adds_nothing_to_the_instructions() {
    let (listener, base) = local().await;
    let (session, rx) = start(base, false);
    drop(connected(&listener, &rx).await);
    let mut second = accept(&listener).await;
    assert_eq!(instructions(&read(&mut second).await), "s");
    session.close();
}

#[tokio::test]
async fn a_request_the_model_leaves_unanswered_frees_the_capture_button() {
    let (listener, base) = local().await;
    let (session, rx) = start(base, false);
    let mut ws = connected(&listener, &rx).await;
    let _ = session.sender().send(Cmd::Text {
        id: 1,
        label: "Pantalla".into(),
        text: "mira".into(),
        frame: None,
    });
    assert_eq!(read(&mut ws).await["realtimeInput"]["text"], "mira");
    say(
        &mut ws,
        json!({ "serverContent": { "turnComplete": true } }),
    )
    .await;
    wait_for(&rx, |e| matches!(e, Ev::AnalysisDone(1))).await;
    session.close();
}

#[tokio::test]
async fn a_repeated_setup_notice_does_not_send_the_request_again() {
    let (listener, base) = local().await;
    let (session, rx) = start(base, false);
    let mut ws = connected(&listener, &rx).await;
    let _ = session.sender().send(Cmd::Text {
        id: 1,
        label: "x".into(),
        text: "t".into(),
        frame: None,
    });
    assert_eq!(read(&mut ws).await["realtimeInput"]["text"], "t");
    say(&mut ws, json!({ "setupComplete": {} })).await;
    let again = tokio::time::timeout(Duration::from_millis(400), ws.next()).await;
    assert!(again.is_err(), "no debe repetirse: {again:?}");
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
    wait_for(&rx, |e| matches!(e, Ev::Status(Status::Connected))).await;
    session.close();
}

#[tokio::test]
async fn a_go_away_notice_opens_a_new_connection_without_failing() {
    let (listener, base) = local().await;
    let params = SessionParams {
        min_rotate: Duration::ZERO,
        ..SessionParams::sample(base)
    };
    let (session, rx) = start_params(params, SharedHeard::default());
    let mut first = accept(&listener).await;
    read(&mut first).await;
    say(&mut first, json!({ "setupComplete": {} })).await;
    say(&mut first, json!({ "goAway": { "timeLeft": "5s" } })).await;
    let mut second = accept(&listener).await;
    read(&mut second).await;
    say(&mut second, json!({ "setupComplete": {} })).await;
    wait_for(&rx, |e| {
        assert!(!matches!(e, Ev::Status(Status::Reconnecting { .. })));
        matches!(e, Ev::Status(Status::Reconnected))
    })
    .await;
    session.close();
}

#[tokio::test]
async fn a_failed_first_connection_says_what_to_do_not_the_raw_error() {
    let (listener, base) = local().await;
    let (session, rx) = start(base, false);
    let mut ws = accept(&listener).await;
    read(&mut ws).await;
    say(
        &mut ws,
        json!({ "error": { "message": "API key not valid. {code: 400}" } }),
    )
    .await;
    let status = wait_for(&rx, |e| matches!(e, Ev::Status(Status::Error(_)))).await;
    assert!(matches!(
        status,
        Ev::Status(Status::Error(
            "The key was rejected. Check it in Connection."
        ))
    ));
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
