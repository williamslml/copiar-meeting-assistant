//! Almacenamiento local en %APPDATA%\<slug>-config.
use crate::brand;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

pub fn config_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join(format!("{}-config", brand::SLUG))
}

fn history_dir() -> PathBuf {
    config_dir().join("history")
}

/// Lee un archivo de la carpeta de la app; si falta o está dañado, los valores de fábrica.
pub fn read_json<T: for<'de> Deserialize<'de> + Default>(name: &str) -> T {
    crate::secure::load_json(&config_dir().join(name)).unwrap_or_default()
}

fn write_json<T: Serialize + ?Sized>(name: &str, value: &T) {
    crate::secure::save_json(&config_dir().join(name), value, false);
}

/// Para lo personal (clave, contexto, perfiles, adjuntos): cifrado con la cuenta de Windows.
pub fn write_private<T: Serialize + ?Sized>(name: &str, value: &T) {
    crate::secure::save_json(&config_dir().join(name), value, true);
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub onboarded: bool,
    pub gemini_live_model: String,
    /// true si el usuario eligió el modelo a mano: la recomendación ya no lo cambia.
    pub model_chosen_by_user: bool,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Credentials {
    pub api_key: String,
}

/// Opacidad real que corresponde al 0 del deslizador: más transparente que esto la ventana no se vería.
const MIN_OPACITY: f32 = 0.30;

/// Convierte la posición del deslizador (0 = muy transparente, 100 = sólida) en opacidad real.
pub fn window_opacity(solidity: u8) -> f32 {
    MIN_OPACITY + (1.0 - MIN_OPACITY) * f32::from(solidity.min(100)) / 100.0
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct Preferences {
    pub custom_prompt: String,
    pub selected_profile: String,
    pub selected_language: String,
    pub selected_image_quality: String,
    pub font_size: f32,
    pub google_search_enabled: bool,
    pub content_protection: bool,
    pub theme: String,
    pub ui_language: String,
    pub realtime: bool,
    pub screen_mode: String,
    pub reply_delay_ms: u32,
    /// Gasta menos cuota: menos memoria, instrucciones más cortas y menos imágenes.
    pub saving_mode: bool,
    /// Tipo de respuesta: "short", "medium" o "long".
    pub reply_length: String,
    /// Idioma de las respuestas ("auto", "es", "en"), tono ("default", "formal", "friendly", "human", "direct") y nivel ("standard", "simple", "technical").
    pub answer_language: String,
    pub tone: String,
    pub level: String,
    /// Solidez de toda la ventana: 0 = muy transparente, 100 = sólida.
    pub window_solidity: u8,
    pub app_icon: String,
    pub icon_target: String,
    pub window_size: Option<[f32; 2]>,
    pub window_pos: Option<[f32; 2]>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            custom_prompt: String::new(),
            selected_profile: "interview".into(),
            selected_language: "es-US".into(),
            selected_image_quality: "medium".into(),
            font_size: 20.0,
            google_search_enabled: false,
            content_protection: true,
            theme: "dark".into(),
            ui_language: "es".into(),
            realtime: true,
            screen_mode: "auto".into(),
            reply_delay_ms: 1200,
            saving_mode: true,
            reply_length: "short".into(),
            answer_language: "auto".into(),
            tone: "default".into(),
            level: "standard".into(),
            window_solidity: 100,
            app_icon: "brand".into(),
            icon_target: "both".into(),
            window_size: None,
            window_pos: None,
        }
    }
}

pub type Keybinds = HashMap<String, String>;

pub const KEYBIND_ACTIONS: [&str; 12] = [
    "moveUp",
    "moveDown",
    "moveLeft",
    "moveRight",
    "toggleVisibility",
    "toggleClickThrough",
    "nextStep",
    "previousResponse",
    "nextResponse",
    "scrollUp",
    "scrollDown",
    "emergencyErase",
];

