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
    /// Cambios de preferencias escritos a mano que aún no se han guardado.
    pub prefs_dirty: Option<Instant>,
    /// Lo mismo para los nombres y las claves de repuesto.
    pub creds_dirty: Option<Instant>,
    pub win_right: f32,
    pub test: TestState,
    pub attachments: Vec<attachments::Attachment>,
    pub attach_msg: String,
    /// Tandas de archivos que todavía se están leyendo.
    pub reading_files: usize,
    /// Cuántas veces se ha borrado todo: lo que se estaba leyendo antes ya no se guarda.
    erase_no: u64,
    /// La interfaz pidió el diálogo de archivos; se abre donde está el identificador de la ventana.
    pub pick_files: bool,
    /// Respuesta mostrada que aún no está en el historial.
    unsaved: Option<u64>,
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
    /// Nombre de la clave a la que pasó la sesión al agotarse la cuota.
    pub key_in_use: Option<String>,
    /// Resultado de "Probar" en las claves de repuesto, por clave.
    pub key_tests: std::collections::HashMap<String, TestState>,
    /// Clave de repuesto desplegada en la pantalla de Conexión.
    pub open_key: Option<usize>,
    /// La clave recién agregada: hay que desplazar la pantalla hasta ella.
    pub reveal_key: bool,
    /// El último envío en vivo, para que el siguiente salga después.
    request_task: Option<tokio::task::JoinHandle<()>>,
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
    pub history_loading: bool,
    history_request: u64,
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
        let mut prefs = store::load_prefs();
        let custom_profiles = profiles::load();
        prefs.selected_profile = profiles::selection(&custom_profiles, &prefs.selected_profile);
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
            prefs_dirty: None,
            creds_dirty: None,
            win_right: 0.0,
            test: TestState::Idle,
            attachments: attachments::load(),
            attach_msg: String::new(),
            reading_files: 0,
            erase_no: 0,
            pick_files: false,
            unsaved: None,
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
            key_in_use: None,
            key_tests: Default::default(),
            open_key: None,
            reveal_key: false,
            request_task: None,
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
            history_loading: false,
            history_request: 0,
            selected_session: None,
            hist_tab: 0,
            search: String::new(),
            capturing_keybind: None,
            confirm_delete_all: false,
            confirm_delete_row: None,
            profiles: custom_profiles,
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
        tray::set_lang(self.lang);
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
        let mut busy = Vec::new();
        for (name, combo) in &self.keybinds {
            let (Some(action), Some(hk)) = (Action::from_key(name), keys::parse(combo)) else {
                continue;
            };
            if self.hotkeys.register(hk).is_ok() {
                map.insert(hk.id(), action);
                self.registered.push(hk);
            } else {
                busy.push(combo.clone());
            }
        }
        drop(map);
        if !busy.is_empty() {
            self.show_toast(&busy_shortcuts_message(self.lang, &busy));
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
        let keys = self.all_keys();
        if self.creds.api_key.trim().is_empty() || self.evaluating.is_some() || self.is_live() {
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
            let current = std::sync::atomic::AtomicUsize::new(0);
            futures_util::stream::iter(targets)
                .for_each_concurrent(bench::PARALLEL, |model| {
                    let (stop, base, keys, timeouts, em) = (&stop, &base, &keys, &timeouts, &em);
                    let current = &current;
                    async move {
                        if stop.load(std::sync::atomic::Ordering::Relaxed) {
                            return;
                        }
                        let result = bench::probe_any(base, keys, current, &model, timeouts).await;
                        if bench::stops_batch(&result.error) {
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
            // La captura vio todos los búferes; el medidor, solo el último de cada vuelta.
            let peak = t.capture.stop();
            self.audio_result = Some(audio::check_level(peak.max(t.peak)));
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

    // ---------- Historial ----------
    pub fn open_history(&mut self) {
        self.selected_session = None;
        self.sessions.clear();
        self.history_loading = true;
        self.history_request += 1;
        read_history(self.em.clone(), self.history_request, store::load_sessions);
    }

    // ---------- Adjuntos ----------
    pub fn add_attachment_paths(&mut self, paths: Vec<std::path::PathBuf>) {
        if paths.is_empty() {
            return;
        }
        self.reading_files += 1;
        let (em, erased, lang) = (self.em.clone(), self.erase_no, self.lang);
        std::thread::spawn(move || {
            let (found, errors) = read_attachments(&paths, lang);
            em.emit(Ev::Attachments {
                erased,
                found,
                errors,
            });
        });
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
            response_timeout: gemini::RESPONSE_TIMEOUT,
            spares: spares(
                &self.creds.extra,
                &key,
                &self.config.gemini_live_model,
                self.lang.tr("Account"),
            ),
            api_key: key,
            model: self.config.gemini_live_model.clone(),
            system_prompt: self.system_prompt(self.prefs.google_search_enabled),
            language: self.prefs.selected_language.clone(),
            google_search: self.prefs.google_search_enabled,
            silence_ms: self.prefs.reply_delay_ms,
        };
        self.key_in_use = None;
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
            session.ready_handle(),
            em,
            saving,
            screen::grab,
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
        self.key_in_use = None;
        self.session_no.fetch_add(1, Ordering::SeqCst);
        self.analyzing = false;
        self.click_through = false;
        let partial = partial_turn(
            self.unsaved.take(),
            &self.response_ids,
            &self.questions,
            &self.responses,
        );
        if let (Some(s), Some((question, answer))) = (&mut self.current_session, partial) {
            s.conversation_history.push(store::Turn {
                timestamp: store::now_ms(),
                transcription: question.trim().into(),
                ai_response: answer.trim().into(),
            });
            s.last_updated = store::now_ms();
            store::save_session(s);
        }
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
        self.ask(label, prompt.to_string(), Origin::Button);
    }

    pub fn send_text(&mut self) {
        let mut input = std::mem::take(&mut self.text_input);
        submit_typed(&mut input, |label, text| {
            self.ask(&label, text, Origin::Typed)
        });
        self.text_input = input;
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
        self.ask(label, prompt, Origin::Screen);
    }

    /// Punto único para texto escrito, botones rápidos y el botón de pantalla.
    /// Siempre se responde con lo que se oye; la pantalla se añade solo si hace falta (o si el usuario la pide).
    /// Devuelve `false` si no se pudo pedir (sin sesión, sin modelo o con otra petición en curso).
    fn ask(&mut self, label: &str, prompt: String, origin: Origin) -> bool {
        if self.simulating {
            self.simulated_reply(label);
            return true;
        }
        let Some(live) = &self.live else {
            return false;
        };
        if blocks_repeat(live.session.is_ready(), self.analyzing) {
            return false;
        }
        let force_screen = origin == Origin::Screen;
        let mode = ScreenMode::from_pref(&self.prefs.screen_mode);
        let recent = self
            .heard_log
            .lock()
            .map(|h| h.recent(30))
            .unwrap_or_default();
        let want_screen =
            vision::wants_screen(mode, force_screen, typed_part(origin, &prompt), &recent);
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
            let quality = screen::quality_of(&self.prefs.selected_image_quality);
            let lang = self.lang;
            spawn_in_order(self.rt.handle(), &mut self.request_task, async move {
                // La captura se envía ya y va también con la petición, por si hay que repetirla tras un corte.
                let mut frame = None;
                if want_screen && em.is_current() {
                    let shot =
                        tokio::task::spawn_blocking(move || screen::capture(1024, quality)).await;
                    match screen_reply(force_screen, shot.ok().and_then(Result::ok)) {
                        Ok(Some(shot)) => {
                            frame = Some(shot.jpeg_b64.clone());
                            let _ = tx.send(Cmd::Frame(shot.jpeg_b64));
                            em.emit(Ev::FrameSent);
                            tokio::time::sleep(gemini::FRAME_SETTLE).await;
                        }
                        // Si no se pidió la pantalla, se responde solo con el audio.
                        Ok(None) => {}
                        Err(failed) => {
                            em.emit(Ev::Response {
                                id: crate::core::next_id(),
                                text: lang.tr(failed).to_string(),
                            });
                            em.emit(Ev::AnalysisDone);
                            return;
                        }
                    }
                }
                let _ = tx.send(Cmd::Text {
                    label: shown,
                    text: prompt,
                    frame,
                });
            });
        } else {
            // Respaldo: la sesión se está reconectando. Se responde por HTTP con lo oído (y la pantalla si hace falta).
            return self.ask_http(label, prompt, want_screen, force_screen);
        }
        true
    }

    fn ask_http(&mut self, label: &str, prompt: String, with_screen: bool, required: bool) -> bool {
        self.analyzing = true;
        self.analyze_started = Some(Instant::now());
        let em = self.session_emitter();
        let mut keys = self.all_keys();
        // Se empieza por la clave con la que va la sesión: las anteriores ya se quedaron sin cuota.
        if let Some(live) = &self.live {
            start_with_key(&mut keys, &live.session.active_key());
        }
        let quality = self.prefs.selected_image_quality.clone();
        // El modelo sale de la lista de Google; sin ella no se inventa ninguno.
        let Some(model) = self.vision_model.clone() else {
            self.analyzing = false;
            let msg = self
                .lang
                .tr("No model available. Test the connection again.")
                .to_string();
            self.add_response(crate::core::next_id(), msg);
            return false;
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
        let lang = self.lang;
        let id = crate::core::next_id();
        let cut_note = self.lang.tr(gemini::CUT_NOTE);
        self.rt.spawn(async move {
            // Si se detuvo la sesión (o se borró todo), no se captura ni se envía nada más.
            if !em.is_current() {
                return;
            }
            let image = if with_screen {
                tokio::task::spawn_blocking(move || screen::capture_jpeg_b64(&quality))
                    .await
                    .ok()
                    .and_then(|r| r.ok())
            } else {
                None
            };
            let image = match screen_reply(required, image) {
                Ok(image) => image,
                Err(failed) => {
                    em.emit(Ev::Response {
                        id,
                        text: lang.tr(failed).to_string(),
                    });
                    em.emit(Ev::AnalysisDone);
                    return;
                }
            };
            // Si un modelo está saturado o sin cuota se prueba el siguiente, y después otra clave.
            let models: Vec<String> = std::iter::once(model.clone())
                .chain(others.into_iter().filter(|m| *m != model))
                .collect();
            match gemini::analyze_any(
                &keys,
                &models,
                image,
                Some(&system),
                &full,
                cut_note,
                id,
                &em,
            )
            .await
            {
                Ok((response, model)) => em.emit(Ev::ScreenAnalysis {
                    prompt: label,
                    response,
                    model,
                }),
                Err(e) => em.emit(Ev::Response {
                    id,
                    text: lang.tr(gemini::error_advice(&e)).to_string(),
                }),
            }
            em.emit(Ev::AnalysisDone);
        });
        true
    }

    /// Las claves guardadas, sin las vacías, empezando por la principal.
    fn all_keys(&self) -> Vec<String> {
        let main = self.creds.api_key.trim();
        std::iter::once(main.to_string())
            .filter(|k| !k.is_empty())
            .chain(
                spares(&self.creds.extra, main, "", "")
                    .into_iter()
                    .map(|s| s.api_key),
            )
            .collect()
    }

    /// Comprueba que Google acepta una clave de repuesto.
    pub fn test_extra_key(&mut self, key: &str) {
        let key = key.trim().to_string();
        if key.is_empty() {
            self.show_toast(self.lang.tr("Paste your key first."));
            return;
        }
        store::save_credentials(&self.creds);
        self.key_tests.insert(key.clone(), TestState::Testing);
        let em = self.em.clone();
        self.rt.spawn(async move {
            let error = gemini::list_models(&key).await.err();
            em.emit(Ev::KeyTested { key, error });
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
        self.forget_evaluation();
        self.prefs_dirty = None;
        self.creds_dirty = None;
        self.erase_no += 1;
        self.reading_files = 0;
        self.unsaved = None; // nada se vuelve a guardar
        self.end_session();
        forget_typed_text(ctx);
        self.show_key = false;
        if !store::clear_all() {
            self.show_toast(
                self.lang
                    .tr("Some files are in use and could not be deleted"),
            );
        }
        self.config = store::load_config();
        self.creds = store::load_credentials();
        self.key_tests.clear();
        self.open_key = None;
        self.key_in_use = None;
        self.prefs = store::load_prefs();
        self.keybinds = store::load_keybinds();
        self.lang = if self.prefs.ui_language == "en" {
            Lang::En
        } else {
            Lang::Es
        };
        self.sessions.clear();
        self.history_request += 1; // una lectura en curso ya no vale
        self.history_loading = false;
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

    /// Corta las pruebas de modelos: su resultado ya no vale (clave cambiada o datos borrados).
    pub fn forget_evaluation(&mut self) {
        if let Some(task) = self.eval_task.take() {
            task.abort();
        }
        self.evaluating = None;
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
                if self.current_session.is_some() {
                    self.unsaved = Some(id);
                }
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
                self.unsaved = None;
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
                self.unsaved = None;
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
            Ev::Quit => {
                self.end_session();
                self.flush_prefs();
                std::process::exit(0);
            }
            Ev::AnalysisDone => {
                self.analyzing = false;
                self.unsaved = None; // un aviso de fallo no es una respuesta
            }
            Ev::KeySwitched(name) => {
                let name = if name.is_empty() {
                    self.lang.tr("Main key").to_string()
                } else {
                    name
                };
                let notice = self.lang.tr("Now using:");
                self.show_toast(&format!("{notice} {name}"));
                self.key_in_use = Some(name);
            }
            // Se quitó mientras se probaba: su resultado ya no interesa y no se guarda.
            Ev::KeyTested { key, .. }
                if !self
                    .creds
                    .extra
                    .iter()
                    .any(|k| k.api_key.trim() == key.trim()) => {}
            Ev::KeyTested { key, error } => {
                let state = match error {
                    None => TestState::Ok,
                    Some(e) => TestState::Err(self.lang.tr(gemini::error_advice(&e)).to_string()),
                };
                self.key_tests.insert(key, state);
            }
            Ev::Sessions { request, found } => {
                if request == self.history_request {
                    self.sessions = found;
                    self.history_loading = false;
                }
            }
            Ev::Attachments {
                erased,
                found,
                errors,
            } => {
                if erased == self.erase_no {
                    self.reading_files = self.reading_files.saturating_sub(1);
                    attachments::add_new(&mut self.attachments, found);
                    attachments::save(&self.attachments);
                    self.attach_msg = errors;
                }
            }
            Ev::Eval(result)
                if !keeps_eval(self.evaluating.is_some(), &self.models, &result.model) => {}
            Ev::Eval(result) => {
                if let Some((done, _)) = &mut self.evaluating {
                    *done += 1;
                }
                if bench::inconclusive(&result.error) {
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
                    self.test = TestState::Err(self.lang.tr(gemini::NO_COMPATIBLE_MODEL).into())
                }
                Err(e) => {
                    // Si la clave dejó de valer se olvida la lista; un fallo de red no la borra.
                    if !bench::is_transient(&e) {
                        store::forget_models();
                    }
                    self.models.clear();
                    self.test = TestState::Err(self.lang.tr(gemini::error_advice(&e)).into());
                }
            },
            Ev::ReconnectFailed(reason) => {
                // La sesión se acabó: lo que se estaba esperando ya no va a llegar.
                self.analyzing = false;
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
        let window = ctx.input(|i| i.viewport().outer_rect);
        let area = platform::work_area(ctx.pixels_per_point());
        let mv = |dx: f32, dy: f32| {
            if let Some(r) = window {
                let mut to = (r.min.x + dx, r.min.y + dy);
                if let Some(area) = area {
                    to = platform::keep_inside(to, r.width(), area);
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(Pos2::new(to.0, to.1)));
            }
        };
        // Minimizada no tiene sitio que mover.
        let minimized = ctx.input(|i| i.viewport().minimized) == Some(true);
        match a {
            Action::MoveUp | Action::MoveDown | Action::MoveLeft | Action::MoveRight
                if minimized => {}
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
    let quitter = em.clone();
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
                // La app guarda lo que quedó a medias y sale; si no responde, se sale igual.
                quitter.emit(Ev::Quit);
                std::thread::sleep(Duration::from_secs(1));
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

    /// Minimizada, eframe solo llama aquí: atender los eventos (también el borrado de emergencia)
    /// no puede depender de que la ventana se pinte.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(ev) = self.rx.try_recv() {
            self.handle_event(ctx, ev);
        }
        if crate::secure::take_save_failure() {
            self.show_toast(
                self.lang
                    .tr("Could not save. Free up space or close the program using the file, then reopen the app."),
            );
        }
        if typing_paused([self.prefs_dirty, self.creds_dirty], Instant::now()) {
            self.flush_prefs();
        }
        // Aquí y no al pintar: minimizada, la ventana se cierra sin volver a pintarse.
        if ctx.input(|i| i.viewport().close_requested()) {
            self.flush_prefs();
            // Cerrar a media sesión guarda lo que ya se veía.
            if self.is_live() {
                self.end_session();
            }
        }
        self.tick_audio_test(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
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
                .is_some_and(|t| analysis_expired(t.elapsed(), 1 + self.creds.extra.len() as u32))
        {
            self.analyzing = false; // por si la respuesta no llega
        }
        if std::mem::take(&mut self.icons_dirty) {
            self.apply_icons(&ctx);
        }
        if self.view != View::Help {
            self.capturing_keybind = None;
        }
        // Con la ventana oculta, cambiar el paso de clics la volvería a mostrar: se espera.
        if self.applied_click_through != self.click_through && platform::is_window_visible() {
            self.applied_click_through = self.click_through;
            ctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(self.click_through));
        }
        if std::mem::take(&mut self.pick_files) {
            // Con dueño, el diálogo sale delante de la app (que está siempre visible) y no detrás.
            if let Some(paths) = rfd::FileDialog::new()
                .add_filter("PDF, MD, DOCX, TXT", &["pdf", "md", "docx", "txt"])
                .add_filter("*", &["*"])
                .set_parent(&*frame)
                .pick_files()
            {
                self.add_attachment_paths(paths);
            }
        }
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
            // Sin foco de teclado: arrastrar la ventana solo se hace con el ratón.
            Sense::CLICK | Sense::DRAG,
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
    /// Guarda ya lo que estaba esperando a que se dejara de escribir.
    fn flush_prefs(&mut self) {
        if self.prefs_dirty.take().is_some() {
            store::save_prefs(&self.prefs);
        }
        if self.creds_dirty.take().is_some() {
            store::save_credentials(&self.creds);
        }
    }

    fn window_housekeeping(&mut self, ctx: &egui::Context) {
        let closing = ctx.input(|i| i.viewport().close_requested());
        let live_now = self.is_live();
        if live_now != self.was_live {
            self.was_live = live_now;
            self.last_win_save = Instant::now() + Duration::from_millis(1500);
            if live_now {
                let size = ctx.input(|i| i.viewport().inner_rect.map(|r| r.size()));
                let pos = ctx.input(|i| i.viewport().outer_rect.map(|r| r.min));
                self.saved_win = size.zip(pos);
                ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(Vec2::new(420.0, 340.0)));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(560.0, 420.0)));
                if let Some(area) = platform::work_area(ctx.pixels_per_point()) {
                    let (x, y) = platform::session_position(area, 560.0);
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(Pos2::new(x, y)));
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
        if !geometry_due(self.last_win_save.elapsed(), closing) {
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
        paint_toast(ui.painter(), full, msg, &self.pal, alpha);
    }
}

/// Dibuja el aviso centrado cerca del pie y devuelve el sitio que ocupa.
fn paint_toast(painter: &egui::Painter, full: Rect, msg: &str, pal: &Palette, alpha: f32) -> Rect {
    let font = egui::FontId::proportional(13.0);
    // Un aviso largo pasa a varias líneas en vez de salirse de la ventana.
    let g = painter.layout(msg.to_string(), font, pal.text, full.width() - 64.0);
    let size = Vec2::new(g.size().x + 32.0, (g.size().y + 16.0).max(34.0));
    let rect = Rect::from_center_size(Pos2::new(full.center().x, full.max.y - 96.0), size);
    painter.rect_filled(rect, 17.0, pal.hover.gamma_multiply(alpha));
    painter.rect_stroke(
        rect,
        17.0,
        Stroke::new(1.0, pal.border.gamma_multiply(alpha)),
        StrokeKind::Inside,
    );
    painter.galley(
        Pos2::new(rect.min.x + 16.0, rect.center().y - g.size().y / 2.0),
        g,
        pal.text.gamma_multiply(alpha),
    );
    rect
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

/// Quién hace la petición.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    Typed,
    Button,
    Screen,
}

/// La parte que escribió la persona: es lo único donde se buscan referencias a la pantalla.
fn typed_part(origin: Origin, prompt: &str) -> &str {
    // La instrucción fija de un botón nombra la pantalla: buscarla ahí la enviaría en cada clic.
    match origin {
        Origin::Typed => prompt,
        Origin::Button | Origin::Screen => "",
    }
}

/// Si la persona pidió la pantalla y no se pudo capturar, se le dice en vez de responder sin ella.
fn screen_reply<T>(required: bool, shot: Option<T>) -> Result<Option<T>, &'static str> {
    if required && shot.is_none() {
        return Err("Could not capture the screen. Unlock it and try again.");
    }
    Ok(shot)
}

/// Un resultado de prueba en cola no vale si la prueba se canceló o la clave cambió.
fn keeps_eval(evaluating: bool, models: &[String], model: &str) -> bool {
    evaluating && models.iter().any(|m| m == model)
}

/// Silencio al teclado tras el que se guarda lo escrito (cifrar en cada tecla traba la interfaz).
pub(crate) const TYPING_PAUSE: Duration = Duration::from_millis(600);

/// ¿Hay algo escrito sin guardar y ya se dejó de teclear?
fn typing_paused(pending: [Option<Instant>; 2], now: Instant) -> bool {
    pending
        .into_iter()
        .flatten()
        .any(|t| now.saturating_duration_since(t) >= TYPING_PAUSE)
}

/// La posición de la ventana se guarda como mucho una vez por segundo, y siempre al cerrar.
fn geometry_due(since_last_save: Duration, closing: bool) -> bool {
    closing || since_last_save >= Duration::from_secs(1)
}

/// Lo escrito en los campos queda en la memoria de egui (Ctrl+Z): al borrar todo, se olvida.
pub(crate) fn forget_typed_text(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove_by_type::<egui::widgets::text_edit::TextEditState>());
}

/// La respuesta que se estaba escribiendo y aún no está en el historial.
fn partial_turn(
    unsaved: Option<u64>,
    ids: &[u64],
    questions: &[String],
    responses: &[String],
) -> Option<(String, String)> {
    let i = ids.iter().position(|id| Some(*id) == unsaved)?;
    Some((questions.get(i)?.clone(), responses.get(i)?.clone()))
}

/// Las peticiones en vivo salen en el orden en que se pulsaron: la que espera una captura no puede
/// llegar después de la siguiente, o se respondería al clic anterior.
fn spawn_in_order(
    rt: &tokio::runtime::Handle,
    last: &mut Option<tokio::task::JoinHandle<()>>,
    job: impl std::future::Future<Output = ()> + Send + 'static,
) {
    let previous = last.take();
    *last = Some(rt.spawn(async move {
        if let Some(previous) = previous {
            // Con plazo: una captura colgada no puede retener para siempre lo que se pulsa después.
            let _ = tokio::time::timeout(Duration::from_secs(10), previous).await;
        }
        job.await;
    }));
}

/// Las claves de repuesto listas para la sesión, con su modelo. Las vacías y las repetidas no
/// cuentan: repetir una clave no añade cuota.
fn spares(
    extra: &[store::ExtraKey],
    main_key: &str,
    main_model: &str,
    account: &str,
) -> Vec<gemini::Spare> {
    let mut seen = std::collections::HashSet::from([main_key.trim()]);
    extra
        .iter()
        .enumerate()
        .filter(|(_, k)| !k.api_key.trim().is_empty() && seen.insert(k.api_key.trim()))
        .map(|(i, k)| gemini::Spare {
            name: match k.name.trim() {
                "" => format!("{account} #{}", i + 2),
                name => name.to_string(),
            },
            api_key: k.api_key.trim().to_string(),
            model: match k.model.as_str() {
                "" => main_model.to_string(),
                model => model.to_string(),
            },
        })
        .collect()
}

/// Pone delante la clave `active`, conservando el orden de la vuelta.
fn start_with_key(keys: &mut [String], active: &str) {
    if let Some(i) = keys.iter().position(|k| k == active) {
        keys.rotate_left(i);
    }
}

/// El aviso de "analizando" solo se apaga solo si la respuesta ya no puede llegar.
/// Cada clave puede gastar el plazo entero.
fn analysis_expired(elapsed: Duration, keys: u32) -> bool {
    elapsed > gemini::ANALYSIS_LIMIT * keys
}

/// Lee el historial fuera del hilo de la interfaz: con miles de sesiones tarda segundos.
fn read_history(
    em: Emitter,
    request: u64,
    load: impl FnOnce() -> Vec<store::Session> + Send + 'static,
) {
    std::thread::spawn(move || {
        let found = load();
        em.emit(Ev::Sessions { request, found });
    });
}

/// Envía lo escrito. La caja solo se vacía si de verdad se envió: si no, se perdería.
fn submit_typed(input: &mut String, ask: impl FnOnce(String, String) -> bool) {
    let text = input.trim().to_string();
    if text.is_empty() {
        return;
    }
    let label = text.chars().take(80).collect();
    if ask(label, text) {
        input.clear();
    }
}

/// Sin conexión en vivo, cada clic sería otra petición HTTP: mientras una sigue, no se repite.
fn blocks_repeat(live_ready: bool, busy: bool) -> bool {
    !live_ready && busy
}

/// Aviso de atajos ocupados, diciendo cuáles.
fn busy_shortcuts_message(lang: Lang, combos: &[String]) -> String {
    let mut combos: Vec<&str> = combos.iter().map(String::as_str).collect();
    combos.sort_unstable();
    format!(
        "{}: {}",
        lang.tr("Some shortcuts are used by another app"),
        combos.join(", ")
    )
}

/// Lee los archivos elegidos (fuera del hilo de la interfaz) y junta los errores en el idioma elegido.
fn read_attachments(
    paths: &[std::path::PathBuf],
    lang: Lang,
) -> (Vec<attachments::Attachment>, String) {
    let mut found = Vec::new();
    let mut errors = Vec::new();
    for p in paths {
        match attachments::add_from_path(p) {
            Ok(a) => found.push(a),
            Err(e) => errors.push(format!(
                "{}: {}",
                p.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default(),
                lang.tr(e)
            )),
        }
    }
    (found, errors.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_typed_stays_in_the_box_when_it_cannot_be_sent() {
        let mut input = "  mi pregunta ".to_string();
        submit_typed(&mut input, |_, _| false);
        assert_eq!(input, "  mi pregunta ");
        submit_typed(&mut input, |label, text| {
            label == "mi pregunta" && text == "mi pregunta"
        });
        assert!(input.is_empty());
    }

    #[test]
    fn typed_text_is_saved_only_after_a_pause() {
        let now = Instant::now();
        let paused = now + TYPING_PAUSE;
        assert!(!typing_paused([None, None], paused));
        assert!(!typing_paused([None, Some(now)], now));
        // Preferencias y claves esperan igual.
        assert!(typing_paused([None, Some(now)], paused));
        assert!(typing_paused([Some(now), None], paused));
    }

    #[test]
    fn closing_saves_the_window_without_waiting() {
        assert!(!geometry_due(Duration::from_millis(100), false));
        assert!(geometry_due(Duration::from_millis(100), true));
        assert!(geometry_due(Duration::from_secs(2), false));
    }

    #[test]
    fn reading_the_history_does_not_block_the_window() {
        let (tx, rx) = std::sync::mpsc::channel();
        let em = Emitter::new(tx, egui::Context::default());
        let (release, wait) = std::sync::mpsc::channel::<()>();
        read_history(em, 7, move || {
            // Si se leyera en este hilo, aquí se quedaría hasta agotar el plazo.
            let waited = wait.recv_timeout(Duration::from_secs(5));
            assert!(waited.is_ok(), "la lectura bloqueó al que la pidió");
            vec![store::Session::default()]
        });
        release.send(()).unwrap();
        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            Ev::Sessions { request, found } => assert_eq!((request, found.len()), (7, 1)),
            _ => panic!("se esperaba el historial"),
        }
    }

    #[test]
    fn analysing_stays_while_another_model_may_still_answer() {
        // Tres modelos, cada uno con 15 s para conectar y 25 s sin recibir nada.
        assert!(!analysis_expired(Duration::from_secs(119), 1));
        assert!(analysis_expired(Duration::from_secs(121), 1));
        // Con una clave de repuesto, el doble.
        assert!(!analysis_expired(Duration::from_secs(239), 2));
    }

    #[test]
    fn a_quick_button_does_not_send_the_screen_because_of_its_own_instruction() {
        for (_, _, es, en) in crate::views::QUICK_ACTIONS {
            for prompt in [es, en] {
                assert!(
                    !vision::wants_screen(
                        ScreenMode::Auto,
                        false,
                        typed_part(Origin::Button, prompt),
                        ""
                    ),
                    "{prompt}"
                );
            }
        }
        assert_eq!(typed_part(Origin::Typed, "mira"), "mira");
    }

    #[test]
    fn a_requested_screen_that_cannot_be_captured_is_said() {
        assert!(screen_reply::<u8>(true, None).is_err());
        assert_eq!(screen_reply::<u8>(false, None), Ok(None));
        assert_eq!(screen_reply(true, Some(1)), Ok(Some(1)));
    }

    #[test]
    fn a_queued_test_result_is_dropped_after_a_cancel_or_a_key_change() {
        let models = vec!["a".to_string()];
        assert!(keeps_eval(true, &models, "a"));
        assert!(!keeps_eval(false, &models, "a"), "prueba cancelada");
        assert!(!keeps_eval(true, &[], "a"), "la clave cambió");
    }

    #[test]
    fn erasing_everything_forgets_the_undo_history_of_the_fields() {
        use egui::widgets::text_edit::TextEditState;
        let ctx = egui::Context::default();
        let id = egui::Id::unique("api_key");
        TextEditState::default().store(&ctx, id);
        forget_typed_text(&ctx);
        assert!(TextEditState::load(&ctx, id).is_none());
    }

    #[test]
    fn the_answer_being_written_is_kept_when_the_session_ends() {
        let (q, a) = (vec!["¿Qué?".to_string()], vec!["Es que…".to_string()]);
        assert_eq!(
            partial_turn(Some(7), &[7], &q, &a),
            Some(("¿Qué?".into(), "Es que…".into()))
        );
        assert_eq!(partial_turn(None, &[7], &q, &a), None, "ya guardada");
    }

    #[test]
    fn a_button_is_not_repeated_while_the_fallback_answers() {
        assert!(blocks_repeat(false, true));
        assert!(!blocks_repeat(false, false));
        assert!(
            !blocks_repeat(true, true),
            "en vivo un segundo botón es legítimo"
        );
    }

    #[test]
    fn each_spare_key_goes_once_with_its_own_model() {
        let key = |name: &str, api_key: &str, model: &str| store::ExtraKey {
            name: name.into(),
            api_key: api_key.into(),
            model: model.into(),
        };
        let extra = [
            key("", " b ", ""),
            key("vacía", "  ", ""),
            key("Trabajo", "c", "otro"),
            key("la principal", "a ", ""),
            key("repetida", "c", ""),
        ];
        let out = spares(&extra, "a", "principal", "Cuenta");
        let got: Vec<_> = out
            .iter()
            .map(|s| (s.name.as_str(), s.api_key.as_str(), s.model.as_str()))
            .collect();
        assert_eq!(
            got,
            [("Cuenta #2", "b", "principal"), ("Trabajo", "c", "otro")]
        );
    }

    #[test]
    fn a_new_request_starts_with_the_key_in_use() {
        let mut keys = ["a", "b", "c"].map(String::from);
        start_with_key(&mut keys, "b");
        assert_eq!(keys, ["b", "c", "a"]);
        start_with_key(&mut keys, "otra");
        assert_eq!(keys, ["b", "c", "a"]);
    }

    #[test]
    fn requests_leave_in_the_order_they_were_pressed() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let mut last = None;
        // La primera espera la captura de la pantalla; la segunda no captura nada.
        for (label, wait) in [("Capturar", 200u64), ("Resumir", 0)] {
            let tx = tx.clone();
            spawn_in_order(rt.handle(), &mut last, async move {
                tokio::time::sleep(Duration::from_millis(wait)).await;
                tx.send(label).unwrap();
            });
        }
        let sent: Vec<_> = (0..2)
            .map(|_| rx.recv_timeout(Duration::from_secs(5)).unwrap())
            .collect();
        assert_eq!(sent, ["Capturar", "Resumir"]);
    }

    #[test]
    fn a_long_notice_stays_inside_the_smallest_window() {
        let ctx = egui::Context::default();
        // La ventana de sesión más pequeña.
        let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(420.0, 340.0));
        let keys: Vec<String> = store::default_keybinds().into_values().collect();
        let msg = busy_shortcuts_message(Lang::Es, &keys);
        let mut rect = Rect::NOTHING;
        let input = egui::RawInput {
            screen_rect: Some(full),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            rect = paint_toast(ui.painter(), full, &msg, &theme::palette("dark"), 1.0);
        });
        out.textures_delta.clear();
        assert!(full.contains_rect(rect), "{rect:?}");
    }

    #[test]
    fn a_busy_shortcut_is_named() {
        let msg = busy_shortcuts_message(Lang::Es, &["Ctrl+Shift+E".into(), "Ctrl+M".into()]);
        assert!(msg.ends_with(": Ctrl+M, Ctrl+Shift+E"), "{msg}");
    }

    #[test]
    fn attachment_errors_come_in_the_interface_language() {
        let missing = std::env::temp_dir().join("copiar-no-existe.txt");
        let (found, errors) = read_attachments(&[missing], Lang::Es);
        assert!(found.is_empty());
        assert_eq!(errors, "copiar-no-existe.txt: El archivo ya no existe.");
    }
}
