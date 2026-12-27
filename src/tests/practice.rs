//! La práctica con la app entera: elegir con quién, la llamada, colgar y lo que queda en el historial.
use super::{session_summary::written, window::*};
use crate::audio::{Capture, Device, Speaker, Speech};
use crate::events::Cmd;
use crate::shortcuts::Action;
use crate::testing::{http_server_logged, plain, refuse, Script, Server};
use crate::ui::ICON_BACK;
use crate::{
    app::*, attachments, history, i18n::Lang, profiles, settings, status::Status, system::System,
};
use base64::Engine;
use eframe::egui::{vec2, Event, Key, Modifiers, Rect};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::UnboundedSender;

/// Lo que ha abierto la prueba en curso: el micrófono, con quien lo oye, y la voz.
#[derive(Default)]
struct Opened {
    microphones: Vec<(UnboundedSender<Cmd>, Capture)>,
    speech: Option<Speech>,
}

static OPENED: Mutex<Opened> = Mutex::new(Opened {
    microphones: Vec::new(),
    speech: None,
});

fn opened() -> std::sync::MutexGuard<'static, Opened> {
    OPENED.lock().unwrap_or_else(|e| e.into_inner())
}

struct Google {
    live: Gemini,
    asked: Arc<AtomicUsize>,
    log: Arc<Mutex<Vec<String>>>,
}

fn window(script: impl Fn(usize) -> Script + Send + 'static) -> (Window, Google) {
    let (http, asked, log) = http_server_logged(script);
    let (live, endpoint) = Gemini::new();
    let mut system = System::fake(crate::gemini::Endpoint { http, ..endpoint });
    system.microphone = |tx, system, _| {
        let capture = Capture::beside(system);
        opened().microphones.push((tx, capture.clone()));
        capture
    };
    system.speak = |speech| {
        opened().speech = Some(speech.clone());
        Speaker::mute(speech)
    };
    let mut w = Window::open_on(system, |_| *opened() = Opened::default());
    w.app.config.onboarded = true;
    w.app.creds.api_key = "k-uno".into();
    w.app.config.gemini_live_model = "modelo".into();
    w.app.test = TestState::Ok;
    w.app.vision_models = vec!["modelo-texto".into()];
    (w, Google { live, asked, log })
}

fn review() -> Script {
    let review = json!({
        "title": "Entrevista de prueba", "text": "Contestaste con calma.",
        "strengths": ["Diste una cifra"], "improvements": ["Explica cómo"],
    });
    let event =
        json!({ "candidates": [{ "content": { "parts": [{ "text": review.to_string() }] } }] });
    plain("200 OK", "text/event-stream", &format!("data: {event}\n\n"))
}

fn practising() -> (Window, Google, Server, Value) {
    let (mut w, google) = window(|_| review());
    w.app.start_practice();
    let (mut ws, _, setup) = google.live.connect();
    w.wait("la conexión", |a| a.meeting.status == Status::Connected);
    assert_eq!(
        google.live.read(&mut ws)["realtimeInput"]["text"],
        "[start]"
    );
    (w, google, ws, setup)
}

fn voice(words: &str, seconds: usize) -> Value {
    let pcm = vec![1u8; 48_000 * seconds];
    let data = base64::engine::general_purpose::STANDARD.encode(pcm);
    let part = json!({ "inlineData": { "mimeType": "audio/pcm;rate=24000", "data": data } });
    json!({ "serverContent": {
        "outputTranscription": { "text": words }, "modelTurn": { "parts": [part] } } })
}

fn heard(words: &str) -> Value {
    json!({ "serverContent": { "inputTranscription": { "text": words } } })
}

fn over() -> Value {
    json!({ "serverContent": { "generationComplete": true, "turnComplete": true } })
}

fn turns(app: &App) -> usize {
    let record = app.meeting.record.as_ref();
    record.map_or(0, |s| s.conversation_history.len())
}

