//! Lo que dice la persona por el micrófono: la sesión lo sabe y no lo contesta.
use super::*;

fn says(session: &Session, text: &str) {
    let _ = session.sender().send(Cmd::UserSaid(text.into()));
}

/// Lo que se añadió a la conversación sin pedir respuesta.
fn context(message: &Value) -> &str {
    let content = &message["clientContent"];
    assert_eq!(content["turnComplete"], false, "{message}");
    content["turns"][0]["parts"][0]["text"].as_str().unwrap()
}

async fn answers(ws: &mut Server, text: &str) {
    let answer = json!({ "serverContent": { "outputTranscription": { "text": text } } });
    say(ws, answer).await;
}

async fn ends_turn(ws: &mut Server) {
    let end = json!({ "serverContent": { "generationComplete": true, "turnComplete": true } });
    say(ws, end).await;
}

#[tokio::test]
async fn it_is_told_as_context_and_never_as_a_question() {
    let (listener, base) = local().await;
    let heard = SharedHeard::default();
    let (session, rx) = start_with(base, false, heard.clone(), RESPONSE_TIMEOUT);
    let mut ws = connected(&listener, &rx).await;
    says(&session, "¿Y quién no quiere ahorrar?");
    let message = read(&mut ws).await;
    assert!(context(&message).ends_with("[User said]: ¿Y quién no quiere ahorrar?"));
    wait_for(&rx, |e| matches!(e, Ev::UserSaid { .. })).await;
    let known = heard.lock().unwrap().transcript(1000);
    assert_eq!(known, "[User said]: ¿Y quién no quiere ahorrar?");
    // Lo siguiente que pide la persona sale tal cual: ya se contó.
    ask(&session, "resume");
    assert_eq!(read(&mut ws).await["realtimeInput"]["text"], "resume");
    session.close();
}

#[tokio::test]
async fn an_answer_nobody_asked_for_is_not_shown() {
    let (listener, base) = local().await;
    let (session, rx) = start(base, false);
    session.set_realtime(true);
    let mut ws = connected(&listener, &rx).await;
    says(&session, "¿Cuál es la capital de Francia?");
    read(&mut ws).await;
    answers(&mut ws, "París.").await; // el modelo no hizo caso
    ends_turn(&mut ws).await;
    hears(&mut ws, &rx, "¿cuánto cuesta el plan?").await;
    answers(&mut ws, "Diez.").await;
    ends_turn(&mut ws).await;
    let shown = wait_for(&rx, |e| matches!(e, Ev::Response { .. })).await;
    assert!(matches!(shown, Ev::Response { text, .. } if text == "Diez."));
    session.close();
}

#[tokio::test]
async fn it_waits_for_the_other_person_and_for_the_answer_to_end() {
    let (listener, base) = local().await;
    let (session, rx) = start(base, false);
    let mut ws = connected(&listener, &rx).await;
    // Hablan los dos a la vez.
    let _ = session.sender().send(Cmd::Audio(vec![0; 4]));
    says(&session, "Lo hace Ramiro.");
    let _ = session.sender().send(Cmd::AudioEnd);
    assert!(read(&mut ws).await["realtimeInput"]["audio"].is_object());
    let end = read(&mut ws).await;
    assert_eq!(end["realtimeInput"]["audioStreamEnd"], true, "{end}");
    hears(&mut ws, &rx, "¿cuánto cuesta?").await;
    says(&session, "Cuesta diez.");
    answers(&mut ws, "Diez").await;
    // Un mensaje antes de este punto habría cortado la respuesta.
    let quiet = tokio::time::timeout(Duration::from_millis(300), ws.next()).await;
    assert!(quiet.is_err(), "llegó algo antes de tiempo");
    ends_turn(&mut ws).await;
    let message = read(&mut ws).await;
    let expected = "[User said]: Lo hace Ramiro.\n[User said]: Cuesta diez.";
    assert!(context(&message).ends_with(expected), "{message}");
    session.close();
}

