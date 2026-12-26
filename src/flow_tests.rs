//! Los flujos principales sobre la app entera, sin ventana, bandeja, atajos, audio ni pantalla reales.
use crate::testing::{accept_at, app_data, http_server, plain, read, refuse, say, AppData, Server};
use crate::{
    app::*, attachments, gemini, history, i18n::Lang, models, profiles, settings, status::Status,
    system::System,
};
use eframe::egui::{self, Event, FullOutput, PointerButton, Pos2, RawInput, Rect, Shape, Vec2};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const SMALLEST: Vec2 = Vec2::new(800.0, 460.0);
const SESSION: Vec2 = Vec2::new(420.0, 340.0);

struct Window {
    app: App,
    ctx: egui::Context,
    size: Vec2,
    frames: u32,
    data: AppData,
}

impl Window {
    fn open(google: gemini::Endpoint) -> Self {
        Self::open_with(google, |_| {})
    }

    /// `prepare` deja en disco los datos con los que se abre la app.
    fn open_with(google: gemini::Endpoint, prepare: impl FnOnce(&AppData)) -> Self {
        let data = app_data();
        prepare(&data);
        let ctx = egui::Context::default();
        let app = App::new(&ctx, |_, _, _, _| System::fake(google));
        let mut window = Self {
            app,
            ctx,
            size: SMALLEST,
            frames: 0,
            data,
        };
        window.frame(Vec::new());
        window
    }

    /// Lista para empezar una sesión: con clave, conectada y con modelo.
    fn ready(google: gemini::Endpoint) -> Self {
        let mut w = Self::open(google);
        w.app.config.onboarded = true;
        w.app.creds.api_key = "k-uno".into();
        w.app.config.gemini_live_model = "modelo".into();
        w.app.test = TestState::Ok;
        w
    }

    fn frame(&mut self, events: Vec<Event>) -> FullOutput {
        self.frames += 1;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(f64::from(self.frames) * 0.2), // las animaciones ya terminaron
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        app.tick(&self.ctx);
        let mut out = self.ctx.run_ui(input, |ui| app.paint(ui));
        out.textures_delta.clear();
        out
    }

    /// La pantalla ya asentada (los desplazamientos y las medidas necesitan varios fotogramas).
    fn shapes(&mut self) -> Vec<Shape> {
        for _ in 0..5 {
            self.frame(Vec::new());
        }
        let out = self.frame(Vec::new());
        out.shapes.into_iter().map(|s| s.shape).collect()
    }

    fn texts(&mut self) -> Vec<(String, Rect)> {
        texts_in(&self.shapes())
    }

    fn shows(&mut self, text: &str) -> bool {
        self.texts().iter().any(|(t, _)| t.contains(text))
    }

