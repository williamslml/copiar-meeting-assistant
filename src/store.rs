//! Almacenamiento local en %APPDATA%\<slug>-config.
use crate::brand;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

pub fn config_dir() -> PathBuf {
    base_dir(std::env::var_os("APPDATA"), std::env::var_os("USERPROFILE"))
        .join(format!("{}-config", brand::SLUG))
}

/// `APPDATA` o, si falta, su sitio habitual: nunca la carpeta desde la que se abrió la app.
fn base_dir(appdata: Option<OsString>, profile: Option<OsString>) -> PathBuf {
    let set = |v: Option<OsString>| v.filter(|v| !v.is_empty()).map(PathBuf::from);
    set(appdata)
        .or_else(|| set(profile).map(|p| p.join("AppData").join("Roaming")))
        .unwrap_or_else(|| PathBuf::from("."))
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

/// Claves en total: la principal y las de repuesto.
pub const MAX_KEYS: usize = 5;

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Credentials {
    /// La clave principal (la única en versiones anteriores).
    pub api_key: String,
    /// Claves de otras cuentas, por orden, para cuando se agote la cuota.
    #[serde(deserialize_with = "readable_keys")]
    pub extra: Vec<ExtraKey>,
}

/// Las claves que se entiendan: una lista dañada no puede llevarse por delante la principal.
fn readable_keys<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<ExtraKey>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    let items = value.as_array().cloned().unwrap_or_default();
    Ok(items
        .into_iter()
        .filter(serde_json::Value::is_object)
        .filter_map(|item| serde_json::from_value(item).ok())
        .collect())
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ExtraKey {
    pub name: String,
    pub api_key: String,
    /// Vacío: el mismo modelo que la principal.
    pub model: String,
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
#[serde(default)]
pub struct Turn {
    pub timestamp: u64,
    pub transcription: String,
    pub ai_response: String,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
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
    let mut c: Credentials = read_json("credentials.json");
    c.extra.truncate(MAX_KEYS - 1);
    c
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
    // El historial puede ser enorme (con antivirus, minutos): no retiene la primera ventana.
    let dir = history_dir();
    std::thread::spawn(move || seal_history(&dir));
}

/// Serializa lo que escribe o borra el historial: sin esto, cifrar un archivo antiguo podría
/// volver a crear uno recién borrado.
fn history_lock() -> std::sync::MutexGuard<'static, ()> {
    static HISTORY: std::sync::Mutex<()> = std::sync::Mutex::new(());
    HISTORY.lock().unwrap_or_else(|e| e.into_inner())
}

fn seal_history(dir: &Path) {
    let history = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path());
    for path in history.filter(|p| p.extension().is_some_and(|x| x == "json")) {
        let sealing = history_lock();
        crate::secure::seal_existing(&path);
        drop(sealing);
        // Deja pasar a quien espera para guardar o borrar: el candado no respeta el turno.
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}
pub fn save_credentials(c: &Credentials) {
    write_private("credentials.json", c);
}
/// "Restaurar todos los ajustes": vuelven los de fábrica, pero el idioma y lo que la persona
/// escribió (sus instrucciones) no son ajustes y se conservan.
pub fn restored_prefs(old: &Preferences) -> Preferences {
    Preferences {
        custom_prompt: old.custom_prompt.clone(),
        ui_language: old.ui_language.clone(),
        ..Default::default()
    }
}

pub fn load_prefs() -> Preferences {
    in_range(read_json("preferences.json"))
}

/// El archivo puede venir editado a mano: un tamaño de letra absurdo dejaría las respuestas ilegibles.
fn in_range(mut p: Preferences) -> Preferences {
    p.font_size = if p.font_size.is_finite() {
        p.font_size.clamp(12.0, 40.0)
    } else {
        Preferences::default().font_size
    };
    p
}
pub fn save_prefs(p: &Preferences) {
    write_private("preferences.json", p);
}
pub fn load_keybinds() -> Keybinds {
    let saved: Option<Keybinds> = crate::secure::load_json(&config_dir().join("keybinds.json"));
    merged_keybinds(saved.unwrap_or_default())
}

/// El archivo puede venir editado a mano: solo valen combinaciones que no dejen a otras aplicaciones
/// sin una tecla y que no se repitan; si no, la de fábrica. El borrado de emergencia elige primero.
fn merged_keybinds(saved: Keybinds) -> Keybinds {
    let defaults = default_keybinds();
    let mut taken = Vec::new();
    let mut out = Keybinds::new();
    let first = std::iter::once("emergencyErase");
    for action in first.chain(
        KEYBIND_ACTIONS
            .into_iter()
            .filter(|a| *a != "emergencyErase"),
    ) {
        let combo = [saved.get(action), defaults.get(action)]
            .into_iter()
            .flatten()
            .find(|c| global_key(c).is_some_and(|id| !taken.contains(&id)));
        taken.extend(combo.and_then(|c| global_key(c)));
        out.insert(action.to_string(), combo.cloned().unwrap_or_default());
    }
    out
}

/// Identificador de la combinación, si sirve como atajo global: con Ctrl, Alt o Win, o una tecla F.
fn global_key(combo: &str) -> Option<u32> {
    use global_hotkey::hotkey::{Code as C, Modifiers as M};
    let key = crate::keys::parse(combo)?;
    let function = matches!(
        key.key,
        C::F1
            | C::F2
            | C::F3
            | C::F4
            | C::F5
            | C::F6
            | C::F7
            | C::F8
            | C::F9
            | C::F10
            | C::F11
            | C::F12
    );
    let modified = key.mods.intersects(M::CONTROL | M::ALT | M::META);
    (function || modified).then_some(key.id())
}
pub fn save_keybinds(k: &Keybinds) {
    write_json("keybinds.json", k);
}
pub fn reset_keybinds() {
    let _ = fs::remove_file(config_dir().join("keybinds.json"));
}

pub fn save_session(s: &Session) {
    let _history = history_lock();
    crate::secure::save_json(
        &history_dir().join(format!("{}.json", s.session_id)),
        s,
        true,
    );
}

pub fn load_sessions() -> Vec<Session> {
    load_sessions_from(&history_dir())
}

fn load_sessions_from(dir: &Path) -> Vec<Session> {
    let mut out: Vec<Session> = fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "json"))
                .filter_map(|p| {
                    // El id es el nombre del archivo: es el que se usa para borrarlo y volver a guardarlo.
                    let mut session = crate::secure::load_json::<Session>(&p)?;
                    session.session_id = p.file_stem()?.to_string_lossy().into_owned();
                    Some(session)
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|s| std::cmp::Reverse(s.created_at));
    out
}

