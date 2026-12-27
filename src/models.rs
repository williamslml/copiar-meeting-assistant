//! Los modelos que ofrece Google: cuál se elige cuando no hay pruebas y la última lista guardada.
use crate::store;
use serde::{Deserialize, Serialize};

/// Claves de texto que la app muestra (se traducen en `i18n`).
pub const NO_COMPATIBLE_MODEL: &str =
    "This key has no model compatible with Gemini Live. Check it or use another one.";

/// Modelos disponibles para la clave: los que admiten Gemini Live (bidiGenerateContent) y los que sirven para analizar imágenes.
#[derive(Serialize, Deserialize, Default, Clone)]
pub struct ModelList {
    pub live: Vec<String>,
    pub vision: Vec<String>,
    /// Los que solo transcriben en vivo: no conversan. Las listas de versiones anteriores no lo traen.
    #[serde(default)]
    pub transcription: Vec<String>,
}

/// ¿Es un modelo en vivo que solo transcribe?
pub fn only_transcribes(name: &str) -> bool {
    name.contains("transcribe")
}

/// ¿Sirve para practicar? Los que traducen o transcriben no conversan.
pub fn converses(name: &str) -> bool {
    !only_transcribes(name) && !name.contains("translate")
}

/// El modelo de una práctica: el elegido o, si no conversa, el que se elegiría entre los demás.
pub fn conversing(chosen: &str, models: &[String]) -> Option<String> {
    if converses(chosen) {
        return Some(chosen.to_string());
    }
    let able: Vec<String> = models.iter().filter(|m| converses(m)).cloned().collect();
    provisional_model(&able)
}

/// El que transcribe el micrófono: de la familia propia ("gemini-transcribe-…", que cuenta sus versiones
/// desde 1), el más nuevo y estable.
pub fn transcription_model(models: &[String]) -> Option<String> {
    let rank = |m: &str| {
        (
            m.starts_with("gemini-transcribe-"),
            is_stable(m),
            version_of(m),
        )
    };
    models.iter().max_by_key(|m| rank(m)).cloned()
}

/// Versión que aparece en el nombre ("gemini-3.1-flash-…" → 310). Sin número, 0.
fn version_of(name: &str) -> u32 {
    name.split('-')
        .find_map(|part| part.parse::<f32>().ok())
        .map_or(0, |v| (v * 100.0) as u32)
}

fn is_stable(name: &str) -> bool {
    !name.contains("preview") && !name.contains("exp")
}

/// Los modelos para capturas, del preferido al último recurso.
pub fn vision_candidates(vision: &[String]) -> Vec<String> {
    let mut list = vision.to_vec();
    list.sort_by(|a, b| {
        (!b.contains("lite"), is_stable(b), version_of(b), b.as_str()).cmp(&(
            !a.contains("lite"),
            is_stable(a),
            version_of(a),
            a.as_str(),
        ))
    });
    list
}

/// Pone delante el modelo que acaba de funcionar: la próxima vez se prueba primero.
pub fn prefer(candidates: &mut [String], model: &str) {
    if let Some(i) = candidates.iter().position(|m| m == model) {
        candidates[..=i].rotate_right(1);
    }
}

/// Elección provisional mientras no hay pruebas (no se muestra como recomendado), sin nombres fijos: de la lista de Google se prefiere la familia Flash
/// (respuesta rápida), no "lite", la versión más alta y, a igual versión, la estable.
pub fn provisional_model(models: &[String]) -> Option<String> {
    models
        .iter()
        .max_by_key(|m| {
            (
                m.contains("flash"),
                !m.contains("lite"),
                version_of(m),
                is_stable(m),
                m.contains("live"),
                m.as_str(),
            )
        })
        .cloned()
}

/// Última lista de modelos obtenida con éxito: permite abrir ya conectado y comprobar por detrás.
pub fn load_models() -> Option<ModelList> {
    let list: ModelList = store::read_json("models.json");
    (!list.live.is_empty()).then_some(list)
}