#[tokio::test]
async fn a_request_takes_along_what_was_not_told_yet() {
    let (listener, base) = local().await;
    let (session, rx) = start(base, false);
    let mut ws = connected(&listener, &rx).await;
    hears(&mut ws, &rx, "¿cuánto cuesta?").await;
    says(&session, "Cuesta diez.");
    ask(&session, "resume");
    let message = read(&mut ws).await;
    let text = message["realtimeInput"]["text"].as_str().unwrap();
    assert!(
        text.ends_with("[User said]: Cuesta diez.\n\nresume"),
        "{text}"
    );
    // En la pantalla y el historial, solo lo que pidió.
    answers(&mut ws, "Listo").await;
    ends_turn(&mut ws).await;
    let turn = wait_for(&rx, |e| matches!(e, Ev::Turn { .. })).await;
    let Ev::Turn { transcription, .. } = turn else {
        unreachable!()
    };
    assert!(!transcription.contains("Cuesta diez"), "{transcription}");
    session.close();
}

#[tokio::test]
async fn after_a_cut_the_new_connection_knows_who_said_what() {
    let (listener, base) = local().await;
    let params = SessionParams {
        other_side: Some("Prospect"),
        ..SessionParams::sample(base)
    };
    let (session, rx) = start_params(params, SharedHeard::default());
    let mut first = connected(&listener, &rx).await;
    says(&session, "Cuesta diez.");
    read(&mut first).await;
    hears(&mut first, &rx, "¿y al año?").await;
    ask(&session, "Responder");
    read(&mut first).await;
    answers(&mut first, "Cien.").await;
    ends_turn(&mut first).await;
    wait_for(&rx, |e| matches!(e, Ev::Turn { .. })).await;
    says(&session, "Cien al año.");
    read(&mut first).await;
    drop(first); // se cae la red
    let lost = |e: &Ev| matches!(e, Ev::Status(Status::Reconnecting { .. }));
    wait_for(&rx, lost).await;
    says(&session, "¿Hola?");
    let mut second = accept(&listener).await;
    let setup = read(&mut second).await;
    let told = instructions(&setup);
    let expected = "[User said]: Cuesta diez.\n[Prospect]: ¿y al año?\n[User request]: Responder\n\
                    [Your answer]: Cien.\n\n[User said]: Cien al año.\n[User said]: ¿Hola?";
    assert!(told.contains(expected), "{told}");
    // Lo que dice mientras se conecta se cuenta después, y lo que ya va en la memoria no se repite.
    says(&session, "¿Sigue ahí?");
    say(&mut second, json!({ "setupComplete": {} })).await;
    let message = read(&mut second).await;
    assert!(context(&message).ends_with("do not answer it.\n[User said]: ¿Sigue ahí?"));
    session.close();
}

/// Sin conexión, las respuestas por HTTP y el historial cuentan igual con lo que dice.
#[tokio::test]
async fn what_is_said_during_a_cut_is_known_at_once_and_not_lost_if_the_session_ends() {
    let (listener, base) = local().await;
    let heard = SharedHeard::default();
    let (session, rx) = start_with(base, false, heard.clone(), RESPONSE_TIMEOUT);
    drop(connected(&listener, &rx).await);
    let lost = |e: &Ev| matches!(e, Ev::Status(Status::Reconnecting { .. }));
    wait_for(&rx, lost).await;
    // Llega ya, no al conectar: lo que se pida después va detrás en el historial.
    let placed = async |words: &str, known: &str| {
        let said = wait_for(&rx, |e| matches!(e, Ev::UserSaid { .. }));
        let said = tokio::time::timeout(Duration::from_secs(1), said).await;
        assert!(matches!(said, Ok(Ev::UserSaid { text, .. }) if text == words));
        assert_eq!(heard.lock().unwrap().transcript(1000), known);
    };
    // En la pausa antes de reintentar.
    says(&session, "Cuesta doscientos.");
    let known = "[User said]: Cuesta doscientos.";
    placed("Cuesta doscientos.", known).await;
    // Mientras se conecta: el servidor aún no contesta.
    let (stream, _) = listener.accept().await.unwrap();
    says(&session, "Al mes.");
    let known = "[User said]: Cuesta doscientos.\n[User said]: Al mes.";
    placed("Al mes.", known).await;
    // La sesión termina sola sin haber vuelto a conectar.
    let mut second = tokio_tungstenite::accept_async(stream).await.unwrap();
    read(&mut second).await;
    refuse(&mut second, SPENT).await;
    assert_eq!(said_before_the_end(&rx).await, 0, "se repite lo ya anotado");
}

