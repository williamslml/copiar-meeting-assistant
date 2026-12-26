//! Guardar una sesión del historial en un archivo, con la app entera. En lugar del diálogo de Windows
//! contesta la prueba.
use super::window::*;
#[cfg(windows)]
use crate::{events::Ev, shortcuts::Action, testing::child_test};
use crate::{history, i18n::Lang, testing::TempDir, ui::*};
use eframe::egui::{Event, Key, Modifiers, OutputCommand};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// El historial abierto con esa única sesión.
fn open_with_session(session: history::Session) -> Window {
    let mut w = Window::open_with(nowhere(), |_| history::save_session(&session));
    w.app.config.onboarded = true;
    w.click("Historial");
    w.wait("el historial", |a| !a.history.loading);
    w
}

fn session() -> history::Session {
    let mut s = history::Session::new("sales", "contexto privado");
    s.add_turn(
        "¿Cuánto cuesta el año?\nCon señal",
        "**Diez** `mil` €\n\n- 日本 🙂\n- $x^2$",
    );
    s.add_screen("Pantalla".into(), "| a | b |\n|---|---|", "m".into());
    s
}

/// Pulsa el botón y elige `path` en el diálogo. Devuelve el aviso.
fn save_to(w: &mut Window, path: &Path) -> String {
    w.app.toast = None;
    w.click(ICON_SAVE);
    assert!(w.app.export_asked());
    let path = path.to_path_buf();
    w.app.choose_where(move |_| Some(path));
    w.wait("el aviso", |a| a.toast.is_some());
    w.app.toast.clone().unwrap().0
}

