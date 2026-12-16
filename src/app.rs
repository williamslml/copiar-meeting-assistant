use crate::{
    appicon, attachments,
    audio::{self, Capture},
    bench,
    core::{Action, Emitter, Ev, SharedHeard},
    gemini::{self, Cmd, Session, SessionParams},
    i18n::Lang,
    keys,
    logo::Logo,
    platform, profiles, prompts, screen, store,
    theme::{self, Palette},
    tray,
    vision::{self, ScreenMode},
};
use eframe::egui::{self, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use futures_util::StreamExt;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tray_icon::{
    menu::{MenuEvent, MenuId},
    MouseButton, MouseButtonState, TrayIcon, TrayIconEvent,
};

pub const SIDEBAR_W: f32 = 200.0;
/// Alto de la cabecera (icono a la izquierda, minimizar y cerrar a la derecha).
pub const TOP_BAR_H: f32 = 44.0;
const RESIZE_MARGIN: f32 = 8.0;
/// Las esquinas son más fáciles de agarrar que los bordes.
const RESIZE_CORNER: f32 = 18.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    Home,
    Connection,
    History,
    Settings,
    Help,
    Profiles,
    Assistant,
}

#[derive(Clone, PartialEq)]
pub enum TestState {
    Idle,
    Testing,
    Ok,
    Err(String),
}

pub struct Live {
    pub session: Session,
    pub capture: Option<Capture>,
    pub started: Instant,
}

/// Prueba de audio en curso.
pub struct AudioTest {
    pub capture: Capture,
    rx: tokio::sync::mpsc::UnboundedReceiver<Cmd>,
    started: Instant,
    peak: f32,
}

pub struct App {
    pub rt: tokio::runtime::Runtime,
    pub em: Emitter,
    rx: Receiver<Ev>,
    pub config: store::Config,
    pub creds: store::Credentials,
    pub prefs: store::Preferences,
    pub models: Vec<String>,
    pub vision_model: Option<String>,
    /// Modelos para capturas, por orden: si uno falla se prueba el siguiente.
    pub vision_models: Vec<String>,
    /// Resultados de las pruebas de cada modelo y progreso de la evaluación (hechos, total).
    pub evals: Vec<bench::Eval>,
    pub evaluating: Option<(usize, usize)>,
    pub eval_note: String,
    /// Altura del contenido del paso 1 y del cuadro de instrucciones (para que el paso 2 mida lo mismo).
    pub step_height: f32,
    pub instructions_height: f32,
    /// Prueba de audio en curso (antes de la reunión) y su resultado: ¿se oyó algo?
    pub audio_test: Option<AudioTest>,
    pub audio_result: Option<audio::AudioCheck>,
    pub show_key: bool,
    pub step: u8,
    pub heard_log: SharedHeard,
    pub screen_mode: Arc<std::sync::atomic::AtomicU8>,
    pub analyze_started: Option<Instant>,
    pub last_frame: Option<Instant>,
    pub simulating: bool,
    pub sim_start: Instant,
    pub toast: Option<(String, Instant)>,
    was_live: bool,
    saved_win: Option<(Vec2, Pos2)>,
    last_win_save: Instant,
    pub win_right: f32,
    pub test: TestState,
    pub attachments: Vec<attachments::Attachment>,
    pub attach_msg: String,
    pub keybinds: store::Keybinds,
    pub lang: Lang,
    pub pal: Palette,
    pub view: View,
    pub logo: Logo,
    // Bienvenida
    // Inicio
    pub key_error_until: Option<Instant>,
    // Sesión en vivo
    pub live: Option<Live>,
    pub responses: Vec<String>,
    /// Identificador de cada respuesta, para actualizar la suya y no otra.
    response_ids: Vec<u64>,
    /// Sube al empezar o terminar una sesión: lo que llegue de la anterior se descarta.
    session_no: Arc<AtomicU64>,
    /// Pruebas de modelos en curso (se cortan al empezar una reunión para no gastar su cuota).
    eval_task: Option<tokio::task::AbortHandle>,
    pub questions: Vec<String>,
    pub heard: String,
    pub cur: usize,
    pub status: String,
    pub analyzing: bool,
    pub text_input: String,
    pub pending_scroll: f32,
    pub click_through: bool,
    pub current_session: Option<store::Session>,
    // Historial
    pub sessions: Vec<store::Session>,
    pub selected_session: Option<usize>,
    pub hist_tab: u8,
    pub search: String,
    // Ajustes
    pub capturing_keybind: Option<String>,
    pub confirm_delete_all: bool,
    /// Borrado pendiente de confirmar: una sesión de la lista (por id) o una reunión del detalle (pestaña, posición).
    pub confirm_delete_row: Option<String>,
    // Perfiles propios
    pub profiles: Vec<profiles::CustomProfile>,
    /// Perfil que se está creando o editando: (id si ya existe, nombre, instrucciones).
    pub profile_edit: Option<(Option<String>, String, String)>,
    pub profile_error: Option<&'static str>,
    pub confirm_delete_profile: Option<String>,
    pub confirm_delete_item: Option<(u8, usize)>,
    pub settings_msg: String,
    // Sistema
    applied_capture: Option<bool>,
    applied_click_through: bool,
    tray: TrayIcon,
    pub icon_tiles: Vec<(appicon::Style, egui::TextureHandle)>,
    pub header_icon: Option<(appicon::Style, egui::TextureHandle)>,
    icons_dirty: bool,
    hotkeys: GlobalHotKeyManager,
    registered: Vec<global_hotkey::hotkey::HotKey>,
    hotkey_map: Arc<Mutex<HashMap<u32, Action>>>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        store::seal_old_files();
        let config = store::load_config();
        let creds = store::load_credentials();
        let prefs = store::load_prefs();
        let keybinds = store::load_keybinds();
        let lang = if prefs.ui_language == "en" {
            Lang::En
        } else {
            Lang::Es
        };
        let pal = theme::palette(&prefs.theme);
        crate::ui::setup(&cc.egui_ctx);
        theme::apply(&cc.egui_ctx, &pal);
        crate::ui::style(&cc.egui_ctx, &pal);

        let (tx, rx) = channel();
        let em = Emitter::new(tx, cc.egui_ctx.clone());
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("runtime");
        let (_, tray_style) = appicon::effective(
            appicon::Style::from_key(&prefs.app_icon),
            appicon::Target::from_key(&prefs.icon_target),
        );
        let (tray, quit_id) = tray::create(lang, tray_style);

        spawn_tray_listener(quit_id.clone(), cc.egui_ctx.clone(), em.clone());
        let hotkeys = GlobalHotKeyManager::new().expect("atajos globales");
        let hotkey_map = Arc::new(Mutex::new(HashMap::new()));
        spawn_hotkey_listener(hotkey_map.clone(), em.clone());

