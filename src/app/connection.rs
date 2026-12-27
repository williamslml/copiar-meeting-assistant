//! La clave, los modelos y sus pruebas.
use super::*;
use crate::{
    bench, gemini,
    service_errors::{error_advice, is_transient},
};
use futures_util::StreamExt;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Cuánto se señala que falta la clave.
const MISSING_KEY_NOTICE: Duration = Duration::from_secs(2);

impl App {
    pub(super) fn warn_missing_key(&mut self) {
        self.keys.missing_until = Some(Instant::now() + MISSING_KEY_NOTICE);
    }

    /// Con una clave guardada se abre ya conectado (con la lista de la última vez) y se comprueba por
    /// detrás; solo se avisa si algo falla.
    pub(super) fn connect_saved_key(&mut self) {
        if self.creds.api_key.trim().is_empty() {
            return;
        }
        if let Some(saved) = models::load_models() {
            self.use_models(saved);
        }
        self.verify_key();
    }

    fn use_models(&mut self, found: models::ModelList) {
        self.vision_models = models::vision_candidates(&found.vision);
        self.transcription_model = models::transcription_model(&found.transcription);
        self.models = found.live;
        self.test = TestState::Ok;
    }

    /// Llegó la lista de modelos (o el motivo de que no) de la clave que se comprobó.
    pub(super) fn on_models(&mut self, key: &str, found: Result<models::ModelList, String>) {
        if key != self.creds.api_key.trim() {
            return; // respuesta de una clave anterior
        }
        match found {
            Ok(found) if !found.live.is_empty() => {
                models::save_models(&found);
                if !found.live.contains(&self.config.gemini_live_model) {
                    let model = evals::best(&self.evals.results, &found.live)
                        .or_else(|| models::provisional_model(&found.live));
                    if let Some(model) = model {
                        self.choose_model(model, false);
                    }
                }
                self.use_models(found);
                self.evaluate_models(); // solo los que aún no se han probado
            }
            Ok(_) => {
                self.test = TestState::Err(self.lang.tr(models::NO_COMPATIBLE_MODEL).into());
            }
            // Sin conexión y con la lista de la última vez: se conserva y solo se avisa.
            Err(e)
                if is_transient(&e)
                    && !self.models.is_empty()
                    && self.test != TestState::Testing =>
            {
                self.show_toast(self.lang.tr("No connection to check your key"));
            }
            Err(e) => {
                // Si la clave dejó de valer se olvida la lista; un fallo de red no la borra.
                if !is_transient(&e) {
                    models::forget_models();
                }
                self.models.clear();
                self.test = TestState::Err(self.lang.tr(error_advice(&e)).into());
            }
        }
    }

    pub fn choose_model(&mut self, model: String, by_user: bool) {
        self.config.gemini_live_model = model;
        self.config.model_chosen_by_user = by_user;
        settings::save_config(&self.config);
    }

    pub(super) fn on_key_tested(&mut self, key: String, error: Option<String>) {
        // Se quitó mientras se probaba: su resultado ya no interesa y no se guarda.
        if !self.creds.extra.iter().any(|k| k.api_key.trim() == key) {
            return;
        }
        let state = match error {
            None => TestState::Ok,
            Some(e) => TestState::Err(self.lang.tr(error_advice(&e)).to_string()),
        };
        self.keys.tests.insert(key, state);
    }

    pub(super) fn on_eval(&mut self, result: evals::Eval) {
        if !keeps_eval(self.evals.progress.is_some(), &self.models, &result.model) {
            return;
        }
        if let Some((done, _)) = &mut self.evals.progress {
            *done += 1;
        }
        if evals::inconclusive(&result.error) {
            self.evals.note = result.error; // cuota o red: no se guarda como fallo del modelo
        } else {
            self.evals.results.retain(|e| e.model != result.model);
            self.evals.results.push(result);
            evals::save(&self.evals.results);
            self.apply_recommendation();
        }
    }

    pub fn main_key_typed(&mut self, ctx: &egui::Context) {
        self.creds_typed(ctx);
        self.forget_evaluation(); // las pruebas en curso usan la clave anterior
        self.test = TestState::Idle;
        self.models.clear();
    }

    pub fn test_key(&mut self) {
        let key = self.creds.api_key.trim().to_string();
        if key.is_empty() {
            self.warn_missing_key();
            return;
        }
        self.save_creds();
        self.test = TestState::Testing;
        self.verify_key();
    }

    /// Pide la lista de modelos (comprueba la clave) sin cambiar lo que se ve mientras tanto.
    fn verify_key(&mut self) {
        let key = self.creds.api_key.trim().to_string();
        let (em, google) = (self.em.clone(), self.system.google.clone());
        self.rt.spawn(async move {
            let found = gemini::list_models(&google, &key).await;
            em.emit(Ev::Models { key, found });
        });
    }

    /// Prueba los modelos en vivo de la lista que aún no tienen resultado.
    fn evaluate_models(&mut self) {
        let keys = self.all_keys();
        if self.creds.api_key.trim().is_empty()
            || self.evals.progress.is_some()
            || self.live.is_some()
            || self.is_live()
        {
            return;
        }
        let targets = evals::pending(&self.evals.results, &self.models);
        if targets.is_empty() {
            self.apply_recommendation();
            return;
        }
        self.evals.progress = Some((0, targets.len()));
        self.evals.note.clear();
        let base = self.system.google.live.clone();
        let task = self
            .rt
            .spawn(evaluate(targets, base, keys, self.em.clone()));
        self.evals.task = Some(task.abort_handle());
    }