    /// Pulsa el texto exacto, como lo haría la persona.
    fn click(&mut self, text: &str) {
        let texts = self.texts();
        let Some((_, rect)) = texts.iter().rfind(|(t, _)| t == text) else {
            panic!("no se ve «{text}» en {:?}", names(&texts));
        };
        let pos = rect.center();
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(pos)]);
        self.frame(vec![button(true)]);
        self.frame(vec![button(false)]);
        self.frame(vec![Event::PointerGone]);
    }

    /// Deja pasar fotogramas hasta que se cumpla `done`.
    fn wait(&mut self, what: &str, done: impl Fn(&App) -> bool) {
        let started = Instant::now();
        while !done(&self.app) {
            assert!(
                started.elapsed() < Duration::from_secs(15),
                "no llegó: {what} (estado: {:?})",
                self.app.meeting.status
            );
            self.frame(Vec::new());
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn saved_sessions(&self) -> Vec<history::Session> {
        history::load_sessions()
    }
}

fn names(texts: &[(String, Rect)]) -> Vec<&str> {
    texts.iter().map(|(t, _)| t.as_str()).collect()
}

fn texts_in(shapes: &[Shape]) -> Vec<(String, Rect)> {
    let mut found = Vec::new();
    shapes.iter().for_each(|s| collect_texts(s, &mut found));
    found
}

fn collect_texts(shape: &Shape, out: &mut Vec<(String, Rect)>) {
    match shape {
        Shape::Text(t) => out.push((t.galley.text().to_string(), t.visual_bounding_rect())),
        Shape::Vec(list) => list.iter().for_each(|s| collect_texts(s, out)),
        _ => {}
    }
}

/// Todo lo pintado, en texto: sirve para comparar una pantalla antes y después de un cambio.
fn describe(shape: &Shape, out: &mut String) {
    match shape {
        Shape::Noop => {}
        Shape::Vec(list) => list.iter().for_each(|s| describe(s, out)),
        Shape::Text(t) => {
            let looks: Vec<_> = t
                .galley
                .job
                .sections
                .iter()
                .map(|s| (&s.format.font_id, s.format.color, s.format.background))
                .collect();
            out.push_str(&format!(
                "texto {:?} {:?} {:?} {:?} {} {looks:?}\n",
                t.galley.text(),
                t.visual_bounding_rect(),
                t.fallback_color,
                t.override_text_color,
                t.opacity_factor,
            ));
        }
        Shape::Mesh(m) => out.push_str(&format!("malla {:?}\n", m.calc_bounds())),
        other => out.push_str(&format!("{other:?}\n")),
    }
}

/// Un servicio al que no se llega: nada de lo que se prueba con él debe salir a la red.
fn nowhere() -> gemini::Endpoint {
    gemini::Endpoint {
        live: "ws://127.0.0.1:1".into(),
        http: "http://127.0.0.1:1".into(),
        idle: Duration::from_millis(500),
    }
}

/// El otro lado de la sesión: un Gemini local al que se le dicta qué contestar.
struct Gemini {
    rt: tokio::runtime::Runtime,
    listener: tokio::net::TcpListener,
}

impl Gemini {
    fn new() -> (Self, gemini::Endpoint) {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let listener = rt
            .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
            .unwrap();
        let endpoint = gemini::Endpoint {
            live: format!("ws://{}", listener.local_addr().unwrap()),
            ..nowhere()
        };
        (Self { rt, listener }, endpoint)
    }

    /// Acepta la conexión y su configuración. Devuelve también la clave con la que llegó.
    fn connect(&self) -> (Server, String, Value) {
        self.rt.block_on(async {
            let (mut ws, uri) = accept_at(&self.listener).await;
            let setup = read(&mut ws).await;
            say(&mut ws, json!({ "setupComplete": {} })).await;
            let key = uri.split("key=").nth(1).unwrap_or_default().to_string();
            (ws, key, setup)
        })
    }

    fn say(&self, ws: &mut Server, value: Value) {
        self.rt.block_on(say(ws, value));
    }

    fn read(&self, ws: &mut Server) -> Value {
        self.rt.block_on(read(ws))
    }

    /// Una pregunta oída y su respuesta completa.
    fn answer(&self, ws: &mut Server, heard: &str, reply: &str) {
        self.say(
            ws,
            json!({ "serverContent": { "inputTranscription": { "text": heard } } }),
        );
        self.say(
            ws,
            json!({ "serverContent": { "outputTranscription": { "text": reply } } }),
        );
        self.say(
            ws,
            json!({ "serverContent": { "generationComplete": true, "turnComplete": true } }),
        );
    }
}

/// Nombre, tamaño de la ventana, cómo se llega y un texto que debe verse.
type Screen = (&'static str, Vec2, fn(&mut App), &'static str);

/// Deja cada pantalla lista para verla, siempre con los mismos datos.
fn screens() -> Vec<Screen> {
    fn history(app: &mut App) {
        app.history.list = demo_sessions();
        for (i, s) in app.history.list.iter_mut().enumerate() {
            s.created_at = 1_700_000_000_000 + i as u64 * 86_400_000;
            for t in &mut s.conversation_history {
                t.timestamp = s.created_at;
            }
            for a in &mut s.screen_analysis_history {
                a.timestamp = s.created_at;
            }
        }
        app.view = View::History;
    }
    fn connected(app: &mut App) {
        app.test = TestState::Ok;
        app.models = vec!["modelo-a".into(), "modelo-b".into()];
        app.config.gemini_live_model = "modelo-a".into();
    }
    fn live(app: &mut App) {
        let answers = &mut app.meeting.answers;
        answers.put(1, "¿Qué experiencia tienes?", "Primera".into());
        answers.put(2, "¿Y en la nube?", "**Resumen**\n\n- Uno\n- `dos`".into());
        app.view = View::Assistant;
    }
    vec![
        (
            "bienvenida",
            SMALLEST,
            |a| a.config.onboarded = false,
            "Comenzar",
        ),
        (
            "inicio-sin-clave",
            SMALLEST,
            |_| {},
            "Conecta tu clave de Gemini",
        ),
        (
            "inicio-verificando",
            SMALLEST,
            |a| a.test = TestState::Testing,
            "Verificando conexión...",
        ),
        (
            "inicio-error",
            SMALLEST,
            |a| a.test = TestState::Err("x".into()),
            "No se pudo conectar",
        ),
        (
            "inicio-paso-1",
            Vec2::new(1000.0, 640.0),
            connected,
            "Perfil",
        ),
        (
            "inicio-paso-2",
            Vec2::new(1000.0, 640.0),
            |a| {
                connected(a);
                a.home.step = 1;
                a.attachments = vec![attachments::Attachment {
                    name: "curriculum.pdf".into(),
                    text: "Hola".into(),
                    bytes: 2048,
                    ..Default::default()
                }];
            },
            "Instrucciones personalizadas",
        ),
        (
            "conexion",
            SMALLEST,
            |a| a.view = View::Connection,
            "Cómo conectar",
        ),
        (
            "conexion-claves",
            Vec2::new(1000.0, 900.0),
            |a| {
                connected(a);
                a.view = View::Connection;
                a.creds.extra = vec![
                    settings::ExtraKey {
                        name: "Trabajo".into(),
                        ..Default::default()
                    },
                    Default::default(),
                ];
                a.keys.open = Some(0);
                a.evals.progress = Some((3, 12));
            },
            "Trabajo",
        ),
        (
            "historial-vacio",
            SMALLEST,
            |a| a.view = View::History,
            "Historial",
        ),
        (
            "historial",
            SMALLEST,
            history,
            "3 mensajes · 1 de pantalla · Entrevista",
        ),
        (
            "historial-borrar",
            SMALLEST,
            |a| {
                history(a);
                a.history.confirm_row = Some("1".into());
            },
            "Borrar",
        ),
        (
            "detalle",
            Vec2::new(1000.0, 640.0),
            |a| {
                history(a);
                a.history.selected = Some(0);
            },
            "Conversación (3)",
        ),
        (
            "detalle-pantalla",
            Vec2::new(1000.0, 640.0),
            |a| {
                history(a);
                a.history.selected = Some(0);
                a.history.tab = HistoryTab::Screen;
                a.history.confirm_item = Some((HistoryTab::Screen, 0));
            },
            "Pantalla (1)",
        ),
        (
            "perfiles",
            Vec2::new(1000.0, 900.0),
            |a| {
                a.view = View::Profiles;
                a.profiles = vec![
                    profiles::CustomProfile {
                        id: "1".into(),
                        name: "Soporte".into(),
                        instructions: "Pasos cortos".into(),
                    },
                    profiles::CustomProfile {
                        id: "2".into(),
                        name: "Clase".into(),
                        instructions: "En inglés".into(),
                    },
                ];
                a.profile.confirm_delete = Some("2".into());
            },
            "Soporte",
        ),
        (
            "perfiles-editar",
            Vec2::new(1000.0, 900.0),
            |a| {
                a.view = View::Profiles;
                a.profile.form = Some(ProfileForm {
                    id: None,
                    name: "Nuevo".into(),
                    instructions: "Hola".into(),
                });
                a.profile.error = Some("Write the instructions.");
            },
            "Guardar",
        ),
        (
            "ajustes",
            Vec2::new(1000.0, 1800.0),
            |a| a.view = View::Settings,
            "Icono de la app",
        ),
        (
            "ajustes-minima",
            SMALLEST,
            |a| a.view = View::Settings,
            "Captura",
        ),
        (
            "ajustes-borrar",
            Vec2::new(1000.0, 1800.0),
            |a| {
                a.view = View::Settings;
                a.confirm_delete_all = true;
            },
            "No se puede deshacer.",
        ),
        (
            "atajos",
            Vec2::new(1000.0, 800.0),
            |a| a.view = View::Help,
            "Ctrl",
        ),
        (
            "atajos-capturando",
            Vec2::new(1000.0, 800.0),
            |a| {
                a.view = View::Help;
                a.capturing_keybind = Some("moveUp".into());
            },
            "Presiona las teclas...",
        ),
        ("sesion", Vec2::new(560.0, 420.0), live, "2 / 2"),
        ("sesion-ancha", Vec2::new(1000.0, 640.0), live, "Capturar"),
        (
            "sesion-minima",
            SESSION,
            |a| {
                live(a);
                a.meeting.answers = Answers::default();
                a.click_through = true;
                a.meeting.status = Status::Error("Something went wrong. Try again.");
            },
            "Error: Algo salió mal",
        ),
    ]
}

#[test]
fn every_screen_opens_in_both_themes_and_languages() {
    let dump = crate::dev::dev_var("COPIAR_SHAPES").map(std::path::PathBuf::from);
    for (name, size, prepare, expected) in screens() {
        for (theme, lang) in [("dark", Lang::Es), ("light", Lang::En)] {
            let mut w = Window::open(nowhere());
            w.app.config.onboarded = true;
            w.app.prefs.theme = theme.into();
            w.app.apply_theme(&w.ctx.clone());
            w.app.lang = lang;
            w.size = size;
            prepare(&mut w.app);
            let shapes = w.shapes();
            if lang == Lang::Es {
                let texts = texts_in(&shapes);
                assert!(
                    texts.iter().any(|(t, _)| t.contains(expected)),
                    "{name}: falta «{expected}» en {:?}",
                    names(&texts)
                );
            }
            if let Some(dir) = &dump {
                let mut text = String::new();
                shapes.iter().for_each(|s| describe(s, &mut text));
                std::fs::write(dir.join(format!("{name}-{theme}.txt")), text).unwrap();
            }
        }
    }
}

#[test]
fn the_menu_opens_each_screen() {
    let mut w = Window::ready(nowhere());
    for (entry, title) in [
        ("Perfiles", "Mis perfiles"),
        ("Conexión", "Más claves (una por cuenta)"),
        (
            "Historial",
            "Aún no hay sesiones. Inicia una desde Comenzar.",
        ),
        ("Configuración", "Captura"),
        ("Atajos", "Mover ventana arriba"),
        ("Comenzar", "Idioma de la reunión"),
    ] {
        w.click(entry);
        w.wait("el historial", |a| !a.history.loading);
        assert!(w.shows(title), "{entry}: no se ve «{title}»");
    }
}

#[test]
fn a_session_is_heard_answered_saved_and_ended() {
    let (gemini, google) = Gemini::new();
    let mut w = Window::ready(google);
    w.click("Iniciar ahora");
    let (mut ws, key, _) = gemini.connect();
    assert_eq!(key, "k-uno");
    w.wait("la conexión", |a| a.meeting.status == Status::Connected);
    gemini.answer(
        &mut ws,
        "¿Cuántos años tienes de experiencia?",
        "Cuatro años.",
    );
    w.wait("la respuesta guardada", |a| {
        a.meeting
            .record
            .as_ref()
            .is_some_and(|s| s.conversation_history.len() == 1)
    });
    assert!(w.shows("Cuatro años."));
    w.app.end_session();
    assert!(w.app.live.is_none() && w.app.view == View::Home);
    let saved = w.saved_sessions();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].conversation_history[0].ai_response, "Cuatro años.");
}