        let mut app = Self {
            rt,
            em,
            rx,
            config,
            creds,
            prefs,
            models: Vec::new(),
            vision_model: None,
            vision_models: Vec::new(),
            evals: bench::load(),
            evaluating: None,
            eval_note: String::new(),
            step_height: 423.0,
            instructions_height: 130.0,
            audio_test: None,
            audio_result: None,
            show_key: false,
            step: 0,
            heard_log: SharedHeard::default(),
            screen_mode: Arc::new(std::sync::atomic::AtomicU8::new(0)),
            analyze_started: None,
            last_frame: None,
            simulating: false,
            sim_start: Instant::now(),
            toast: None,
            was_live: false,
            saved_win: None,
            last_win_save: Instant::now(),
            win_right: 0.0,
            test: TestState::Idle,
            attachments: attachments::load(),
            attach_msg: String::new(),
            keybinds,
            lang,
            pal,
            view: View::Home,
            logo: Logo::load(),
            key_error_until: None,
            live: None,
            responses: Vec::new(),
            response_ids: Vec::new(),
            session_no: Default::default(),
            eval_task: None,
            questions: Vec::new(),
            heard: String::new(),
            cur: 0,
            status: String::new(),
            analyzing: false,
            text_input: String::new(),
            pending_scroll: 0.0,
            click_through: false,
            current_session: None,
            sessions: Vec::new(),
            selected_session: None,
            hist_tab: 0,
            search: String::new(),
            capturing_keybind: None,
            confirm_delete_all: false,
            confirm_delete_row: None,
            profiles: profiles::load(),
            profile_edit: None,
            profile_error: None,
            confirm_delete_profile: None,
            confirm_delete_item: None,
            settings_msg: String::new(),
            applied_capture: None,
            applied_click_through: false,
            tray,
            icon_tiles: Vec::new(),
            header_icon: None,
            icons_dirty: true, // al abrir también se aplica el icono elegido (el grande de la barra de tareas)
            hotkeys,
            registered: Vec::new(),
            hotkey_map,
        };
        app.register_hotkeys();
        // Con una clave guardada se abre ya conectado (con la lista de la última vez) y se comprueba por detrás;
        // solo se avisa si algo falla.
        if !app.creds.api_key.trim().is_empty() {
            if let Some(saved) = store::load_models() {
                app.vision_model = gemini::pick_vision_model(&saved.vision);
                app.vision_models = gemini::vision_candidates(&saved.vision);
                app.models = saved.live;
                app.test = TestState::Ok;
            }
            app.verify_key();
        }
        // Opciones de desarrollo para revisar la interfaz sin sesión real.
        if let Some(t) = crate::dev_var("COPIAR_THEME") {
            app.prefs.theme = t;
            app.pal = theme::palette(&app.prefs.theme);
            theme::apply(&cc.egui_ctx, &app.pal);
            crate::ui::style(&cc.egui_ctx, &app.pal);
        }
        if crate::dev_var("COPIAR_CONNECTED").is_some() {
            app.test = TestState::Ok;
            app.models = vec![
                "modelo-de-ejemplo-a".into(),
                "modelo-de-ejemplo-b".into(),
                "modelo-de-ejemplo-c".into(),
            ];
            app.config.gemini_live_model = app.models[0].clone();
            if let Some(done) = crate::dev_var("COPIAR_PREP") {
                app.evaluating = Some((done.parse().unwrap_or(0), 12));
            }
            let sample = |m: &str, correct, hears, sees, ms, error: &str| bench::Eval {
                model: m.into(),
                version: bench::TEST_VERSION,
                compatible: error.is_empty(),
                correct,
                total: 4,
                hears,
                sees,
                latency_ms: ms,
                error: error.into(),
                replies: Vec::new(),
            };
            app.evals = vec![
                sample("modelo-de-ejemplo-a", 4, true, true, 850, ""),
                sample("modelo-de-ejemplo-b", 3, true, true, 1400, ""),
                sample(
                    "modelo-de-ejemplo-c",
                    0,
                    false,
                    false,
                    0,
                    "el modelo no admite respuestas de audio",
                ),
            ];
        }
        if let Some(st) = crate::dev_var("COPIAR_STEP") {
            app.step = st.parse().unwrap_or(0);
        }
        if let Some(v) = crate::dev_var("COPIAR_VIEW") {
            app.config.onboarded = v != "onboarding";
            app.view = match v.as_str() {
                "connection" => View::Connection,
                "history" | "history_detail" => {
                    app.sessions = store::load_sessions();
                    if crate::dev_var("COPIAR_DEMO").is_some() {
                        app.sessions = demo_sessions();
                        if v == "history_detail" {
                            app.selected_session = Some(0);
                        }
                    }
                    View::History
                }
                "settings" => View::Settings,
                "profiles" => {
                    if crate::dev_var("COPIAR_DEMO").is_some() {
                        app.profiles = vec![
                            profiles::CustomProfile { id: "1".into(), name: "Soporte técnico".into(), instructions: "Eres agente de soporte técnico. Responde con pasos cortos y claros.".into() },
                            profiles::CustomProfile { id: "2".into(), name: "Clase de inglés".into(), instructions: "Ayúdame a responder en inglés, con frases sencillas y naturales, y explica en español las palabras difíciles que aparezcan en la conversación.".into() },
                        ];
                        if crate::dev_var("COPIAR_EDIT").is_some() {
                            app.profile_edit = Some((None, String::new(), String::new()));
                        }
                    }
                    View::Profiles
                }
                "help" => View::Help,
                "live" => {
                    app.status = "Listening...".into();
                    app.responses = vec!["**Respuesta de ejemplo**\n\n- Primer punto importante\n- Segundo punto con `codigo`\n\nUn párrafo con más texto para ver el interlineado y el ajuste de línea de la interfaz.".into()];
                    View::Assistant
                }
                _ => View::Home,
            };
        }
        app
    }

    pub fn onboarding(&self) -> bool {
        !self.config.onboarded
    }

    pub fn is_live(&self) -> bool {
        self.view == View::Assistant
    }

    // ---------- Persistencia ----------
    pub fn save_prefs(&self) {
        store::save_prefs(&self.prefs);
    }

    pub fn apply_theme(&mut self, ctx: &egui::Context) {
        self.pal = theme::palette(&self.prefs.theme);
        theme::apply(ctx, &self.pal);
        crate::ui::style(ctx, &self.pal);
    }

    pub fn set_lang(&mut self, lang: Lang) {
        self.lang = lang;
        self.prefs.ui_language = if lang == Lang::En {
            "en".into()
        } else {
            "es".into()
        };
        self.save_prefs();
        self.icons_dirty = true; // el nombre de la ventana cambia con el idioma
    }

    /// Aplica el icono y el nombre elegidos a la barra de tareas y a la bandeja.
    pub fn apply_icons(&mut self, ctx: &egui::Context) {
        let (taskbar, tray) = appicon::effective(
            appicon::Style::from_key(&self.prefs.app_icon),
            appicon::Target::from_key(&self.prefs.icon_target),
        );
        let big = appicon::rgba(taskbar, 64);
        let small = appicon::rgba(taskbar, 32);
        if !platform::set_window_icon((&big, 64), (&small, 32)) {
            self.icons_dirty = true; // la ventana aún no está lista: se reintenta en el siguiente fotograma
            ctx.request_repaint();
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Icon(Some(Arc::new(
            egui::IconData {
                rgba: big,
                width: 64,
                height: 64,
            },
        ))));
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(
            taskbar.label(self.lang).to_string(),
        ));
        let _ = self.tray.set_icon(Some(tray::icon_for(tray)));
        let _ = self.tray.set_tooltip(Some(tray.label(self.lang)));
    }

    // ---------- Atajos globales ----------
    pub fn register_hotkeys(&mut self) {
        for hk in self.registered.drain(..) {
            let _ = self.hotkeys.unregister(hk);
        }
        let mut map = self.hotkey_map.lock().unwrap();
        map.clear();
        // Los atajos globales solo existen durante una sesión: así no le quitan teclas (p. ej. Ctrl+Enter) a otras aplicaciones.
        if self.live.is_none() {
            return;
        }
        let mut failed = false;
        for (name, combo) in &self.keybinds {
            let (Some(action), Some(hk)) = (Action::from_key(name), keys::parse(combo)) else {
                continue;
            };
            if self.hotkeys.register(hk).is_ok() {
                map.insert(hk.id(), action);
                self.registered.push(hk);
            } else {
                failed = true;
            }
        }
        drop(map);
        if failed {
            self.show_toast(self.lang.tr("Some shortcuts are used by another app"));
        }
    }

    /// Respuestas automáticas: sin escribir ni pulsar botones, responde cuando la otra persona termina de hablar.
    pub fn toggle_realtime(&mut self) {
        self.prefs.realtime = !self.prefs.realtime;
        store::save_prefs(&self.prefs);
        if let Some(live) = &self.live {
            live.session.set_realtime(self.prefs.realtime);
        }
        let msg = if self.prefs.realtime {
            self.lang.tr("Automatic answers on")
        } else {
            self.lang.tr("Automatic answers off")
        };
        self.show_toast(msg);
    }

    pub fn show_toast(&mut self, msg: &str) {
        self.toast = Some((msg.to_string(), Instant::now()));
    }

    // ---------- Probar clave y cargar modelos ----------
    pub fn test_key(&mut self) {
        let key = self.creds.api_key.trim().to_string();
        if key.is_empty() {
            self.key_error_until = Some(Instant::now() + Duration::from_secs(2));
            return;
        }
        store::save_credentials(&self.creds);
        self.test = TestState::Testing;
        self.verify_key();
    }

    /// Pide la lista de modelos (comprueba la clave) sin cambiar lo que se ve mientras tanto.
    fn verify_key(&mut self) {
        let key = self.creds.api_key.trim().to_string();
        let em = self.em.clone();
        self.rt.spawn(async move {
            let found = gemini::list_models(&key).await;
            em.emit(Ev::Models { key, found });
        });
    }

    /// Prueba los modelos en vivo de la lista que aún no tienen resultado.
    pub fn evaluate_models(&mut self) {
        let key = self.creds.api_key.trim().to_string();
        if key.is_empty() || self.evaluating.is_some() || self.is_live() {
            return;
        }
        let targets = bench::pending(&self.evals, &self.models);
        if targets.is_empty() {
            self.apply_recommendation();
            return;
        }
        self.evaluating = Some((0, targets.len()));
        self.eval_note.clear();
        let em = self.em.clone();
        let task = self.rt.spawn(async move {
            // Varios modelos a la vez para terminar antes. Si se acaba la cuota o la red, no se empiezan más.
            let stop = std::sync::atomic::AtomicBool::new(false);
            let base = gemini::live_base();
            let timeouts = bench::Timeouts::default();
            futures_util::stream::iter(targets)
                .for_each_concurrent(bench::PARALLEL, |model| {
                    let (stop, base, key, timeouts, em) = (&stop, &base, &key, &timeouts, &em);
                    async move {
                        if stop.load(std::sync::atomic::Ordering::Relaxed) {
                            return;
                        }
                        let result = bench::probe(base, key, &model, timeouts).await;
                        if gemini::stops_model_tests(&result.error) {
                            stop.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                        em.emit(Ev::Eval(result));
                    }
                })
                .await;
            em.emit(Ev::EvalDone);
        });
        self.eval_task = Some(task.abort_handle());
    }

    /// Usa el mejor modelo según las pruebas, salvo que el usuario haya elegido otro que siga sirviendo.
    fn apply_recommendation(&mut self) {
        let current = &self.config.gemini_live_model;
        let still_valid = bench::usable(&self.evals, &self.models).contains(current)
            || bench::pending(&self.evals, &self.models).contains(current);
        if self.config.model_chosen_by_user && still_valid {
            return;
        }
        if let Some(best) = bench::best(&self.evals, &self.models) {
            if best != self.config.gemini_live_model {
                self.config.gemini_live_model = best;
                self.config.model_chosen_by_user = false;
                store::save_config(&self.config);
            }
        }
    }

    /// Reglas de estilo elegidas en el paso 1 (tipo, idioma, tono y nivel).
    fn style_rules(&self) -> String {
        prompts::style_rules(
            &self.prefs.reply_length,
            prompts::answer_language(&self.prefs.selected_language, &self.prefs.answer_language),
            &self.prefs.tone,
            &self.prefs.level,
        )
    }

    // ---------- Prueba de audio ----------
    /// Escucha el audio del sistema unos segundos para comprobar que se oye. No se envía a ningún sitio.
    pub fn start_audio_test(&mut self) {
        self.stop_audio_test();
        self.audio_result = None;
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let (capture, problem) = audio::start(tx, self.prefs.reply_delay_ms);
        if problem.is_some() {
            capture.stop();
            self.audio_result = Some(audio::AudioCheck::NoDevice);
        } else {
            self.audio_test = Some(AudioTest {
                capture,
                rx,
                started: Instant::now(),
                peak: 0.0,
            });
        }
    }

    pub fn stop_audio_test(&mut self) {
        if let Some(t) = self.audio_test.take() {
            t.capture.stop();
            self.audio_result = Some(audio::check_level(t.peak));
        }
    }

    fn tick_audio_test(&mut self, ctx: &egui::Context) {
        let on_screen = self.view == View::Home && self.step == 0;
        let Some(t) = &mut self.audio_test else {
            return;
        };
        while t.rx.try_recv().is_ok() {} // el audio se descarta: solo interesa el nivel
        t.peak = t.peak.max(t.capture.level());
        if !on_screen || t.started.elapsed() > Duration::from_secs(10) {
            self.stop_audio_test();
        } else {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
    }

    // ---------- Adjuntos ----------
    pub fn add_attachment_paths(&mut self, paths: Vec<std::path::PathBuf>) {
        let mut errors = Vec::new();
        for p in paths {
            match attachments::add_from_path(&p) {
                Ok(a) => self.attachments.push(a),
                Err(e) => errors.push(format!(
                    "{}: {e}",
                    p.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default()
                )),
            }
        }
        attachments::save(&self.attachments);
        self.attach_msg = errors.join("\n");
    }

    // ---------- Sesión ----------
    pub fn start_session(&mut self) {
        let key = self.creds.api_key.trim().to_string();
        if key.is_empty() {
            self.key_error_until = Some(Instant::now() + Duration::from_secs(2));
            self.view = View::Connection;
            return;
        }
        if self.config.gemini_live_model.is_empty() {
            self.view = View::Connection; // aún no se ha cargado la lista de modelos
            return;
        }
        store::save_credentials(&self.creds);
        self.end_session();
        // Las pruebas de modelos se cortan: gastarían la cuota que necesita la reunión.
        if let Some(task) = self.eval_task.take() {
            task.abort();
            self.evaluating = None;
        }
        let em = self.em.for_session(
            self.session_no.clone(),
            self.session_no.load(Ordering::SeqCst),
        );
        let saving = self.prefs.saving_mode;
        let params = SessionParams {
            base_url: gemini::live_base(),
            saving,
            api_key: key,
            model: self.config.gemini_live_model.clone(),
            system_prompt: self.system_prompt(self.prefs.google_search_enabled),
            language: self.prefs.selected_language.clone(),
            google_search: self.prefs.google_search_enabled,
            silence_ms: self.prefs.reply_delay_ms,
        };
        self.stop_audio_test();
        let heard_log = SharedHeard::default();
        self.heard_log = heard_log.clone();
        let session = Session::start(
            self.rt.handle(),
            em.clone(),
            params,
            self.prefs.realtime,
            heard_log.clone(),
        );
        self.status = "Connecting...".into();
        let (capture, problem) = audio::start(session.sender(), self.prefs.reply_delay_ms);
        if problem.is_some() {
            self.show_toast(self.lang.tr("Could not open the audio output; retrying"));
        }
        // Vigila la pantalla y envía fotogramas a la sesión cuando conviene (según el modo elegido).
        self.screen_mode.store(
            ScreenMode::from_pref(&self.prefs.screen_mode).to_u8(),
            std::sync::atomic::Ordering::Relaxed,
        );
        let paused = capture.paused_handle();
        self.rt.spawn(vision::run(
            session.sender(),
            heard_log,
            self.screen_mode.clone(),
            paused,
            em,
            saving,
        ));
        let id = store::now_ms();
        let s = store::Session {
            session_id: id.to_string(),
            created_at: id,
            last_updated: id,
            profile: Some(self.prefs.selected_profile.clone()),
            custom_prompt: Some(self.prefs.custom_prompt.clone()),
            ..Default::default()
        };
        store::save_session(&s);
        self.current_session = Some(s);
        self.responses.clear();
        self.response_ids.clear();
        self.questions.clear();
        self.heard.clear();
        self.cur = 0;
        self.analyzing = false;
        self.live = Some(Live {
            session,
            capture: Some(capture),
            started: Instant::now(),
        });
        self.view = View::Assistant;
        self.register_hotkeys();
    }

    /// Modo de simulación: muestra la ventana de sesión con datos de ejemplo, sin clave ni conexión.
    pub fn start_simulation(&mut self) {
        let es = self.lang == Lang::Es;
        self.simulating = true;
        self.sim_start = Instant::now();
        self.live = None;
        self.responses.clear();
        self.response_ids.clear();
        self.questions.clear();
        self.cur = 0;
        self.analyzing = false;
        self.heard.clear();
        self.status = "Listening...".into();
        self.questions.push(if es {
            "Cuéntame sobre tu experiencia con proyectos en la nube.".into()
        } else {
            "Tell me about your experience with cloud projects.".into()
        });
        self.responses.push(if es {
            "**Resumen breve**\n\n- Trabajé 4 años migrando aplicaciones a la nube\n- Reduje los costos de infraestructura en un **30 %**\n- Lideré un equipo de 5 personas\n\nPuedo dar un ejemplo concreto si lo desean.".into()
        } else {
            "**Short answer**\n\n- I spent 4 years migrating applications to the cloud\n- I cut infrastructure costs by **30%**\n- I led a team of 5 people\n\nI can give a concrete example if you like.".into()
        });
        self.view = View::Assistant;
    }

    fn simulated_reply(&mut self, what: &str) {
        let es = self.lang == Lang::Es;
        let text = if es {
            format!("**Respuesta simulada**\n\nAquí aparecería la respuesta a «{what}».")
        } else {
            format!("**Simulated reply**\n\nThe answer to “{what}” would appear here.")
        };
        self.questions.push(what.to_string());
        self.responses.push(text);
        self.cur = self.responses.len() - 1;
    }

    pub fn end_session(&mut self) {
        self.simulating = false;
        self.session_no.fetch_add(1, Ordering::SeqCst);
        self.analyzing = false;
        self.click_through = false;
        self.current_session = None;
        if let Some(live) = self.live.take() {
            if let Some(c) = &live.capture {
                c.stop();
            }
            live.session.close();
        }
        self.view = View::Home;
        self.register_hotkeys();
    }

    /// Acción rápida (botón): envía una instrucción predefinida sin escribir.
    pub fn quick_ask(&mut self, label: &str, prompt: &str) {
        self.ask(label, prompt.to_string(), false);
    }

    pub fn send_text(&mut self) {
        let t = self.text_input.trim().to_string();
        if t.is_empty() {
            return;
        }
        let label: String = t.chars().take(80).collect();
        self.ask(&label, t, false);
        self.text_input.clear();
    }

    /// Botón de pantalla: mira la pantalla y lo que se ha oído, y responde.
    pub fn analyze_screen(&mut self) {
        if self.analyzing && !self.simulating {
            return;
        }
        let label = if self.lang == Lang::Es {
            "Pantalla"
        } else {
            "Screen"
        };
        let prompt =
            prompts::screenshot_request(&self.prefs.selected_language, &self.prefs.answer_language);
        self.ask(label, prompt, true);
    }

    /// Punto único para texto escrito, botones rápidos y el botón de pantalla.
    /// Siempre se responde con lo que se oye; la pantalla se añade solo si hace falta (o si el usuario la pide).
    fn ask(&mut self, label: &str, prompt: String, force_screen: bool) {
        if self.simulating {
            self.simulated_reply(label);
            return;
        }
        let Some(live) = &self.live else { return };
        let mode = ScreenMode::from_pref(&self.prefs.screen_mode);
        let recent = self
            .heard_log
            .lock()
            .map(|h| h.recent(30))
            .unwrap_or_default();
        let want_screen = vision::wants_screen(mode, force_screen, &prompt, &recent);
        self.heard = label.to_string();
        self.status = "Message sent...".into();
        if force_screen {
            self.analyzing = true;
            self.analyze_started = Some(Instant::now());
        }
        if live.session.is_ready() {
            let shown = label.to_string();
            // Sesión en vivo: el fotograma (si hace falta) y la petición viajan juntos y en orden.
            let tx = live.session.sender();
            let em = self.session_emitter();
            self.rt.spawn(async move {
                if want_screen {
                    if let Ok(Ok(shot)) =
                        tokio::task::spawn_blocking(|| screen::capture(1024, 65)).await
                    {
                        let _ = tx.send(Cmd::Frame(shot.jpeg_b64));
                        em.emit(Ev::FrameSent);
                        tokio::time::sleep(gemini::FRAME_SETTLE).await;
                    }
                    // Si no se pudo capturar, se responde solo con el audio.
                }
                let _ = tx.send(Cmd::Text {
                    label: shown,
                    text: prompt,
                });
            });
        } else {
            // Respaldo: la sesión se está reconectando. Se responde por HTTP con lo oído (y la pantalla si hace falta).
            self.ask_http(label, prompt, want_screen);
        }
    }

    fn ask_http(&mut self, label: &str, prompt: String, with_screen: bool) {
        self.analyzing = true;
        self.analyze_started = Some(Instant::now());
        let em = self.session_emitter();
        let key = self.creds.api_key.clone();
        let quality = self.prefs.selected_image_quality.clone();
        // El modelo sale de la lista de Google; sin ella no se inventa ninguno.
        let Some(model) = self.vision_model.clone() else {
            self.analyzing = false;
            let msg = self
                .lang
                .tr("No model available. Test the connection again.")
                .to_string();
            self.add_response(crate::core::next_id(), msg);
            return;
        };
        let system = self.system_prompt(false);
        let transcript = self
            .heard_log
            .lock()
            .map(|h| h.transcript(4000))
            .unwrap_or_default();
        let full = if transcript.is_empty() {
            prompt.clone()
        } else {
            format!("{prompt}\n\nWhat has been said in the conversation recently:\n{transcript}")
        };
        let label = label.to_string();
        let others = self.vision_models.clone();
        let id = crate::core::next_id();
        self.rt.spawn(async move {
            let image = if with_screen {
                tokio::task::spawn_blocking(move || screen::capture_jpeg_b64(&quality))
                    .await
                    .ok()
                    .and_then(|r| r.ok())
            } else {
                None
            };
            // Si un modelo está saturado o sin cuota, se prueba el siguiente (hasta tres).
            let mut failure = String::new();
            for model in std::iter::once(model.clone())
                .chain(others.into_iter().filter(|m| *m != model))
                .take(3)
            {
                match gemini::analyze_image(
                    &key,
                    &model,
                    image.clone(),
                    Some(&system),
                    &full,
                    id,
                    &em,
                )
                .await
                {
                    Ok(text) => {
                        em.emit(Ev::ScreenAnalysis {
                            prompt: label.clone(),
                            response: text,
                            model,
                        });
                        failure.clear();
                        break;
                    }
                    Err(e) => {
                        let retry = gemini::is_transient(&e);
                        failure = e;
                        if !retry {
                            break;
                        }
                    }
                }
            }
            if !failure.is_empty() {
                em.emit(Ev::Response {
                    id,
                    text: format!("Error: {failure}"),
                });
            }
            em.emit(Ev::AnalysisDone);
        });
    }

    /// Instrucciones completas para el modelo: perfil, contexto del usuario, adjuntos, ahorro y estilo.
    fn system_prompt(&self, search: bool) -> String {
        let context = format!(
            "{}{}",
            self.prefs.custom_prompt,
            attachments::prompt_section(&self.attachments)
        );
        let mut prompt = profiles::system_prompt(
            &self.profiles,
            &self.prefs.selected_profile,
            &context,
            search,
        );
        if self.prefs.saving_mode {
            prompt = prompts::without_examples(&prompt);
        }
        prompt.push_str(&self.style_rules());
        prompt
    }

    fn session_emitter(&self) -> Emitter {
        self.em.for_session(
            self.session_no.clone(),
            self.session_no.load(Ordering::SeqCst),
        )
    }

    /// Borra los datos del disco y también todo lo que había en memoria, para que nada se vuelva a escribir.
    pub fn erase_all(&mut self, ctx: &egui::Context) {
        if let Some(task) = self.eval_task.take() {
            task.abort();
        }
        self.end_session();
        if !store::clear_all() {
            self.show_toast(
                self.lang
                    .tr("Some files are in use and could not be deleted"),
            );
        }
        self.config = store::load_config();
        self.creds = store::load_credentials();
        self.prefs = store::load_prefs();
        self.keybinds = store::load_keybinds();
        self.lang = if self.prefs.ui_language == "en" {
            Lang::En
        } else {
            Lang::Es
        };
        self.sessions.clear();
        self.selected_session = None;
        self.profiles.clear();
        self.profile_edit = None;
        self.attachments.clear();
        self.attach_msg.clear();
        self.evals.clear();
        self.evaluating = None;
        self.eval_note.clear();
        self.models.clear();
        self.vision_model = None;
        self.vision_models.clear();
        self.test = TestState::Idle;
        self.responses.clear();
        self.response_ids.clear();
        self.questions.clear();
        self.heard.clear();
        self.heard_log = SharedHeard::default();
        self.text_input.clear();
        self.search.clear();
        self.settings_msg.clear();
        self.confirm_delete_all = false;
        self.step = 0;
        self.icons_dirty = true;
        self.register_hotkeys();
        self.apply_theme(ctx);
    }

    /// Cambia el modo de pantalla (Auto → Siempre → Nunca) durante la sesión.
    pub fn cycle_screen_mode(&mut self) {
        let next = ScreenMode::from_pref(&self.prefs.screen_mode).next();
        self.set_screen_mode(next);
        let name = match next {
            ScreenMode::Auto => self.lang.tr("Auto"),
            ScreenMode::Always => self.lang.tr("Always"),
            ScreenMode::Never => self.lang.tr("Never"),
        };
        self.show_toast(&format!("{}: {name}", self.lang.tr("Screen context")));
    }

    pub fn set_screen_mode(&mut self, mode: ScreenMode) {
        self.prefs.screen_mode = mode.as_pref().to_string();
        store::save_prefs(&self.prefs);
        self.screen_mode
            .store(mode.to_u8(), std::sync::atomic::Ordering::Relaxed);
    }

    /// Actualiza la respuesta con ese identificador o agrega una nueva.
    fn put_response(&mut self, id: u64, text: String) {
        if let Some(i) = self.response_ids.iter().position(|r| *r == id) {
            self.responses[i] = text;
        } else {
            self.add_response(id, text);
        }
    }

    fn add_response(&mut self, id: u64, text: String) {
        let on_latest = self.responses.is_empty() || self.cur + 1 >= self.responses.len();
        self.questions.push(self.heard.clone());
        self.responses.push(text);
        self.response_ids.push(id);
        if on_latest {
            self.cur = self.responses.len() - 1;
        }
    }

    fn handle_event(&mut self, ctx: &egui::Context, ev: Ev) {
        match ev {
            Ev::Status(s) => {
                // Este aviso lo taparía enseguida el estado "Escuchando": se muestra también flotando.
                if s.starts_with("Google Search is not available") {
                    let msg = self.lang.tr_dyn(&s);
                    self.show_toast(&msg);
                }
                self.status = s;
            }
            Ev::Response { id, text } => {
                self.analyzing = false;
                self.put_response(id, text);
            }
            Ev::ClickThroughOff => {
                self.click_through = false;
                platform::show_window();
            }
            Ev::Turn {
                transcription,
                response,
            } => {
                if let Some(s) = &mut self.current_session {
                    s.conversation_history.push(store::Turn {
                        timestamp: store::now_ms(),
                        transcription: transcription.trim().into(),
                        ai_response: response.trim().into(),
                    });
                    s.last_updated = store::now_ms();
                    store::save_session(s);
                }
            }
            Ev::ScreenAnalysis {
                prompt,
                response,
                model,
            } => {
                self.vision_model = Some(model.clone()); // el que funcionó va primero la próxima vez
                if let Some(s) = &mut self.current_session {
                    s.screen_analysis_history.push(store::ScreenAnalysis {
                        timestamp: store::now_ms(),
                        prompt,
                        response: response.trim().into(),
                        model,
                    });
                    s.last_updated = store::now_ms();
                    store::save_session(s);
                }
            }
            Ev::AnalysisDone => self.analyzing = false,
            Ev::Eval(result) => {
                if let Some((done, _)) = &mut self.evaluating {
                    *done += 1;
                }
                if bench::is_transient(&result.error) {
                    self.eval_note = result.error; // cuota o red: no se guarda como fallo del modelo
                } else {
                    self.evals.retain(|e| e.model != result.model);
                    self.evals.push(result);
                    bench::save(&self.evals);
                    self.apply_recommendation();
                }
            }
            Ev::EvalDone => self.evaluating = None,
            Ev::FrameSent => self.last_frame = Some(Instant::now()),
            Ev::Heard(t) => self.heard = t,
            Ev::Models { key, .. } if key != self.creds.api_key.trim() => {} // respuesta de una clave anterior
            // Sin conexión y con la lista de la última vez: se conserva y solo se avisa.
            Ev::Models { found: Err(e), .. }
                if gemini::is_transient(&e)
                    && !self.models.is_empty()
                    && self.test != TestState::Testing =>
            {
                self.show_toast(self.lang.tr("No connection to check your key"));
            }
            Ev::Models { found: r, .. } => match r {
                Ok(found) if !found.live.is_empty() => {
                    store::save_models(&found);
                    let list = found.live;
                    self.vision_model = gemini::pick_vision_model(&found.vision);
                    self.vision_models = gemini::vision_candidates(&found.vision);
                    if !list.contains(&self.config.gemini_live_model) {
                        if let Some(rec) = bench::best(&self.evals, &list)
                            .or_else(|| gemini::provisional_model(&list))
                        {
                            self.config.gemini_live_model = rec;
                            self.config.model_chosen_by_user = false;
                            store::save_config(&self.config);
                        }
                    }
                    self.models = list;
                    self.test = TestState::Ok;
                    self.evaluate_models(); // solo los que aún no se han probado
                }
                Ok(_) => {
                    self.test = TestState::Err(
                        "No hay modelos compatibles con Gemini Live para esta clave".into(),
                    )
                }
                Err(e) => {
                    // Si la clave dejó de valer se olvida la lista; un fallo de red no la borra.
                    if !bench::is_transient(&e) {
                        store::forget_models();
                    }
                    self.models.clear();
                    self.test = TestState::Err(e);
                }
            },
            Ev::ReconnectFailed(reason) => {
                let text = if reason == "quota" {
                    self.lang
                        .tr("Gemini quota exhausted. Try again later or choose another model.")
                } else {
                    self.lang
                        .tr("The connection was lost. Start the session again.")
                };
                self.add_response(crate::core::next_id(), text.to_string());
            }
            Ev::Shortcut(a) => self.handle_action(ctx, a),
        }
    }

    fn handle_action(&mut self, ctx: &egui::Context, a: Action) {
        let step = ctx
            .input(|i| i.viewport().monitor_size)
            .map(|s| s.x.min(s.y) * 0.1)
            .unwrap_or(80.0);
        let pos = ctx.input(|i| i.viewport().outer_rect).map(|r| r.min);
        let mv = |dx: f32, dy: f32| {
            if let Some(p) = pos {
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(Pos2::new(
                    p.x + dx,
                    p.y + dy,
                )));
            }
        };
        match a {
            Action::MoveUp => mv(0.0, -step),
            Action::MoveDown => mv(0.0, step),
            Action::MoveLeft => mv(-step, 0.0),
            Action::MoveRight => mv(step, 0.0),
            Action::ToggleVisibility => {} // se resuelve en el hilo de atajos (la ventana puede estar oculta)
            Action::ToggleClickThrough => {
                self.click_through = !self.click_through;
                ctx.request_repaint();
            }
            Action::NextStep => {
                if self.is_live() {
                    self.analyze_screen();
                }
            }
            Action::PreviousResponse => self.cur = self.cur.saturating_sub(1),
            Action::NextResponse => {
                if self.cur + 1 < self.responses.len() {
                    self.cur += 1;
                }
            }
            Action::ScrollUp => self.pending_scroll += 120.0,
            Action::ScrollDown => self.pending_scroll -= 120.0,
            Action::EmergencyErase => {
                platform::hide_window();
                self.end_session();
                store::clear_all();
                std::process::exit(0); // salir ya: nada debe volver a escribir datos
            }
        }
    }
}

