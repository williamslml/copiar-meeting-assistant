//! Una práctica: la IA habla con voz, oye el micrófono y se la puede cortar.
use super::*;
use crate::audio::{Speaker, Speech};
use crate::heard::{BACK, SILENCE, START, UNHEARD};
use base64::Engine;

/// Un segundo de voz de Gemini.
const SECOND: usize = 48_000;

struct Rehearsal {
    session: Session,
    rx: Receiver<Ev>,
    speech: Speech,
    /// Hace avanzar la voz, sin sonar.
    _speaker: Speaker,
}

fn rehearse(base: String, wait: Duration, spares: Vec<Spare>) -> Rehearsal {
    let speech = Speech::default();
    let voice = Voice {
        name: "erinome",
        speech: speech.clone(),
        wait,
    };
    let params = SessionParams {
        voice: Some(voice),
        other_side: Some("User"),
        spares,
        ..SessionParams::sample(base)
    };
    let (session, rx) = start_params(params, SharedHeard::default());
    ask(&session, START);
    Rehearsal {
        session,
        rx,
        _speaker: Speaker::mute(speech.clone()),
        speech,
    }
}

const PATIENT: Duration = Duration::from_secs(60);

fn content(value: Value) -> Value {
    json!({ "serverContent": value })
}

fn voice(words: &str, seconds: f32) -> Value {
    let pcm = vec![1u8; (SECOND as f32 * seconds) as usize / 2 * 2];
    let data = base64::engine::general_purpose::STANDARD.encode(pcm);
    let part = json!({ "inlineData": { "mimeType": "audio/pcm;rate=24000", "data": data } });
    content(json!({ "outputTranscription": { "text": words }, "modelTurn": { "parts": [part] } }))
}

fn person(words: &str) -> Value {
    content(json!({ "inputTranscription": { "text": words } }))
}

fn over() -> Value {
    content(json!({ "generationComplete": true, "turnComplete": true }))
}

async fn exchange(rx: &Receiver<Ev>) -> (String, String) {
    match wait_for(rx, |e| matches!(e, Ev::Exchange { .. })).await {
        Ev::Exchange { said, reply } => (said, reply),
        _ => unreachable!(),
    }
}

fn pair(said: &str, reply: &str) -> (String, String) {
    (said.into(), reply.into())
}

async fn started(listener: &tokio::net::TcpListener, r: &Rehearsal) -> Server {
    let mut ws = connected(listener, &r.rx).await;
    assert_eq!(read(&mut ws).await["realtimeInput"]["text"], START);
    ws
}

#[tokio::test]
async fn the_ai_starts_speaks_with_its_voice_and_hears_the_microphone() {
    let (listener, base) = local().await;
    let r = rehearse(base, PATIENT, Vec::new());
    let mut ws = accept(&listener).await;
    let setup = &read(&mut ws).await["setup"];
    let speech = &setup["generationConfig"]["speechConfig"];
    assert_eq!(
        speech["voiceConfig"]["prebuiltVoiceConfig"]["voiceName"],
        "erinome"
    );
    assert_eq!(speech["languageCode"], "es-US");
    assert!(setup["proactivity"].is_null(), "contesta siempre");
    say(&mut ws, json!({ "setupComplete": {} })).await;
    assert_eq!(read(&mut ws).await["realtimeInput"]["text"], START);
    say(&mut ws, voice("Hola, soy Laura.", 0.5)).await;
    say(&mut ws, over()).await;
    assert_eq!(exchange(&r.rx).await, pair("", "Hola, soy Laura."));
    assert!(r.speech.remaining() > Duration::ZERO, "suena");

    let _ = r.session.sender().send(Cmd::Audio(vec![1, 2]));
    // Antes, un momento de silencio: pegado al principio, un «sí» suelto no se oye.
    let quiet = read(&mut ws).await["realtimeInput"]["audio"]["data"].to_string();
    assert!(quiet.len() > 16_000 && quiet.trim_matches('"').starts_with("AAAA"));
    let sent = read(&mut ws).await;
    assert_eq!(sent["realtimeInput"]["audio"]["data"], "AQI=");
    let kind = &sent["realtimeInput"]["audio"]["mimeType"];
    assert_eq!(kind, "audio/pcm;rate=16000");
    // Un «sí» suelto también se contesta.
    say(&mut ws, person("Sí.")).await;
    say(&mut ws, voice("¿Por qué?", 0.2)).await;
    say(&mut ws, over()).await;
    assert_eq!(exchange(&r.rx).await, pair("Sí.", "¿Por qué?"));
    r.session.close();
}

