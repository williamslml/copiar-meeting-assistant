//! La app en una ventana de prueba y el Gemini local con el que habla.
use crate::testing::{accept_at, app_data, paint, read, refuse, say, AppData, Server};
use crate::{app::*, gemini, history, system::System};
use eframe::egui::{self, Event, FullOutput, PointerButton, Pos2, RawInput, Rect, Shape, Vec2};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub struct Window {
    pub app: App,
    pub ctx: egui::Context,
    pub size: Vec2,
    /// El tema de Windows, que la app no debe seguir.
    pub windows_theme: Option<egui::Theme>,
    frames: u32,
    pub data: AppData,
}

impl Drop for Window {
    /// Espera al guardado en marcha: si no, escribiría en los datos de la prueba siguiente.
    fn drop(&mut self) {
        self.app.end_session();
    }
}

impl Window {
    pub fn open(google: gemini::Endpoint) -> Self {
        Self::open_with(google, |_| {})
    }

    /// `prepare` deja en disco los datos con los que se abre la app.
    pub fn open_with(google: gemini::Endpoint, prepare: impl FnOnce(&AppData)) -> Self {
        Self::open_on(System::fake(google), prepare)
    }

    pub fn open_on(system: System, prepare: impl FnOnce(&AppData)) -> Self {
        let data = app_data();
        prepare(&data);
        let ctx = egui::Context::default();
        let app = App::new(&ctx, |_, _, _, _| system).unwrap();
        let mut window = Self {
            app,
            ctx,
            size: MIN_SIZE,
            windows_theme: None,
            frames: 0,
            data,
        };
        window.frame(Vec::new());
        window
    }

    /// Lista para empezar una sesión: con clave, conectada y con modelo.
    pub fn ready(google: gemini::Endpoint) -> Self {
        let mut w = Self::open(google);
        w.app.config.onboarded = true;
        w.app.creds.api_key = "k-uno".into();
        w.app.config.gemini_live_model = "modelo".into();
        w.app.test = TestState::Ok;
        w
    }

    pub fn frame(&mut self, events: Vec<Event>) -> FullOutput {
        self.run(events, Default::default())
    }

    /// La persona cierra la ventana.
    pub fn close(&mut self) {
        let window = egui::ViewportInfo {
            events: vec![egui::ViewportEvent::Close],
            ..Default::default()
        };
        self.run(Vec::new(), window);
        // La app atiende el cierre con lo que llegó en el fotograma anterior.
        self.app.tick(&self.ctx);
    }

    fn run(&mut self, events: Vec<Event>, window: egui::ViewportInfo) -> FullOutput {
        self.frames += 1;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(f64::from(self.frames) * 0.2), // las animaciones ya terminaron
            events,
            system_theme: self.windows_theme,
            viewports: std::iter::once((egui::ViewportId::ROOT, window)).collect(),
            ..Default::default()
        };
        let app = &mut self.app;
        app.tick(&self.ctx);
        paint(&self.ctx, input, |ui| app.paint(ui))
    }

    /// La pantalla ya asentada (los desplazamientos y las medidas necesitan varios fotogramas).
    pub fn shapes(&mut self) -> Vec<Shape> {
        for _ in 0..5 {
            self.frame(Vec::new());
        }
        let out = self.frame(Vec::new());
        out.shapes.into_iter().map(|s| s.shape).collect()
    }

    pub fn texts(&mut self) -> Vec<(String, Rect)> {
        texts_in(&self.shapes())
    }

    pub fn shows(&mut self, text: &str) -> bool {
        self.texts().iter().any(|(t, _)| t.contains(text))
    }

    /// Pulsa el texto exacto, como lo haría la persona. Devuelve lo que se pidió al sistema (copiar, abrir).
    pub fn click(&mut self, text: &str) -> Vec<egui::OutputCommand> {
        let texts = self.texts();
        let Some((_, rect)) = texts.iter().rfind(|(t, _)| t == text) else {
            panic!("no se ve «{text}» en {:?}", names(&texts));
        };
        self.click_at(rect.center())
    }

    pub fn click_at(&mut self, pos: Pos2) -> Vec<egui::OutputCommand> {
        self.press_at(pos, PointerButton::Primary)
            .platform_output
            .commands
    }

    pub fn press_at(&mut self, pos: Pos2, button: PointerButton) -> FullOutput {
        let button = |pressed| Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(pos)]);
        self.frame(vec![button(true)]);
        let released = self.frame(vec![button(false)]);
        self.frame(vec![Event::PointerGone]);
        released
    }

    /// Deja pasar fotogramas hasta que se cumpla `done`.
    pub fn wait(&mut self, what: &str, done: impl Fn(&App) -> bool) {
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

    pub fn saved_sessions(&self) -> Vec<history::Session> {
        history::load_sessions()
    }
}

pub fn names(texts: &[(String, Rect)]) -> Vec<&str> {
    texts.iter().map(|(t, _)| t.as_str()).collect()
}

pub fn texts_in(shapes: &[Shape]) -> Vec<(String, Rect)> {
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

/// Un servicio al que no se llega: nada de lo que se prueba con él debe salir a la red.
pub fn nowhere() -> gemini::Endpoint {
    gemini::Endpoint {
        live: "ws://127.0.0.1:1".into(),
        http: "http://127.0.0.1:1".into(),
        idle: Duration::from_millis(500),
    }
}

/// El otro lado de la sesión: un Gemini local al que se le dicta qué contestar.
pub struct Gemini {
    pub rt: tokio::runtime::Runtime,
    listener: tokio::net::TcpListener,
}

impl Gemini {
    pub fn new() -> (Self, gemini::Endpoint) {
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
    pub fn connect(&self) -> (Server, String, Value) {
        self.rt.block_on(async {
            let (mut ws, uri) = accept_at(&self.listener).await;
            let setup = read(&mut ws).await;
            say(&mut ws, json!({ "setupComplete": {} })).await;
            let key = uri.split("key=").nth(1).unwrap_or_default().to_string();
            (ws, key, setup)
        })
    }

    /// Acepta la conexión y la rechaza por `why` antes de que llegue a servir.
    pub fn refuse_next(&self, why: &str) {
        self.rt.block_on(async {
            let (mut ws, _) = accept_at(&self.listener).await;
            read(&mut ws).await;
            refuse(&mut ws, why).await;
        });
    }

    pub fn say(&self, ws: &mut Server, value: Value) {
        self.rt.block_on(say(ws, value));
    }

    pub fn read(&self, ws: &mut Server) -> Value {
        self.rt.block_on(read(ws))
    }

    /// Una pregunta oída y su respuesta completa.
    pub fn answer(&self, ws: &mut Server, heard: &str, reply: &str) {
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
