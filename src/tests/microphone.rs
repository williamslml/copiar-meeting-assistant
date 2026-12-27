//! El micrófono opcional, desde que se activa hasta que queda en el historial.
use super::{session_summary::written, window::*};
use crate::audio::{Capture, Device};
use crate::events::Cmd;
use crate::shortcuts::Action;
use crate::testing::{http_server, http_server_logged, plain, refuse, say, Server};
use crate::ui::{ICON_COPY, ICON_MIC, ICON_MIC_OFF};
use crate::{app::*, gemini, history, i18n::Lang, settings, status::Status, system::System};
use eframe::egui::{Event, Key, Modifiers, OutputCommand};
use serde_json::json;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;

/// Los micrófonos que ha abierto la prueba en curso (los datos de la app ya las ponen de una en una).
static OPENED: Mutex<Vec<(UnboundedSender<Cmd>, Capture)>> = Mutex::new(Vec::new());

fn opened() -> std::sync::MutexGuard<'static, Vec<(UnboundedSender<Cmd>, Capture)>> {
    OPENED.lock().unwrap_or_else(|e| e.into_inner())
}

fn window(google: gemini::Endpoint) -> Window {
    let mut system = System::fake(google);
    system.microphone = |tx, system, _| {
        let capture = Capture::beside(system);
        opened().push((tx, capture.clone()));
        capture
    };
    let mut w = Window::open_on(system, |_| opened().clear());
    w.app.config.onboarded = true;
    w.app.creds.api_key = "k-uno".into();
    w.app.config.gemini_live_model = "modelo".into();
    w.app.test = TestState::Ok;
    w.app.transcription_model = Some("transcribe".into());
    w
}

fn speak() {
    let _ = opened().last().unwrap().0.send(Cmd::Audio(vec![1; 3_200]));
}

fn report(device: Device) {
    opened().last().unwrap().1.report(device);
}

fn toast(w: &Window) -> String {
    let toast = w.app.toast.as_ref();
    toast.map(|(text, _)| text.clone()).unwrap_or_default()
}

/// Una sesión conectada, con el micrófono activado.
fn live(w: &mut Window, gemini: &Gemini) -> Server {
    w.app.prefs.microphone = true;
    w.app.start_session();
    let (ws, ..) = gemini.connect();
    w.wait("la conexión", |a| a.meeting.status == Status::Connected);
    ws
}

fn says(w: &mut Window, gemini: &Gemini, ws: &mut Server, text: &str) {
    let before = own_words(w).len();
    gemini.say(
        ws,
        json!({ "serverContent": { "inputTranscription": { "text": text }, "turnComplete": true } }),
    );
    w.wait("lo que dijo la persona", |a| own_in(a).len() > before);
}

fn own_in(app: &App) -> String {
    let record = app.meeting.record.as_ref();
    record
        .iter()
        .flat_map(|s| &s.conversation_history)
        .map(|t| t.user_said.as_str())
        .collect()
}

fn own_words(w: &Window) -> String {
    own_in(&w.app)
}

#[test]
fn it_is_off_by_default_and_a_session_does_not_open_it() {
    let (gemini, google) = Gemini::new();
    let mut w = window(google);
    assert!(!w.app.prefs.microphone);
    w.app.start_session();
    let (_ws, _, setup) = gemini.connect();
    w.wait("la conexión", |a| a.meeting.status == Status::Connected);
    assert!(opened().is_empty(), "nadie lo pidió");
    assert!(!w.shows("Micro"), "ni se ve el botón");
    assert!(!setup.to_string().contains("[User said]"));
    // El atajo tampoco lo abre sin haber leído el aviso.
    let ctx = w.ctx.clone();
    w.app
        .handle_event(&ctx, crate::events::Ev::Shortcut(Action::ToggleMicrophone));
    assert!(opened().is_empty());
    assert_eq!(
        toast(&w),
        "El micrófono no está activado. Actívalo en Configuración."
    );
}