/// Lo dicho en una sesión guardada: (quien practica, la IA).
fn said(s: &history::Session) -> Vec<(&str, &str)> {
    let turns = s.conversation_history.iter();
    turns
        .map(|t| (t.user_said.as_str(), t.transcription.as_str()))
        .collect()
}

fn press(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

/// Lo que un lector de pantalla encuentra en la ventana.
fn described(w: &mut Window) -> Vec<String> {
    w.ctx.enable_accesskit();
    w.frame(Vec::new());
    let out = w.frame(Vec::new());
    let tree = out.platform_output.accesskit_update.unwrap();
    let nodes = tree.nodes.iter();
    nodes
        .filter_map(|(_, node)| node.label().or(node.value()).map(str::to_string))
        .collect()
}

/// El recuadro principal se anuncia con todo eso.
fn partner_is_described(w: &mut Window, wanted: &[&str]) {
    let read = described(w);
    let of_partner =
        |text: &&String| text.contains("simulad") && text.contains("no es una persona");
    let text = read.iter().find(of_partner).unwrap();
    assert!(wanted.iter().all(|t| text.contains(t)), "{text}");
}

/// Avanza con Tab hasta el control que se anuncia así, y dice todo lo que se oyó por el camino.
fn tab_to(w: &mut Window, wanted: &str) -> Vec<String> {
    let mut read: Vec<String> = Vec::new();
    for _ in 0..40 {
        let out = w.frame(vec![press(Key::Tab)]);
        let events = out.platform_output.events.iter();
        read.extend(events.filter_map(|e| e.widget_info().label.clone()));
        if read.last().is_some_and(|name| name.contains(wanted)) {
            return read;
        }
    }
    panic!("no se llega a «{wanted}» con el teclado: {read:?}");
}

#[test]
fn the_partner_is_chosen_with_the_keyboard_and_remembered() {
    let (mut w, _google) = window(|_| review());
    assert!(!w.shows("Practicar"), "se ofrece en el paso 2");
    w.click("Siguiente");
    assert!(w.shows("Empezar"));
    w.click("Practicar");
    assert!(w.shows("Laura") && w.shows("Daniel"));
    assert!(w.shows("Entrevista · Hace de quien te entrevista."));
    assert!(w.shows("simulada por IA") && w.shows("simulado por IA"));
    let read = tab_to(&mut w, "Daniel");
    assert!(read.last().unwrap().contains("Un hombre simulado por IA"));
    w.frame(vec![press(Key::Space)]);
    assert_eq!(settings::load_prefs().practice_partner, "man");
    assert_eq!(w.app.partner().name, "Daniel");
    // Con Esc se vuelve, sin haber empezado nada.
    w.frame(vec![Event::PointerGone]);
    w.ctx.memory_mut(|m| m.stop_text_input());
    w.frame(vec![press(Key::Escape)]);
    assert!(!w.app.home.practice && w.app.live.is_none());
    assert!(opened().microphones.is_empty());
}

#[test]
fn what_is_opened_and_sent_is_read_before_the_first_practice() {
    let (mut w, google) = window(|_| review());
    w.size.y = 1_100.0;
    w.click("Siguiente");
    w.click("Practicar");
    for text in [
        "Se abre al empezar. Tu voz va a Google",
        "Tu perfil, instrucciones y adjuntos",
        "Google puede usar lo que envías",
        "Lo que dicen los dos se guarda cifrado",
        "Gasta 1 petición",
        "Audífonos",
    ] {
        assert!(w.shows(text), "falta «{text}»");
    }
    assert!(opened().microphones.is_empty(), "todavía no se abre");
    assert!(!w.shows("Empezar práctica"));
    w.click("Aceptar y empezar");
    let _ws = google.live.connect();
    assert!(settings::load_prefs().practice_notice_read);
    assert!(
        !w.app.prefs.microphone,
        "el de las reuniones sigue como estaba"
    );
    assert_eq!(opened().microphones.len(), 1);
    let ctx = w.ctx.clone();
    w.app.hang_up(&ctx);
    w.click("Practicar");
    assert!(w.shows("Se abre tu micrófono") && !w.shows("Antes de empezar"));
    assert!(w.shows("Empezar práctica"));
}

#[test]
fn the_notice_fits_in_one_line_per_point_in_the_smallest_window() {
    let (mut w, _google) = window(|_| review());
    w.size = vec2(800.0, 1_100.0);
    w.click("Siguiente");
    w.click("Practicar");
    for (lang, last) in [
        (Lang::Es, "Con altavoces puede"),
        (Lang::En, "With speakers, part"),
    ] {
        w.app.lang = lang;
        let texts = w.texts();
        let row = |start: &str| texts.iter().find(|(t, _)| t.starts_with(start)).unwrap().1;
        let title = row(lang.tr("Before you start"));
        let end = row(last);
        let card = row(lang.tr("Your name (optional)")).min.x + 506.0;
        let points: Vec<_> = texts
            .iter()
            .filter(|(_, r)| r.min.y > title.max.y && r.max.y <= end.max.y)
            .filter(|(t, r)| r.min.x > title.min.x && t.chars().count() > 1) // ni el menú ni los iconos
            .collect();
        assert_eq!(points.len(), 12, "{points:?}");
        for (text, r) in points {
            assert!(r.max.x <= card, "«{text}» no cabe: {r:?}");
        }
    }
    // Una vez leído, basta una línea.
    w.app.prefs.practice_notice_read = true;
    for lang in [Lang::Es, Lang::En] {
        w.app.lang = lang;
        let start = ["Se abre tu micrófono", "Your microphone opens"];
        let texts = w.texts();
        let short = |t: &str| start.iter().any(|s| t.starts_with(s));
        let line = texts.iter().find(|(t, _)| short(t)).unwrap().1;
        assert!(line.height() < 16.0, "{line:?}");
    }
}

#[test]
fn the_ai_is_told_the_profile_the_context_and_the_attachments() {
    let (mut w, google) = window(|_| review());
    w.app.prefs.selected_profile = "sales".into();
    w.app.prefs.custom_prompt = "Vendo planes de Nubaria".into();
    w.app.prefs.practice_partner = "man".into();
    w.app.prefs.practice_name = "Ana Pérez".into();
    w.app.attachments = vec![attachments::Attachment {
        name: "tarifas.pdf".into(),
        text: "Plan básico: diez soles".into(),
        ..Default::default()
    }];
    w.app.start_practice();
    let (_ws, _, setup) = google.live.connect();
    let setup = &setup["setup"];
    let told = setup["systemInstruction"]["parts"][0]["text"]
        .as_str()
        .unwrap();
    for text in [
        "You are Daniel, a potential customer",
        "Vendo planes de Nubaria",
        "Plan básico: diez soles",
        "IN SPANISH",
    ] {
        assert!(told.contains(text), "falta «{text}»");
    }
    assert!(!told.contains("Ana Pérez"), "el nombre no sale del equipo");
    let voice = "/generationConfig/speechConfig/voiceConfig/prebuiltVoiceConfig/voiceName";
    assert_eq!(setup.pointer(voice).unwrap(), "sadaltager");
    assert!(setup.get("tools").is_none());
    let ctx = w.ctx.clone();
    w.app.hang_up(&ctx);
    // Un perfil propio, en inglés.
    w.app.profiles = vec![profiles::CustomProfile {
        id: "1".into(),
        name: "Soporte".into(),
        instructions: "Ayúdame con clientes enfadados".into(),
    }];
    w.app.prefs.selected_profile = "custom-1".into();
    w.app.prefs.selected_language = "en-US".into();
    w.app.start_practice();
    let (_ws, _, setup) = google.live.connect();
    let told = setup["setup"]["systemInstruction"]["parts"][0]["text"].to_string();
    assert!(told.contains("clientes enfadados") && told.contains("IN ENGLISH"));
    let language = "/setup/generationConfig/speechConfig/languageCode";
    assert_eq!(setup.pointer(language).unwrap(), "en-US");
}

#[test]
fn a_whole_practice_is_heard_read_saved_and_reviewed_once() {
    let (mut w, google, mut ws, _) = practising();
    w.size = vec2(1000.0, 640.0);
    assert!(w.shows("Práctica con IA") && w.shows("Laura · IA"));
    google.live.say(&mut ws, voice("Hola, soy Laura.", 1));
    google.live.say(&mut ws, voice(" ¿Por qué este puesto?", 1));
    google.live.say(&mut ws, over());
    w.wait("que hable", |a| a.call_state() == CallState::Speaking);
    assert!(w.shows("Hablando"));
    w.wait("la primera intervención", |a| turns(a) == 1);
    w.wait("que termine", |a| a.call_state() == CallState::Listening);
    assert!(w.shows("Hola, soy Laura. ¿Por qué este puesto?"));
    assert!(w.shows("Escuchando"));
    // Lo que entra por el micrófono va a la sesión, y se lee lo que se entendió.
    opened().microphones[0]
        .0
        .send(Cmd::Audio(vec![1; 3_200]))
        .unwrap();
    let sent = google.live.read(&mut ws);
    assert_eq!(
        sent["realtimeInput"]["audio"]["mimeType"],
        "audio/pcm;rate=16000"
    );
    google.live.say(&mut ws, heard("Por el equipo."));
    w.wait("lo dicho", |a| a.call().unwrap().said == "Por el equipo.");
    assert!(w.shows("Tú: Por el equipo."));
    let read = described(&mut w);
    assert!(read.iter().any(|t| t == "Tú: Por el equipo."), "{read:?}");
    google.live.say(&mut ws, voice("¿Qué equipo?", 1));
    google.live.say(&mut ws, over());
    w.wait("la segunda", |a| turns(a) == 3);

    w.click("Colgar");
    assert!(w.app.live.is_none() && w.app.view == View::Home);
    assert!(
        opened().microphones[0].1.is_stopped(),
        "se suelta el micrófono"
    );
    let saved = w.saved_sessions();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].practice.as_deref(), Some("Laura"));
    assert_eq!(
        said(&saved[0]),
        [
            ("", "Hola, soy Laura. ¿Por qué este puesto?"),
            ("Por el equipo.", ""),
            ("", "¿Qué equipo?")
        ]
    );
    w.wait("el repaso", |a| a.summaries.is_empty());
    assert_eq!(google.asked.load(Ordering::SeqCst), 1, "una sola petición");
    let request = google.log.lock().unwrap()[0].clone();
    assert!(request.contains("strengths") && request.contains("[user said]: por el equipo."));

    w.click("Historial");
    w.wait("el historial", |a| !a.history.loading);
    assert!(w.shows("Práctica: Entrevista") && w.shows("Entrevista de prueba"));
    w.click("Entrevista de prueba");
    w.size.y = 900.0;
    for text in [
        "Qué fue bien",
        "Diste una cifra",
        "Qué mejorar",
        "Explica cómo",
    ] {
        assert!(w.shows(text), "falta «{text}»");
    }
    assert!(!w.shows("Decisiones") && !w.shows("Pantalla ("));
    w.click("Conversación (3)");
    assert!(w.shows("Laura · IA") && w.shows("Tú") && !w.shows("Reunión"));
}

