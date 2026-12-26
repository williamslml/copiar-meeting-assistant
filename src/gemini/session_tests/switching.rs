//! El cambio de clave cuando la que se usa se queda sin cuota o no sirve.
use super::*;

fn spare(name: &str, key: &str) -> Spare {
    Spare {
        name: name.into(),
        api_key: key.into(),
        model: format!("m-{key}"),
    }
}

fn start_keys(base: String, spares: Vec<Spare>) -> (Session, Receiver<Ev>) {
    let params = SessionParams {
        spares,
        ..SessionParams::sample(base)
    };
    start_params(params, SharedHeard::default())
}

const SPENT: &str = "You exceeded your current quota";

#[tokio::test]
async fn a_spent_quota_moves_to_the_next_key_and_keeps_the_conversation() {
    let (listener, base) = local().await;
    let (session, rx) = start_keys(base, vec![spare("Trabajo", "k-dos")]);
    let mut first = connected(&listener, &rx).await;
    ask(&session, "primera pregunta");
    read(&mut first).await;
    say(&mut first, json!({ "serverContent": { "outputTranscription": { "text": "respuesta" }, "generationComplete": true, "turnComplete": true } })).await;
    wait_for(&rx, |e| matches!(e, Ev::Turn { .. })).await;
    ask(&session, "segunda pregunta");
    read(&mut first).await;
    say(
        &mut first,
        json!({ "serverContent": { "inputTranscription": { "text": "lo último que dijeron" } } }),
    )
    .await;
    refuse(&mut first, SPENT).await;
    wait_for(&rx, |e| matches!(e, Ev::KeySwitched(n) if n == "Trabajo")).await;
    assert_eq!(session.active_key(), "k-dos");
    let _ = session.sender().send(Cmd::Audio(vec![1, 2, 3, 4]));

    let (mut second, uri) = accept_at(&listener).await;
    assert!(uri.ends_with("key=k-dos"), "{uri}");
    let setup = read(&mut second).await;
    assert_eq!(setup["setup"]["model"], "models/m-k-dos");
    let instructions = setup["setup"]["systemInstruction"]["parts"][0]["text"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(instructions.starts_with("s\n"), "{instructions}");
    for kept in ["primera pregunta", "respuesta", "lo último que dijeron"] {
        assert!(instructions.contains(kept), "{instructions}");
    }
    say(&mut second, json!({ "setupComplete": {} })).await;
    // La pregunta sin contestar se repite y el audio del cambio no se pierde.
    assert_eq!(
        read(&mut second).await["realtimeInput"]["text"],
        "segunda pregunta"
    );
    assert_eq!(
        read(&mut second).await["realtimeInput"]["audio"]["data"],
        "AQIDBA=="
    );
    session.close();
}

#[tokio::test]
async fn with_every_key_spent_the_session_ends_saying_so() {
    let (listener, base) = local().await;
    let (session, rx) = start_keys(base, vec![spare("Dos", "k-dos")]);
    let mut first = connected(&listener, &rx).await;
    refuse(&mut first, SPENT).await;
    let mut second = accept(&listener).await;
    read(&mut second).await;
    refuse(&mut second, SPENT).await;
    wait_for(&rx, |e| matches!(e, Ev::ReconnectFailed(SessionEnd::Quota))).await;
    session.close();
}

#[tokio::test]
async fn a_quota_notice_on_an_open_connection_also_changes_key() {
    let (listener, base) = local().await;
    let (session, rx) = start_keys(base, vec![spare("Dos", "k-dos")]);
    let mut first = connected(&listener, &rx).await;
    say(&mut first, json!({ "error": { "message": SPENT } })).await;
    wait_for(&rx, |e| matches!(e, Ev::KeySwitched(_))).await;
    session.close();
}

#[tokio::test]
async fn a_spoken_question_left_unanswered_is_asked_again_with_the_next_key() {
    let (listener, base) = local().await;
    let (session, rx) = start_keys(base, vec![spare("Dos", "k-dos")]);
    session.set_realtime(true);
    let mut first = connected(&listener, &rx).await;
    say(
        &mut first,
        json!({ "serverContent": { "inputTranscription": { "text": "cuál es tu experiencia" } } }),
    )
    .await;
    refuse(&mut first, SPENT).await;
    let mut second = accept(&listener).await;
    read(&mut second).await;
    say(&mut second, json!({ "setupComplete": {} })).await;
    assert_eq!(
        read(&mut second).await["realtimeInput"]["text"],
        "cuál es tu experiencia"
    );
    session.close();
}

#[tokio::test]
async fn a_spent_key_does_not_claim_there_is_no_google_search() {
    let (listener, base) = local().await;
    let params = SessionParams {
        google_search: true,
        spares: vec![spare("Dos", "k-dos")],
        ..SessionParams::sample(base)
    };
    let (session, rx) = start_params(params, SharedHeard::default());
    // La primera clave falla con búsqueda y sin ella; la segunda conecta.
    for _ in 0..2 {
        let mut ws = accept(&listener).await;
        read(&mut ws).await;
        refuse(&mut ws, SPENT).await;
    }
    let mut second = accept(&listener).await;
    read(&mut second).await;
    say(&mut second, json!({ "setupComplete": {} })).await;
    let claimed = std::cell::Cell::new(false);
    wait_for(&rx, |e| {
        if let Ev::Status(s) = e {
            claimed.set(claimed.get() || s.starts_with("Google Search is not available"));
        }
        matches!(e, Ev::Status(s) if s == "Reconnected! Listening...")
    })
    .await;
    assert!(!claimed.get(), "avisó de la búsqueda sin motivo");
    session.close();
}

#[tokio::test]
async fn a_noise_heard_before_the_switch_is_not_asked_again() {
    let (listener, base) = local().await;
    let (session, rx) = start_keys(base, vec![spare("Dos", "k-dos")]);
    session.set_realtime(true);
    let mut first = connected(&listener, &rx).await;
    say(
        &mut first,
        json!({ "serverContent": { "inputTranscription": { "text": "eh" } } }),
    )
    .await;
    refuse(&mut first, SPENT).await;
    let mut second = accept(&listener).await;
    read(&mut second).await;
    say(&mut second, json!({ "setupComplete": {} })).await;
    // Lo primero que llega es lo que se pide ahora, no el ruido.
    wait_for(
        &rx,
        |e| matches!(e, Ev::Status(s) if s == "Reconnected! Listening..."),
    )
    .await;
    let _ = session.sender().send(Cmd::Text {
        label: "x".into(),
        text: "siguiente".into(),
        frame: None,
    });
    assert_eq!(
        read(&mut second).await["realtimeInput"]["text"],
        "siguiente"
    );
    session.close();
}

#[tokio::test]
async fn a_rejected_spare_key_is_skipped() {
    let (listener, base) = local().await;
    let (session, rx) = start_keys(base, vec![spare("Mala", "k-dos"), spare("Buena", "k-tres")]);
    let mut first = connected(&listener, &rx).await;
    refuse(&mut first, SPENT).await;
    let mut second = accept(&listener).await;
    read(&mut second).await;
    refuse(&mut second, "API key not valid").await;
    let (mut third, uri) = accept_at(&listener).await;
    assert!(uri.ends_with("key=k-tres"), "{uri}");
    read(&mut third).await;
    say(&mut third, json!({ "setupComplete": {} })).await;
    wait_for(
        &rx,
        |e| matches!(e, Ev::Status(s) if s == "Live session connected"),
    )
    .await;
    session.close();
}

/// Atiende `times` intentos de conexión cerrándolos sin decir por qué.
async fn mute_closes(listener: &tokio::net::TcpListener, key: &str, times: u32) {
    for _ in 0..times {
        let (mut ws, uri) = accept_at(listener).await;
        assert!(uri.ends_with(&format!("key={key}")), "{uri}");
        read(&mut ws).await;
        refuse(&mut ws, "").await;
    }
}

#[tokio::test]
async fn a_spare_key_that_never_connects_gives_way_to_the_next_one() {
    let (listener, base) = local().await;
    let (session, rx) = start_keys(base, vec![spare("Muda", "k-dos"), spare("Buena", "k-tres")]);
    let mut first = connected(&listener, &rx).await;
    refuse(&mut first, SPENT).await;
    mute_closes(&listener, "k-dos", MAX_RECONNECTS + 1).await;
    let (_third, uri) = accept_at(&listener).await;
    assert!(uri.ends_with("key=k-tres"), "{uri}");
    session.close();
}

#[tokio::test]
async fn when_no_spare_key_connects_the_session_ends_as_a_network_problem() {
    let (listener, base) = local().await;
    let (session, rx) = start_keys(base, vec![spare("Dos", "k-dos"), spare("Tres", "k-tres")]);
    let mut first = connected(&listener, &rx).await;
    refuse(&mut first, SPENT).await;
    mute_closes(&listener, "k-dos", MAX_RECONNECTS + 1).await;
    mute_closes(&listener, "k-tres", MAX_RECONNECTS + 1).await;
    // Ninguna se vuelve a probar.
    let end = wait_for(&rx, |e| matches!(e, Ev::ReconnectFailed(_))).await;
    assert!(matches!(end, Ev::ReconnectFailed(SessionEnd::Network)));
    session.close();
}

#[tokio::test]
async fn a_spare_key_that_did_connect_is_not_changed_by_a_network_failure() {
    let (listener, base) = local().await;
    let (session, rx) = start_keys(base, vec![spare("Dos", "k-dos"), spare("Tres", "k-tres")]);
    let mut first = connected(&listener, &rx).await;
    refuse(&mut first, SPENT).await;
    drop(connected(&listener, &rx).await); // la segunda conecta y se cae la red
    mute_closes(&listener, "k-dos", MAX_RECONNECTS).await;
    let end = wait_for(&rx, |e| matches!(e, Ev::ReconnectFailed(_))).await;
    assert!(matches!(end, Ev::ReconnectFailed(SessionEnd::Network)));
    assert_eq!(session.active_key(), "k-dos");
    session.close();
}
