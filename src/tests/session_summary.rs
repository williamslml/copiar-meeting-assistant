//! El resumen al terminar una sesión, con la app entera y un Gemini local.
use super::window::*;
use crate::events::{Ev, SessionEnd};
use crate::shortcuts::Action;
use crate::testing::{http_server_logged, plain, refuse, Script, Server};
use crate::ui::{ICON_COPY, ICON_DELETE};
use crate::{app::*, gemini::Endpoint, history, i18n::Lang, settings, status::Status};
use eframe::egui::{Event, Key, Modifiers, OutputCommand};
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Lo que contesta Gemini cuando todo va bien.
pub(super) fn written(title: &str) -> Script {
    let summary = json!({
        "title": title, "text": "Hablaron del precio.", "decisions": ["Contratar el plan Básico"],
        "tasks": ["Enviar el contrato el lunes"], "followUp": "Hola, [nombre]: gracias.",
    });
    let event =
        json!({ "candidates": [{ "content": { "parts": [{ "text": summary.to_string() }] } }] });
    plain("200 OK", "text/event-stream", &format!("data: {event}\n\n"))
}

/// Como `open`, con cada respuesta retenida hasta que la prueba la suelta.
fn open_held(title: &'static str) -> (Window, Google, Sender<()>) {
    let (release, wait) = channel();
    let (w, google) = open(move |_| {
        let _ = wait.recv_timeout(Duration::from_secs(20));
        written(title)
    });
    (w, google, release)
}

struct Google {
    live: Gemini,
    asked: Arc<AtomicUsize>,
    log: Arc<Mutex<Vec<String>>>,
}

impl Google {
    fn asked(&self) -> usize {
        self.asked.load(Ordering::SeqCst)
    }

    fn request(&self, n: usize) -> String {
        self.log.lock().unwrap()[n].clone()
    }
}

/// La app lista para una sesión; `script` contesta a cada petición de resumen.
fn open(script: impl Fn(usize) -> Script + Send + 'static) -> (Window, Google) {
    let (http, asked, log) = http_server_logged(script);
    let (live, endpoint) = Gemini::new();
    let mut w = Window::ready(Endpoint { http, ..endpoint });
    w.app.vision_models = vec!["modelo-texto".into()];
    (w, Google { live, asked, log })
}

fn start(w: &mut Window, google: &Google) -> Server {
    w.app.start_session();
    let (ws, ..) = google.live.connect();
    w.wait("la conexión", |a| a.meeting.status == Status::Connected);
    ws
}

fn heard_turns(app: &App) -> usize {
    app.meeting.heard_log.lock().unwrap().closed()
}

/// Algo que se oye y que el modelo decide no contestar.
fn hear(w: &mut Window, google: &Google, ws: &mut Server, text: &str) {
    let before = heard_turns(&w.app);
    google.live.say(
        ws,
        json!({ "serverContent": { "inputTranscription": { "text": text }, "turnComplete": true } }),
    );
    w.wait("lo oído", |a| heard_turns(a) == before + 1);
}

fn meet(w: &mut Window, google: &Google) {
    let mut ws = start(w, google);
    hear(w, google, &mut ws, "Nos quedamos con el plan Básico");
    w.app.end_session();
}

fn summarized(w: &mut Window) {
    w.wait("el resumen", |a| a.summaries.is_empty());
}

fn failed(app: &App) -> bool {
    let mut all = app.summaries.values();
    all.any(|s| matches!(s, Summarizing::Failed(_)))
}

fn open_history(w: &mut Window) {
    w.click("Historial");
    w.wait("el historial", |a| !a.history.loading);
}

