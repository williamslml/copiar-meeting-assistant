//! Buscar en el historial, con la app entera: se escribe, se recorre con el teclado, se abre y se borra.
use super::window::*;
use crate::{app::*, history, i18n::Lang};
use eframe::egui::{Event, Key, Modifiers};

fn press(w: &mut Window, key: Key, modifiers: Modifiers) {
    w.frame(vec![Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }]);
}

/// Cambia lo escrito en el buscador, que ya tiene el foco.
fn retype(w: &mut Window, text: &str) {
    press(w, Key::A, Modifiers::COMMAND);
    press(w, Key::Backspace, Modifiers::NONE);
    w.frame(vec![Event::Text(text.into())]);
}

/// Una sesión de cada perfil: cada una habla de algo distinto, en un sitio distinto.
fn save_three() {
    let mut heard = history::Session::new("sales", "");
    heard.add_turn("¿Cuánto cuesta la migración?", "Diez mil.");
    let mut answered = history::Session::new("meeting", "");
    answered.add_turn(
        "¿Qué hicieron?",
        "Bajamos el gasto en un **30 %** con [caché].",
    );
    let mut seen = history::Session::new("exam", "");
    seen.add_screen("Pantalla".into(), "Un diagrama de Kubernetes", "m".into());
    for (id, mut session) in [(1, heard), (2, answered), (3, seen)] {
        session.session_id = id.to_string();
        session.created_at = 1_700_000_000_000 + id * 86_400_000;
        history::save_session(&session);
    }
}

/// El historial abierto desde el menú, con el foco en el buscador.
fn open_search(prepare: impl FnOnce()) -> Window {
    let mut w = Window::open_with(nowhere(), |_| prepare());
    w.app.config.onboarded = true;
    w.click("Historial");
    w.wait("el historial", |a| !a.history.loading);
    w.click("Buscar sesiones...");
    w
}

/// Los perfiles de las filas a la vista, en el orden de la lista.
fn rows(w: &mut Window) -> Vec<String> {
    let texts = w.texts();
    let rows = texts.iter().filter(|(t, _)| t.contains(" · "));
    rows.filter_map(|(t, _)| t.rsplit(" · ").next())
        .filter(|t| !t.contains(':')) // la fecha termina en la hora
        .map(str::to_string)
        .collect()
}

#[test]
fn a_session_is_found_by_what_was_said_answered_or_seen() {
    let mut w = open_search(save_three);
    for (query, found) in [
        ("cuanto cuesta", "Ventas"),
        ("MIGRACION", "Ventas"),
        ("gasto en un 30 %", "Reunión"),
        ("[caché]", "Reunión"),
        ("kubernetes", "Examen"),
        ("examen", "Examen"),
    ] {
        retype(&mut w, query);
        assert_eq!(rows(&mut w), [found], "{query}");
    }
}

#[test]
fn an_empty_search_shows_everything_and_a_vain_one_says_so() {
    let mut w = open_search(save_three);
    assert_eq!(rows(&mut w).len(), 3);
    for vain in ["zanahoria", ".*", "\\"] {
        retype(&mut w, vain);
        assert!(w.shows("No hay sesiones que coincidan."), "{vain}");
        assert!(rows(&mut w).is_empty(), "{vain}");
    }
    w.app.lang = Lang::En;
    assert!(w.shows("No matching sessions."));
    w.app.lang = Lang::Es;
    for empty in ["", "   "] {
        retype(&mut w, empty);
        assert_eq!(rows(&mut w).len(), 3, "«{empty}»");
    }
}

/// Los espacios no son una búsqueda: sin sesiones, se sigue invitando a empezar una.
#[test]
fn only_spaces_in_an_empty_history_do_not_announce_a_vain_search() {
    let mut w = open_search(|| ());
    let none_yet = "Aún no hay sesiones. Inicia una desde Comenzar.";
    assert!(w.shows(none_yet));
    retype(&mut w, "   ");
    assert_eq!(w.app.history.search, "   ");
    assert!(w.shows(none_yet) && !w.shows("No hay sesiones que coincidan."));
    retype(&mut w, " zanahoria ");
    assert!(w.shows("No hay sesiones que coincidan.") && !w.shows(none_yet));
}

#[test]
fn a_result_is_opened_with_the_keyboard_and_the_search_is_still_there_on_return() {
    let mut w = open_search(save_three);
    retype(&mut w, "kubernetes");
    w.shapes();
    press(&mut w, Key::Tab, Modifiers::NONE);
    press(&mut w, Key::Enter, Modifiers::NONE);
    assert!(w.shows("Detalle de la sesión") && w.shows("Examen · "));
    w.app.history.selected = None;
    assert_eq!(rows(&mut w), ["Examen"]);
    assert_eq!(w.app.history.search, "kubernetes");
}