#[test]
fn it_is_activated_only_after_reading_what_it_means() {
    let mut w = window(nowhere());
    w.app.view = View::Settings;
    w.size.y = 1_800.0;
    let row = |w: &mut Window| {
        let texts = w.texts();
        let title = texts
            .iter()
            .find(|(t, _)| t.starts_with("Escuchar también"));
        let (_, rect) = title.expect("la fila del micrófono");
        // El interruptor está en la misma fila, pegado a la derecha.
        eframe::egui::pos2(w.app.win_right - 60.0, rect.center().y + 25.0)
    };
    let at = row(&mut w);
    w.click_at(at);
    assert!(w.shows("se enviará a Google") && w.shows("Usa audífonos"));
    assert!(!w.app.prefs.microphone, "todavía no");
    w.click("Cancelar");
    assert!(!w.shows("se enviará a Google") && !w.app.prefs.microphone);
    w.click_at(at);
    w.click("Activar micrófono");
    assert!(w.app.prefs.microphone && settings::load_prefs().microphone);
    // Y se desactiva sin preguntar.
    let at = row(&mut w);
    w.click_at(at);
    assert!(!settings::load_prefs().microphone && !w.shows("se enviará a Google"));
}

#[test]
fn what_the_person_says_is_context_and_the_next_answer_knows_it() {
    let (gemini, google) = Gemini::new();
    let mut w = window(google);
    let mut ws = live(&mut w, &gemini);
    speak();
    let (mut mic, key, setup) = gemini.connect();
    assert_eq!(key, "k-uno");
    assert_eq!(setup["setup"]["model"], "models/transcribe");
    says(&mut w, &gemini, &mut mic, "¿Y quién no quiere ahorrar?");
    let told = gemini.read(&mut ws);
    assert_eq!(told["clientContent"]["turnComplete"], false);
    assert!(w.app.meeting.answers.is_empty(), "no se contesta");
    gemini.answer(&mut ws, "¿Cuánto cuesta el plan?", "Diez soles.");
    w.wait("la respuesta guardada", |a| {
        let record = a.meeting.record.as_ref();
        record.is_some_and(|s| s.conversation_history.len() == 2)
    });
    w.app.end_session();
    let saved = &w.saved_sessions()[0].conversation_history;
    assert_eq!(saved[0].user_said, "¿Y quién no quiere ahorrar?");
    assert_eq!(saved[1].transcription, "¿Cuánto cuesta el plan?");
    assert!(saved[1].user_said.is_empty());
    // En el historial se distingue quién dijo qué.
    w.click("Historial");
    w.wait("el historial", |a| a.history.list.len() == 1);
    w.app.history.selected = Some(0);
    assert!(w.shows("Tú") && w.shows("Reunión") && w.shows("¿Y quién no quiere ahorrar?"));
}

/// Sin esta regla, el modelo atribuye a la persona lo que oye de la otra.
#[test]
fn the_session_is_told_whose_voice_it_hears() {
    let (gemini, google) = Gemini::new();
    let mut w = window(google);
    w.app.prefs.microphone = true;
    w.app.start_session();
    let (_ws, _, setup) = gemini.connect();
    let rules = setup["setup"]["systemInstruction"]["parts"][0]["text"].as_str();
    let rules = rules.unwrap();
    assert!(rules.contains("never the user you assist") && rules.contains("[User said]"));
}

#[test]
fn the_open_microphone_is_always_in_sight_and_is_turned_off_and_on() {
    let (gemini, google) = Gemini::new();
    let mut w = window(google);
    let _ws = live(&mut w, &gemini);
    for size in [eframe::egui::vec2(1000.0, 640.0), LIVE_MIN_SIZE] {
        w.size = size;
        let texts = w.texts();
        let inside = |(text, rect): &(String, eframe::egui::Rect)| {
            text == "Micro abierto" && rect.max.x < size.x && rect.max.y < size.y
        };
        assert!(texts.iter().any(inside), "{size:?}: {:?}", names(&texts));
        assert!(w.shows(ICON_MIC));
    }
    // Con el ratón: se suelta de verdad.
    w.click("Micro abierto");
    assert_eq!(w.app.microphone_state(), MicrophoneState::Off);
    assert!(opened()[0].1.is_stopped());
    assert!(w.shows("Micro apagado") && w.shows(ICON_MIC_OFF));
    assert!(w.app.prefs.microphone, "el ajuste no cambia");
    // Con el atajo.
    let ctx = w.ctx.clone();
    w.app
        .handle_event(&ctx, crate::events::Ev::Shortcut(Action::ToggleMicrophone));
    assert_eq!(w.app.microphone_state(), MicrophoneState::Open);
    assert_eq!(opened().len(), 2);
    // Con el teclado: Tab hasta el botón y Espacio.
    let press = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    // Se oye el nombre al llegar.
    let mut read = Vec::new();
    for _ in 0..20 {
        let out = w.frame(vec![press(Key::Tab)]);
        let events = out.platform_output.events.iter();
        read.extend(events.filter_map(|e| e.widget_info().label.clone()));
        if read.last().is_some_and(|name| name == "Micro abierto") {
            break;
        }
    }
    w.frame(vec![press(Key::Space)]);
    let stopped = opened()[1].1.is_stopped();
    assert!(stopped, "no se llega con el teclado: {read:?}");
    assert!(w.app.live.is_some(), "la sesión sigue");
}