/// Borra una sesión del historial; `false` si sigue en el disco.
pub fn delete_session(id: &str) -> bool {
    let _history = history_lock();
    remove_retrying(&history_dir().join(format!("{id}.json")))
}

/// Borra un archivo, insistiendo si otro programa lo retiene un momento. Si ya no estaba, también vale.
fn remove_retrying(path: &Path) -> bool {
    for _ in 0..10 {
        match fs::remove_file(path) {
            Ok(()) => return true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return true,
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(50)),
        }
    }
    false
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

/// Borra la carpeta archivo por archivo, para que uno en uso no salve a los demás; `false` si algo quedó.
/// No entra en enlaces ni uniones: los quita sin tocar a dónde apuntan.
fn clear_dir(dir: &Path) -> bool {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            clear_dir(&path);
        } else if fs::remove_file(&path).is_err() {
            let _ = fs::remove_dir(&path); // una unión o un enlace a una carpeta
        }
    }
    fs::remove_dir(dir).is_ok()
}

/// Borra todos los datos locales (ajustes, clave e historial) y deja los valores iniciales.
pub fn clear_all() -> bool {
    let _history = history_lock();
    let dir = config_dir();
    let mut gone = false;
    for _ in 0..5 {
        gone = clear_dir(&dir) || !dir.exists();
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

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir()
            .join(format!("copiar-store-{}", std::process::id()))
            .join(name);
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_damaged_list_of_extra_keys_does_not_lose_the_main_one() {
        for extra in [
            "null",
            "[1]",
            r#"[1,{"name":"b","apiKey":"k2","model":""}]"#,
            "{}",
        ] {
            let json = format!(r#"{{"apiKey":"k1","extra":{extra}}}"#);
            let c: Credentials = serde_json::from_str(&json).expect(extra);
            assert_eq!(c.api_key, "k1");
            assert!(c.extra.iter().all(|k| k.api_key == "k2"), "{extra}");
        }
    }

    #[test]
    fn the_single_key_of_before_is_read_and_extra_keys_are_kept() {
        let mut c: Credentials = serde_json::from_str(r#"{"apiKey":"a"}"#).unwrap();
        assert!(c.api_key == "a" && c.extra.is_empty());
        c.extra.push(ExtraKey {
            name: "Trabajo".into(),
            api_key: "b".into(),
            ..Default::default()
        });
        let back: Credentials = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert!(back.extra[0].name == "Trabajo" && back.extra[0].api_key == "b");
    }

    #[cfg(windows)]
    #[test]
    fn a_file_in_use_does_not_keep_the_others_from_being_erased() {
        use std::os::windows::fs::OpenOptionsExt;
        let base = scratch("borrado");
        let dir = base.join("datos");
        let history = dir.join("history");
        fs::create_dir_all(&history).unwrap();
        let files = ["a.json", "b.json", "c.json", "d.dañado", "e.tmp"].map(|n| history.join(n));
        for f in &files {
            fs::write(f, "x").unwrap();
        }
        fs::write(dir.join("credentials.json"), "x").unwrap();
        let mut frozen = fs::metadata(&files[4]).unwrap().permissions();
        frozen.set_readonly(true);
        fs::set_permissions(&files[4], frozen).unwrap();
        // Una unión hacia fuera: se quita, pero lo que hay al otro lado no es de la app.
        let outside = base.join("fuera");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("ajeno.txt"), "no tocar").unwrap();
        let linked = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(dir.join("union"))
            .arg(&outside)
            .output()
            .unwrap();
        assert!(linked.status.success(), "no se pudo crear la unión");

        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&files[1])
            .unwrap();
        assert!(!clear_dir(&dir), "queda un archivo en uso");
        for (i, f) in files.iter().enumerate() {
            assert_eq!(f.exists(), i == 1, "{}", f.display());
        }
        assert!(!dir.join("credentials.json").exists() && !dir.join("union").exists());
        assert!(outside.join("ajeno.txt").exists());
        drop(lock);
        assert!(clear_dir(&dir) && !dir.exists());
    }

    #[cfg(windows)]
    #[test]
    fn a_session_that_cannot_be_deleted_is_reported() {
        use std::os::windows::fs::OpenOptionsExt;
        let file = scratch("sesion").join("1.json");
        fs::write(&file, "{}").unwrap();
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&file)
            .unwrap();
        assert!(!remove_retrying(&file) && file.exists());
        drop(lock);
        assert!(remove_retrying(&file) && remove_retrying(&file) && !file.exists());
    }

    #[test]
    fn a_session_is_named_after_its_file_not_after_what_it_says() {
        let dir = scratch("copias");
        let saved = Session {
            session_id: r"..\..\fuera".into(),
            created_at: 1,
            ..Default::default()
        };
        for name in ["111.json", "111 - copia.json"] {
            assert!(crate::secure::save_json(&dir.join(name), &saved, false));
        }
        let mut ids: Vec<String> = load_sessions_from(&dir)
            .into_iter()
            .map(|s| s.session_id)
            .collect();
        ids.sort();
        assert_eq!(ids, ["111", "111 - copia"]);
    }

    #[test]
    fn shortcuts_edited_by_hand_cannot_steal_single_keys_or_repeat() {
        let saved = |list: &[(&str, &str)]| {
            merged_keybinds(
                list.iter()
                    .map(|(a, c)| (a.to_string(), c.to_string()))
                    .collect(),
            )
        };
        let k = saved(&[
            ("emergencyErase", "E"),
            ("nextStep", "nada"),
            ("scrollUp", "Shift+A"),
            ("moveUp", "ctrl+e"),
            ("moveDown", "F8"),
            ("moveLeft", "Alt+K"),
            ("moveRight", "Alt+K"),
            ("previousResponse", "Ctrl+Shift+E"),
        ]);
        let defaults = default_keybinds();
        for action in ["emergencyErase", "nextStep", "scrollUp", "previousResponse"] {
            assert_eq!(k[action], defaults[action], "{action}");
        }
        assert_eq!(k["moveUp"], "ctrl+e");
        assert_eq!(k["moveDown"], "F8");
        assert_eq!(k["moveLeft"], "Alt+K");
        assert_eq!(k["moveRight"], defaults["moveRight"], "repetido");
        // Si la de fábrica ya está ocupada, la acción queda sin atajo en vez de chocar.
        assert_eq!(saved(&[("moveUp", "Ctrl+Enter")])["nextStep"], "");
        assert_eq!(k.len(), defaults.len());
    }

    #[test]
    fn a_font_size_written_by_hand_stays_readable() {
        for (written, shown) in [
            ("1e39", 40.0),
            ("1e30", 40.0),
            ("-5", 12.0),
            ("0", 12.0),
            ("24", 24.0),
        ] {
            let p = serde_json::from_str(&format!(r#"{{"fontSize":{written}}}"#)).unwrap();
            let size = in_range(p).font_size;
            assert!(
                size == shown || written == "1e39" && size == 20.0,
                "{written}: {size}"
            );
        }
    }

    #[test]
    fn without_appdata_the_data_stays_in_the_user_folder() {
        let some = |s: &str| Some(OsString::from(s));
        let home = Path::new("C:/Users/x").join("AppData").join("Roaming");
        assert_eq!(
            base_dir(some("D:/datos"), some("C:/Users/x")),
            Path::new("D:/datos")
        );
        assert_eq!(base_dir(None, some("C:/Users/x")), home);
        assert_eq!(base_dir(some(""), some("C:/Users/x")), home);
        assert_eq!(base_dir(None, None), Path::new("."));
    }

    #[test]
    fn restoring_the_settings_keeps_what_the_person_wrote() {
        let old = Preferences {
            custom_prompt: "Mi currículum".into(),
            ui_language: "en".into(),
            theme: "light".into(),
            ..Default::default()
        };
        let new = restored_prefs(&old);
        assert_eq!(new.custom_prompt, "Mi currículum");
        assert_eq!(new.ui_language, "en");
        assert_eq!(new.theme, Preferences::default().theme);
    }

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

    #[test]
    fn a_session_without_a_field_still_shows() {
        let dir = scratch("campo-ausente");
        let old = r#"{"sessionId":"1","conversationHistory":[{"timestamp":1,"transcription":"a"}],
            "screenAnalysisHistory":[{"timestamp":2,"prompt":"p","response":"r"}]}"#;
        fs::write(dir.join("1.json"), old).unwrap();
        assert_eq!(load_sessions_from(&dir).len(), 1);
    }

    #[test]
    fn a_session_erased_while_old_files_are_sealed_stays_erased() {
        let dir = scratch("borrado-al-cifrar");
        let file = dir.join("1.json");
        fs::write(&file, r#"{"sessionId":"1"}"#).unwrap();
        let lock = history_lock();
        let sealing = {
            let dir = dir.clone();
            std::thread::spawn(move || seal_history(&dir))
        };
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(
            fs::read(&file).unwrap().starts_with(b"{"),
            "no esperó su turno"
        );
        fs::remove_file(&file).unwrap();
        drop(lock);
        sealing.join().unwrap();
        assert!(!file.exists());
    }
}
