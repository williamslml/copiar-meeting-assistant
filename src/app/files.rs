//! Lo que se lee del disco en segundo plano: historial y adjuntos.
use super::*;

impl App {
    pub fn open_history(&mut self) {
        self.history = HistoryScreen {
            loading: true,
            request: self.history.request + 1,
            search: std::mem::take(&mut self.history.search),
            tab: self.history.tab,
            ..Default::default()
        };
        read_history(
            self.em.clone(),
            self.history.request,
            history::load_sessions,
        );
    }

    pub fn add_attachment_paths(&mut self, paths: Vec<std::path::PathBuf>) {
        if paths.is_empty() {
            return;
        }
        self.files.reading += 1;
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

    pub(super) fn on_attachments(&mut self, found: Vec<attachments::Attachment>, errors: String) {
        self.files.reading = self.files.reading.saturating_sub(1);
        attachments::add_new(&mut self.attachments, found);
        attachments::save(&self.attachments);
        self.files.message = errors;
    }
}

/// Lee el historial fuera del hilo de la interfaz: con miles de sesiones tarda segundos.
fn read_history(
    em: Emitter,
    request: u64,
    load: impl FnOnce() -> Vec<history::Session> + Send + 'static,
) {
    std::thread::spawn(move || {
        let found = load();
        em.emit(Ev::Sessions { request, found });
    });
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
    fn reading_the_history_does_not_block_the_window() {
        let (tx, rx) = std::sync::mpsc::channel();
        let em = Emitter::new(tx, egui::Context::default());
        let (release, wait) = std::sync::mpsc::channel::<()>();
        read_history(em, 7, move || {
            // Si se leyera en este hilo, aquí se quedaría hasta agotar el plazo.
            let waited = wait.recv_timeout(Duration::from_secs(5));
            assert!(waited.is_ok(), "la lectura bloqueó al que la pidió");
            vec![history::Session::default()]
        });
        release.send(()).unwrap();
        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            Ev::Sessions { request, found } => assert_eq!((request, found.len()), (7, 1)),
            _ => panic!("se esperaba el historial"),
        }
    }

    #[test]
    fn attachment_errors_come_in_the_interface_language() {
        let missing = std::env::temp_dir().join("copiar-no-existe.txt");
        let (found, errors) = read_attachments(&[missing], Lang::Es);
        assert!(found.is_empty());
        assert_eq!(errors, "copiar-no-existe.txt: El archivo ya no existe.");
    }
}
