//! Perfiles creados por el usuario. Se guardan en `profiles.json`, junto al resto de la configuración.
use crate::{i18n::Lang, prompts, store};
use serde::{Deserialize, Serialize};

/// Longitud máxima del nombre: tiene que caber en el desplegable.
pub const NAME_MAX: usize = 20;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CustomProfile {
    pub id: String,
    pub name: String,
    pub instructions: String,
}

const FILE: &str = "profiles.json";

pub fn load() -> Vec<CustomProfile> {
    store::read_json(FILE)
}

pub fn save(list: &[CustomProfile]) {
    // En modo de ejemplo (pruebas) no se escribe nada en disco.
    if crate::dev_var("COPIAR_DEMO").is_some() {
        return;
    }
    store::write_private(FILE, list);
}

/// Clave con la que se guarda un perfil propio en las preferencias y en el historial.
pub fn key_of(p: &CustomProfile) -> String {
    format!("custom-{}", p.id)
}

fn find<'a>(list: &'a [CustomProfile], key: &str) -> Option<&'a CustomProfile> {
    let id = key.strip_prefix("custom-")?;
    list.iter().find(|p| p.id == id)
}

/// Todos los perfiles que se pueden elegir: (clave, nombre visible). Los incluidos van primero.
pub fn all(list: &[CustomProfile], lang: Lang) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = prompts::PROFILES
        .iter()
        .map(|p| (p.key.to_string(), lang.tr(p.label).to_string()))
        .collect();
    out.extend(list.iter().map(|p| (key_of(p), p.name.clone())));
    out
}

/// Nombre de un perfil por su clave. Si era propio y ya se borró, devuelve "Sesión".
pub fn label(list: &[CustomProfile], key: &str, lang: Lang) -> String {
    if key.starts_with("custom-") {
        return find(list, key)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| lang.tr("Session").to_string());
    }
    lang.tr(prompts::profile(key).label).to_string()
}

/// Instrucciones completas para la IA según el perfil elegido (incluido o propio).
pub fn system_prompt(
    list: &[CustomProfile],
    key: &str,
    context: &str,
    google_search: bool,
) -> String {
    match find(list, key) {
        Some(p) => prompts::custom_prompt(&p.instructions, context, google_search),
        None => prompts::system_prompt(key, context, google_search),
    }
}

/// Comprueba un perfil antes de guardarlo. `editing` es el id que se está editando, si lo hay.
/// Devuelve el mensaje de error (en inglés, para traducirlo al mostrarlo).
pub fn validate(
    list: &[CustomProfile],
    editing: Option<&str>,
    name: &str,
    instructions: &str,
    lang: Lang,
) -> Result<(), &'static str> {
    let name = name.trim();
    if name.is_empty() || instructions.trim().is_empty() {
        return Err("Write a name and the instructions.");
    }
    let lower = name.to_lowercase();
    let taken_builtin = prompts::PROFILES
        .iter()
        .any(|p| lang.tr(p.label).to_lowercase() == lower || p.label.to_lowercase() == lower);
    let taken_custom = list
        .iter()
        .any(|p| Some(p.id.as_str()) != editing && p.name.to_lowercase() == lower);
    if taken_builtin || taken_custom {
        return Err("That name already exists.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<CustomProfile> {
        vec![CustomProfile {
            id: "1".into(),
            name: "Soporte".into(),
            instructions: "Eres agente de soporte técnico.".into(),
        }]
    }

    #[test]
    fn custom_profile_is_listed_after_the_included_ones() {
        let all = all(&sample(), Lang::Es);
        assert_eq!(all.len(), prompts::PROFILES.len() + 1);
        assert_eq!(
            all.last().unwrap(),
            &("custom-1".to_string(), "Soporte".to_string())
        );
    }

    #[test]
    fn custom_prompt_carries_the_instructions_context_and_rules() {
        let s = system_prompt(&sample(), "custom-1", "MI CONTEXTO", false);
        assert!(s.contains("Eres agente de soporte técnico.") && s.contains("MI CONTEXTO"));
        assert!(s.contains("CONTEXT RULES") && !s.contains("WEB SEARCH"));
        assert!(system_prompt(&sample(), "custom-1", "", true).contains("WEB SEARCH"));
    }

    #[test]
    fn deleted_custom_profile_falls_back_safely() {
        assert_eq!(label(&[], "custom-9", Lang::Es), "Sesión");
        assert_eq!(
            system_prompt(&[], "custom-9", "", false),
            prompts::system_prompt("interview", "", false)
        );
    }

    #[test]
    fn validation_rejects_empty_and_repeated_names() {
        let list = sample();
        assert!(validate(&list, None, "  ", "x", Lang::Es).is_err());
        assert!(validate(&list, None, "Nuevo", " ", Lang::Es).is_err());
        assert!(validate(&list, None, "soporte", "x", Lang::Es).is_err());
        assert!(validate(&list, None, "Entrevista", "x", Lang::Es).is_err());
        assert!(validate(&list, Some("1"), "Soporte", "x", Lang::Es).is_ok());
    }
}