pub fn default_keybinds() -> Keybinds {
    [
        ("moveUp", "Ctrl+Up"),
        ("moveDown", "Ctrl+Down"),
        ("moveLeft", "Ctrl+Left"),
        ("moveRight", "Ctrl+Right"),
        ("toggleVisibility", "Ctrl+\\"),
        ("toggleClickThrough", "Ctrl+M"),
        ("nextStep", "Ctrl+Enter"),
        ("previousResponse", "Ctrl+["),
        ("nextResponse", "Ctrl+]"),
        ("scrollUp", "Ctrl+Shift+Up"),
        ("scrollDown", "Ctrl+Shift+Down"),
        ("emergencyErase", "Ctrl+Shift+E"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Turn {
    pub timestamp: u64,
    pub transcription: String,
    pub ai_response: String,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct ScreenAnalysis {
    pub timestamp: u64,
    pub prompt: String,
    pub response: String,
    pub model: String,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Session {
    pub session_id: String,
    pub created_at: u64,
    pub last_updated: u64,
    pub profile: Option<String>,
    pub custom_prompt: Option<String>,
    pub conversation_history: Vec<Turn>,
    pub screen_analysis_history: Vec<ScreenAnalysis>,
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn load_config() -> Config {
    read_json("config.json")
}
pub fn save_config(c: &Config) {
    write_json("config.json", c);
}
pub fn load_credentials() -> Credentials {
    read_json("credentials.json")
}

/// Cifra lo personal que una versión anterior guardó en claro.
pub fn seal_old_files() {
    for name in [
        "credentials.json",
        "preferences.json",
        "profiles.json",
        "attachments.json",
    ] {
        crate::secure::seal_existing(&config_dir().join(name));
    }
    let history = fs::read_dir(history_dir())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path());
    for path in history.filter(|p| p.extension().is_some_and(|x| x == "json")) {
        crate::secure::seal_existing(&path);
    }
}
pub fn save_credentials(c: &Credentials) {
    write_private("credentials.json", c);
}
pub fn load_prefs() -> Preferences {
    read_json("preferences.json")
}
pub fn save_prefs(p: &Preferences) {
    write_private("preferences.json", p);
}
pub fn load_keybinds() -> Keybinds {
    let mut k = default_keybinds();
    let saved: Option<Keybinds> = crate::secure::load_json(&config_dir().join("keybinds.json"));
    if let Some(saved) = saved {
        k.extend(saved);
    }
    k
}
pub fn save_keybinds(k: &Keybinds) {
    write_json("keybinds.json", k);
}
pub fn reset_keybinds() {
    let _ = fs::remove_file(config_dir().join("keybinds.json"));
}

pub fn save_session(s: &Session) {
    crate::secure::save_json(
        &history_dir().join(format!("{}.json", s.session_id)),
        s,
        true,
    );
}

pub fn load_sessions() -> Vec<Session> {
    let mut out: Vec<Session> = fs::read_dir(history_dir())
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "json"))
                .filter_map(|p| crate::secure::load_json::<Session>(&p))
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|s| std::cmp::Reverse(s.created_at));
    out
}

pub fn delete_session(id: &str) {
    let _ = fs::remove_file(history_dir().join(format!("{id}.json")));
}

/// Última lista de modelos obtenida con éxito: permite abrir ya conectado y comprobar por detrás.
pub fn load_models() -> Option<crate::gemini::ModelList> {
    let list: crate::gemini::ModelList = read_json("models.json");
    (!list.live.is_empty()).then_some(list)
}
pub fn save_models(list: &crate::gemini::ModelList) {
    write_json("models.json", list);
}
pub fn forget_models() {
    let _ = fs::remove_file(config_dir().join("models.json"));
}

/// Borra todos los datos locales (ajustes, clave e historial) y deja los valores iniciales.
pub fn clear_all() -> bool {
    let dir = config_dir();
    // Primero lo personal: si otro programa retiene algún archivo, que no sea uno de estos.
    for name in [
        "credentials.json",
        "preferences.json",
        "profiles.json",
        "attachments.json",
    ] {
        let _ = fs::remove_file(dir.join(name));
    }
    let _ = fs::remove_dir_all(history_dir());
    let mut gone = false;
    for _ in 0..5 {
        gone = fs::remove_dir_all(&dir).is_ok() || !dir.exists();
        if gone {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let _ = fs::create_dir_all(history_dir());
    save_config(&Config {
        onboarded: false,
        ..Config::default()
    });
    gone
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_keybinds_cover_every_action() {
        let d = default_keybinds();
        for a in KEYBIND_ACTIONS {
            assert!(d.contains_key(a), "falta {a}");
        }
        assert_eq!(d.len(), KEYBIND_ACTIONS.len());
    }

    #[test]
    fn the_slider_goes_from_see_through_to_solid_and_never_invisible() {
        assert!((window_opacity(100) - 1.0).abs() < 1e-6);
        assert!((window_opacity(0) - 0.30).abs() < 1e-6);
        assert!(window_opacity(50) > window_opacity(0) && window_opacity(50) < 1.0);
    }

    #[test]
    fn partial_preferences_fill_in_defaults() {
        let p: Preferences =
            serde_json::from_str(r#"{"theme":"light","customPrompt":"hola"}"#).unwrap();
        assert_eq!(p.theme, "light");
        assert_eq!(p.custom_prompt, "hola");
        assert_eq!(p.selected_profile, "interview");
        assert!(p.content_protection);
    }

    #[test]
    fn files_with_unknown_fields_still_load() {
        // Un archivo puede traer campos que esta versión ya no usa.
        let p: Preferences = serde_json::from_str(r#"{"providerMode":"byok","audioMode":"speaker_only","whisperModel":"tiny.en","fontSize":20}"#).unwrap();
        assert_eq!(p.font_size, 20.0);
        let c: Config =
            serde_json::from_str(r#"{"configVersion":1,"onboarded":true,"groqModel":"x"}"#)
                .unwrap();
        assert!(c.onboarded);
    }
}
