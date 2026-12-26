//! Resultados de probar los modelos: cuáles sirven, cuál se recomienda y cuáles faltan por probar.
use crate::{service_errors, store};
use serde::{Deserialize, Serialize};

/// Se sube cuando cambian las pruebas: los resultados anteriores dejan de valer.
pub const TEST_VERSION: u32 = 4;

const FILE: &str = "model-tests.json";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Eval {
    pub model: String,
    pub version: u32,
    /// Conectó con nuestra configuración y contestó al menos una prueba.
    pub compatible: bool,
    pub correct: u32,
    pub total: u32,
    pub hears: bool,
    pub sees: bool,
    /// Mediana del tiempo hasta la primera palabra.
    pub latency_ms: u32,
    pub error: String,
    /// Lo que contestó en cada prueba (para saber por qué falló).
    pub replies: Vec<String>,
}

impl Eval {
    /// Orden de mejor a peor: que oiga, que acierte, que vea, y a igualdad, que sea más rápido.
    fn score(&self) -> (bool, u32, bool, std::cmp::Reverse<u32>) {
        (
            self.hears,
            self.correct,
            self.sees,
            std::cmp::Reverse(self.latency_ms),
        )
    }
}

/// Los modelos que sirven para la app completa (conectan, oyen y ven), del mejor al peor según las pruebas.
pub fn usable(evals: &[Eval], available: &[String]) -> Vec<String> {
    let mut good: Vec<&Eval> = evals
        .iter()
        .filter(|e| {
            e.version == TEST_VERSION
                && e.compatible
                && e.hears
                && e.sees
                && available.contains(&e.model)
        })
        .collect();
    good.sort_by(|a, b| {
        b.score()
            .cmp(&a.score())
            .then_with(|| a.model.cmp(&b.model))
    });
    good.into_iter().map(|e| e.model.clone()).collect()
}

/// El recomendado: el primero de los que sirven.
pub fn best(evals: &[Eval], available: &[String]) -> Option<String> {
    usable(evals, available).into_iter().next()
}

/// Modelos de la lista que todavía no tienen un resultado válido.
pub fn pending(evals: &[Eval], available: &[String]) -> Vec<String> {
    available
        .iter()
        .filter(|m| {
            !evals
                .iter()
                .any(|e| e.version == TEST_VERSION && &e.model == *m)
        })
        .cloned()
        .collect()
}

pub fn load() -> Vec<Eval> {
    let mut evals: Vec<Eval> = store::read_json(FILE);
    evals.retain(|e| !inconclusive(&e.error)); // un fallo pasajero no descarta un modelo para siempre
    evals
}

pub fn save(evals: &[Eval]) {
    if crate::dev::dev_var("COPIAR_DEMO").is_some() {
        return;
    }
    store::write_json(FILE, evals);
}

/// Marca de un modelo que no está en una cuenta de repuesto (en minúsculas, como se compara).
pub const NOT_IN_SPARE_KEY: &str = "sin este modelo la clave de repuesto";

/// Resultados que no dicen nada del modelo: no se guardan y se vuelve a probar.
pub fn inconclusive(error: &str) -> bool {
    let e = error.to_lowercase();
    // La clave, un fallo interno o un cierre sin motivo hablan de la cuenta o del servicio.
    service_errors::is_transient(&e)
        || service_errors::is_key_refused(&e)
        || [
            "permission",
            "internal",
            "cerró la conexión",
            NOT_IN_SPARE_KEY,
        ]
        .iter()
        .any(|w| e.contains(w))
}

/// ¿La clave está mal escrita o no existe? Un permiso denegado puede ser de un solo modelo.
fn is_key_error(error: &str) -> bool {
    let e = error.to_lowercase();
    [
        "api key",
        "api_key",
        "unauthenticated",
        "invalid uri character",
    ]
    .iter()
    .any(|w| e.contains(w))
}

/// ¿Fallaría igual con los demás modelos? Entonces no se empiezan más pruebas.
pub fn stops_batch(error: &str) -> bool {
    service_errors::stops_model_tests(error) || is_key_error(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(model: &str, correct: u32, hears: bool, latency_ms: u32) -> Eval {
        Eval {
            model: model.into(),
            version: TEST_VERSION,
            compatible: true,
            correct,
            total: 4,
            hears,
            sees: true,
            latency_ms,
            error: String::new(),
            replies: Vec::new(),
        }
    }

    #[test]
    fn recommendation_comes_from_results_not_from_names() {
        let available: Vec<String> = ["zeta-9", "alfa-1", "beta-2", "sordo"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let evals = vec![
            eval("zeta-9", 3, true, 500),
            eval("alfa-1", 4, true, 900),
            eval("beta-2", 4, true, 700),
            eval("sordo", 4, false, 100),
            eval("retirado", 4, true, 1),
        ];
        // gana el que acierta todo y es más rápido; el que no oye y el que ya no existe quedan fuera
        assert_eq!(best(&evals, &available).as_deref(), Some("beta-2"));
        assert_eq!(best(&[], &available), None);
        // la lista para elegir solo trae los que sirven, del mejor al peor
        assert_eq!(
            usable(&evals, &available),
            vec!["beta-2".to_string(), "alfa-1".into(), "zeta-9".into()]
        );
    }

    #[test]
    fn only_new_models_or_old_tests_are_evaluated_again() {
        let available: Vec<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
        let mut old = eval("b", 4, true, 1);
        old.version = TEST_VERSION - 1;
        assert_eq!(
            pending(&[eval("a", 4, true, 1), old], &available),
            vec!["b".to_string(), "c".to_string()]
        );
    }

    #[test]
    fn only_the_models_own_failures_are_verdicts() {
        for error in [
            "API key not valid. Please pass a valid API key.",
            "Internal error encountered.",
            "el servidor cerró la conexión",
            "Permission denied on resource",
            "429 Too Many Requests",
        ] {
            assert!(inconclusive(error), "{error}");
        }
        assert!(
            inconclusive("HTTP error: 403 Forbidden"),
            "un proxy, no el modelo"
        );
        assert!(!inconclusive("model does not support audio output"));
        assert!(!stops_batch("Permission denied on resource"));
        assert!(!stops_batch("Internal error encountered."));
    }

    #[test]
    fn a_key_that_cannot_go_in_an_address_counts_as_a_bad_key() {
        let error = "HTTP format error: invalid uri character";
        assert!(inconclusive(error) && stops_batch(error));
        assert_eq!(
            service_errors::error_advice(error),
            "The key was rejected. Check it in Connection."
        );
    }
}