/// Atiende la bandeja en su propio hilo: así funciona aunque la ventana esté oculta.
/// Clic izquierdo = mostrar la ventana; menú "Salir" = cerrar la app.
fn spawn_tray_listener(quit_id: MenuId, ctx: egui::Context, em: Emitter) {
    std::thread::spawn(move || {
        let rx = TrayIconEvent::receiver();
        while let Ok(ev) = rx.recv() {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                platform::show_window();
                em.emit(Ev::ClickThroughOff);
                ctx.request_repaint();
            }
        }
    });
    std::thread::spawn(move || {
        let rx = MenuEvent::receiver();
        while let Ok(ev) = rx.recv() {
            if ev.id == quit_id {
                std::process::exit(0);
            }
        }
    });
}

fn spawn_hotkey_listener(map: Arc<Mutex<HashMap<u32, Action>>>, em: Emitter) {
    std::thread::spawn(move || {
        let rx = GlobalHotKeyEvent::receiver();
        while let Ok(ev) = rx.recv() {
            if ev.state != HotKeyState::Pressed {
                continue;
            }
            let action = map.lock().unwrap().get(&ev.id).copied();
            match action {
                Some(Action::ToggleVisibility) => platform::toggle_window(),
                Some(a) => em.emit(Ev::Shortcut(a)),
                None => {}
            }
        }
    });
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        while let Ok(ev) = self.rx.try_recv() {
            self.handle_event(&ctx, ev);
        }
        platform::remember_window(frame);
        // Toda la ventana (también el texto) con la transparencia elegida.
        platform::set_window_opacity(store::window_opacity(self.prefs.window_solidity));
        if self.applied_capture != Some(self.prefs.content_protection) {
            platform::set_capture_protection(self.prefs.content_protection);
            self.applied_capture = Some(self.prefs.content_protection);
        }
        if self.live.is_some() || self.simulating {
            ctx.request_repaint_after(Duration::from_millis(120)); // temporizador y medidor de audio
        }
        if self.analyzing
            && self
                .analyze_started
                .is_some_and(|t| t.elapsed() > Duration::from_secs(40))
        {
            self.analyzing = false; // por si la respuesta no llega
        }
        if std::mem::take(&mut self.icons_dirty) {
            self.apply_icons(&ctx);
        }
        if self.view != View::Help {
            self.capturing_keybind = None;
        }
        if self.applied_click_through != self.click_through {
            self.applied_click_through = self.click_through;
            ctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(self.click_through));
        }
        self.tick_audio_test(&ctx);
        self.window_housekeeping(&ctx);
        self.keyboard_shortcuts(&ctx);
        if let Some(t) = self.key_error_until {
            if Instant::now() >= t {
                self.key_error_until = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }

        let full = ui.max_rect();
        self.win_right = full.max.x;
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let radius = if maximized { 0.0 } else { 10.0 };

        ui.painter().rect_filled(full, radius, self.pal.bg);
        ui.painter().rect_stroke(
            full,
            radius,
            Stroke::new(1.0, self.pal.border),
            StrokeKind::Inside,
        );

        // En la sesión se puede mover la ventana arrastrando desde cualquier zona libre;
        // en las demás pantallas, desde la barra superior.
        let bar = Rect::from_min_size(full.min, Vec2::new(full.width(), TOP_BAR_H));
        let drag_zone = if self.is_live() && !self.onboarding() {
            full
        } else {
            bar
        };
        let drag = ui.interact(
            drag_zone,
            ui.make_persistent_id("top_bar"),
            Sense::click_and_drag(),
        );
        if drag.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }

        if self.onboarding() {
            self.window_buttons(ui, &ctx, full);
            self.onboarding_ui(ui, full);
        } else if self.is_live() {
            self.live_ui(ui, &ctx, full);
        } else {
            let header = Rect::from_min_size(full.min, Vec2::new(full.width(), TOP_BAR_H));
            let sidebar = Rect::from_min_max(
                Pos2::new(full.min.x, header.max.y),
                Pos2::new(full.min.x + SIDEBAR_W, full.max.y),
            );
            ui.painter().line_segment(
                [
                    Pos2::new(sidebar.max.x, sidebar.min.y),
                    Pos2::new(sidebar.max.x, sidebar.max.y),
                ],
                Stroke::new(1.0, self.pal.border),
            );
            self.sidebar_ui(ui, sidebar);
            self.header_ui(ui, &ctx, header);
            let body = Rect::from_min_max(
                Pos2::new(sidebar.max.x + 28.0, header.max.y + 14.0),
                Pos2::new(full.max.x - 28.0, full.max.y - 20.0),
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
                self.main_view_ui(ui, &ctx)
            });
        }

        self.draw_toast(ui, full);

        if !maximized {
            paint_resize_grip(ui, full, &self.pal);
            resize_grips(&ctx, full);
        }
    }
}