/// Tiempo de sobra para que se note una petición que no debe hacerse.
fn settle(w: &mut Window) {
    for _ in 0..30 {
        w.frame(Vec::new());
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_finished_session_is_saved_at_once_and_summarized_behind() {
    let (mut w, google, release) = open_held("Precio del plan");
    let mut ws = start(&mut w, &google);
    hear(&mut w, &google, &mut ws, "Buenos días a todos");
    google.live.answer(&mut ws, "¿Cuánto cuesta?", "Diez.");
    w.wait("la respuesta", |a| !a.meeting.answers.is_empty());
    w.app.end_session(); // vuelve aunque el resumen no haya llegado
    let saved = &w.saved_sessions()[0];
    assert!(saved.summary.is_none(), "primero se guarda como siempre");
    let heard: Vec<_> = saved
        .conversation_history
        .iter()
        .map(|t| (t.transcription.as_str(), t.ai_response.as_str()))
        .collect();
    assert_eq!(
        heard,
        [("Buenos días a todos", ""), ("¿Cuánto cuesta?", "Diez.")]
    );

    open_history(&mut w);
    w.app.history.selected = Some(0);
    w.app.history.tab = HistoryTab::Summary;
    assert!(w.shows("Resumiendo..."));
    release.send(()).unwrap();
    summarized(&mut w);
    w.size.y = 900.0; // todas las tarjetas a la vista
    for text in [
        "Precio del plan",
        "Hablaron del precio.",
        "Contratar el plan Básico",
        "Enviar el contrato el lunes",
        "Hola, [nombre]: gracias.",
    ] {
        assert!(w.shows(text), "{text}");
    }
    let copied = w.click("Copiar borrador");
    assert!(matches!(&copied[..], [OutputCommand::CopyText(t)] if t == "Hola, [nombre]: gracias."));
    let summary = w.saved_sessions()[0].summary.clone().unwrap();
    assert_eq!(summary.decisions, ["Contratar el plan Básico"]);

    assert_eq!(google.asked(), 1, "una sola petición");
    let request = google.request(0);
    assert!(request.contains("modelo-texto:streamgeneratecontent"));
    assert!(request.contains("- buenos días a todos\\n- ¿cuánto cuesta?"));
    assert!(!request.contains("diez."), "la respuesta sugerida no va");
}

#[test]
fn the_title_heads_the_row_and_everything_is_found_and_copied() {
    let (mut w, google) = open(|_| written("Precio del plan"));
    meet(&mut w, &google);
    summarized(&mut w);
    open_history(&mut w);
    assert!(w.shows("Precio del plan") && w.shows("1 mensaje · Entrevista"));
    for typed in ["contrato el lunes", "PRECIO DEL PLAN", "quedamos con"] {
        w.app.history.search = typed.into();
        assert!(w.shows("Precio del plan"), "{typed}");
    }
    let copied = w.click(ICON_COPY);
    let [OutputCommand::CopyText(copied)] = &copied[..] else {
        panic!("no se copió");
    };
    for text in [
        "# Precio del plan\n",
        "## Decisiones\n\n- Contratar el plan Básico",
        "> Nos quedamos con el plan Básico",
    ] {
        assert!(copied.contains(text), "{copied}");
    }
    // Una sesión con resumen se abre por él.
    w.click("Precio del plan");
    assert!(w.app.history.tab == HistoryTab::Summary);
}

#[test]
fn a_long_session_without_answers_is_kept_and_sent_whole() {
    let (mut w, google) = open(|_| written("Larga"));
    let mut ws = start(&mut w, &google);
    for i in 0..90 {
        let text = json!({ "text": format!("frase número {i}") });
        google.live.say(
            &mut ws,
            json!({ "serverContent": { "inputTranscription": text, "turnComplete": true } }),
        );
    }
    w.wait("todo lo oído", |a| heard_turns(a) == 90);
    w.app.end_session();
    let saved = w.saved_sessions()[0].conversation_history.clone();
    assert_eq!(saved.len(), 90);
    assert_eq!(saved[0].transcription, "frase número 0");
    summarized(&mut w);
    let request = google.request(0);
    assert!(request.contains("- frase número 0\\n") && request.contains("- frase número 89\\n"));
}

#[test]
fn what_nobody_answers_is_saved_during_the_session_too() {
    let (mut w, google) = open(|_| written("a"));
    let mut ws = start(&mut w, &google);
    hear(&mut w, &google, &mut ws, "Nadie contesta a esto");
    // Sin esperar a que termine: así queda si el equipo se apaga.
    w.wait("el guardado", |_| {
        let sessions = history::load_sessions();
        let session = sessions.first();
        session.is_some_and(|s| s.conversation_history.len() == 1)
    });
}

#[test]
fn a_session_in_which_nothing_was_heard_is_not_sent() {
    let noted = |a: &App| {
        let record = a.meeting.record.as_ref();
        record.is_some_and(|s| s.conversation_history.len() == 1)
    };
    let (mut w, google) = open(|_| written("a"));
    let mut ws = start(&mut w, &google);
    w.app.quick_ask("Resumir", "Resume");
    google.live.read(&mut ws);
    google.live.answer(&mut ws, "", "No he oído nada.");
    w.wait("la respuesta guardada", noted);
    w.app.end_session();
    drop(ws);
    // Lo mismo, con un ruido transcrito como un signo suelto.
    let mut ws = start(&mut w, &google);
    hear(&mut w, &google, &mut ws, "...");
    w.app.quick_ask("Resumir", "Resume");
    google.live.read(&mut ws);
    google.live.answer(&mut ws, "", "No he oído nada.");
    w.wait("la respuesta guardada", noted);
    w.app.end_session();
    drop(ws);
    let _empty = start(&mut w, &google);
    w.app.end_session();
    settle(&mut w);
    assert_eq!((google.asked(), w.app.summaries.len()), (0, 0));
    open_history(&mut w);
    let list = w.app.history.list.iter();
    let turns: Vec<_> = list.map(|s| s.conversation_history.len()).collect();
    assert_eq!(turns, [0, 1, 1]);
    for i in 0..turns.len() {
        w.app.history.selected = Some(i);
        w.app.history.tab = HistoryTab::Summary;
        assert!(
            w.shows("no se oyó nada") && !w.shows("Crear resumen"),
            "{i}"
        );
    }
}

#[test]
fn a_question_repeated_while_it_is_answered_is_not_saved_three_times() {
    let (mut w, google) = open(|_| written("a"));
    w.app.prefs.realtime = true;
    let mut ws = start(&mut w, &google);
    let said = |text| json!({ "serverContent": { "inputTranscription": { "text": text } } });
    let reply = |text| json!({ "serverContent": { "outputTranscription": { "text": text } } });
    let end = json!({ "serverContent": { "generationComplete": true, "turnComplete": true } });
    google.live.say(&mut ws, said("¿Me oyes?"));
    google.live.say(&mut ws, reply("Sí."));
    google.live.say(&mut ws, said("¿Me oyes?"));
    google.live.say(&mut ws, end.clone());
    google.live.say(&mut ws, reply("Te oigo."));
    google.live.say(&mut ws, end);
    w.wait("las dos respuestas", |a| {
        let record = a.meeting.record.as_ref();
        record.is_some_and(|s| s.conversation_history.len() == 2)
    });
    w.app.end_session();
    let saved = w.saved_sessions()[0].conversation_history.clone();
    let turns: Vec<_> = saved
        .iter()
        .map(|t| (t.transcription.as_str(), t.ai_response.as_str()))
        .collect();
    assert_eq!(turns, [("¿Me oyes?", "Sí."), ("¿Me oyes?", "Te oigo.")]);
}

#[test]
fn turned_off_nothing_is_sent_until_the_person_asks() {
    let (mut w, google) = open(|_| written("Precio del plan"));
    w.app.view = View::Settings;
    w.size.y = 1800.0; // todas las tarjetas a la vista
    let texts = w.texts();
    let title = "Resumen al terminar la sesión";
    let row = texts.iter().find(|(t, _)| t == title).unwrap().1;
    let x = w.app.win_right - 90.0;
    w.click_at(eframe::egui::pos2(x, row.center().y + 8.0));
    assert!(!w.app.prefs.session_summary && !settings::load_prefs().session_summary);
    w.size = MIN_SIZE;
    meet(&mut w, &google);
    settle(&mut w);
    assert_eq!(google.asked(), 0);
    open_history(&mut w);
    w.app.history.selected = Some(0);
    w.app.history.tab = HistoryTab::Summary;
    assert!(w.shows("Los resúmenes automáticos están desactivados"));
    w.click("Crear resumen");
    summarized(&mut w);
    assert!(w.shows("Precio del plan"));
    assert_eq!(google.asked(), 1);
}

#[test]
fn without_quota_or_network_the_session_stays_whole_and_can_be_asked_again() {
    // Sin cuota y, después, una conexión que se corta sin contestar.
    let (mut w, google) = open(|n| match n {
        0 => plain("429 Too Many Requests", "application/json", "{}"),
        1 => Vec::new(),
        _ => written("Precio del plan"),
    });
    meet(&mut w, &google);
    w.wait("el fallo", failed);
    open_history(&mut w);
    w.app.history.selected = Some(0);
    w.app.history.tab = HistoryTab::Summary;
    assert!(w.shows("No se pudo resumir la sesión") && w.shows("Se agotó la cuota."));
    assert_eq!(w.app.history.list[0].conversation_history.len(), 1);
    w.click("Volver a intentar");
    w.wait("el segundo fallo", failed);
    assert!(w.shows("No se pudo contactar con Google."));
    w.click("Volver a intentar");
    summarized(&mut w);
    assert!(w.shows("Hablaron del precio."));
    assert!(w.saved_sessions()[0].summary.is_some());
}

#[test]
fn without_a_model_to_ask_it_says_what_to_do() {
    let (mut w, google) = open(|_| written("a"));
    w.app.vision_models.clear();
    meet(&mut w, &google);
    assert!(failed(&w.app));
    open_history(&mut w);
    w.app.history.selected = Some(0);
    w.app.history.tab = HistoryTab::Summary;
    assert!(w.shows("Prueba la conexión de nuevo."));
    assert_eq!(google.asked(), 0);
}

#[test]
fn a_session_that_lost_its_connection_is_summarized_when_it_ends() {
    let (mut w, google) = open(|_| written("Precio del plan"));
    let mut ws = start(&mut w, &google);
    hear(&mut w, &google, &mut ws, "Lo firmamos el martes");
    drop(ws);
    let ctx = w.ctx.clone();
    w.app
        .handle_event(&ctx, Ev::ReconnectFailed(SessionEnd::Network));
    w.app.end_session();
    summarized(&mut w);
    assert!(google.request(0).contains("- lo firmamos el martes"));
    assert!(w.saved_sessions()[0].summary.is_some());
}

#[test]
fn the_key_in_use_is_asked_first() {
    let (mut w, google) = open(|_| written("a"));
    w.app.creds.extra = vec![settings::ExtraKey {
        api_key: "k-dos".into(),
        ..Default::default()
    }];
    let mut ws = start(&mut w, &google);
    google
        .live
        .rt
        .block_on(refuse(&mut ws, "You exceeded your current quota"));
    let (mut ws, ..) = google.live.connect();
    w.wait("la otra clave", |a| a.meeting.status == Status::Reconnected);
    hear(&mut w, &google, &mut ws, "Seguimos con la otra");
    w.app.end_session();
    summarized(&mut w);
    assert!(google.request(0).contains("x-goog-api-key: k-dos"));
}

#[test]
fn leaving_the_app_asks_for_nothing_and_the_summary_can_be_asked_later() {
    let (mut w, google) = open(|_| written("Precio del plan"));
    let mut ws = start(&mut w, &google);
    hear(&mut w, &google, &mut ws, "Nos quedamos con el plan");
    w.close();
    settle(&mut w);
    assert_eq!(google.asked(), 0, "se gastaría cuota en balde");
    let saved = w.saved_sessions()[0].clone();
    assert!(saved.summary.is_none() && saved.conversation_history.len() == 1);
    // La app se cerró mientras se resumía: al volver a abrirla no queda nada pendiente.
    open_history(&mut w);
    w.click("1 mensaje · Entrevista");
    assert!(w.app.history.tab == HistoryTab::Talk);
    w.click("Resumen");
    assert!(w.shows("Esta sesión no tiene resumen."));
    w.click("Crear resumen");
    summarized(&mut w);
    assert!(w.shows("Precio del plan"));
}

#[test]
fn a_new_session_goes_on_while_the_last_one_is_summarized() {
    let (mut w, google, release) = open_held("Precio del plan");
    meet(&mut w, &google);
    let mut ws = start(&mut w, &google);
    google
        .live
        .answer(&mut ws, "¿Seguimos ahora con otra cosa?", "Claro.");
    w.wait("la respuesta", |a| !a.meeting.answers.is_empty());
    assert_eq!(w.app.summaries.len(), 1, "aún se está escribiendo");
    release.send(()).unwrap();
    summarized(&mut w);
    assert!(w.app.live.is_some() && w.shows("Claro."));
    let saved = w.saved_sessions();
    assert!(saved[0].summary.is_none() && saved[1].summary.is_some());
}

#[test]
fn a_session_of_an_earlier_version_can_be_summarized() {
    let (http, _, log) = http_server_logged(|_| written("Old meeting"));
    let mut w = Window::open_with(Endpoint { http, ..nowhere() }, |data| {
        let dir = data.dir.join("history");
        std::fs::create_dir_all(&dir).unwrap();
        let old = r#"{"sessionId":"9","createdAt":1700000000000,"profile":"sales","conversationHistory":[{"timestamp":1700000000000,"transcription":"How much is it?","ai_response":"Ten."}]}"#;
        std::fs::write(dir.join("9.json"), old).unwrap();
        std::fs::write(dir.join("8.json"), "{roto").unwrap();
    });
    w.app.config.onboarded = true;
    w.app.creds.api_key = "k-uno".into();
    w.app.vision_models = vec!["modelo-texto".into()];
    w.app.prefs.answer_language = "en".into();
    open_history(&mut w);
    w.app.history.selected = Some(0);
    w.click("Resumen");
    w.click("Crear resumen");
    summarized(&mut w);
    assert!(w.shows("Old meeting"));
    let request = log.lock().unwrap()[0].clone();
    assert!(request.contains("entirely in english"), "{request}");
    let saved = &w.saved_sessions()[0];
    assert_eq!(saved.conversation_history[0].ai_response, "Ten.");
    assert_eq!(saved.title(), Some("Old meeting"));
}

#[test]
fn the_summary_is_in_the_language_of_the_answers_not_of_the_app() {
    let (mut w, google) = open(|_| written("a"));
    for (meeting, answers, expected) in [
        ("es-US", "auto", "entirely in spanish"),
        ("en-US", "auto", "entirely in english"),
        ("es-US", "en", "entirely in english"),
    ] {
        w.app.prefs.selected_language = meeting.into();
        w.app.prefs.answer_language = answers.into();
        meet(&mut w, &google);
        // Cambiarlo después no afecta a la sesión ya hecha.
        w.app.prefs.answer_language = "auto".into();
        summarized(&mut w);
        let request = google.request(google.asked() - 1);
        assert!(request.contains(expected), "{meeting} {answers}");
    }
}

#[test]
fn a_repeated_title_is_told_apart_in_the_list() {
    let (mut w, google) = open(|_| written("Precio del plan"));
    meet(&mut w, &google);
    summarized(&mut w);
    open_history(&mut w);
    meet(&mut w, &google);
    summarized(&mut w);
    open_history(&mut w);
    assert!(w.shows("Precio del plan (2)"));
    let titles: Vec<_> = w.app.history.list.iter().map(|s| s.title()).collect();
    assert_eq!(
        titles,
        [Some("Precio del plan (2)"), Some("Precio del plan")]
    );
}

#[test]
fn what_is_erased_while_it_is_summarized_does_not_come_back() {
    let (mut w, google, release) = open_held("Precio del plan");
    meet(&mut w, &google);
    open_history(&mut w);
    w.app.delete_session(0);
    assert!(w.app.summaries.is_empty());
    release.send(()).unwrap();
    settle(&mut w);
    assert!(w.saved_sessions().is_empty() && w.app.history.list.is_empty());

    // Todo, con una respuesta que ya había llegado y otra en camino.
    meet(&mut w, &google);
    let id = w.saved_sessions()[0].session_id.clone();
    let ctx = w.ctx.clone();
    w.app.erase_all(&ctx);
    let late = Ev::Summary {
        session: id,
        found: Ok((history::Summary::default(), "m".into())),
    };
    w.app.handle_event(&ctx, late);
    release.send(()).unwrap();
    settle(&mut w);
    assert!(w.saved_sessions().is_empty() && w.app.summaries.is_empty());
}

#[test]
fn a_turn_deleted_while_it_is_summarized_does_not_come_back() {
    let (mut w, google, release) = open_held("Precio del plan");
    let mut ws = start(&mut w, &google);
    hear(&mut w, &google, &mut ws, "Mi contraseña es girasol");
    hear(&mut w, &google, &mut ws, "Nos quedamos con el plan");
    w.app.end_session();
    open_history(&mut w);
    let id = w.app.history.list[0].session_id.clone();
    w.app.history.selected = Some(0);
    w.app.delete_from_session(0, HistoryTab::Talk, 0);
    // Tampoco si ya había llegado.
    let late = Ev::Summary {
        session: id,
        found: Ok((history::Summary::default(), "m".into())),
    };
    let ctx = w.ctx.clone();
    w.app.handle_event(&ctx, late);
    release.send(()).unwrap();
    settle(&mut w);
    let saved = &w.saved_sessions()[0];
    assert!(saved.summary.is_none() && saved.conversation_history.len() == 1);
    // Queda el botón, y lo borrado no se vuelve a enviar.
    w.app.history.tab = HistoryTab::Summary;
    let asked = google.asked();
    release.send(()).unwrap();
    w.click("Crear resumen");
    summarized(&mut w);
    let request = google.request(asked);
    assert!(request.contains("nos quedamos con el plan") && !request.contains("girasol"));
}

#[test]
fn a_summary_never_replaces_the_session_with_an_older_copy() {
    let (mut w, google, release) = open_held("Precio del plan");
    meet(&mut w, &google);
    // La lista la leyó cuando la sesión acababa de empezar.
    let mut early = w.saved_sessions();
    early[0].conversation_history.clear();
    w.app.history.list = early;
    release.send(()).unwrap();
    summarized(&mut w);
    let saved = &w.saved_sessions()[0];
    for session in [saved, &w.app.history.list[0]] {
        assert_eq!(session.conversation_history.len(), 1);
        assert_eq!(session.title(), Some("Precio del plan"));
    }
}

#[test]
fn a_summary_that_cannot_be_kept_says_so() {
    let (mut w, google, release) = open_held("Precio del plan");
    meet(&mut w, &google);
    open_history(&mut w);
    let id = w.app.history.list[0].session_id.clone();
    assert!(history::delete_session(&id)); // otro programa se lo llevó
    release.send(()).unwrap();
    w.wait("el fallo", failed);
    w.app.history.selected = Some(0);
    w.app.history.tab = HistoryTab::Summary;
    assert!(w.shows("No se pudo leer el archivo."));
    assert!(w.saved_sessions().is_empty(), "no reaparece");
}

#[test]
fn a_summary_is_erased_with_everything_else_and_on_its_own() {
    let (mut w, google) = open(|_| written("Precio del plan"));
    meet(&mut w, &google);
    summarized(&mut w);
    open_history(&mut w);
    w.click("Precio del plan");
    w.click(ICON_DELETE);
    w.click("Borrar");
    assert!(w.shows("Esta sesión no tiene resumen."));
    let saved = w.saved_sessions();
    assert!(saved[0].summary.is_none() && saved[0].conversation_history.len() == 1);
    w.click("Crear resumen");
    summarized(&mut w);
    assert!(settings::erase_everything()); // el borrado de emergencia
    assert!(w.saved_sessions().is_empty());
}

/// Lo lanza la otra prueba en su propio proceso, porque termina cerrándolo.
#[cfg(windows)]
#[test]
fn erase_child_process() {
    let Some(file) = std::env::var_os("COPIAR_ERASE_CHILD") else {
        return;
    };
    let (mut w, google) = open(move |_| {
        std::fs::write(&file, "pedido").unwrap();
        written("a")
    });
    let mut ws = start(&mut w, &google);
    hear(&mut w, &google, &mut ws, "algo que se dijo");
    let ctx = w.ctx.clone();
    w.app
        .handle_event(&ctx, Ev::Shortcut(Action::EmergencyErase));
    panic!("la app sigue abierta");
}

#[cfg(windows)]
#[test]
fn the_emergency_erase_does_not_send_anything_else() {
    let dir = crate::testing::TempDir::new();
    let asked = dir.join("pedido");
    let child = "tests::session_summary::erase_child_process";
    let out = crate::testing::child_test(child, "COPIAR_ERASE_CHILD", &asked)
        .env("TEMP", &*dir)
        .env("TMP", &*dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(!asked.exists(), "no debe pedirse un resumen de lo borrado");
}

#[test]
fn the_summary_is_asked_with_the_keyboard() {
    let (mut w, google) = open(|_| written("Precio del plan"));
    w.app.prefs.session_summary = false;
    meet(&mut w, &google);
    open_history(&mut w);
    w.app.history.selected = Some(0);
    w.app.history.tab = HistoryTab::Summary;
    w.shapes();
    let mut heard = Vec::new();
    for _ in 0..20 {
        for key in [Key::Tab, Key::Enter] {
            if key == Key::Enter && heard.last() != Some(&"Crear resumen".to_string()) {
                continue;
            }
            let out = w.frame(vec![Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
            let events = out.platform_output.events.iter();
            heard.extend(events.filter_map(|e| e.widget_info().label.clone()));
        }
        if !w.app.summaries.is_empty() {
            return;
        }
    }
    panic!("no se llega al botón: {heard:?}");
}

#[test]
fn a_very_long_title_stays_clear_of_the_buttons_in_the_smallest_window() {
    let long = "Presupuesto y calendario de la migración a la nube del área de logística para mayo";
    let (mut w, google) = open(move |_| written(long));
    meet(&mut w, &google);
    summarized(&mut w);
    open_history(&mut w);
    for lang in [Lang::Es, Lang::En] {
        w.app.lang = lang;
        let texts = w.texts();
        let title = texts
            .iter()
            .find(|(t, _)| t.starts_with("Presup"))
            .unwrap()
            .1;
        let icon = texts
            .iter()
            .find(|(t, _)| t == crate::ui::ICON_SAVE)
            .unwrap()
            .1;
        assert!(title.right() < icon.left(), "{title:?} {icon:?}");
    }
}