#[test]
fn pausing_the_session_pauses_the_microphone_too() {
    let (gemini, google) = Gemini::new();
    let mut w = window(google);
    let _ws = live(&mut w, &gemini);
    w.app.capture().unwrap().toggle_pause();
    assert!(w.shows("Micro en pausa"));
    assert!(opened()[0].1.is_paused());
    w.app.capture().unwrap().toggle_pause();
    assert!(w.shows("Micro abierto"));
}

#[test]
fn a_microphone_that_is_missing_blocked_or_unplugged_does_not_end_the_session() {
    let (gemini, google) = Gemini::new();
    let mut w = window(google);
    let mut ws = live(&mut w, &gemini);
    for (device, shown, notice) in [
        (
            Device::Missing,
            "Sin micro",
            "No hay ningún micrófono disponible",
        ),
        (Device::Denied, "Micro bloqueado", "Privacidad > Micrófono"),
    ] {
        report(device);
        assert!(w.shows(shown), "{device:?}");
        assert!(toast(&w).contains(notice), "{}", toast(&w));
        w.app.toast = None;
        w.frame(Vec::new());
        assert!(w.app.toast.is_none(), "se avisa una vez");
        report(Device::Open); // se conectó otro
        assert!(w.shows("Micro abierto"));
    }
    gemini.answer(&mut ws, "¿Cuánto cuesta el plan?", "Diez soles.");
    w.wait("la respuesta", |a| !a.meeting.answers.is_empty());
}

#[test]
fn without_quota_the_microphone_closes_and_the_session_goes_on() {
    let (gemini, google) = Gemini::new();
    let mut w = window(google);
    let mut ws = live(&mut w, &gemini);
    speak();
    let (mut mic, ..) = gemini.connect();
    gemini
        .rt
        .block_on(refuse(&mut mic, "You exceeded your current quota"));
    w.wait("el aviso", |a| a.microphone_state() == MicrophoneState::Off);
    assert!(
        toast(&w).starts_with("Micrófono apagado. Se agotó la cuota"),
        "{}",
        toast(&w)
    );
    assert!(opened()[0].1.is_stopped());
    gemini.answer(&mut ws, "¿Cuánto cuesta el plan?", "Diez soles.");
    w.wait("la respuesta", |a| !a.meeting.answers.is_empty());
}

/// Nadie más va a saber lo que se diga: ni se escucha ni se puede volver a encender.
fn expect_closed_for_good(w: &mut Window) {
    w.wait("el micrófono cerrado", |a| {
        a.microphone_state() == MicrophoneState::Off
    });
    assert!(opened()[0].1.is_stopped());
    let ended = "La sesión terminó. Empiézala de nuevo para usar el micrófono.";
    w.click("Micro apagado");
    assert_eq!(toast(w), ended);
    w.app.toast = None;
    let ctx = w.ctx.clone();
    w.app
        .handle_event(&ctx, crate::events::Ev::Shortcut(Action::ToggleMicrophone));
    assert_eq!(toast(w), ended);
    assert_eq!(opened().len(), 1);
}

