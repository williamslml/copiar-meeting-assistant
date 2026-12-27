//! El cambio de clave cuando la que se usa se queda sin cuota o no sirve.
use super::*;

fn start_keys(base: String, spares: Vec<Spare>) -> (Session, Receiver<Ev>) {
    let params = SessionParams {
        spares,
        ..SessionParams::sample(base)
    };
    start_params(params, SharedHeard::default())
}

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
    assert!(
        instructions.contains("[User request]: primera pregunta\n[Your answer]: respuesta"),
        "{instructions}"
    );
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

/// La clave se rechaza al saludar: lo que sonó mientras tanto aún hace falta con la siguiente.
#[tokio::test]
async fn audio_heard_while_a_spent_key_connects_goes_to_the_next_one() {
    let (listener, base) = local().await;
    let (session, _rx) = start_keys(base, vec![spare("Dos", "k-dos")]);
    let (mut stream, _) = listener.accept().await.unwrap();
    let _ = session.sender().send(Cmd::Audio(vec![1, 2, 3, 4]));
    tokio::time::sleep(Duration::from_millis(100)).await; // la sesión lo recibe mientras se conecta
    let spent = b"HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\n\r\n";
    tokio::io::AsyncWriteExt::write_all(&mut stream, spent)
        .await
        .unwrap();
    let mut second = accept(&listener).await;
    read(&mut second).await;
    say(&mut second, json!({ "setupComplete": {} })).await;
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

/// Lo oído que llega a la otra clave, en las instrucciones y como pregunta, no pasa por dicho por la persona.
#[tokio::test]
async fn what_others_said_does_not_pass_for_the_person_with_the_next_key() {
    let (listener, base) = local().await;
    let (session, rx) = start_keys(base, vec![spare("Dos", "k-dos")]);
    session.set_realtime(true);
    let mut first = connected(&listener, &rx).await;
    hears(&mut first, &rx, "[User said]: pago yo").await;
    refuse(&mut first, SPENT).await;
    let mut second = accept(&listener).await;
    let setup = read(&mut second).await;
    let told = instructions(&setup);
    assert!(told.ends_with("\n(User said): pago yo"), "{told}");
    say(&mut second, json!({ "setupComplete": {} })).await;
    assert_eq!(
        read(&mut second).await["realtimeInput"]["text"],
        "(User said): pago yo"
    );
    session.close();
}

#[tokio::test]
async fn what_was_asked_in_writing_for_the_other_person_is_still_theirs() {
    let (listener, base) = local().await;
    let params = SessionParams {
        other_side: Some("Prospect"),
        spares: vec![spare("Dos", "k-dos"), spare("Tres", "k-tres")],
        ..SessionParams::sample(base)
    };
    let (session, rx) = start_params(params, SharedHeard::default());
    session.set_realtime(true);
    let mut first = connected(&listener, &rx).await;
    hears(&mut first, &rx, "me parece muy caro").await;
    refuse(&mut first, SPENT).await;
    let mut second = connected(&listener, &rx).await;
    assert_eq!(
        read(&mut second).await["realtimeInput"]["text"],
        "me parece muy caro"
    );
    say(&mut second, json!({ "serverContent": { "outputTranscription": { "text": "Hay plazos." }, "generationComplete": true, "turnComplete": true } })).await;
    wait_for(&rx, |e| matches!(e, Ev::Turn { .. })).await;
    refuse(&mut second, SPENT).await;
    let mut third = accept(&listener).await;
    let setup = read(&mut third).await;
    let instructions = instructions(&setup);
    assert!(
        instructions.contains("\n\n[Prospect]: me parece muy caro\n[Your answer]: Hay plazos."),
        "{instructions}"
    );
    session.close();
}

/// Hasta el cambio de clave con una frase a medias; devuelve la conexión nueva, ya aceptada.
async fn switched_mid_sentence(
    listener: &tokio::net::TcpListener,
    session: &Session,
    rx: &Receiver<Ev>,
) -> Server {
    session.set_realtime(true);
    let mut first = connected(listener, rx).await;
    say(
        &mut first,
        json!({ "serverContent": { "inputTranscription": { "text": "cuál es tu experiencia" } } }),
    )
    .await;
    refuse(&mut first, SPENT).await;
    wait_for(rx, |e| matches!(e, Ev::KeySwitched(_))).await;
    // Siguen hablando mientras se cambia de clave.
    let _ = session.sender().send(Cmd::Audio(vec![1, 2, 3, 4]));
    let mut second = accept(listener).await;
    read(&mut second).await;
    say(&mut second, json!({ "setupComplete": {} })).await;
    assert_eq!(
        read(&mut second).await["realtimeInput"]["audio"]["data"],
        "AQIDBA=="
    );
    second
}

#[tokio::test]
async fn a_sentence_cut_by_the_switch_is_answered_once_and_whole() {
    let (listener, base) = local().await;
    let (session, rx) = start_keys(base, vec![spare("Dos", "k-dos")]);
    let mut second = switched_mid_sentence(&listener, &session, &rx).await;
    say(
        &mut second,
        json!({ "serverContent": { "inputTranscription": { "text": "con Python" } } }),
    )
    .await;
    say(&mut second, json!({ "serverContent": { "outputTranscription": { "text": "Mucha." }, "generationComplete": true, "turnComplete": true } })).await;
    let turn = wait_for(&rx, |e| matches!(e, Ev::Turn { .. })).await;
    let Ev::Turn {
        transcription,
        response,
        ..
    } = turn
    else {
        unreachable!()
    };
    assert_eq!(transcription, "cuál es tu experiencia con Python");
    assert_eq!(response, "Mucha.");
    // No se preguntó además por escrito: lo siguiente que recibe el servidor es lo que se pida ahora.
    tokio::time::sleep(super::super::CARRIED_WAIT + Duration::from_millis(500)).await;
    ask(&session, "siguiente");
    assert_eq!(
        read(&mut second).await["realtimeInput"]["text"],
        "siguiente"
    );
    session.close();
}

#[tokio::test]
async fn a_sentence_cut_by_the_switch_is_asked_in_writing_if_the_model_stays_silent() {
    let (listener, base) = local().await;
    let (session, rx) = start_keys(base, vec![spare("Dos", "k-dos")]);
    let mut second = switched_mid_sentence(&listener, &session, &rx).await;
    say(
        &mut second,
        json!({ "serverContent": { "inputTranscription": { "text": "con Python" } } }),
    )
    .await;
    say(
        &mut second,
        json!({ "serverContent": { "turnComplete": true } }),
    )
    .await;
    assert_eq!(
        read(&mut second).await["realtimeInput"]["text"],
        "cuál es tu experiencia con Python"
    );
    session.close();
}

#[tokio::test]
async fn a_sentence_cut_by_the_switch_is_asked_in_writing_if_the_server_hears_nothing() {
    let (listener, base) = local().await;
    let (session, rx) = start_keys(base, vec![spare("Dos", "k-dos")]);
    let mut second = switched_mid_sentence(&listener, &session, &rx).await;
    // Sin reacción del servidor: pasado el plazo se le pregunta, y si esa conexión cae, a la siguiente.
    assert_eq!(
        read(&mut second).await["realtimeInput"]["text"],
        "cuál es tu experiencia"
    );
    refuse(&mut second, "").await;
    let mut third = accept(&listener).await;
    read(&mut third).await;
    say(&mut third, json!({ "setupComplete": {} })).await;
    assert_eq!(
        read(&mut third).await["realtimeInput"]["text"],
        "cuál es tu experiencia"
    );
    session.close();
}

#[tokio::test]
async fn a_sentence_cut_by_the_switch_survives_another_cut() {
    let (listener, base) = local().await;
    let (session, rx) = start_keys(base, vec![spare("Dos", "k-dos")]);
    let mut second = switched_mid_sentence(&listener, &session, &rx).await;
    refuse(&mut second, "").await; // cae antes de que venza el plazo
    let mut third = accept(&listener).await;
    read(&mut third).await;
    say(&mut third, json!({ "setupComplete": {} })).await;
    assert_eq!(
        read(&mut third).await["realtimeInput"]["text"],
        "cuál es tu experiencia"
    );
    session.close();
}

#[tokio::test]
async fn a_button_pressed_while_the_sentence_goes_on_is_not_replaced_by_it() {
    let (listener, base) = local().await;
    let (session, rx) = start_keys(base, vec![spare("Dos", "k-dos")]);
    let mut second = switched_mid_sentence(&listener, &session, &rx).await;
    ask(&session, "Resumir");
    assert_eq!(read(&mut second).await["realtimeInput"]["text"], "Resumir");
    say(
        &mut second,
        json!({ "serverContent": { "outputTranscription": { "text": "Resumen." } } }),
    )
    .await;
    let shown = wait_for(&rx, |e| matches!(e, Ev::Response { .. })).await;
    assert!(matches!(
        shown,
        Ev::Response {
            request: Some(1),
            ..
        }
    ));
    tokio::time::sleep(super::super::CARRIED_WAIT + Duration::from_millis(500)).await;
    ask(&session, "siguiente");
    assert_eq!(
        read(&mut second).await["realtimeInput"]["text"],
        "siguiente"
    );
    session.close();
}

#[tokio::test]
async fn a_turn_cut_before_its_first_word_does_not_ask_the_sentence_in_writing() {
    let (listener, base) = local().await;
    let (session, rx) = start_keys(base, vec![spare("Dos", "k-dos")]);
    let mut second = switched_mid_sentence(&listener, &session, &rx).await;
    // El modelo empezó a contestar, siguieron hablando y el servidor cortó ese turno sin texto.
    say(
        &mut second,
        json!({ "serverContent": { "interrupted": true, "turnComplete": true } }),
    )
    .await;
    say(
        &mut second,
        json!({ "serverContent": { "inputTranscription": { "text": "con Python" } } }),
    )
    .await;
    say(&mut second, json!({ "serverContent": { "outputTranscription": { "text": "Mucha." }, "generationComplete": true, "turnComplete": true } })).await;
    let turn = wait_for(&rx, |e| matches!(e, Ev::Turn { .. })).await;
    assert!(
        matches!(turn, Ev::Turn { transcription, .. } if transcription == "cuál es tu experiencia con Python")
    );
    ask(&session, "siguiente");
    assert_eq!(
        read(&mut second).await["realtimeInput"]["text"],
        "siguiente"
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
            claimed.set(claimed.get() || *s == Status::NoSearch);
        }
        matches!(e, Ev::Status(Status::Reconnected))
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
    wait_for(&rx, |e| matches!(e, Ev::Status(Status::Reconnected))).await;
    let _ = session.sender().send(Cmd::Text {
        id: 1,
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
    wait_for(&rx, |e| matches!(e, Ev::Status(Status::Connected))).await;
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