#[test]
fn deleting_a_result_keeps_the_others_found() {
    let mut w = open_search(save_three);
    retype(&mut w, "a"); // las tres
    assert_eq!(rows(&mut w), ["Examen", "Reunión", "Ventas"]);
    w.app.history.confirm_row = Some("2".into());
    w.click("Borrar");
    assert_eq!(rows(&mut w), ["Examen", "Ventas"]);
    assert_eq!(w.saved_sessions().len(), 2);
}

#[test]
fn deleting_the_meeting_that_matched_takes_its_session_out_of_the_results() {
    let mut w = open_search(save_three);
    retype(&mut w, "migración");
    assert_eq!(rows(&mut w), ["Ventas"]);
    let i = w.app.history.list.iter().position(|s| s.session_id == "1");
    w.app.delete_from_session(i.unwrap(), HistoryTab::Talk, 0);
    assert!(rows(&mut w).is_empty());
}

#[test]
fn sessions_of_an_earlier_version_are_searched_and_a_damaged_file_does_not_stop_it() {
    let mut w = open_search(|| {
        save_three();
        let dir = crate::testing::data_dir().join("history");
        let old = r#"{"sessionId":"9","createdAt":1,"conversationHistory":[{"transcription":"El camión"}]}"#;
        std::fs::write(dir.join("9.json"), old).unwrap();
        std::fs::write(dir.join("8.json"), "{roto").unwrap();
    });
    assert_eq!(w.app.history.list.len(), 4);
    retype(&mut w, "camion");
    assert!(w.shows("1 mensaje"));
    retype(&mut w, "kubernetes");
    assert_eq!(rows(&mut w), ["Examen"]);
}

#[test]
fn erasing_everything_also_forgets_what_was_found() {
    let mut w = open_search(save_three);
    retype(&mut w, "kubernetes");
    assert_eq!(rows(&mut w), ["Examen"]);
    let ctx = w.ctx.clone();
    w.app.erase_all(&ctx);
    w.app.config.onboarded = true;
    w.app.view = View::History;
    assert!(w.app.history.search.is_empty());
    assert!(rows(&mut w).is_empty() && w.saved_sessions().is_empty());
}

#[test]
fn among_thousands_of_sessions_the_right_one_is_found_while_the_window_goes_on() {
    let mut w = open_search(save_three);
    let mut long = w.app.history.list[0].clone();
    long.add_turn("¿Qué hiciste?", &"Bajé el gasto. ".repeat(100));
    let long = std::iter::repeat_n(long, 2_000);
    w.app.history.list.splice(0..0, long);
    w.app.history.found = Default::default();
    retype(&mut w, "migración");
    assert!(
        w.app.history.found.rows().is_empty(),
        "leyó todo de una vez"
    );
    assert!(w.shows("Buscando..."));
    w.wait("la sesión buscada", |a| a.history.found.rows() == [2_002]);
    assert_eq!(rows(&mut w), ["Ventas"]);
}

#[test]
fn deleting_with_the_keyboard_keeps_the_focus_at_hand() {
    let mut w = open_search(save_three);
    retype(&mut w, "kubernetes");
    let ask_to_delete = |w: &mut Window| {
        w.shapes();
        for key in [Key::Tab, Key::Tab, Key::Enter] {
            press(w, key, Modifiers::NONE);
        }
        assert!(w.shows("Cancelar"));
    };
    ask_to_delete(&mut w);
    press(&mut w, Key::Enter, Modifiers::NONE); // otro Enter no borra: cancela
    assert!(!w.shows("Cancelar"));
    assert_eq!(rows(&mut w), ["Examen"]);

    ask_to_delete(&mut w);
    press(&mut w, Key::Tab, Modifiers::SHIFT);
    press(&mut w, Key::Enter, Modifiers::NONE);
    assert!(rows(&mut w).is_empty() && w.saved_sessions().len() == 2);
    // De vuelta en el buscador, se sigue escribiendo.
    retype(&mut w, "migración");
    assert_eq!(rows(&mut w), ["Ventas"]);
}

/// Los archivos de datos y su contenido.
fn files_on_disk() -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut folders = vec![crate::testing::data_dir()];
    let mut files = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                files.push((path.clone(), std::fs::read(path).unwrap()));
            }
        }
    }
    files.sort();
    files
}

/// El borrado de emergencia solo toca el disco y cierra la app: la búsqueda no puede dejar nada allí.
#[test]
fn searching_writes_nothing_and_the_emergency_erase_leaves_no_session() {
    let mut w = open_search(save_three);
    let before = files_on_disk();
    retype(&mut w, "kubernetes");
    assert_eq!(rows(&mut w), ["Examen"]);
    assert!(before.len() >= 3 && files_on_disk() == before);
    assert!(crate::settings::erase_everything());
    assert!(w.saved_sessions().is_empty());
}
