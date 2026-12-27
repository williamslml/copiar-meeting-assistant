//! El estado de la app y lo que se hace con él, sin pintar nada: las pantallas están en `views`.
mod actions;
mod answers;
mod ask;
mod audio_test;
mod connection;
mod demo;
mod export;
mod files;
mod history_edit;
mod inbox;
mod microphone;
mod own_profiles;
mod practice;
mod saving;
mod session;
mod summary;
mod updates;
mod window;

#[cfg(test)]
pub use self::{
    actions::busy_shortcuts_message, demo::sessions as demo_sessions, window::LIVE_MIN_SIZE,
};
pub use self::{
    answers::Answers, audio_test::AudioTest, microphone::MicrophoneState, practice::CallState,
    saving::forget_typed_text, summary::Summarizing, window::MIN_SIZE,
};

use crate::{
    appicon, attachments,
    audio::{AudioCheck, Capture},
    evals,
    events::{Emitter, Ev},
    gemini::Session,
    heard::SharedHeard,
    history, history_text,
    i18n::Lang,
    logo::Logo,
    models, profiles, settings, shortcuts,
    status::Status,
    system::System,
    theme::{self, Palette},
    vision::ScreenMode,
};
use eframe::egui::{self, Pos2, Vec2};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicU8};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    Home,
    Connection,
    History,
    Settings,
    Help,
    Profiles,
    Assistant,
    /// La videollamada de una práctica.
    Practice,
    /// La persona animada del modo práctica, para revisarla: solo en el binario de depuración.
    #[cfg(debug_assertions)]
    PersonaPreview,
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
    pub capture: Capture,
    /// Abierto solo si la persona lo activó y no lo apagó durante la sesión.
    microphone: Option<microphone::Microphone>,
    pub started: Instant,
    /// Ya se dijo si la salida de audio se pudo abrir.
    audio_checked: bool,
    /// Con quién se habla, si es una práctica.
    call: Option<practice::Call>,
}

/// Lo que se ve y se guarda de la sesión en curso.
#[derive(Default)]
pub struct Meeting {
    pub answers: Answers,
    pub status: Status,
    /// Lo último que se oyó o se pidió: encabeza la siguiente respuesta.
    pub heard: String,
    pub heard_log: SharedHeard,
    /// Cuántos turnos oídos había en el último guardado, y cuándo fue.
    heard_saved: Option<(usize, Instant)>,
    /// Nombre de la clave a la que pasó la sesión al agotarse la cuota.
    pub key_in_use: Option<String>,
    /// Lo que se escribe en el historial.
    pub record: Option<history::Session>,
    /// El guardado en curso, que va por detrás.
    saving: Option<std::thread::JoinHandle<()>>,
    /// Respuestas mostradas que aún no están en el historial.
    unsaved: Vec<u64>,
    /// La petición que se espera: mientras tanto no se repite.
    pending: Option<session::Pending>,
    /// Cuándo se envió la última imagen de la pantalla.
    pub last_frame: Option<Instant>,
    /// Desde cuándo se simula una sesión, si es el caso.
    pub simulated: Option<Instant>,
    /// El último envío en vivo, para que el siguiente salga después.
    last_request: Option<tokio::task::JoinHandle<()>>,
}

/// Las pruebas de los modelos.
#[derive(Default)]
pub struct Evaluation {
    pub results: Vec<evals::Eval>,
    /// Cuántos se han probado y cuántos son, mientras se prueban.
    pub progress: Option<(usize, usize)>,
    /// Por qué no se pudo terminar (cuota o red).
    pub note: String,
    /// Se corta al empezar una reunión, para no gastar su cuota.
    task: Option<tokio::task::AbortHandle>,
}

pub struct HomeScreen {
    pub step: u8,
    /// Se está eligiendo con quién practicar.
    pub practice: bool,
    /// Altura del contenido del paso 1 y del cuadro de instrucciones (para que el paso 2 mida lo mismo).
    pub step_height: f32,
    pub instructions_height: f32,
}

#[derive(Default)]
pub struct KeysScreen {
    pub show: bool,
    /// Se quiso probar o empezar sin clave: se señala hasta que se escriba algo.
    pub missing: bool,
    /// Resultado de "Probar" en las claves de repuesto, por clave.
    pub tests: HashMap<String, TestState>,
    /// Clave de repuesto desplegada.
    pub open: Option<usize>,
    /// La clave recién agregada: hay que desplazar la pantalla hasta ella.
    pub reveal: bool,
}