#[test]
fn hanging_up_halfway_keeps_what_was_heard_and_what_was_being_said() {
    let (mut w, google, mut ws, _) = practising();
    google.live.say(&mut ws, voice("Hola, soy Laura.", 1));
    google
        .live
        .say(&mut ws, voice(" Le voy a contar algo muy largo.", 60));
    w.wait("el principio", |a| {
        a.call().unwrap().speech.untold() == "Hola, soy Laura."
    });
    let ctx = w.ctx.clone();
    w.app.hang_up(&ctx);
    assert_eq!(said(&w.saved_sessions()[0]), [("", "Hola, soy Laura.")]);
    assert!(
        w.app.summaries.is_empty(),
        "no dijo nada: no se gasta cuota"
    );

    w.app.start_practice();
    let (mut ws, ..) = google.live.connect();
    google.live.say(&mut ws, heard("Yo creo que"));
    w.wait("lo dicho", |a| !a.call().unwrap().said.is_empty());
    w.close(); // la ventana, sin colgar
    let mut saved = w.saved_sessions();
    saved.retain(|s| said(s) == [("Yo creo que", "")]);
    assert_eq!(saved.len(), 1);
}

#[test]
fn the_microphone_is_muted_and_opened_from_the_call_and_with_the_shortcut() {
    let (mut w, _google, _ws, _) = practising();
    assert_eq!(w.app.microphone_state(), MicrophoneState::Open);
    let read = tab_to(&mut w, "Silenciar");
    assert!(!read.is_empty());
    w.frame(vec![press(Key::Space)]);
    assert!(
        opened().microphones[0].1.is_stopped(),
        "se suelta de verdad"
    );
    assert!(w.shows("Silenciado") && w.shows("Activar micro"));
    let ctx = w.ctx.clone();
    let shortcut = crate::events::Ev::Shortcut(Action::ToggleMicrophone);
    w.app.handle_event(&ctx, shortcut);
    assert_eq!(w.app.microphone_state(), MicrophoneState::Open);
    assert_eq!(opened().microphones.len(), 2);
    for (device, shown) in [
        (Device::Missing, "Sin micro"),
        (Device::Denied, "Micro bloqueado"),
    ] {
        opened().microphones[1].1.report(device);
        assert!(w.shows(shown));
    }
    // Todo lo de la barra se alcanza con el teclado, y colgar es lo último antes de la ventana.
    tab_to(&mut w, "Subtítulos");
    w.frame(vec![press(Key::Space)]);
    assert!(!settings::load_prefs().practice_captions);
    tab_to(&mut w, "Colgar");
    w.frame(vec![press(Key::Enter)]);
    assert!(w.app.live.is_none());
}