#[test]
fn a_session_that_runs_out_of_quota_closes_the_microphone() {
    let (gemini, google) = Gemini::new();
    let mut w = window(google);
    let mut ws = live(&mut w, &gemini);
    speak();
    let _mic = gemini.connect();
    gemini
        .rt
        .block_on(refuse(&mut ws, "You exceeded your current quota"));
    expect_closed_for_good(&mut w);
    assert_eq!(w.app.meeting.answers.len(), 1, "y se dice por qué");
}

#[test]
fn a_session_that_loses_the_network_closes_the_microphone() {
    let (gemini, google) = Gemini::new();
    let mut w = window(google);
    let ws = live(&mut w, &gemini);
    drop((ws, gemini)); // ni esta conexión ni las siguientes
    w.wait("el primer reintento", |a| {
        matches!(a.meeting.status, Status::Reconnecting { .. })
    });
    assert_eq!(w.app.microphone_state(), MicrophoneState::Open, "aún sigue");
    expect_closed_for_good(&mut w);
}

#[test]
fn a_key_refused_at_the_start_closes_the_microphone() {
    let (gemini, google) = Gemini::new();
    let mut w = window(google);
    w.app.prefs.microphone = true;
    w.app.start_session();
    assert_eq!(opened().len(), 1);
    gemini.refuse_next("API key not valid. Please pass a valid API key.");
    expect_closed_for_good(&mut w);
    assert!(matches!(w.app.meeting.status, Status::Error(_)));
}

#[test]
fn ending_the_session_during_an_answer_keeps_what_the_person_said() {
    let (gemini, google) = Gemini::new();
    let mut w = window(google);
    w.app.prefs.realtime = true;
    let mut ws = live(&mut w, &gemini);
    speak();
    let (mut mic, ..) = gemini.connect();
    let heard = json!({ "inputTranscription": { "text": "¿Cuánto cuesta el plan?" } });
    gemini.say(&mut ws, json!({ "serverContent": heard }));
    let answer = json!({ "outputTranscription": { "text": "Diez" } });
    gemini.say(&mut ws, json!({ "serverContent": answer }));
    w.wait("la respuesta", |a| !a.meeting.answers.is_empty());
    let own = json!({ "inputTranscription": { "text": "Cuesta diez." }, "turnComplete": true });
    gemini.say(&mut mic, json!({ "serverContent": own }));
    w.wait("lo que dijo la persona", |a| {
        let heard = a.meeting.heard_log.lock().unwrap();
        heard.transcript(1000).contains("Cuesta diez.")
    });
    w.app.end_session();
    let saved = &w.saved_sessions()[0].conversation_history;
    assert_eq!(saved[0].ai_response, "Diez");
    assert_eq!(saved[1].user_said, "Cuesta diez.", "detrás de la respuesta");
}

/// Terminar a media respuesta deja lo que dijo la persona donde quedaría con la respuesta acabada: detrás de lo
/// que se contestaba y delante de la pregunta siguiente. También si la respuesta es la de un botón.
#[test]
fn ending_during_an_answer_keeps_the_order_of_what_was_said() {
    const PRICE: &str = "¿Cuánto cuesta el plan?";
    const YEAR: &str = "¿Y al año?";
    type Case = (
        &'static str,
        bool,
        &'static str,
        &'static [(&'static str, &'static str)],
    );
    const OWN: (&str, &str) = ("Cuesta diez.", "");
    // Lo oído antes de la respuesta, si se pide con un botón y lo que se oye después de hablar la persona.
    let cases: [Case; 5] = [
        (PRICE, true, "", &[("", "Responder"), ("", PRICE), OWN]),
        (
            PRICE,
            true,
            YEAR,
            &[("", "Responder"), ("", PRICE), OWN, ("", YEAR)],
        ),
        ("", true, YEAR, &[("", "Responder"), OWN, ("", YEAR)]),
        (PRICE, false, "", &[("", PRICE), OWN]),
        (PRICE, false, YEAR, &[("", PRICE), OWN, ("", YEAR)]),
    ];
    for (heard, button, next, expected) in cases {
        let mut r = recorded();
        r.w.app.prefs.realtime = !button;
        let live = r.w.app.live.as_ref().unwrap();
        live.session.set_realtime(!button);
        if !heard.is_empty() {
            r.hears_so_far(heard);
        }
        if button {
            r.asks_to_answer();
        }
        r.starts_answering();
        r.says_meanwhile(OWN.0);
        if !next.is_empty() {
            r.hears_so_far(next);
        }
        r.w.app.end_session();
        assert_eq!(r.saved(), turns(expected), "{heard} {button} {next}");
    }
}