#[tokio::test]
async fn speaking_over_the_ai_silences_it_and_keeps_only_what_was_heard() {
    let (listener, base) = local().await;
    let r = rehearse(base, PATIENT, Vec::new());
    let mut ws = started(&listener, &r).await;
    say(&mut ws, voice("Hola. ", 0.6)).await;
    say(&mut ws, voice("Le voy a contar todo.", 20.0)).await;
    say(&mut ws, content(json!({ "generationComplete": true }))).await;
    for _ in 0..200 {
        if r.speech.heard() == "Hola." {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    say(&mut ws, person("Perdone, ")).await;
    say(&mut ws, content(json!({ "interrupted": true }))).await;
    assert_eq!(exchange(&r.rx).await, pair("", "Hola."));
    assert!(r.speech.remaining() < Duration::from_millis(100), "calla");
    say(&mut ws, content(json!({ "turnComplete": true }))).await;
    say(&mut ws, person("una duda.")).await;
    say(&mut ws, voice("Dígame.", 0.2)).await;
    say(&mut ws, over()).await;
    assert_eq!(exchange(&r.rx).await, pair("Perdone, una duda.", "Dígame."));
    r.session.close();
}

#[tokio::test]
async fn a_silent_person_is_asked_a_few_times_and_then_waited_for() {
    let (listener, base) = local().await;
    let r = rehearse(base, Duration::from_millis(300), Vec::new());
    let mut ws = started(&listener, &r).await;
    say(&mut ws, voice("Hola.", 0.1)).await;
    say(&mut ws, over()).await;
    for _ in 0..3 {
        assert_eq!(read(&mut ws).await["realtimeInput"]["text"], SILENCE);
        say(&mut ws, voice("¿Sigue ahí?", 0.1)).await;
        say(&mut ws, over()).await;
    }
    // Ya no insiste: solo mantiene la conexión.
    for _ in 0..3 {
        let sent = read(&mut ws).await;
        assert_eq!(sent["realtimeInput"]["audioStreamEnd"], true, "{sent}");
    }
    // Vuelve a hablar: la cuenta empieza de nuevo.
    say(&mut ws, person("Perdón, ya estoy.")).await;
    say(&mut ws, voice("Bien.", 0.1)).await;
    say(&mut ws, over()).await;
    loop {
        let sent = read(&mut ws).await;
        if sent["realtimeInput"]["text"] == SILENCE {
            break;
        }
    }
    r.session.close();
}

#[tokio::test]
async fn what_the_model_left_unanswered_is_asked_in_writing() {
    let (listener, base) = local().await;
    let r = rehearse(base, Duration::from_millis(300), Vec::new());
    let mut ws = started(&listener, &r).await;
    say(&mut ws, voice("Hola.", 0.1)).await;
    say(&mut ws, over()).await;
    say(&mut ws, person("Sí.")).await;
    say(&mut ws, content(json!({ "turnComplete": true }))).await; // calla
    assert_eq!(read(&mut ws).await["realtimeInput"]["text"], "Sí.");
    say(&mut ws, voice("¿Por qué?", 0.1)).await;
    say(&mut ws, over()).await;
    assert_eq!(exchange(&r.rx).await, pair("", "Hola."));
    assert_eq!(exchange(&r.rx).await, pair("Sí.", "¿Por qué?"));
    r.session.close();
}

#[tokio::test]
async fn what_the_model_did_not_hear_is_asked_again_soon() {
    let (listener, base) = local().await;
    let r = rehearse(base, Duration::from_millis(900), Vec::new());
    let mut ws = started(&listener, &r).await;
    say(&mut ws, voice("Hola.", 0.1)).await;
    say(&mut ws, over()).await;
    exchange(&r.rx).await;
    let speaks = || {
        let _ = r.session.sender().send(Cmd::Audio(vec![1, 2]));
        let _ = r.session.sender().send(Cmd::AudioEnd);
    };
    speaks();
    let spoke = std::time::Instant::now();
    for _ in 0..3 {
        read(&mut ws).await; // silencio, voz y final
    }
    assert_eq!(read(&mut ws).await["realtimeInput"]["text"], UNHEARD);
    assert!(
        spoke.elapsed() < Duration::from_millis(800),
        "no espera tanto como a quien calla"
    );
    say(&mut ws, voice("¿Cómo dice?", 0.1)).await;
    say(&mut ws, over()).await;
    exchange(&r.rx).await;
    // Si se le entendió y la respuesta tarda, no se le interrumpe con eso.
    speaks();
    for _ in 0..3 {
        read(&mut ws).await;
    }
    say(&mut ws, person("Que sí.")).await;
    let next = tokio::time::timeout(Duration::from_millis(700), read(&mut ws)).await;
    assert!(next.is_err(), "{next:?}");
    r.session.close();
}

/// La respuesta tarda, pero Gemini avisó de que oía una voz. Pedirle entonces que la persona lo repita
/// cortaba la respuesta en cuanto empezaba a sonar.
#[tokio::test]
async fn a_slow_answer_to_a_voice_it_noticed_is_not_interrupted() {
    let noticed = || json!({ "voiceActivity": { "type": "ACTIVITY_START" }, "serverContent": {} });
    for late in [false, true] {
        let (listener, base) = local().await;
        let r = rehearse(base, Duration::from_millis(1_200), Vec::new());
        let mut ws = started(&listener, &r).await;
        say(&mut ws, voice("Hola.", 0.1)).await;
        say(&mut ws, over()).await;
        exchange(&r.rx).await;
        let _ = r.session.sender().send(Cmd::Audio(vec![1, 2]));
        read(&mut ws).await; // silencio
        read(&mut ws).await; // voz
        if !late {
            say(&mut ws, noticed()).await;
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let _ = r.session.sender().send(Cmd::AudioEnd);
        read(&mut ws).await; // final
        if late {
            say(&mut ws, noticed()).await;
        }
        let next = tokio::time::timeout(Duration::from_millis(600), read(&mut ws)).await;
        assert!(next.is_err(), "{late}: {next:?}");
        // Y si al final no contesta, se le pide.
        assert_eq!(read(&mut ws).await["realtimeInput"]["text"], UNHEARD);
        r.session.close();
    }
}

#[tokio::test]
async fn after_a_cut_or_a_change_of_key_it_remembers_and_repeats_the_question() {
    let (listener, base) = local().await;
    let r = rehearse(base, PATIENT, vec![spare("Trabajo", "k-dos")]);
    let mut first = started(&listener, &r).await;
    say(&mut first, voice("¿Por qué este puesto?", 0.1)).await;
    say(&mut first, over()).await;
    exchange(&r.rx).await;
    drop(first); // se cae la red
    for spent in [true, false] {
        let mut ws = accept(&listener).await;
        let setup = read(&mut ws).await;
        let told = setup["setup"]["systemInstruction"]["parts"][0]["text"].to_string();
        assert!(
            told.contains("[Your answer]: ¿Por qué este puesto?"),
            "{told}"
        );
        let voice_name = "/setup/generationConfig/speechConfig/voiceConfig";
        assert!(setup.pointer(voice_name).is_some(), "la misma voz");
        say(&mut ws, json!({ "setupComplete": {} })).await;
        assert_eq!(read(&mut ws).await["realtimeInput"]["text"], BACK);
        if spent {
            refuse(&mut ws, SPENT).await;
            wait_for(&r.rx, |e| matches!(e, Ev::KeySwitched(_))).await;
        } else {
            say(&mut ws, voice("Se cortó. ¿Por qué?", 0.1)).await;
            say(&mut ws, over()).await;
            exchange(&r.rx).await;
        }
    }
    r.session.close();
}

/// Una práctica cuya conexión se puede renovar desde el primer momento.
fn renewable(base: String, wait: Duration) -> (Session, Receiver<Ev>) {
    renewable_with(base, wait, Vec::new())
}

fn renewable_with(base: String, wait: Duration, spares: Vec<Spare>) -> (Session, Receiver<Ev>) {
    let params = SessionParams {
        voice: Some(Voice {
            name: "erinome",
            speech: Speech::default(),
            wait,
        }),
        min_rotate: Duration::ZERO,
        spares,
        ..SessionParams::sample(base)
    };
    start_params(params, SharedHeard::default())
}

fn closing_soon() -> Value {
    json!({ "goAway": { "timeLeft": "50s" } })
}

#[tokio::test]
async fn a_connection_renewed_between_turns_goes_unnoticed_and_loses_nothing() {
    let (listener, base) = local().await;
    let (session, rx) = renewable(base, PATIENT);
    let mut first = connected(&listener, &rx).await;
    say(&mut first, closing_soon()).await;
    let mut second = accept(&listener).await;
    read(&mut second).await;
    let _ = session.sender().send(Cmd::Audio(vec![1, 2])); // ya contesta, aún sin conexión
    tokio::time::sleep(Duration::from_millis(100)).await;
    say(&mut second, json!({ "setupComplete": {} })).await;
    // También aquí va antes un momento de silencio.
    let quiet = read(&mut second).await["realtimeInput"]["audio"]["data"].to_string();
    assert!(quiet.len() > 16_000, "{quiet}");
    let sent = read(&mut second).await;
    assert_eq!(sent["realtimeInput"]["audio"]["data"], "AQI=");
    session.close();
}

/// El estado que se ve mientras se abre la conexión con otra clave, si lo hay.
async fn status_until_the_switch(rx: &Receiver<Ev>, listener: &tokio::net::TcpListener) -> bool {
    let _next = accept(listener).await;
    let shown = |e: Ev| matches!(e, Ev::Status(Status::Reconnecting { .. }));
    rx.try_iter().any(shown)
}

#[tokio::test]
async fn a_renewal_refused_for_quota_is_seen_but_a_first_call_is_not_a_reconnection() {
    let spares = || vec![spare("Trabajo", "k-dos"), spare("Casa", "k-tres")];
    let (listener, base) = local().await;
    let (session, rx) = renewable_with(base, PATIENT, spares());
    let mut first = connected(&listener, &rx).await;
    say(&mut first, closing_soon()).await;
    refuse(&mut accept(&listener).await, SPENT).await;
    assert!(status_until_the_switch(&rx, &listener).await);
    session.close();
    // Ninguna clave ha conectado todavía: sigue llamando.
    let (listener, base) = local().await;
    let (session, rx) = renewable_with(base, PATIENT, spares());
    for _ in 0..2 {
        refuse(&mut accept(&listener).await, SPENT).await;
    }
    assert!(!status_until_the_switch(&rx, &listener).await);
    session.close();
}

#[tokio::test]
async fn a_connection_is_not_renewed_until_what_the_person_says_is_answered() {
    for understood in [true, false] {
        let (listener, base) = local().await;
        let (session, rx) = renewable(base, Duration::from_millis(900));
        let mut first = connected(&listener, &rx).await;
        let _ = session.sender().send(Cmd::Audio(vec![1, 2]));
        read(&mut first).await; // silencio
        read(&mut first).await; // voz
        say(&mut first, closing_soon()).await; // aún no la ha transcrito
        tokio::time::sleep(Duration::from_millis(100)).await;
        let _ = session.sender().send(Cmd::Audio(vec![3, 4]));
        let _ = session.sender().send(Cmd::AudioEnd);
        let sent = read(&mut first).await;
        assert_eq!(sent["realtimeInput"]["audio"]["data"], "AwQ=");
        read(&mut first).await; // final
        if understood {
            say(&mut first, person("Que sí.")).await;
        } else {
            assert_eq!(read(&mut first).await["realtimeInput"]["text"], UNHEARD);
        }
        say(&mut first, voice("Bien.", 0.1)).await;
        say(&mut first, over()).await;
        let said = if understood { "Que sí." } else { "" };
        assert_eq!(exchange(&rx).await, pair(said, "Bien."));
        let renewed = tokio::time::timeout(Duration::from_secs(3), accept(&listener));
        assert!(renewed.await.is_ok(), "y entonces se renueva");
        session.close();
    }
}

#[tokio::test]
async fn a_renewal_left_for_later_happens_without_waiting_for_another_message() {
    let (listener, base) = local().await;
    let (session, rx) = renewable(base, Duration::from_millis(300));
    let mut first = connected(&listener, &rx).await;
    for _ in 0..3 {
        assert_eq!(read(&mut first).await["realtimeInput"]["text"], SILENCE);
        say(&mut first, voice("¿Sigue ahí?", 0.1)).await;
        say(&mut first, over()).await;
    }
    let _ = session.sender().send(Cmd::Audio(vec![1, 2])); // un ruido
    while read(&mut first).await["realtimeInput"]["audio"]["data"] != "AQI=" {}
    say(&mut first, closing_soon()).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    let _ = session.sender().send(Cmd::AudioEnd);
    // Ya no insiste, así que el servidor no contesta nada más.
    let renewed = tokio::time::timeout(Duration::from_secs(8), accept(&listener));
    assert!(renewed.await.is_ok());
    session.close();
}

#[tokio::test]
async fn what_was_asked_in_writing_and_not_answered_is_kept_after_a_cut() {
    let (listener, base) = local().await;
    let r = rehearse(base, Duration::from_millis(300), Vec::new());
    let mut ws = started(&listener, &r).await;
    say(&mut ws, voice("Hola.", 0.1)).await;
    say(&mut ws, over()).await;
    say(&mut ws, person("Sí.")).await;
    say(&mut ws, content(json!({ "turnComplete": true }))).await; // calla
    assert_eq!(read(&mut ws).await["realtimeInput"]["text"], "Sí.");
    assert_eq!(exchange(&r.rx).await, pair("", "Hola."));
    say(&mut ws, person("Me gusta.")).await;
    // Lo que se guardaría al colgar ahora.
    let whole = |e: &Ev| matches!(e, Ev::Heard(t) if t == "Sí. Me gusta.");
    wait_for(&r.rx, whole).await;
    drop(ws);
    assert_eq!(exchange(&r.rx).await, pair("Sí. Me gusta.", ""));
    r.session.close();
}

/// La IA calló ante lo que dijo la persona y se le acaba de preguntar por escrito.
async fn asked_in_writing(
    listener: &tokio::net::TcpListener,
    base: String,
    said: &str,
    spares: Vec<Spare>,
) -> (Rehearsal, Server) {
    let r = rehearse(base, Duration::from_millis(300), spares);
    let mut ws = started(listener, &r).await;
    say(&mut ws, voice("Hola.", 0.1)).await;
    say(&mut ws, over()).await;
    assert_eq!(exchange(&r.rx).await, pair("", "Hola."));
    say(&mut ws, person(said)).await;
    say(&mut ws, content(json!({ "turnComplete": true }))).await;
    assert_eq!(read(&mut ws).await["realtimeInput"]["text"], said);
    (r, ws)
}

#[tokio::test]
async fn an_answer_cut_before_it_was_heard_does_not_lose_what_was_asked_in_writing() {
    for spoken_over in [false, true] {
        let (listener, base) = local().await;
        let (r, mut ws) = asked_in_writing(&listener, base, "Sí.", Vec::new()).await;
        say(&mut ws, voice("¿Por", 0.1)).await; // no llena el colchón: aún no suena
        if spoken_over {
            say(&mut ws, content(json!({ "interrupted": true }))).await;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        drop(ws);
        assert_eq!(exchange(&r.rx).await, pair("Sí.", ""));
        let told = read(&mut accept(&listener).await).await.to_string();
        assert!(told.contains("[User]: Sí."), "{told}");
        r.session.close();
    }
    // Con otra clave, una frase entera se vuelve a preguntar.
    let (listener, base) = local().await;
    let spares = vec![spare("Trabajo", "k-dos")];
    let (r, mut ws) = asked_in_writing(&listener, base, "Me gusta enseñar.", spares).await;
    r.session.set_realtime(true); // como en la app
    say(&mut ws, voice("¿Por", 0.1)).await;
    refuse(&mut ws, SPENT).await;
    let mut ws = accept(&listener).await;
    read(&mut ws).await;
    say(&mut ws, json!({ "setupComplete": {} })).await;
    let sent = read(&mut ws).await;
    assert_eq!(sent["realtimeInput"]["text"], "Me gusta enseñar.");
    r.session.close();
}

#[tokio::test]
async fn what_was_asked_in_writing_is_asked_again_with_what_the_person_adds() {
    let interrupted = || content(json!({ "interrupted": true, "turnComplete": true }));
    let silent = || content(json!({ "turnComplete": true }));
    for (then, again) in [
        (vec![person("Me gusta.")], "Sí. Me gusta."),
        (vec![voice("¿Por", 0.1), interrupted()], "Sí."),
        // Y ante lo que la interrumpió, calla.
        (vec![voice("¿Por", 0.1), interrupted(), silent()], "Sí."),
    ] {
        let (listener, base) = local().await;
        let (r, mut ws) = asked_in_writing(&listener, base, "Sí.", Vec::new()).await;
        for message in then {
            say(&mut ws, message).await;
        }
        assert_eq!(read(&mut ws).await["realtimeInput"]["text"], again);
        say(&mut ws, voice("¿Por qué?", 0.1)).await;
        say(&mut ws, over()).await;
        assert_eq!(exchange(&r.rx).await, pair(again, "¿Por qué?"));
        r.session.close();
    }
}

#[tokio::test]
async fn what_the_model_ignores_twice_is_kept() {
    let (listener, base) = local().await;
    let (r, mut ws) = asked_in_writing(&listener, base, "Sí.", Vec::new()).await;
    say(&mut ws, content(json!({ "turnComplete": true }))).await;
    assert_eq!(exchange(&r.rx).await, pair("Sí.", ""));
    r.session.close();
}