#[test]
fn a_practice_that_cannot_go_on_says_why_and_is_kept() {
    let (mut w, google, mut ws, _) = practising();
    google.live.say(&mut ws, voice("Hola.", 1));
    google.live.say(&mut ws, over());
    w.wait("la primera", |a| turns(a) == 1);
    google
        .live
        .rt
        .block_on(refuse(&mut ws, "You exceeded your current quota"));
    w.wait(
        "el final",
        |a| matches!(a.call_state(), CallState::Ended(why) if why.contains("quota")),
    );
    w.wait("el micrófono suelto", |_| {
        opened().microphones[0].1.is_stopped()
    });
    assert!(w.shows("La práctica se detuvo") && w.shows("Se agotó la cuota"));
    partner_is_described(&mut w, &["La práctica se detuvo", "Se agotó la cuota"]);
    assert!(w.shows("Práctica con IA"), "se sigue viendo qué era");
    w.click("Colgar");
    assert_eq!(said(&w.saved_sessions()[0]), [("", "Hola.")]);

    // Sin conexión desde el principio.
    w.app.start_practice();
    google.live.refuse_next("API key not valid");
    w.wait("el error", |a| {
        matches!(a.call_state(), CallState::Ended(_))
    });
    assert!(w.shows("Revísala en Conexión"));
}