pub fn save_models(list: &ModelList) {
    store::write_json("models.json", list);
}

pub fn forget_models() {
    let _ = std::fs::remove_file(store::config_dir().join("models.json"));
}

/// Modelos de texto/visión generales (descarta audio, imágenes generadas, embeddings, etc.).
pub fn is_vision_candidate(name: &str) -> bool {
    name.starts_with("gemini-")
        && name.contains("flash")
        && ![
            "live",
            "tts",
            "image",
            "audio",
            "embedding",
            "native",
            "robotics",
            "computer",
        ]
        .iter()
        .any(|w| name.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn recommends_the_newest_flash_from_the_list() {
        let list = v(&[
            "gemini-2.5-flash-live",
            "gemini-3.1-flash-live-preview",
            "gemini-3.5-pro-live",
            "gemini-3.5-flash-lite-live",
        ]);
        assert_eq!(
            provisional_model(&list).as_deref(),
            Some("gemini-3.1-flash-live-preview")
        );
        assert_eq!(provisional_model(&[]), None);
    }

    #[test]
    fn the_microphone_is_transcribed_with_the_newest_model_of_its_family() {
        let list = v(&[
            "gemini-3.5-transcribe-live",
            "gemini-transcribe-live-1",
            "gemini-transcribe-live-2-preview",
        ]);
        assert_eq!(
            transcription_model(&list).as_deref(),
            Some("gemini-transcribe-live-1")
        );
        assert_eq!(transcription_model(&[]), None);
        // La lista que guardó una versión anterior no los trae.
        let old: ModelList = serde_json::from_str(r#"{"live":["a"],"vision":[]}"#).unwrap();
        assert!(old.transcription.is_empty());
    }

    #[test]
    fn a_model_that_translates_or_transcribes_is_not_used_to_practise() {
        let list = v(&["gemini-4-live-translate", "gemini-4-live"]);
        let used = |chosen: &str| conversing(chosen, &list);
        assert_eq!(used("gemini-3.1-live").as_deref(), Some("gemini-3.1-live"));
        for chosen in ["gemini-4-live-translate", "gemini-transcribe-live-1"] {
            assert_eq!(used(chosen).as_deref(), Some("gemini-4-live"));
        }
        assert_eq!(conversing(&list[0], &list[..1]), None);
    }

    #[test]
    fn same_version_prefers_the_stable_one() {
        let list = v(&["gemini-3.0-flash-live-preview", "gemini-3.0-flash-live"]);
        assert_eq!(
            provisional_model(&list).as_deref(),
            Some("gemini-3.0-flash-live")
        );
    }

    #[test]
    fn vision_model_prefers_stable_flash() {
        assert!(is_vision_candidate("gemini-2.5-flash"));
        assert!(!is_vision_candidate("gemini-2.5-flash-live"));
        assert!(!is_vision_candidate("gemini-2.5-flash-image"));
        assert!(!is_vision_candidate("gemini-2.5-flash-preview-tts"));
        assert!(!is_vision_candidate("gemini-2.5-pro"));
        let list = v(&[
            "gemini-2.5-flash",
            "gemini-2.5-flash-lite",
            "gemini-3.0-flash-preview",
        ]);
        assert_eq!(
            vision_candidates(&list).first().map(String::as_str),
            Some("gemini-2.5-flash")
        );
        assert_eq!(
            vision_candidates(&v(&["gemini-3.0-flash-preview"]))
                .first()
                .map(String::as_str),
            Some("gemini-3.0-flash-preview")
        );
    }

    #[test]
    fn a_busy_vision_model_is_replaced_by_the_next_one() {
        let list: Vec<String> = [
            "gemini-2.5-flash-lite",
            "gemini-2.5-flash",
            "gemini-3.8-flash",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(
            vision_candidates(&list),
            vec![
                "gemini-3.8-flash".to_string(),
                "gemini-2.5-flash".into(),
                "gemini-2.5-flash-lite".into()
            ]
        );
    }
}