fn files_in(dir: &Path) -> Vec<String> {
    let files = std::fs::read_dir(dir).unwrap().flatten();
    files
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

#[test]
fn the_file_has_the_same_text_as_copying() {
    let mut long = session();
    for i in 0..5_000 {
        long.add_turn(
            &format!("¿Pregunta {i}?"),
            &"Respuesta **larga**. ".repeat(20),
        );
    }
    let empty = history::Session::new("interview", "");
    for (name, session) in [("normal", session()), ("vacía", empty), ("larga", long)] {
        let mut w = open_with_session(session);
        let dir = TempDir::new();
        let file = dir.join("Reunión del año.md");
        assert_eq!(
            save_to(&mut w, &file),
            "Sesión guardada en Reunión del año.md. El archivo no está cifrado."
        );
        let copied = w.click(ICON_COPY);
        let [OutputCommand::CopyText(copied)] = &copied[..] else {
            panic!("no se copió");
        };
        assert!(copied.starts_with("# "), "{name}");
        let saved = std::fs::read(&file).unwrap();
        assert!(saved == copied.as_bytes(), "{name}: no es lo que se copia");
        assert_eq!(files_in(&dir), ["Reunión del año.md"], "{name}");
    }
}

#[test]
fn a_session_of_an_earlier_version_is_saved_next_to_a_damaged_file() {
    let mut w = Window::open_with(nowhere(), |data| {
        let dir = data.dir.join("history");
        std::fs::create_dir_all(&dir).unwrap();
        let old = r#"{"sessionId":"9","createdAt":1,"conversationHistory":[{"transcription":"El camión"}]}"#;
        std::fs::write(dir.join("9.json"), old).unwrap();
        std::fs::write(dir.join("8.json"), "{roto").unwrap();
    });
    w.app.config.onboarded = true;
    w.click("Historial");
    w.wait("el historial", |a| a.history.list.len() == 1);
    let dir = TempDir::new();
    save_to(&mut w, &dir.join("a.md"));
    let saved = std::fs::read_to_string(dir.join("a.md")).unwrap();
    assert!(saved.contains("> El camión"), "{saved}");
}

#[test]
fn the_window_goes_on_while_the_dialog_is_open_and_cancelling_does_nothing() {
    let mut w = open_with_session(session());
    w.click(ICON_SAVE);
    let (answer, wait) = std::sync::mpsc::channel::<Option<PathBuf>>();
    let (proposed, name) = std::sync::mpsc::channel();
    w.app.choose_where(move |name| {
        proposed.send(name).unwrap();
        wait.recv_timeout(Duration::from_secs(10)).unwrap()
    });
    let name = name.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(
        name.starts_with("20") && name.ends_with(" Ventas.md"),
        "{name}"
    );
    assert!(w.shows("1 mensaje · 1 de pantalla · Ventas"));
    // Otro clic no abre un segundo diálogo.
    w.click(ICON_SAVE);
    assert!(!w.app.export_asked());

    let before = files_in(&w.data.dir);
    answer.send(None).unwrap();
    let started = std::time::Instant::now();
    while !w.app.export_asked() {
        assert!(started.elapsed() < Duration::from_secs(10));
        w.click(ICON_SAVE); // en cuanto se cierra, se puede volver a pedir
    }
    assert!(w.app.toast.is_none());
    assert_eq!(files_in(&w.data.dir), before);
}

#[test]
fn an_existing_file_is_replaced_whole() {
    let mut w = open_with_session(session());
    let dir = TempDir::new();
    let file = dir.join("a.md");
    std::fs::write(&file, "x".repeat(100_000)).unwrap();
    std::fs::write(dir.join("a.tmp"), "de la persona").unwrap();
    assert!(save_to(&mut w, &file).starts_with("Sesión guardada"));
    let saved = std::fs::read_to_string(&file).unwrap();
    assert!(saved.starts_with("# Ventas") && !saved.contains('x'.to_string().repeat(9).as_str()));
    let neighbour = std::fs::read_to_string(dir.join("a.tmp")).unwrap();
    assert_eq!(neighbour, "de la persona");
}

#[cfg(windows)]
#[test]
fn a_failed_save_says_so_and_leaves_everything_as_it_was() {
    use std::os::windows::fs::OpenOptionsExt;
    let mut w = open_with_session(session());
    let dir = TempDir::new();

    let file = dir.join("anterior.md");
    std::fs::write(&file, "lo anterior").unwrap();
    let in_use = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&file)
        .unwrap();
    let said = save_to(&mut w, &file);
    assert!(said.contains("Cierra el programa que lo usa"), "{said}");
    drop(in_use);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "lo anterior");
    assert_eq!(files_in(&dir), ["anterior.md"]);

    let said = save_to(&mut w, &dir.join("ya-no-esta").join("a.md"));
    assert!(said.contains("Esa carpeta ya no está"), "{said}");
    assert_eq!(files_in(&dir), ["anterior.md"], "no crea la carpeta");

    let closed = dir.join("cerrada");
    std::fs::create_dir(&closed).unwrap();
    let kept = closed.join("anterior.md");
    std::fs::write(&kept, "lo anterior").unwrap();
    let denied = std::process::Command::new("icacls")
        .arg(&closed)
        .args(["/deny", "*S-1-1-0:(WD)"])
        .output()
        .unwrap();
    assert!(denied.status.success());
    let said = save_to(&mut w, &closed.join("a.md"));
    assert!(said.contains("No tienes permiso en esa carpeta"), "{said}");
    // Con un archivo que ya existe, el problema sigue siendo la carpeta: otro nombre tampoco serviría.
    let said = save_to(&mut w, &kept);
    assert!(said.contains("No tienes permiso en esa carpeta"), "{said}");
    w.app.lang = Lang::En;
    let said = save_to(&mut w, &closed.join("a.md"));
    assert!(said.contains("You do not have permission"), "{said}");
    assert_eq!(files_in(&closed), ["anterior.md"]);
    assert_eq!(std::fs::read_to_string(&kept).unwrap(), "lo anterior");
}

/// Empieza a guardar en `file`, que otro programa retiene un momento para que siga en marcha al salir.
#[cfg(windows)]
fn start_slow_save(w: &mut Window, file: &Path) -> std::thread::JoinHandle<()> {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::write(file, "lo anterior").unwrap();
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(file)
        .unwrap();
    w.click(ICON_SAVE);
    let path = file.to_path_buf();
    w.app.choose_where(move |_| Some(path));
    std::thread::sleep(Duration::from_millis(100));
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        drop(held);
    })
}