#[tokio::test]
async fn what_was_still_unread_when_the_session_ends_is_not_lost() {
    let (listener, base) = local().await;
    let (session, rx) = start(base, false);
    let _ = session.sender().send(Cmd::Frame("foto".into()));
    let mut ws = connected(&listener, &rx).await;
    read(&mut ws).await; // tras la captura, la sesión hace una pausa sin leer nada
    for n in 0..20 {
        says(&session, &format!("Frase {n}."));
    }
    refuse(&mut ws, SPENT).await;
    assert_eq!(said_before_the_end(&rx).await, 20);
}

/// Cuántas frases de la persona llegaron al historial antes de que la sesión terminara sola.
async fn said_before_the_end(rx: &Receiver<Ev>) -> usize {
    let said = std::cell::Cell::new(0);
    wait_for(rx, |e| {
        said.set(said.get() + usize::from(matches!(e, Ev::UserSaid { .. })));
        matches!(e, Ev::ReconnectFailed(_))
    })
    .await;
    said.get()
}

/// Un modelo 2.x contesta al turno cerrado y, a mitad, la otra persona pregunta.
#[tokio::test]
async fn a_question_during_an_answer_nobody_asked_for_gets_its_own() {
    let (listener, base) = local().await;
    let params = SessionParams {
        model: "gemini-2.5-flash".into(),
        ..SessionParams::sample(base)
    };
    let (session, rx) = start_params(params, SharedHeard::default());
    session.set_realtime(true);
    let mut ws = connected(&listener, &rx).await;
    says(&session, "¿Cuál es la capital de Francia?");
    let told = read(&mut ws).await;
    assert_eq!(told["clientContent"]["turnComplete"], true);
    answers(&mut ws, "París, ").await;
    hears(&mut ws, &rx, "¿cuánto cuesta el plan?").await;
    answers(&mut ws, "la ciudad de la luz.").await;
    ends_turn(&mut ws).await;
    answers(&mut ws, "Diez.").await;
    ends_turn(&mut ws).await;
    let shown = wait_for(&rx, |e| matches!(e, Ev::Response { .. })).await;
    assert!(matches!(shown, Ev::Response { text, .. } if text == "Diez."));
    let turn = wait_for(&rx, |e| matches!(e, Ev::Turn { .. })).await;
    assert!(matches!(turn, Ev::Turn { transcription, response, .. }
            if transcription == "¿cuánto cuesta el plan?" && response == "Diez."));
    session.close();
}

/// Suena algo sin voz mientras la persona habla: el servidor no contesta nada a ese ruido.
#[tokio::test]
async fn what_was_said_over_a_noise_is_told_although_the_server_stays_quiet() {
    let (listener, base) = local().await;
    let (session, rx) = start(base, false);
    let mut ws = connected(&listener, &rx).await;
    let _ = session.sender().send(Cmd::Audio(vec![0; 4]));
    says(&session, "Cuesta diez.");
    let _ = session.sender().send(Cmd::AudioEnd);
    read(&mut ws).await;
    let end = read(&mut ws).await;
    assert_eq!(end["realtimeInput"]["audioStreamEnd"], true, "{end}");
    // No enseguida: si era una voz, cortaría la respuesta que empieza.
    let quiet = tokio::time::timeout(Duration::from_secs(1), ws.next()).await;
    assert!(quiet.is_err(), "llegó algo antes de tiempo");
    let message = read(&mut ws).await;
    assert!(context(&message).ends_with("[User said]: Cuesta diez."));
    session.close();
}

