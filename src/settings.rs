//! Ajustes, claves y estado de la app: qué se guarda y con qué valores empieza.
use crate::{i18n::Lang, store};
use serde::{Deserialize, Serialize};

/// Claves en total: la principal y las de repuesto.
pub const MAX_KEYS: usize = 5;
/// Opacidad real que corresponde al 0 del deslizador: más transparente que esto la ventana no se vería.
const MIN_OPACITY: f32 = 0.30;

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

impl ExtraKey {
    /// Cómo se la llama: su nombre o, sin él, su número de cuenta (la principal es la 1).
    pub fn title(&self, position: usize, lang: Lang) -> String {
        match self.name.trim() {
            "" => format!("{} #{}", lang.tr("Account"), position + 2),
            name => name.to_string(),
        }
    }
}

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
    /// Escuchar también el micrófono durante la sesión.
    pub microphone: bool,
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
    /// Con quién se practica ("woman" o "man") y si se leyó qué se envía.
    pub practice_partner: String,
    pub practice_notice_read: bool,
    /// De quien practica, para las iniciales de su recuadro: no sale del equipo.
    pub practice_name: String,
    pub practice_captions: bool,
    /// Al terminar una sesión, pedir su resumen: gasta una petición de la cuota.
    pub session_summary: bool,
    /// Al abrir la app, preguntar a GitHub si hay una versión más nueva.
    pub check_updates: bool,
    /// La última versión cuyo aviso se descartó.
    pub dismissed_version: String,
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
            microphone: false,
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
            practice_partner: "woman".into(),
            practice_notice_read: false,
            practice_name: String::new(),
            practice_captions: true,
            session_summary: true,
            check_updates: true,
            dismissed_version: String::new(),
            window_size: None,
            window_pos: None,
        }
    }
}

pub fn load_config() -> Config {
    store::read_json("config.json")
}

pub fn save_config(c: &Config) {
    store::write_json("config.json", c);
}

pub fn load_credentials() -> Credentials {
    let mut c: Credentials = store::read_json("credentials.json");
    c.extra.truncate(MAX_KEYS - 1);
    c
}

pub fn save_credentials(c: &Credentials) {
    store::write_private("credentials.json", c);
}

/// "Restaurar todos los ajustes": vuelven los de fábrica, pero el idioma y lo que la persona
/// escribió (sus instrucciones y su nombre) o ya descartó (un aviso de versión) no son ajustes y se conservan.
pub fn restored_prefs(old: &Preferences) -> Preferences {
    Preferences {
        custom_prompt: old.custom_prompt.clone(),
        practice_name: old.practice_name.clone(),
        ui_language: old.ui_language.clone(),
        dismissed_version: old.dismissed_version.clone(),
        ..Default::default()
    }
}

pub fn load_prefs() -> Preferences {
    in_range(store::read_json("preferences.json"))
}

/// Tamaños de letra de las respuestas.
pub const TEXT_SIZES: std::ops::RangeInclusive<f32> = 12.0..=40.0;

/// El archivo puede venir editado a mano: un tamaño de letra absurdo dejaría las respuestas ilegibles.
fn in_range(mut p: Preferences) -> Preferences {
    p.font_size = if p.font_size.is_finite() {
        p.font_size.clamp(*TEXT_SIZES.start(), *TEXT_SIZES.end())
    } else {
        Preferences::default().font_size
    };
    p
}

pub fn save_prefs(p: &Preferences) {
    store::write_private("preferences.json", p);
}

/// Borra todos los datos locales y deja los valores iniciales; `false` si algo quedó en el disco.
pub fn erase_everything() -> bool {
    let gone = store::clear_all();
    save_config(&Config::default());
    gone
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn restoring_the_settings_keeps_what_the_person_wrote() {
        let old = Preferences {
            custom_prompt: "Mi currículum".into(),
            practice_name: "Ana".into(),
            ui_language: "en".into(),
            theme: "light".into(),
            ..Default::default()
        };
        let new = restored_prefs(&old);
        assert_eq!(new.custom_prompt, "Mi currículum");
        assert_eq!(new.practice_name, "Ana");
        assert_eq!(new.ui_language, "en");
        assert_eq!(new.theme, Preferences::default().theme);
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
        assert!(p.session_summary);
        assert!(!p.microphone, "apagado mientras no se active");
        assert!(!p.practice_notice_read, "el aviso aún no se ha leído");
        assert!(p.practice_partner == "woman" && p.practice_captions);
        assert!(p.check_updates && p.dismissed_version.is_empty());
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