/// Al acabar la respuesta de un botón, lo que se oía mientras tanto pasa a ser el turno en curso.
#[test]
fn what_the_person_says_during_the_question_after_an_answer_goes_after_it() {
    let mut r = recorded();
    r.asks_to_answer();
    r.starts_answering();
    r.hears_so_far("¿Y al año?");
    let end = json!({ "serverContent": { "generationComplete": true } });
    r.gemini.say(&mut r.ws, end);
    r.w.wait("la respuesta guardada", |a| {
        let record = a.meeting.record.as_ref();
        record.is_some_and(|s| !s.conversation_history.is_empty())
    });
    r.says_meanwhile("Cien.");
    r.w.app.end_session();
    let order = [("", "Responder"), ("", "¿Y al año?"), ("Cien.", "")];
    assert_eq!(r.saved(), turns(&order));
}

#[test]
fn the_simulation_has_no_microphone_to_turn_on() {
    let mut w = window(nowhere());
    w.app.prefs.microphone = true;
    w.app.start_simulation();
    assert!(w.shows("Capturar") && !w.shows("Micro"));
}

#[test]
fn a_key_without_a_transcription_model_says_so() {
    let (gemini, google) = Gemini::new();
    let mut w = window(google);
    w.app.transcription_model = None;
    w.app.prefs.microphone = true;
    w.app.start_session();
    let _ws = gemini.connect();
    w.wait("la conexión", |a| a.meeting.status == Status::Connected);
    assert!(opened().is_empty());
    assert!(w.shows("Micro apagado"));
    w.click("Micro apagado");
    assert!(toast(&w).contains("no tiene un modelo que transcriba"));
}

#[test]
fn the_model_list_says_which_one_transcribes() {
    let body = r#"{"models":[{"name":"models/gemini-live-1","supportedGenerationMethods":["bidiGenerateContent"]},{"name":"models/gemini-transcribe-live-1","supportedGenerationMethods":["bidiGenerateContent"]}]}"#;
    let (http, _) = http_server(move |_| plain("200 OK", "application/json", body));
    let mut w = Window::open(gemini::Endpoint { http, ..nowhere() });
    w.app.creds.api_key = "k-uno".into();
    w.app.test_key();
    w.wait("la lista de modelos", |a| a.test == TestState::Ok);
    assert_eq!(w.app.models, ["gemini-live-1"]);
    let model = w.app.transcription_model.as_deref();
    assert_eq!(model, Some("gemini-transcribe-live-1"));
}

#[test]
fn ending_or_erasing_closes_it_and_leaves_nothing_said() {
    let (gemini, google) = Gemini::new();
    let mut w = window(google);
    let _ws = live(&mut w, &gemini);
    speak();
    let (mut mic, ..) = gemini.connect();
    says(&mut w, &gemini, &mut mic, "algo muy privado");
    let ctx = w.ctx.clone();
    w.app.erase_all(&ctx);
    assert!(opened()[0].1.is_stopped());
    gemini.rt.block_on(async {
        // Lo que Google mande después ya no se guarda.
        let late = json!({ "serverContent": { "inputTranscription": { "text": "tarde" } } });
        let _ = tokio::time::timeout(Duration::from_millis(200), say(&mut mic, late)).await;
    });
    w.frame(Vec::new());
    assert!(w.saved_sessions().is_empty());
    assert!(!settings::load_prefs().microphone, "vuelve a estar apagado");
}

/// El atajo cierra la sesión, lo borra todo y termina el proceso: aquí, lo mismo sin terminarlo.
#[test]
fn the_emergency_erase_closes_it_and_leaves_nothing_said() {
    let (gemini, google) = Gemini::new();
    let mut w = window(google);
    let _ws = live(&mut w, &gemini);
    w.app.save_prefs();
    speak();
    let (mut mic, ..) = gemini.connect();
    says(&mut w, &gemini, &mut mic, "algo muy privado");
    w.app.end_session();
    assert!(opened()[0].1.is_stopped());
    assert_eq!(w.saved_sessions().len(), 1, "había algo que borrar");
    assert!(settings::load_prefs().microphone);
    assert!(settings::erase_everything());
    assert!(w.saved_sessions().is_empty());
    assert!(!settings::load_prefs().microphone);
}