#[test]
fn a_dropped_call_comes_back_and_goes_on() {
    let (mut w, google, ws, _) = practising();
    drop(ws);
    w.wait("el corte", |a| a.call_state() == CallState::Reconnecting);
    assert!(w.shows("Reconectando...") && w.shows("Se cortó la llamada"));
    partner_is_described(&mut w, &["Reconectando...", "Se cortó la llamada"]);
    let _ws = google.live.connect();
    w.wait("la vuelta", |a| a.call_state() == CallState::Listening);
    assert!(!w.shows("Se cortó la llamada"));
    partner_is_described(&mut w, &["Escuchando."]);
}

#[test]
fn a_call_dropped_while_the_ai_speaks_keeps_only_what_was_heard_and_once() {
    let (mut w, google, mut ws, _) = practising();
    google.live.say(&mut ws, voice("Hola, soy Laura.", 1));
    google.live.say(&mut ws, voice(" Esto no se oye.", 60));
    w.wait("el principio", |a| {
        a.call().unwrap().speech.heard() == "Hola, soy Laura."
    });
    drop(ws);
    w.wait("el corte", |a| a.call_state() == CallState::Reconnecting);
    assert!(w.shows("Se cortó la llamada"));
    let (mut ws, _, setup) = google.live.connect();
    let told = setup["setup"]["systemInstruction"]["parts"][0]["text"].to_string();
    assert!(told.contains("Hola, soy Laura.") && !told.contains("Esto no se oye"));
    google.live.say(&mut ws, voice("Se cortó.", 1));
    // Los subtítulos no pegan la frase cortada a la nueva.
    w.wait("la vuelta", |a| {
        a.call().unwrap().speech.heard() == "Se cortó."
    });
    google.live.say(&mut ws, over());
    w.wait("la segunda", |a| turns(a) == 2);
    drop(ws);
    w.wait("otro corte", |a| a.call_state() == CallState::Reconnecting);
    w.click("Colgar");
    assert_eq!(
        said(&w.saved_sessions()[0]),
        [("", "Hola, soy Laura."), ("", "Se cortó.")]
    );
}

