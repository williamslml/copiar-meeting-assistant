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

    /// Pregunta con `choose` qué archivos adjuntar, sin detener la ventana.
    pub fn choose_files(
        &mut self,
        choose: impl FnOnce() -> Option<Vec<std::path::PathBuf>> + Send + 'static,
    ) {
        let open = self.files.choosing.as_ref();
        if open.is_some_and(|dialog| !dialog.is_finished()) {
            return; // un doble clic no abre dos diálogos
        }
        let (em, erased) = (self.em.clone(), self.erase_no);
        self.files.choosing = Some(std::thread::spawn(move || {
            if let Some(paths) = choose() {
                em.emit(Ev::FilesChosen { erased, paths });
            }
        }));
    }

    pub fn add_attachment_paths(&mut self, paths: Vec<std::path::PathBuf>) {
        if paths.is_empty() {
            return;
        }
        if self.files.reading == 0 {
            self.files.message.clear();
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
        // Puede haber otros archivos leyéndose a la vez: sus errores no se pisan.
        let message = &mut self.files.message;
        if !message.is_empty() && !errors.is_empty() {
            message.push('\n');
        }
        message.push_str(&errors);
    }

    pub fn remove_attachment(&mut self, i: usize) {
        self.attachments.remove(i);
        attachments::save(&self.attachments);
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
        let (em, rx) = Emitter::for_test();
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
    fn the_window_goes_on_while_files_are_chosen_and_only_one_dialog_opens() {
        let data = crate::testing::app_data();
        let google = crate::gemini::Endpoint::google();
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, |_, _, _, _| System::fake(google)).unwrap();
        let file = data.dir.join("nota.txt");
        std::fs::write(&file, "hola").unwrap();
        let (answer, wait) = std::sync::mpsc::channel();
        // Si se eligiera en este hilo, aquí se quedaría hasta agotar el plazo.
        app.choose_files(move || wait.recv_timeout(Duration::from_secs(5)).unwrap());
        app.choose_files(|| panic!("se abrió un segundo diálogo"));
        assert!(app.attachments.is_empty());
        answer.send(Some(vec![file.clone()])).unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        while app.attachments.is_empty() {
            assert!(Instant::now() < until, "no se adjuntó lo elegido");
            app.tick(&ctx);
        }
        assert_eq!(app.attachments[0].name, "nota.txt");
        // Lo elegido antes de borrar todos los datos ya no se adjunta.
        app.erase_all(&ctx);
        app.handle_event(
            &ctx,
            Ev::FilesChosen {
                erased: app.erase_no - 1,
                paths: vec![file],
            },
        );
        assert_eq!(app.files.reading, 0);
    }

    #[test]
    fn attachments_read_at_once_keep_their_errors_and_can_be_removed() {
        let _data = crate::testing::app_data();
        let google = crate::gemini::Endpoint::google();
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, |_, _, _, _| System::fake(google)).unwrap();
        app.files.reading = 2;
        app.on_attachments(Vec::new(), "a.pdf: dañado".into());
        let read = attachments::Attachment {
            name: "b.txt".into(),
            text: "hola".into(),
            ..Default::default()
        };
        app.on_attachments(vec![read], String::new());
        assert_eq!(app.files.message, "a.pdf: dañado");
        assert_eq!(attachments::load().len(), 1);
        app.remove_attachment(0);
        assert!(attachments::load().is_empty());
    }

    #[test]
    fn attachment_errors_come_in_the_interface_language() {
        let dir = crate::testing::TempDir::new();
        let missing = dir.join("copiar-no-existe.txt");
        let (found, errors) = read_attachments(&[missing], Lang::Es);
        assert!(found.is_empty());
        assert_eq!(errors, "copiar-no-existe.txt: El archivo ya no existe.");
    }
}