#[test]
fn a_session_of_a_previous_version_and_a_damaged_one_do_not_get_in_the_way() {
    let mut w = Window::open_with(nowhere(), |data| {
        let dir = data.dir.join("history");
        std::fs::create_dir_all(&dir).unwrap();
        let old = r#"{"sessionId":"1","createdAt":1,"conversationHistory":[{"timestamp":1,"transcription":"¿Qué tal?","ai_response":"Bien."}]}"#;
        std::fs::write(dir.join("1.json"), old).unwrap();
        std::fs::write(
            dir.join("2.json"),
            r#"{"conversationHistory":[{"user_said":"#,
        )
        .unwrap();
        let mut new = history::Session::new("sales", "");
        new.add_user_words(1, "Cuesta diez.");
        history::save_session(&new);
    });
    w.app.config.onboarded = true;
    w.app.lang = Lang::En;
    w.click("History");
    w.wait("el historial", |a| a.history.list.len() == 2);
    w.app.history.selected = Some(0);
    assert!(w.shows("You") && w.shows("Cuesta diez.") && !w.shows("Meeting"));
    w.app.history.selected = Some(1);
    assert!(w.shows("Meeting") && w.shows("¿Qué tal?") && !w.shows("You"));
}

/// Una sesión con el micrófono en marcha y un Gemini que escribe resúmenes: cada uno espera a que la prueba
/// lo suelte.
struct Recorded {
    w: Window,
    gemini: Gemini,
    ws: Server,
    mic: Server,
    requests: Arc<Mutex<Vec<String>>>,
    release: Sender<()>,
}

fn recorded() -> Recorded {
    let (release, held) = channel();
    let (http, _, requests) = http_server_logged(move |_| {
        let _ = held.recv_timeout(Duration::from_secs(20));
        written("Contrato")
    });
    let (gemini, endpoint) = Gemini::new();
    let mut w = window(gemini::Endpoint { http, ..endpoint });
    w.app.vision_models = vec!["modelo-texto".into()];
    let ws = live(&mut w, &gemini);
    speak();
    let (mic, ..) = gemini.connect();
    Recorded {
        w,
        gemini,
        ws,
        mic,
        requests,
        release,
    }
}

impl Recorded {
    /// La otra persona dice algo que la IA no contesta.
    fn hears(&mut self, text: &str) {
        let left = |a: &App| a.meeting.heard_log.lock().unwrap().unanswered().count();
        let before = left(&self.w.app);
        self.hears_so_far(text);
        let end = json!({ "serverContent": { "turnComplete": true } });
        self.gemini.say(&mut self.ws, end);
        self.w.wait("el turno cerrado", |a| left(a) > before);
    }

    fn hears_so_far(&mut self, text: &str) {
        let heard = json!({ "inputTranscription": { "text": text } });
        self.gemini
            .say(&mut self.ws, json!({ "serverContent": heard }));
        self.w
            .wait("lo oído", |a| a.meeting.heard.contains(text.trim()));
    }

    fn says(&mut self, text: &str) {
        says(&mut self.w, &self.gemini, &mut self.mic, text);
    }

    /// La persona lo dice sin que la otra haya acabado: se sabe, pero aún no tiene sitio.
    fn says_meanwhile(&mut self, text: &str) {
        let own = json!({ "inputTranscription": { "text": text }, "turnComplete": true });
        self.gemini
            .say(&mut self.mic, json!({ "serverContent": own }));
        self.w.wait("lo que dijo la persona", |a| {
            let heard = a.meeting.heard_log.lock().unwrap();
            heard.transcript(1000).contains(text)
        });
    }

    fn asks_to_answer(&mut self) {
        self.w.app.quick_ask("Responder", "Answer");
        let sent = self.gemini.read(&mut self.ws);
        assert_eq!(sent["realtimeInput"]["text"], "Answer");
    }