#[test]
fn what_the_person_said_before_a_cut_is_kept_even_if_nobody_answered_it() {
    let (mut w, google, mut ws, _) = practising();
    google.live.say(&mut ws, voice("¿Qué logró?", 1));
    google.live.say(&mut ws, over());
    google
        .live
        .say(&mut ws, heard("Reduje los errores un veinte por ciento."));
    w.wait("lo dicho", |a| !a.call().unwrap().said.is_empty());
    drop(ws);
    let (mut ws, _, setup) = google.live.connect();
    let told = setup["setup"]["systemInstruction"]["parts"][0]["text"].to_string();
    assert!(told.contains("[User]: Reduje los errores"), "{told}");
    google.live.say(&mut ws, voice("Se cortó. ¿Qué logró?", 1));
    google.live.say(&mut ws, over());
    google.live.say(&mut ws, heard("Como le decía, mejoró."));
    google.live.say(&mut ws, voice("Bien.", 1));
    google.live.say(&mut ws, over());
    w.wait("todo", |a| turns(a) == 5);
    w.click("Colgar");
    assert_eq!(
        said(&w.saved_sessions()[0]),
        [
            ("", "¿Qué logró?"),
            ("Reduje los errores un veinte por ciento.", ""),
            ("", "Se cortó. ¿Qué logró?"),
            ("Como le decía, mejoró.", ""),
            ("", "Bien.")
        ]
    );
}

#[test]
fn a_short_answer_is_kept_when_the_key_changes_and_a_long_one_is_answered_once() {
    for (answer, asked_again) in [("Sí.", false), ("Me gusta enseñar.", true)] {
        let (mut w, google) = window(|_| review());
        w.app.creds.extra = vec![settings::ExtraKey {
            name: "Trabajo".into(),
            api_key: "k-dos".into(),
            ..Default::default()
        }];
        w.app.start_practice();
        let (mut ws, ..) = google.live.connect();
        google.live.say(&mut ws, voice("¿Le gusta?", 1));
        google.live.say(&mut ws, over());
        google.live.say(&mut ws, heard(answer));
        w.wait("lo dicho", |a| !a.call().unwrap().said.is_empty());
        google
            .live
            .rt
            .block_on(refuse(&mut ws, "You exceeded your current quota"));
        w.wait("el cambio", |a| a.call_state() == CallState::Reconnecting);
        assert!(w.shows("Reconectando..."));
        let (mut ws, ..) = google.live.connect();
        w.wait("la vuelta", |a| a.call_state() == CallState::Listening);
        let sent = google.live.read(&mut ws)["realtimeInput"]["text"].clone();
        assert_eq!(sent, if asked_again { answer } else { "[back]" });
        google.live.say(&mut ws, voice("¿Por qué?", 1));
        google.live.say(&mut ws, over());
        w.wait("la respuesta", |a| turns(a) == 3);
        w.click("Colgar");
        assert_eq!(
            said(&w.saved_sessions()[0]),
            [("", "¿Le gusta?"), (answer, ""), ("", "¿Por qué?")]
        );
    }
}