#[derive(Default)]
pub struct FilesCard {
    pub message: String,
    /// Tandas de archivos que todavía se están leyendo.
    pub reading: usize,
    /// Se pidió el diálogo de archivos; se abre donde está el identificador de la ventana.
    pub pick: bool,
    /// El diálogo abierto.
    pub(super) choosing: Option<std::thread::JoinHandle<()>>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum HistoryTab {
    Summary,
    #[default]
    Talk,
    Screen,
}

/// El último de los pasos previos a la reunión (el primero es el 0).
pub const LAST_STEP: u8 = 1;

#[derive(Default)]
pub struct HistoryScreen {
    pub list: Vec<history::Session>,
    pub loading: bool,
    /// Número de la última lectura pedida: las anteriores ya no interesan.
    request: u64,
    pub selected: Option<usize>,
    pub tab: HistoryTab,
    pub search: String,
    /// Lo encontrado con `search`; se empieza de nuevo cuando cambia `list`.
    pub found: history_text::Search,
    /// Borrado por confirmar: una sesión de la lista (por id) o una reunión del detalle.
    pub confirm_row: Option<String>,
    /// El control que se usó con el teclado va a desaparecer: el foco pasa a lo que lo sustituye.
    pub refocus: bool,
    pub confirm_item: Option<(HistoryTab, usize)>,
}

/// Perfil que se está creando (sin `id`) o editando.
#[derive(Clone, Default)]
pub struct ProfileForm {
    pub id: Option<String>,
    pub name: String,
    pub instructions: String,
}

#[derive(Default)]
pub struct ProfilesScreen {
    pub form: Option<ProfileForm>,
    pub error: Option<&'static str>,
    pub confirm_delete: Option<String>,
}

/// Lo que ya se aplicó a la ventana y lo que falta por aplicar.
pub struct WindowState {
    was_live: bool,
    /// Tamaño y posición de antes de la sesión.
    before_live: Option<(Vec2, Pos2)>,
    last_save: Instant,
    applied_capture: Option<bool>,
    applied_click_through: bool,
    icons_dirty: bool,
}

pub struct App {
    pub rt: tokio::runtime::Runtime,
    pub em: Emitter,
    rx: Receiver<Ev>,
    system: System,

    pub config: settings::Config,
    pub creds: settings::Credentials,
    pub prefs: settings::Preferences,
    pub keybinds: shortcuts::Keybinds,
    pub profiles: Vec<profiles::CustomProfile>,
    pub attachments: Vec<attachments::Attachment>,
    /// Cambios escritos a mano que aún no se han guardado.
    pub prefs_dirty: Option<Instant>,
    pub creds_dirty: Option<Instant>,
    /// Cuántas veces se ha borrado todo: lo que se estaba leyendo antes ya no se guarda.
    erase_no: u64,

    pub test: TestState,
    pub models: Vec<String>,
    /// Modelos para capturas, por orden: si uno falla se prueba el siguiente.
    pub vision_models: Vec<String>,
    /// El que pasa a texto lo que se dice por el micrófono.
    pub transcription_model: Option<String>,
    pub evals: Evaluation,

    pub live: Option<Live>,
    pub meeting: Meeting,
    /// Sube al empezar o terminar una sesión: lo que llegue de la anterior se descarta.
    session_no: Arc<AtomicU64>,
    screen_mode: Arc<AtomicU8>,
    pub text_input: String,
    pub pending_scroll: f32,
    pub click_through: bool,
    /// Prueba de audio en curso (antes de la reunión) y su resultado: ¿se oyó algo?
    pub audio_test: Option<AudioTest>,
    pub audio_result: Option<AudioCheck>,