#[test]
fn ending_halfway_keeps_the_answer_being_written() {
    let (gemini, google) = Gemini::new();
    let mut w = Window::ready(google);
    w.app.start_session();
    let (mut ws, ..) = gemini.connect();
    w.wait("la conexión", |a| a.meeting.status == Status::Connected);
    w.app.quick_ask("Resumir", "Resume");
    assert_eq!(gemini.read(&mut ws)["realtimeInput"]["text"], "Resume");
    gemini.say(
        &mut ws,
        json!({ "serverContent": { "outputTranscription": { "text": "A medias" } } }),
    );
    w.wait("el principio de la respuesta", |a| {
        !a.meeting.answers.is_empty()
    });
    w.app.end_session();
    let saved = w.saved_sessions();
    assert_eq!(saved[0].conversation_history[0].ai_response, "A medias");
}

#[test]
fn a_dropped_connection_comes_back_and_the_session_goes_on() {
    let (gemini, google) = Gemini::new();
    let mut w = Window::ready(google);
    w.app.start_session();
    let (ws, ..) = gemini.connect();
    w.wait("la conexión", |a| a.meeting.status == Status::Connected);
    drop(ws);
    w.wait("el aviso", |a| {
        matches!(a.meeting.status, Status::Reconnecting { .. })
    });
    let (mut ws, key, _) = gemini.connect();
    assert_eq!(key, "k-uno");
    w.wait("la reconexión", |a| {
        a.meeting.status == Status::Reconnected
    });
    gemini.answer(&mut ws, "¿Sigues ahí conmigo ahora?", "Aquí sigo.");
    w.wait("la respuesta", |a| {
        a.meeting
            .answers
            .current()
            .is_some_and(|x| x.text == "Aquí sigo.")
    });
}