#[cfg(windows)]
#[test]
fn closing_the_app_waits_for_the_file_being_written() {
    let mut w = open_with_session(session());
    let dir = TempDir::new();
    let file = dir.join("a.md");
    let release = start_slow_save(&mut w, &file);
    w.close();
    let saved = std::fs::read_to_string(&file).unwrap();
    release.join().unwrap();
    assert!(saved.starts_with("# Ventas"), "{saved}");
}

#[cfg(windows)]
const EXIT_CHILD: &str = "COPIAR_EXIT_CHILD";

/// Hace de app que sale del todo cuando lo lanza la otra prueba; suelta, no hace nada.
#[cfg(windows)]
#[test]
fn exit_child_process() {
    let Some(order) = std::env::var_os(EXIT_CHILD) else {
        return;
    };
    let mut w = open_with_session(session());
    start_slow_save(&mut w, &std::env::temp_dir().join("a.md"));
    let ctx = w.ctx.clone();
    let ev = if order == "erase" {
        Ev::Shortcut(Action::EmergencyErase)
    } else {
        Ev::Quit
    };
    w.app.handle_event(&ctx, ev);
    panic!("la app sigue abierta");
}

#[cfg(windows)]
#[test]
fn leaving_at_once_does_not_cut_the_file_being_written() {
    for order in ["erase", "quit"] {
        let dir = TempDir::new();
        // Sus temporales van aquí dentro: al salir de golpe no los borra.
        let out = child_test(
            "tests::history_export::exit_child_process",
            EXIT_CHILD,
            order,
        )
        .env("TEMP", &*dir)
        .env("TMP", &*dir)
        .output()
        .unwrap();
        assert!(out.status.success(), "{order}: {out:?}");
        let saved = std::fs::read_to_string(dir.join("a.md")).unwrap();
        assert!(saved.starts_with("# Ventas"), "{order}: {saved}");
        let left = files_in(&dir);
        assert!(
            !left.iter().any(|f| f.ends_with(".tmp")),
            "{order}: {left:?}"
        );
    }
}

#[test]
fn a_session_is_saved_with_the_keyboard() {
    let mut w = open_with_session(session());
    w.click("Buscar sesiones...");
    let mut heard = Vec::new();
    for key in [Key::Tab, Key::Tab, Key::Tab, Key::Tab, Key::Enter] {
        assert!(!w.app.export_asked());
        let out = w.frame(vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
        let events = out.platform_output.events.iter();
        heard.extend(events.filter_map(|e| e.widget_info().label.clone()));
    }
    // Lo que dice un lector de pantalla al llegar al botón.
    assert!(heard.contains(&"Guardar en un archivo".into()), "{heard:?}");
    assert!(w.app.export_asked());
}

#[test]
fn the_button_says_what_it_does_when_pointed_at() {
    let mut w = open_with_session(session());
    for (lang, tip) in [
        (Lang::Es, "Guardar en un archivo"),
        (Lang::En, "Save to a file"),
    ] {
        w.app.lang = lang;
        let texts = w.texts();
        let icon = texts.iter().find(|(text, _)| text == ICON_SAVE).unwrap().1;
        w.frame(vec![Event::PointerMoved(icon.center())]);
        assert!(w.shows(tip), "{tip}");
        w.frame(vec![Event::PointerGone]);
    }
}

/// Lo exportado es de la persona: borrar los datos de la app no lo toca, y en los datos no queda copia.
#[test]
fn erasing_everything_keeps_the_exported_file() {
    let mut w = open_with_session(session());
    let dir = TempDir::new();
    let before = files_in(&w.data.dir);
    save_to(&mut w, &dir.join("a.md"));
    assert_eq!(files_in(&w.data.dir), before);
    let ctx = w.ctx.clone();
    w.app.erase_all(&ctx);
    assert!(w.saved_sessions().is_empty());
    assert!(crate::settings::erase_everything()); // el borrado de emergencia
    assert_eq!(files_in(&dir), ["a.md"]);
}