    fn starts_answering(&mut self) {
        let answer = json!({ "outputTranscription": { "text": "Diez" } });
        self.gemini
            .say(&mut self.ws, json!({ "serverContent": answer }));
        self.w
            .wait("la respuesta", |a| !a.meeting.answers.is_empty());
    }

    fn summarized(&mut self) {
        self.release.send(()).unwrap();
        self.w.wait("el resumen", |a| a.summaries.is_empty());
    }

    /// Los turnos guardados: lo que dijo la persona y lo que dijo la reunión.
    fn saved(&self) -> Vec<(String, String)> {
        let turns = self.w.saved_sessions()[0].conversation_history.clone();
        turns
            .into_iter()
            .map(|t| (t.user_said, t.transcription))
            .collect()
    }
}

fn turns(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    let owned = |(own, heard): &(&str, &str)| (own.to_string(), heard.to_string());
    expected.iter().map(owned).collect()
}

#[test]
fn the_summary_knows_what_the_person_said_and_when() {
    let mut r = recorded();
    r.hears("¿Quién envía el contrato?");
    r.says("Lo envío yo.");
    r.hears("Perfecto.");
    r.says("El lunes sin falta.");
    // A la vez que habla la otra persona: va detrás de lo que está diciendo.
    r.hears_so_far("Nos vemos entonces");
    r.says_meanwhile("Hasta el lunes.");
    r.w.app.end_session();
    let order = [
        ("", "¿Quién envía el contrato?"),
        ("Lo envío yo.", ""),
        ("", "Perfecto."),
        ("El lunes sin falta.", ""),
        ("", "Nos vemos entonces"),
        ("Hasta el lunes.", ""),
    ];
    assert_eq!(r.saved(), turns(&order));
    r.summarized();
    let requests = r.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let sent = "- ¿quién envía el contrato?\\n- [user said]: lo envío yo.\\n- perfecto.\\n\
                - [user said]: el lunes sin falta.\\n- nos vemos entonces\\n- [user said]: hasta el lunes.\\n";
    assert!(requests[0].contains(sent), "{}", requests[0]);
    drop(requests);
    // El texto que se copia y se guarda en un archivo lleva el resumen y lo que dijo cada uno.
    r.w.click("Historial");
    r.w.wait("el historial", |a| a.history.list.len() == 1);
    let copied = r.w.click(ICON_COPY);
    let [OutputCommand::CopyText(copied)] = &copied[..] else {
        panic!("no se copió");
    };
    for text in [
        "# Contrato\n",
        "> ¿Quién envía el contrato?\n",
        "(Tú)\n\nLo envío yo.\n",
    ] {
        assert!(copied.contains(text), "{copied}");
    }
    r.w.app.history.search = "sin falta".into();
    assert!(r.w.shows("Contrato"), "se encuentra lo que dijo la persona");
}

#[test]
fn a_session_in_which_only_the_person_spoke_is_summarized_too() {
    let mut r = recorded();
    r.says("Mañana envío el contrato.");
    r.w.app.end_session();
    r.summarized();
    let request = r.requests.lock().unwrap()[0].clone();
    assert!(request.contains("- [user said]: mañana envío el contrato.\\n"));
    assert_eq!(r.saved(), turns(&[("Mañana envío el contrato.", "")]));
    assert_eq!(r.w.saved_sessions()[0].title(), Some("Contrato"));
}