#[test]
fn a_spent_key_gives_way_to_the_next_one_and_says_so() {
    let (gemini, google) = Gemini::new();
    let mut w = Window::ready(google);
    w.app.creds.extra = vec![settings::ExtraKey {
        name: "Trabajo".into(),
        api_key: "k-dos".into(),
        model: String::new(),
    }];
    w.app.start_session();
    let (mut ws, ..) = gemini.connect();
    w.wait("la conexión", |a| a.meeting.status == Status::Connected);
    gemini
        .rt
        .block_on(refuse(&mut ws, "You exceeded your current quota"));
    let (_ws, key, _) = gemini.connect();
    assert_eq!(key, "k-dos");
    w.wait("el cambio de clave", |a| {
        a.meeting.key_in_use.as_deref() == Some("Trabajo")
    });
    assert!(w.shows("Trabajo"));
}

#[test]
fn erasing_everything_leaves_nothing_on_disk_nor_on_screen() {
    let (gemini, google) = Gemini::new();
    let mut w = Window::ready(google);
    w.app.start_session();
    let (mut ws, ..) = gemini.connect();
    w.wait("la conexión", |a| a.meeting.status == Status::Connected);
    gemini.answer(&mut ws, "¿Cuántos años tienes de experiencia?", "Cuatro.");
    w.wait("la respuesta", |a| !a.meeting.answers.is_empty());
    w.app.prefs.custom_prompt = "Mi currículum".into();
    w.app.prefs_dirty = Some(Instant::now());
    w.app.creds_dirty = Some(Instant::now());
    let ctx = w.ctx.clone();
    w.app.erase_all(&ctx);
    for _ in 0..20 {
        w.frame(Vec::new());
        std::thread::sleep(Duration::from_millis(50)); // más que la pausa de guardado
    }
    assert!(w.saved_sessions().is_empty());
    assert!(settings::load_credentials().api_key.is_empty());
    assert!(settings::load_prefs().custom_prompt.is_empty());
    assert!(w.app.meeting.answers.is_empty() && w.app.creds.api_key.is_empty());
    let left: Vec<_> = walk(&w.data.dir);
    assert!(left.iter().all(|t| !t.contains("k-uno")), "{left:?}");
}