impl App {
    /// Modo compacto durante la sesión y recuerdo del tamaño y la posición de la ventana.
    fn window_housekeeping(&mut self, ctx: &egui::Context) {
        let live_now = self.is_live();
        if live_now != self.was_live {
            self.was_live = live_now;
            self.last_win_save = Instant::now() + Duration::from_millis(1500);
            if live_now {
                let size = ctx.input(|i| i.viewport().inner_rect.map(|r| r.size()));
                let pos = ctx.input(|i| i.viewport().outer_rect.map(|r| r.min));
                self.saved_win = size.zip(pos);
                ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(Vec2::new(420.0, 260.0)));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(560.0, 420.0)));
                if let Some(m) = ctx.input(|i| i.viewport().monitor_size) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(Pos2::new(
                        (m.x - 590.0).max(0.0),
                        40.0,
                    )));
                }
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(Vec2::new(800.0, 460.0)));
                if let Some((s, p)) = self.saved_win.take() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(s));
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(p));
                }
            }
            return;
        }
        if live_now || Instant::now() < self.last_win_save {
            return;
        }
        if self.last_win_save.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.last_win_save = Instant::now();
        if crate::dev_var("COPIAR_SIZE").is_some() {
            return; // tamaño de prueba: no se guarda
        }
        let size = ctx.input(|i| i.viewport().inner_rect.map(|r| r.size()));
        let pos = ctx.input(|i| i.viewport().outer_rect.map(|r| r.min));
        if let (Some(s), Some(p)) = (size, pos) {
            let ns = [s.x.round(), s.y.round()];
            let np = [p.x.round(), p.y.round()];
            if self.prefs.window_size != Some(ns) || self.prefs.window_pos != Some(np) {
                self.prefs.window_size = Some(ns);
                self.prefs.window_pos = Some(np);
                store::save_prefs(&self.prefs);
            }
        }
    }

    /// Teclado: Intro avanza (o inicia) y Esc retrocede, siempre que no se esté escribiendo.
    fn keyboard_shortcuts(&mut self, ctx: &egui::Context) {
        if self.is_live() || ctx.egui_wants_keyboard_input() || self.capturing_keybind.is_some() {
            return;
        }
        let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if self.onboarding() {
            if enter {
                self.config.onboarded = true;
                store::save_config(&self.config);
            }
        } else if self.view == View::Home && self.test == TestState::Ok {
            if enter {
                if self.step < 1 {
                    self.step += 1;
                } else {
                    self.start_session();
                }
            } else if esc && self.step > 0 {
                self.step -= 1;
            }
        }
    }

    fn draw_toast(&mut self, ui: &mut egui::Ui, full: Rect) {
        let Some((msg, t)) = &self.toast else { return };
        let age = t.elapsed().as_secs_f32();
        if age > 1.8 {
            self.toast = None;
            return;
        }
        ui.ctx().request_repaint_after(Duration::from_millis(60));
        let alpha = ((1.8 - age) / 0.4).clamp(0.0, 1.0);
        let font = egui::FontId::proportional(13.0);
        let g = ui
            .painter()
            .layout_no_wrap(msg.clone(), font, self.pal.text);
        let size = Vec2::new(g.size().x + 32.0, 34.0);
        let rect = Rect::from_center_size(Pos2::new(full.center().x, full.max.y - 96.0), size);
        ui.painter()
            .rect_filled(rect, 17.0, self.pal.hover.gamma_multiply(alpha));
        ui.painter().rect_stroke(
            rect,
            17.0,
            Stroke::new(1.0, self.pal.border.gamma_multiply(alpha)),
            StrokeKind::Inside,
        );
        ui.painter().galley(
            Pos2::new(rect.min.x + 16.0, rect.center().y - g.size().y / 2.0),
            g,
            self.pal.text.gamma_multiply(alpha),
        );
    }
}