    pub lang: Lang,
    pub pal: Palette,
    pub logo: Logo,
    pub view: View,
    pub window: WindowState,
    pub win_right: f32,
    pub toast: Option<(String, Instant)>,
    /// La versión publicada, si es más nueva que esta.
    newer: Option<String>,
    pub home: HomeScreen,
    pub keys: KeysScreen,
    pub files: FilesCard,
    pub history: HistoryScreen,
    /// Los resúmenes que se están escribiendo o que fallaron, por sesión.
    pub summaries: HashMap<String, Summarizing>,
    exporting: export::Exporting,
    pub profile: ProfilesScreen,
    /// Atajo que se está cambiando.
    pub capturing_keybind: Option<String>,
    pub confirm_delete_all: bool,
    /// Se está leyendo el aviso previo a activar el micrófono.
    pub confirm_microphone: bool,
    pub settings_msg: String,
    pub icon_tiles: Vec<(appicon::Style, egui::TextureHandle)>,
    pub header_icon: Option<(appicon::Style, egui::TextureHandle)>,
}

impl App {
    /// `connect` crea lo que la app toma de fuera (`System::start`; las pruebas, uno simulado).
    pub fn new(
        ctx: &egui::Context,
        connect: impl FnOnce(&egui::Context, &Emitter, Lang, appicon::Style) -> System,
    ) -> std::io::Result<Self> {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?;
        crate::store::seal_old_files();
        history::seal_old_files();
        let mut prefs = settings::load_prefs();
        let profiles = profiles::load();
        prefs.selected_profile = profiles::selection(&profiles, &prefs.selected_profile);
        let lang = Lang::from_key(&prefs.ui_language);
        let (tx, rx) = channel();
        let em = Emitter::new(tx, ctx.clone());
        let (_, tray_style) = appicon::shown(&prefs);
        let system = connect(ctx, &em, lang, tray_style);
        crate::ui::setup(ctx);

        let mut app = Self {
            rt,
            em,
            rx,
            system,
            config: settings::load_config(),
            creds: settings::load_credentials(),
            pal: theme::palette(&prefs.theme),
            prefs,
            keybinds: shortcuts::load_keybinds(),
            profiles,
            attachments: attachments::load(),
            prefs_dirty: None,
            creds_dirty: None,
            erase_no: 0,
            test: TestState::Idle,
            models: Vec::new(),
            vision_models: Vec::new(),
            transcription_model: None,
            evals: Evaluation {
                results: evals::load(),
                ..Default::default()
            },
            live: None,
            meeting: Meeting::default(),
            session_no: Default::default(),
            screen_mode: Default::default(),
            text_input: String::new(),
            pending_scroll: 0.0,
            click_through: false,
            audio_test: None,
            audio_result: None,
            lang,
            logo: Logo::load(),
            view: View::Home,
            window: WindowState::new(),
            win_right: 0.0,
            toast: None,
            newer: None,
            home: HomeScreen {
                step: 0,
                practice: false,
                step_height: 423.0,
                instructions_height: 130.0,
            },
            keys: Default::default(),
            files: Default::default(),
            history: Default::default(),
            summaries: HashMap::new(),
            exporting: Default::default(),
            profile: Default::default(),
            capturing_keybind: None,
            confirm_delete_all: false,
            confirm_microphone: false,
            settings_msg: String::new(),
            icon_tiles: Vec::new(),
            header_icon: None,
        };
        app.apply_theme(ctx);
        app.register_hotkeys();
        app.connect_saved_key();
        app.apply_dev_options(ctx);
        app.check_updates();
        Ok(app)
    }

    pub fn onboarding(&self) -> bool {
        !self.config.onboarded
    }

    pub fn is_live(&self) -> bool {
        self.view == View::Assistant
    }

    /// El audio de la sesión en curso.
    pub fn capture(&self) -> Option<&Capture> {
        self.live.as_ref().map(|live| &live.capture)
    }

    pub fn show_toast(&mut self, msg: &str) {
        self.toast = Some((msg.to_string(), Instant::now()));
    }

    /// Abre una página en el navegador; si no se puede, al menos se ve la dirección.
    pub fn open_page(&mut self, url: &str) {
        if !(self.system.browse)(url) {
            self.show_toast(url);
        }
    }

    /// Lo que no espera a que se pinte: eventos, guardados pendientes y cierre.
    pub fn tick(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.rx.try_recv() {
            self.handle_event(ctx, ev);
        }
        if crate::secure::take_save_failure() {
            self.show_toast(
                self.lang
                    .tr("Could not save. Free up space or close the program using the file, then reopen the app."),
            );
        }
        self.save_after_typing();
        // Aquí y no al pintar: minimizada, la ventana se cierra sin volver a pintarse.
        if ctx.input(|i| i.viewport().close_requested()) {
            self.flush_prefs();
            // Cerrar a media sesión guarda lo que ya se veía.
            if self.live.is_some() || self.is_live() {
                self.close_session();
            }
            drop(crate::secure::finish_writing()); // no a un diálogo abierto
        }
        self.watch_audio();
        self.save_heard();
        self.watch_microphone();
        self.tick_audio_test(ctx);
    }
}