/// El contenido de todos los archivos de la carpeta.
fn walk(dir: &std::path::Path) -> Vec<String> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        if entry.path().is_dir() {
            out.extend(walk(&entry.path()));
        } else {
            let bytes = std::fs::read(entry.path()).unwrap();
            out.push(String::from_utf8_lossy(&bytes).into_owned());
        }
    }
    out
}

#[test]
fn testing_the_key_loads_the_models_and_remembers_it() {
    let body = r#"{"models":[{"name":"models/gemini-9-flash-live","supportedGenerationMethods":["bidiGenerateContent"]},{"name":"models/gemini-9-flash","supportedGenerationMethods":["generateContent"]}]}"#;
    let (http, _) = http_server(move |_| plain("200 OK", "application/json", body));
    let mut w = Window::open(gemini::Endpoint { http, ..nowhere() });
    w.app.config.onboarded = true;
    w.app.creds.api_key = " k-uno ".into();
    w.app.view = View::Connection;
    w.click("Probar conexión");
    w.wait("la lista de modelos", |a| a.test == TestState::Ok);
    assert_eq!(w.app.models, ["gemini-9-flash-live"]);
    assert_eq!(w.app.vision_models, ["gemini-9-flash"]);
    assert_eq!(settings::load_credentials().api_key.trim(), "k-uno");
    assert_eq!(models::load_models().unwrap().live, ["gemini-9-flash-live"]);
}

#[test]
fn a_saved_session_is_found_opened_and_deleted() {
    let mut w = Window::open_with(nowhere(), |_| {
        let mut s = demo_sessions().remove(0);
        s.session_id = "7".into();
        history::save_session(&s);
    });
    w.app.config.onboarded = true;
    w.click("Historial");
    w.wait("el historial", |a| a.history.list.len() == 1);
    w.app.history.selected = Some(0);
    assert!(w.shows("Detalle de la sesión"));
    w.app.history.selected = None;
    w.app.history.confirm_row = Some("7".into());
    w.click("Borrar");
    assert!(w.app.history.list.is_empty() && w.saved_sessions().is_empty());
}