/// Marca discreta en la esquina inferior derecha que indica que se puede estirar la ventana.
fn paint_resize_grip(ui: &egui::Ui, full: Rect, pal: &Palette) {
    let hovering = ui
        .ctx()
        .pointer_hover_pos()
        .is_some_and(|p| p.x > full.max.x - RESIZE_CORNER && p.y > full.max.y - RESIZE_CORNER);
    let color = if hovering {
        pal.text
    } else {
        pal.secondary.gamma_multiply(0.8)
    };
    for k in [5.0_f32, 9.0, 13.0] {
        ui.painter().line_segment(
            [
                Pos2::new(full.max.x - k - 2.0, full.max.y - 3.0),
                Pos2::new(full.max.x - 3.0, full.max.y - k - 2.0),
            ],
            Stroke::new(1.3, color),
        );
    }
}

fn resize_grips(ctx: &egui::Context, full: Rect) {
    use egui::viewport::ResizeDirection as D;
    let Some(p) = ctx.pointer_hover_pos() else {
        return;
    };
    let (m, c) = (RESIZE_MARGIN, RESIZE_CORNER);
    let (near_l, near_r, near_t, near_b) = (
        p.x < full.min.x + c,
        p.x > full.max.x - c,
        p.y < full.min.y + c,
        p.y > full.max.y - c,
    );
    let left = p.x < full.min.x + m || (near_l && (near_t || near_b));
    let right = p.x > full.max.x - m || (near_r && (near_t || near_b));
    let top = p.y < full.min.y + m || (near_t && (near_l || near_r));
    let bottom = p.y > full.max.y - m || (near_b && (near_l || near_r));
    let (dir, cursor) = match (left, right, top, bottom) {
        (true, _, true, _) => (D::NorthWest, egui::CursorIcon::ResizeNwSe),
        (_, true, true, _) => (D::NorthEast, egui::CursorIcon::ResizeNeSw),
        (true, _, _, true) => (D::SouthWest, egui::CursorIcon::ResizeNeSw),
        (_, true, _, true) => (D::SouthEast, egui::CursorIcon::ResizeNwSe),
        (true, ..) => (D::West, egui::CursorIcon::ResizeHorizontal),
        (_, true, ..) => (D::East, egui::CursorIcon::ResizeHorizontal),
        (_, _, true, _) => (D::North, egui::CursorIcon::ResizeVertical),
        (_, _, _, true) => (D::South, egui::CursorIcon::ResizeVertical),
        _ => return,
    };
    ctx.set_cursor_icon(cursor);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
    }
}

