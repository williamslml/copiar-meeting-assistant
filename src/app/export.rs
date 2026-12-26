//! Guardar una sesión del historial en un archivo de la persona, fuera de la carpeta de la app.
use super::*;
use crate::secure;
use std::io::{Error, ErrorKind};
use std::path::PathBuf;
use std::thread::JoinHandle;

#[derive(Default)]
pub(super) struct Exporting {
    /// Nombre propuesto y texto de la sesión que se pidió guardar.
    asked: Option<(String, String)>,
    /// El diálogo abierto y, después, la escritura.
    working: Option<JoinHandle<()>>,
}

impl App {
    /// Pide guardar la sesión `i`; el diálogo se abre donde está el identificador de la ventana.
    pub fn export_session(&mut self, i: usize) {
        let working = self.exporting.working.as_ref();
        if working.is_some_and(|work| !work.is_finished()) {
            return; // un doble clic no abre dos diálogos
        }
        let session = &self.history.list[i];
        self.exporting.asked = Some((
            history_text::file_name(session, &self.profiles, self.lang),
            history_text::markdown(session, &self.profiles, self.lang),
        ));
    }

    pub fn export_asked(&self) -> bool {
        self.exporting.asked.is_some()
    }

    /// Pregunta con `choose` dónde guardar lo pedido y lo escribe, sin detener la ventana.
    /// Si no se elige nada, no pasa nada.
    pub fn choose_where(
        &mut self,
        choose: impl FnOnce(String) -> Option<PathBuf> + Send + 'static,
    ) {
        let Some((name, text)) = self.exporting.asked.take() else {
            return;
        };
        let em = self.em.clone();
        self.exporting.working = Some(std::thread::spawn(move || {
            let Some(path) = choose(name) else { return };
            let written = secure::write_outside(&path, text.as_bytes());
            em.emit(Ev::Exported {
                file: path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                error: written.err().map(|e| advice(&e)),
            });
        }));
    }

    pub(super) fn on_exported(&mut self, file: &str, error: Option<&'static str>) {
        let saved = "Session saved in {file}. The file is not encrypted.";
        let text = match error {
            Some(error) => self.lang.tr(error).to_string(),
            None => self.lang.tr(saved).replace("{file}", file),
        };
        self.show_toast(&text);
    }
}

/// Qué pasó y cómo seguir (en inglés, para traducirlo al mostrarlo).
fn advice(e: &Error) -> &'static str {
    match e.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => {
            "Could not save. There is no space left. Free up some or choose another folder."
        }
        ErrorKind::NotFound => {
            "Could not save. That folder is no longer there. Choose another one."
        }
        ErrorKind::ResourceBusy => {
            "Could not replace the file. Close the program using it or choose another name."
        }
        ErrorKind::PermissionDenied => {
            "Could not save. You do not have permission in that folder. Choose another one."
        }
        _ => "Could not save the file. Try again or choose another folder.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_failure_says_what_happened_in_both_languages() {
        for (kind, expected) in [
            (ErrorKind::StorageFull, "No queda espacio"),
            (ErrorKind::NotFound, "ya no está"),
            (ErrorKind::PermissionDenied, "No tienes permiso"),
            (ErrorKind::ResourceBusy, "Cierra el programa"),
            (ErrorKind::Other, "Vuelve a intentarlo"),
        ] {
            let text = advice(&kind.into());
            assert!(Lang::Es.tr(text).contains(expected), "{kind}: {text}");
        }
    }
}