#[test]
fn what_was_said_is_kept_once_whatever_part_of_it_was_already_answered() {
    use crate::events::Ev;
    // Lo dicho hasta ahora, lo que se contestó de ello y lo que queda por anotar al colgar.
    for (told, answered, left) in [
        ("Sí. Me gusta.", None, Some("Sí. Me gusta.")), // lo primero, preguntado por escrito
        ("Sí. Me gusta.", Some("Sí. Me gusta."), None),
        ("Sí. Sí.", Some("Sí."), Some("Sí.")),
    ] {
        let (mut w, _google, _ws, _) = practising();
        let ctx = w.ctx.clone();
        w.app.handle_event(&ctx, Ev::Heard(told.into()));
        if let Some(said) = answered {
            let (said, reply) = (said.into(), "Bien.".into());
            w.app.handle_event(&ctx, Ev::Exchange { said, reply });
        }
        w.click("Colgar");
        let answered = answered.map(|said| [(said, ""), ("", "Bien.")]);
        let mut kept: Vec<_> = answered.into_iter().flatten().collect();
        kept.extend(left.map(|said| (said, "")));
        assert_eq!(said(&w.saved_sessions()[0]), kept);
    }
}

#[test]
fn hanging_up_while_speaking_over_the_answer_keeps_what_it_answered() {
    let (mut w, google, mut ws, _) = practising();
    google.live.say(&mut ws, heard("Trabajo aquí."));
    google.live.say(&mut ws, voice("Muy bien.", 1));
    google.live.say(&mut ws, heard("Perdone,"));
    w.wait("lo dicho", |a| a.call().unwrap().said.ends_with("Perdone,"));
    w.wait("la respuesta", |a| {
        a.call().unwrap().speech.heard() == "Muy bien."
    });
    w.click("Colgar");
    assert_eq!(
        said(&w.saved_sessions()[0]),
        [("Trabajo aquí. Perdone,", ""), ("", "Muy bien.")]
    );
}

/// Lo que se ve y el micrófono dicen lo mismo: abierto si la llamada vuelve, suelto si se detuvo.
#[test]
fn an_error_from_the_service_never_leaves_the_microphone_open_in_a_stopped_practice() {
    let error = |why: &str| json!({ "error": { "message": why } });
    let (mut w, google, mut ws, _) = practising();
    google.live.say(&mut ws, error("Internal error"));
    w.wait("el corte", |a| a.call_state() == CallState::Reconnecting);
    assert!(!opened().microphones[0].1.is_stopped());
    let (mut ws, ..) = google.live.connect();
    w.wait("la vuelta", |a| a.call_state() == CallState::Listening);
    google
        .live
        .say(&mut ws, error("You exceeded your current quota"));
    w.wait("el final", |a| {
        matches!(a.call_state(), CallState::Ended(_))
    });
    w.wait("el micrófono suelto", |_| {
        opened().microphones[0].1.is_stopped()
    });
    assert!(w.shows("Se agotó la cuota"));
}