/// Sesiones de ejemplo para revisar el historial (solo con la variable COPIAR_DEMO).
fn demo_sessions() -> Vec<store::Session> {
    let now = store::now_ms();
    let mk = |id: u64, ago_min: u64, profile: &str, turns: usize, shots: usize| {
        store::Session {
        session_id: id.to_string(),
        created_at: now - ago_min * 60_000,
        last_updated: now,
        profile: Some(profile.into()),
        custom_prompt: Some("Soy ingeniero de software con 5 años de experiencia.".into()),
        conversation_history: (0..turns)
            .map(|i| store::Turn { timestamp: now - ago_min * 60_000 + i as u64 * 30_000, transcription: format!("¿Puedes contarme sobre tu experiencia con proyectos en la nube? ({i})"), ai_response: "**Resumen breve**\n\n- Migré aplicaciones a la nube durante 4 años\n- Reduje costos en un **30 %**".into() })
            .collect(),
        screen_analysis_history: (0..shots)
            .map(|i| store::ScreenAnalysis { timestamp: now - ago_min * 60_000 + i as u64 * 45_000, prompt: "Pantalla".into(), response: "La pantalla muestra un ejercicio de código. Usa un mapa para contar frecuencias.".into(), model: "modelo-de-ejemplo".into() })
            .collect(),
    }
    };
    vec![
        mk(1, 12, "interview", 3, 1),
        mk(2, 1500, "sales", 5, 0),
        mk(3, 4000, "meeting", 0, 0),
    ]
}