/// Terminar antes de que la ventana lea lo último que llegó no lo pierde.
#[test]
fn what_the_person_just_said_is_in_the_history_and_in_the_summary() {
    let mut r = recorded();
    let own = json!({ "inputTranscription": { "text": "Lo envío yo." }, "turnComplete": true });
    r.gemini.say(&mut r.mic, json!({ "serverContent": own }));
    let placed = || {
        let heard = r.w.app.meeting.heard_log.lock().unwrap();
        let placed = heard.own_words().count();
        placed > 0
    };
    for _ in 0..200 {
        if placed() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(own_words(&r.w).is_empty(), "la ventana aún no lo leyó");
    r.w.app.end_session();
    assert_eq!(r.saved(), turns(&[("Lo envío yo.", "")]));
}

#[test]
fn the_microphone_closes_with_the_session_while_it_is_summarized() {
    let mut r = recorded();
    r.says("Lo envío yo.");
    r.w.app.end_session();
    let asking = |a: &App| {
        let mut all = a.summaries.values();
        all.any(|s| matches!(s, Summarizing::Asking(_)))
    };
    assert!(asking(&r.w.app));
    assert!(opened()[0].1.is_stopped());
    assert_eq!(r.w.app.microphone_state(), MicrophoneState::Off);
    // El atajo no lo abre fuera de una sesión, y lo que llegue tarde no se anota.
    let ctx = r.w.ctx.clone();
    r.w.app
        .handle_event(&ctx, crate::events::Ev::Shortcut(Action::ToggleMicrophone));
    let late = json!({ "inputTranscription": { "text": "tarde" }, "turnComplete": true });
    let late = say(&mut r.mic, json!({ "serverContent": late }));
    let late = async { tokio::time::timeout(Duration::from_millis(200), late).await };
    let _ = r.gemini.rt.block_on(late);
    r.w.frame(Vec::new());
    assert!(asking(&r.w.app) && opened().len() == 1);
    r.summarized();
    assert_eq!(r.saved(), turns(&[("Lo envío yo.", "")]));
}

#[test]
fn erasing_everything_takes_both_voices_and_the_summary() {
    let mut r = recorded();
    r.hears("¿Quién envía el contrato?");
    r.says("Lo envío yo.");
    r.w.app.end_session();
    r.summarized();
    let saved = r.w.saved_sessions();
    assert!(saved[0].summary.is_some() && saved[0].conversation_history.len() == 2);
    // Otra resumiéndose y otra en marcha.
    r.ws = live(&mut r.w, &r.gemini);
    speak();
    r.mic = r.gemini.connect().0;
    r.says("Y esto es privado.");
    r.w.app.end_session();
    r.ws = live(&mut r.w, &r.gemini);
    speak();
    r.mic = r.gemini.connect().0;
    r.says("Y esto también.");
    let ctx = r.w.ctx.clone();
    r.w.app.erase_all(&ctx);
    assert!(opened().iter().all(|(_, capture)| capture.is_stopped()));
    let _ = r.release.send(());
    for _ in 0..30 {
        r.w.frame(Vec::new());
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(r.w.saved_sessions().is_empty() && r.w.app.summaries.is_empty());
    assert_eq!(r.w.app.meeting.heard_log.lock().unwrap().closed(), 0);
    assert!(!settings::load_prefs().microphone);
}

/// Lo lanza la otra prueba en su propio proceso, porque termina cerrándolo.
#[cfg(windows)]
#[test]
fn erase_child_process() {
    let Some(sent) = std::env::var_os("COPIAR_ERASE_MICROPHONE_CHILD") else {
        return;
    };
    let mut r = recorded();
    r.w.app.save_prefs();
    r.hears("¿Quién envía el contrato?");
    r.says("Lo envío yo.");
    r.w.wait("el guardado", |_| !history::load_sessions().is_empty());
    std::fs::write(&sent, crate::testing::data_dir().to_str().unwrap()).unwrap();
    let ctx = r.w.ctx.clone();
    r.w.app
        .handle_event(&ctx, crate::events::Ev::Shortcut(Action::EmergencyErase));
    panic!("la app sigue abierta");
}

#[cfg(windows)]
#[test]
fn the_emergency_erase_takes_both_voices() {
    let dir = crate::testing::TempDir::new();
    let file = dir.join("carpeta");
    let child = "tests::microphone::erase_child_process";
    let out = crate::testing::child_test(child, "COPIAR_ERASE_MICROPHONE_CHILD", &file)
        .env("TEMP", &*dir)
        .env("TMP", &*dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let data = std::path::PathBuf::from(std::fs::read_to_string(&file).unwrap());
    assert!(data.starts_with(&*dir));
    let left = std::fs::read_dir(&data).unwrap().flatten();
    let left: Vec<_> = left.map(|e| e.file_name()).collect();
    assert_eq!(left, ["config.json"], "ni historial ni preferencias");
}