#[tokio::test]
async fn what_is_said_during_an_answer_goes_after_it() {
    let (listener, base) = local().await;
    let heard = SharedHeard::default();
    let (session, rx) = start_with(base, false, heard.clone(), RESPONSE_TIMEOUT);
    session.set_realtime(true);
    let mut first = connected(&listener, &rx).await;
    hears(&mut first, &rx, "¿cuánto cuesta?").await;
    answers(&mut first, "Diez").await;
    wait_for(&rx, |e| matches!(e, Ev::Response { .. })).await;
    says(&session, "Cuesta diez.");
    let order = "¿cuánto cuesta?\n[User said]: Cuesta diez.";
    let known = || heard.lock().unwrap().transcript(1000);
    for _ in 0..100 {
        if known() == order {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(known(), order, "las respuestas por HTTP ya lo saben");
    hears(&mut first, &rx, "¿y al año?").await; // la pregunta siguiente empieza antes del final
    ends_turn(&mut first).await;
    let turn = |e: &Ev| matches!(e, Ev::Turn { .. } | Ev::UserSaid { .. });
    assert!(matches!(wait_for(&rx, turn).await, Ev::Turn { .. }));
    assert!(matches!(wait_for(&rx, turn).await, Ev::UserSaid { .. }));
    // Y si la conexión se cae a mitad de otra respuesta, igual.
    answers(&mut first, "Cien").await;
    wait_for(&rx, |e| matches!(e, Ev::Response { .. })).await;
    says(&session, "Cien al año.");
    while !known().ends_with("Cien al año.") {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    drop(first);
    assert!(matches!(wait_for(&rx, turn).await, Ev::Turn { .. }));
    assert!(matches!(wait_for(&rx, turn).await, Ev::UserSaid { .. }));
    let mut second = accept(&listener).await;
    let setup = read(&mut second).await;
    let expected = "[Other person]: ¿cuánto cuesta?\n[Your answer]: Diez\n\n\
                    [User said]: Cuesta diez.\n[Other person]: ¿y al año?\n[Your answer]: Cien\n\n\
                    [User said]: Cien al año.";
    let told = instructions(&setup);
    assert!(told.contains(expected), "{told}");
    session.close();
}

/// Una sesión con otra clave de repuesto y las respuestas automáticas.
fn start_with_spare(base: String, heard: &SharedHeard) -> (Session, Receiver<Ev>) {
    let params = SessionParams {
        spares: vec![spare("Dos", "k-dos")],
        ..SessionParams::sample(base)
    };
    let (session, rx) = start_params(params, heard.clone());
    session.set_realtime(true);
    (session, rx)
}

/// La persona dice algo, y la sesión ya lo sabe.
async fn says_and_is_known(session: &Session, heard: &SharedHeard, text: &str) {
    says(session, text);
    let known = async {
        while !heard.lock().unwrap().transcript(1000).ends_with(text) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    let known = tokio::time::timeout(Duration::from_secs(5), known).await;
    assert!(known.is_ok(), "la sesión no llegó a saber «{text}»");
}

/// Lo siguiente que llega al historial es el turno `question`, y detrás `words`.
async fn placed_after(rx: &Receiver<Ev>, question: &str, words: &[&str]) {
    let noted = |e: &Ev| matches!(e, Ev::Turn { .. } | Ev::UserSaid { .. });
    let first = wait_for(rx, noted).await;
    assert!(
        matches!(&first, Ev::Turn { transcription, .. } if transcription == question),
        "llegó antes otra cosa que «{question}»"
    );
    for words in words {
        let next = wait_for(rx, noted).await;
        assert!(matches!(&next, Ev::UserSaid { text, .. } if text == words));
    }
}

/// Se corta a media respuesta y ya se oye la pregunta siguiente: lo dicho es de la primera, se viera o no lo
/// que se contestaba.
#[tokio::test]
async fn what_is_said_during_an_answer_goes_before_the_next_question_although_it_is_cut() {
    for (spent, automatic) in [(false, true), (true, true), (false, false), (true, false)] {
        let (listener, base) = local().await;
        let heard = SharedHeard::default();
        let (session, rx) = start_with_spare(base, &heard);
        session.set_realtime(automatic);
        let mut ws = connected(&listener, &rx).await;
        hears(&mut ws, &rx, "¿cuánto cuesta?").await;
        answers(&mut ws, "Diez").await;
        says_and_is_known(&session, &heard, "Cuesta diez.").await;
        hears(&mut ws, &rx, "¿y al año?").await;
        if spent {
            refuse(&mut ws, SPENT).await;
        } else {
            drop(ws);
        }
        if automatic {
            placed_after(&rx, "¿cuánto cuesta?", &["Cuesta diez."]).await;
        } else {
            wait_for(&rx, |e| matches!(e, Ev::UserSaid { .. })).await;
        }
        assert_eq!(
            heard.lock().unwrap().transcript(1000),
            "¿cuánto cuesta?\n[User said]: Cuesta diez.\n¿y al año?",
            "sin cuota: {spent}; respuestas automáticas: {automatic}"
        );
        session.close();
    }
}

/// La pregunta que hereda la clave siguiente sigue abierta: lo que se dijo tras ella va detrás.
#[tokio::test]
async fn what_was_said_after_a_question_the_next_key_answers_goes_after_it() {
    let (listener, base) = local().await;
    let heard = SharedHeard::default();
    let (session, rx) = start_with_spare(base, &heard);
    let mut first = connected(&listener, &rx).await;
    hears(&mut first, &rx, "¿cuánto cuesta?").await;
    says_and_is_known(&session, &heard, "Cuesta diez.").await;
    refuse(&mut first, SPENT).await;
    // Mientras se conecta y mientras se configura.
    let (stream, _) = listener.accept().await.unwrap();
    says_and_is_known(&session, &heard, "Al mes.").await;
    let mut second = tokio_tungstenite::accept_async(stream).await.unwrap();
    read(&mut second).await;
    says_and_is_known(&session, &heard, "Sin permanencia.").await;
    say(&mut second, json!({ "setupComplete": {} })).await;
    let asked = read(&mut second).await;
    let asked = asked["realtimeInput"]["text"].as_str().unwrap();
    assert!(asked.ends_with("¿cuánto cuesta?"), "{asked}");
    answers(&mut second, "Diez.").await;
    ends_turn(&mut second).await;
    let words = ["Cuesta diez.", "Al mes.", "Sin permanencia."];
    placed_after(&rx, "¿cuánto cuesta?", &words).await;
    drop(second);
    let mut third = accept(&listener).await;
    let setup = read(&mut third).await;
    let told = instructions(&setup);
    let expected = "[Other person]: ¿cuánto cuesta?\n[Your answer]: Diez.\n\n\
                    [User said]: Cuesta diez.\n[User said]: Al mes.\n[User said]: Sin permanencia.";
    assert!(told.contains(expected), "{told}");
    session.close();
}

/// La segunda clave ya la preguntó por escrito y la red cae antes de que conteste.
#[tokio::test]
async fn what_was_said_after_a_question_still_goes_after_it_if_the_next_key_is_cut_too() {
    let (listener, base) = local().await;
    let heard = SharedHeard::default();
    let (session, rx) = start_with_spare(base, &heard);
    let mut first = connected(&listener, &rx).await;
    hears(&mut first, &rx, "¿cuánto cuesta?").await;
    says_and_is_known(&session, &heard, "Cuesta diez.").await;
    refuse(&mut first, SPENT).await;
    let mut second = accept(&listener).await;
    read(&mut second).await;
    say(&mut second, json!({ "setupComplete": {} })).await;
    read(&mut second).await;
    drop(second);
    let mut third = accept(&listener).await;
    let setup = read(&mut third).await;
    let told = instructions(&setup);
    assert!(told.contains("[User said]: Cuesta diez."), "{told}");
    say(&mut third, json!({ "setupComplete": {} })).await;
    read(&mut third).await;
    answers(&mut third, "Diez.").await;
    ends_turn(&mut third).await;
    placed_after(&rx, "¿cuánto cuesta?", &["Cuesta diez."]).await;
    session.close();
}

/// Con un botón pasa lo mismo, se pulse antes del corte o durante él.
#[tokio::test]
async fn what_was_said_after_a_request_goes_after_it_although_the_connection_is_cut() {
    let (listener, base) = local().await;
    let heard = SharedHeard::default();
    let (session, rx) = start_with(base, false, heard.clone(), RESPONSE_TIMEOUT);
    let mut first = connected(&listener, &rx).await;
    ask(&session, "Resumir");
    read(&mut first).await;
    says_and_is_known(&session, &heard, "Cuesta diez.").await;
    drop(first);
    let lost = |e: &Ev| matches!(e, Ev::Status(Status::Reconnecting { .. }));
    let mut second = accept(&listener).await;
    let setup = read(&mut second).await;
    let told = instructions(&setup);
    assert!(told.contains("[User said]: Cuesta diez."), "{told}");
    say(&mut second, json!({ "setupComplete": {} })).await;
    read(&mut second).await;
    answers(&mut second, "Listo.").await;
    ends_turn(&mut second).await;
    placed_after(&rx, "Resumir", &["Cuesta diez."]).await;
    drop(second);
    wait_for(&rx, lost).await;
    ask(&session, "Responder");
    says_and_is_known(&session, &heard, "Al mes.").await;
    let mut third = accept(&listener).await;
    read(&mut third).await;
    say(&mut third, json!({ "setupComplete": {} })).await;
    read(&mut third).await;
    answers(&mut third, "Hecho.").await;
    ends_turn(&mut third).await;
    placed_after(&rx, "Responder", &["Al mes."]).await;
    session.close();
}

/// Si ninguna clave llega a contestarla, lo dicho no se pierde esperando.
#[tokio::test]
async fn what_was_said_after_a_question_nobody_answers_is_not_lost() {
    let (listener, base) = local().await;
    let heard = SharedHeard::default();
    let (session, rx) = start_with_spare(base, &heard);
    let mut first = connected(&listener, &rx).await;
    hears(&mut first, &rx, "¿cuánto cuesta?").await;
    says_and_is_known(&session, &heard, "Cuesta diez.").await;
    refuse(&mut first, SPENT).await;
    let mut second = accept(&listener).await;
    read(&mut second).await;
    refuse(&mut second, SPENT).await;
    assert_eq!(said_before_the_end(&rx).await, 1);
}

/// La otra persona sigue hablando al cambiar de clave, y la nueva cierra el turno sin contestarlo.
/// Devuelve la conexión nueva, justo después.
async fn switched_and_left_mute(
    listener: &tokio::net::TcpListener,
    session: &Session,
    rx: &Receiver<Ev>,
    heard: &SharedHeard,
    realtime: bool,
) -> Server {
    let mut first = connected(listener, rx).await;
    hears(&mut first, rx, "¿cuál es tu experiencia?").await;
    says_and_is_known(session, heard, "Mucha.").await;
    refuse(&mut first, SPENT).await;
    wait_for(rx, |e| matches!(e, Ev::KeySwitched(_))).await;
    let _ = session.sender().send(Cmd::Audio(vec![1, 2, 3, 4]));
    let mut second = accept(listener).await;
    read(&mut second).await;
    say(&mut second, json!({ "setupComplete": {} })).await;
    assert!(read(&mut second).await["realtimeInput"]["audio"].is_object());
    session.set_realtime(realtime);
    say(
        &mut second,
        json!({ "serverContent": { "turnComplete": true } }),
    )
    .await;
    second
}

#[tokio::test]
async fn what_was_said_after_a_question_asked_again_in_writing_goes_after_it() {
    let (listener, base) = local().await;
    let heard = SharedHeard::default();
    let (session, rx) = start_with_spare(base, &heard);
    let mut second = switched_and_left_mute(&listener, &session, &rx, &heard, true).await;
    let asked = read(&mut second).await;
    let asked = asked["realtimeInput"]["text"].as_str().unwrap();
    assert!(asked.ends_with("¿cuál es tu experiencia?"), "{asked}");
    answers(&mut second, "Diez años.").await;
    ends_turn(&mut second).await;
    placed_after(&rx, "¿cuál es tu experiencia?", &["Mucha."]).await;
    assert_eq!(
        heard.lock().unwrap().transcript(1000),
        "¿cuál es tu experiencia?\n[User said]: Mucha."
    );
    session.close();
}

/// Con las respuestas automáticas apagadas, esa pregunta no se hace: lo dicho no la espera.
#[tokio::test]
async fn what_was_said_after_a_question_that_is_not_asked_again_does_not_wait() {
    let (listener, base) = local().await;
    let heard = SharedHeard::default();
    let (session, rx) = start_with_spare(base, &heard);
    let _second = switched_and_left_mute(&listener, &session, &rx, &heard, false).await;
    let said = wait_for(&rx, |e| matches!(e, Ev::UserSaid { .. }));
    let said = tokio::time::timeout(Duration::from_secs(3), said).await;
    assert!(matches!(said, Ok(Ev::UserSaid { text, .. }) if text == "Mucha."));
    let heard = heard.lock().unwrap();
    let left: Vec<_> = heard.unanswered().map(|(_, text)| text).collect();
    assert_eq!(left, ["¿cuál es tu experiencia?"]);
    assert!(heard.transcript(1000).ends_with("[User said]: Mucha."));
    drop(heard);
    session.close();
}