#[test]
fn a_practice_does_not_use_the_screen_nor_the_buttons_of_a_meeting() {
    let (mut w, _google, _ws, _) = practising();
    let ctx = w.ctx.clone();
    for action in [Action::NextStep, Action::NextResponse, Action::ScrollUp] {
        assert!(!action.in_practice());
        w.app
            .handle_event(&ctx, crate::events::Ev::Shortcut(action));
    }
    assert!(!w.app.meeting.analyzing() && w.app.meeting.answers.is_empty());
    assert!(!Action::ToggleClickThrough.in_practice());
    assert!(Action::EmergencyErase.in_practice() && Action::ToggleMicrophone.in_practice());
    assert!(!w.shows("Resumir") && !w.shows("Comenzar") && !w.shows(ICON_BACK));
}

#[test]
fn erasing_everything_erases_the_practices_and_their_settings() {
    let (mut w, _google, _ws, _) = practising();
    w.app.prefs.practice_name = "Ana".into();
    w.app.save_prefs();
    let ctx = w.ctx.clone();
    w.app.erase_all(&ctx);
    assert!(w.app.live.is_none() && w.app.view == View::Home);
    assert!(opened().microphones[0].1.is_stopped());
    assert!(w.saved_sessions().is_empty());
    let prefs = settings::load_prefs();
    assert!(prefs.practice_name.is_empty() && !prefs.practice_notice_read);
}

/// Cada control entero dentro de la ventana y sin taparse, de la mínima a una pantalla grande.
#[test]
fn the_call_fits_in_any_window_in_both_languages() {
    let (mut w, google, mut ws, _) = practising();
    let long =
        "Cuénteme con calma cómo organizó al equipo, qué decidió primero y qué haría distinto. ";
    google.live.say(&mut ws, voice(&long.repeat(6), 60));
    w.wait("que hable", |a| {
        !a.call().unwrap().speech.heard().is_empty()
    });
    w.app.prefs.practice_name = "Ana Pérez".into();
    for lang in [Lang::Es, Lang::En] {
        w.app.lang = lang;
        for size in [MIN_SIZE, vec2(1000.0, 640.0), vec2(1920.0, 1080.0)] {
            w.size = size;
            let texts = w.texts();
            let find = |text: &str| -> Rect {
                let found = texts.iter().find(|(t, _)| t.contains(text));
                let (_, rect) =
                    found.unwrap_or_else(|| panic!("falta {text}: {:?}", names(&texts)));
                assert!(
                    rect.min.x >= 0.0 && rect.max.x <= size.x && rect.max.y <= size.y,
                    "{text} se sale: {rect:?} de {size:?}"
                );
                *rect
            };
            let shown = [
                lang.tr("Practice with AI"),
                "Laura ·",
                "AP",
                lang.tr("Mute"),
                lang.tr("Captions"),
                lang.tr("Hang up"),
                "haría distinto",
            ]
            .map(find);
            for (i, a) in shown.iter().enumerate() {
                for b in &shown[i + 1..] {
                    assert!(!a.intersects(*b), "{a:?} tapa {b:?} en {size:?}");
                }
            }
        }
    }
}

#[test]
fn a_real_session_and_its_summary_stay_as_they_were() {
    let (mut w, google) = window(|_| written("Precio"));
    w.app.start_session();
    let (mut ws, _, setup) = google.live.connect();
    assert!(setup["setup"]["generationConfig"]["speechConfig"]
        .get("voiceConfig")
        .is_none());
    assert!(opened().microphones.is_empty() && opened().speech.is_none());
    w.wait("la conexión", |a| a.meeting.status == Status::Connected);
    google.live.answer(&mut ws, "¿Cuánto cuesta?", "Diez.");
    w.wait("la respuesta", |a| turns(a) == 1);
    w.app.end_session();
    w.wait("el resumen", |a| a.summaries.is_empty());
    let request = google.log.lock().unwrap()[0].clone();
    assert!(request.contains("followup") && !request.contains("strengths"));
    let saved = &w.saved_sessions()[0];
    assert!(saved.practice.is_none() && saved.summary.is_some());
    w.click("Historial");
    w.wait("el historial", |a| !a.history.loading);
    assert!(!w.shows("Práctica"));
}