    /// Usa el mejor modelo según las pruebas, salvo que el usuario haya elegido otro que siga sirviendo.
    fn apply_recommendation(&mut self) {
        let current = &self.config.gemini_live_model;
        let still_valid = evals::usable(&self.evals.results, &self.models).contains(current)
            || evals::pending(&self.evals.results, &self.models).contains(current);
        if self.config.model_chosen_by_user && still_valid {
            return;
        }
        if let Some(best) = evals::best(&self.evals.results, &self.models) {
            if best != self.config.gemini_live_model {
                self.choose_model(best, false);
            }
        }
    }

    /// Las claves guardadas, sin las vacías, empezando por la principal.
    pub(super) fn all_keys(&self) -> Vec<String> {
        let main = self.creds.api_key.trim();
        std::iter::once(main.to_string())
            .filter(|k| !k.is_empty())
            .chain(
                usable_spares(&self.creds.extra, main).map(|(_, k)| k.api_key.trim().to_string()),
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
        self.save_creds();
        self.keys.tests.insert(key.clone(), TestState::Testing);
        let (em, google) = (self.em.clone(), self.system.google.clone());
        self.rt.spawn(async move {
            let error = gemini::list_models(&google, &key).await.err();
            em.emit(Ev::KeyTested { key, error });
        });
    }

    pub fn add_extra_key(&mut self) {
        self.creds.extra.push(settings::ExtraKey::default());
        self.keys.open = Some(self.creds.extra.len() - 1);
        self.keys.reveal = true;
        self.save_creds();
    }

    pub fn move_extra_key_up(&mut self, ctx: &egui::Context, i: usize) {
        self.creds.extra.swap(i, i - 1);
        self.extra_keys_moved(ctx);
    }

    pub fn remove_extra_key(&mut self, ctx: &egui::Context, i: usize) {
        self.creds.extra.remove(i);
        self.extra_keys_moved(ctx);
    }

    /// Las posiciones cambiaron: nada queda abierto sobre otra clave.
    fn extra_keys_moved(&mut self, ctx: &egui::Context) {
        self.keys.open = None;
        forget_typed_text(ctx);
        self.save_creds();
    }

    /// Corta las pruebas de modelos: su resultado ya no vale (clave cambiada o datos borrados).
    pub(super) fn forget_evaluation(&mut self) {
        if let Some(task) = self.evals.task.take() {
            task.abort();
        }
        self.evals.progress = None;
    }
}

/// Un resultado de prueba en cola no vale si la prueba se canceló o la clave cambió.
fn keeps_eval(evaluating: bool, models: &[String], model: &str) -> bool {
    evaluating && models.iter().any(|m| m == model)
}

/// Las claves de repuesto que cuentan, con su posición. Ni vacías ni repetidas: repetir una clave no
/// añade cuota.
fn usable_spares<'a>(
    extra: &'a [settings::ExtraKey],
    main_key: &'a str,
) -> impl Iterator<Item = (usize, &'a settings::ExtraKey)> {
    let mut seen = HashSet::from([main_key.trim()]);
    extra
        .iter()
        .enumerate()
        .filter(move |(_, k)| !k.api_key.trim().is_empty() && seen.insert(k.api_key.trim()))
}

/// Las claves de repuesto listas para la sesión, con su modelo.
pub(super) fn spares(
    extra: &[settings::ExtraKey],
    main_key: &str,
    main_model: &str,
    lang: Lang,
) -> Vec<gemini::Spare> {
    usable_spares(extra, main_key)
        .map(|(i, k)| gemini::Spare {
            name: k.title(i, lang),
            api_key: k.api_key.trim().to_string(),
            model: match k.model.as_str() {
                "" => main_model.to_string(),
                model => model.to_string(),
            },
        })
        .collect()
}

/// Prueba varios modelos a la vez para terminar antes. Si se acaba la cuota o la red, no se empiezan más.
async fn evaluate(targets: Vec<String>, base: String, keys: Vec<String>, em: Emitter) {
    let stop = AtomicBool::new(false);
    let current = AtomicUsize::new(0);
    let timeouts = bench::Timeouts::default();
    futures_util::stream::iter(targets)
        .for_each_concurrent(bench::PARALLEL, |model| {
            let (stop, base, keys, current) = (&stop, &base, &keys, &current);
            let (timeouts, em) = (&timeouts, &em);
            async move {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                let result = bench::probe_any(base, keys, current, &model, timeouts).await;
                if evals::stops_batch(&result.error) {
                    stop.store(true, Ordering::Relaxed);
                }
                em.emit(Ev::Eval(result));
            }
        })
        .await;
    em.emit(Ev::EvalDone);
}

/// Pone delante la clave `active`, conservando el orden de la vuelta.
pub(super) fn start_with_key(keys: &mut [String], active: &str) {
    if let Some(i) = keys.iter().position(|k| k == active) {
        keys.rotate_left(i);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_queued_test_result_is_dropped_after_a_cancel_or_a_key_change() {
        let models = vec!["a".to_string()];
        assert!(keeps_eval(true, &models, "a"));
        assert!(!keeps_eval(false, &models, "a"), "prueba cancelada");
        assert!(!keeps_eval(true, &[], "a"), "la clave cambió");
    }

    #[test]
    fn each_spare_key_goes_once_with_its_own_model() {
        let key = |name: &str, api_key: &str, model: &str| settings::ExtraKey {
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
        let out = spares(&extra, "a", "principal", Lang::Es);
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
}
