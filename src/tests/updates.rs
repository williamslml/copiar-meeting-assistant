//! El aviso de versión nueva sobre la app entera, con un GitHub local.
use super::window::*;
use crate::testing::{http_server, plain, Script};
use crate::{app::*, i18n::Lang, settings, status::Status, system::System};
use eframe::egui::{Event, Key, Modifiers, Pos2, Rect};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

const NOTICE: &str = "Versión 999.0.0 disponible";

fn release(version: &str) -> Script {
    let body = format!(r#"{{"tag_name":"v{version}"}}"#);
    plain("200 OK", "application/json", &body)
}

/// La app ya usada antes, con esas preferencias y ese GitHub. Devuelve también las consultas que recibe.
fn open(prefs: settings::Preferences, script: fn(usize) -> Script) -> (Window, Arc<AtomicUsize>) {
    let (releases, count) = http_server(script);
    let mut system = System::fake(nowhere());
    system.releases = releases;
    let w = Window::open_on(system, |_| {
        settings::save_prefs(&prefs);
        settings::save_config(&settings::Config {
            onboarded: true,
            ..Default::default()
        });
    });
    (w, count)
}

/// Tiempo de sobra para que una consulta que no debe hacerse, o una respuesta que no avisa, se note.
fn settle(w: &mut Window) {
    for _ in 0..30 {
        w.frame(Vec::new());
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn announced(w: &mut Window) {
    w.wait("el aviso", |a| a.new_version().is_some());
}

#[test]
fn a_newer_version_is_announced_on_every_page_and_opens_its_download() {
    let (mut w, count) = open(Default::default(), |_| release("999.0.0"));
    announced(&mut w);
    for view in [
        View::Home,
        View::Profiles,
        View::Connection,
        View::History,
        View::Settings,
        View::Help,
    ] {
        w.app.view = view;
        assert!(w.shows(NOTICE));
    }
    w.click("Descargar");
    // Sin navegador que la abra, se ve la dirección.
    let page = "https://github.com/williamslml/copiar-meeting-assistant/releases/tag/v999.0.0";
    assert_eq!(w.app.toast.as_ref().unwrap().0, page);
    assert!(w.shows(NOTICE), "sigue hasta que se descarte");
    assert_eq!(count.load(Ordering::SeqCst), 1);
}

#[test]
fn the_same_version_or_an_older_one_is_not_announced() {
    let scripts: [fn(usize) -> Script; 2] =
        [|_| release(env!("CARGO_PKG_VERSION")), |_| release("0.0.1")];
    for script in scripts {
        let (mut w, count) = open(Default::default(), script);
        w.wait("la consulta", |_| count.load(Ordering::SeqCst) == 1);
        settle(&mut w);
        assert!(w.app.new_version().is_none() && !w.shows("disponible"));
    }
}

#[test]
fn a_dismissed_version_is_not_announced_again_but_the_next_one_is() {
    let (mut w, _) = open(Default::default(), |_| release("999.0.0"));
    announced(&mut w);
    w.click("Descartar");
    assert!(!w.shows("disponible"));
    let saved = settings::load_prefs(); // lo que quedó en el disco
    drop(w);

    let (mut w, count) = open(saved.clone(), |_| release("999.0.0"));
    w.wait("la consulta", |_| count.load(Ordering::SeqCst) == 1);
    settle(&mut w);
    assert!(!w.shows("disponible"));
    let ctx = w.ctx.clone();
    w.app.restore_settings(&ctx);
    assert!(!w.shows("disponible"), "restablecer no repite el aviso");
    drop(w);

    let (mut w, _) = open(saved, |_| release("999.0.1"));
    announced(&mut w);
    assert!(w.shows("Versión 999.0.1 disponible"));
}

#[test]
fn turned_off_or_before_the_welcome_github_is_not_asked() {
    let off = settings::Preferences {
        check_updates: false,
        ..Default::default()
    };
    let (mut w, count) = open(off, |_| release("999.0.0"));
    settle(&mut w);
    assert_eq!(count.load(Ordering::SeqCst), 0);
    drop(w);

    let (releases, count) = http_server(|_| release("999.0.0"));
    let mut system = System::fake(nowhere());
    system.releases = releases;
    let mut w = Window::open_on(system, |_| {});
    settle(&mut w);
    assert_eq!(count.load(Ordering::SeqCst), 0);
}

#[test]
fn turning_it_off_in_settings_hides_the_notice_and_is_remembered() {
    let (mut w, _) = open(Default::default(), |_| release("999.0.0"));
    announced(&mut w);
    w.app.view = View::Settings;
    w.size.y = 1800.0; // todas las tarjetas a la vista
    let texts = w.texts();
    let title = "Avisar de versiones nuevas";
    let row = texts.iter().find(|(t, _)| t == title).unwrap().1;
    w.click_at(Pos2::new(w.size.x - 28.0 - 18.0 - 75.0, row.center().y));
    assert!(!w.shows("disponible"));
    assert!(!settings::load_prefs().check_updates);
}

#[test]
fn a_slow_github_delays_neither_the_start_nor_a_session() {
    let (gemini, google) = Gemini::new();
    let (releases, _) = http_server(|_| vec![(release("999.0.0").remove(0).0, 3000)]);
    let mut system = System::fake(google);
    system.releases = releases;
    let mut w = Window::open_on(system, |_| {
        settings::save_config(&settings::Config {
            onboarded: true,
            gemini_live_model: "modelo".into(),
            ..Default::default()
        });
    });
    w.app.creds.api_key = "k-uno".into();
    w.app.test = TestState::Ok;
    w.app.start_session();
    let (mut ws, ..) = gemini.connect();
    w.wait("la conexión", |a| a.meeting.status == Status::Connected);
    assert!(w.app.new_version().is_none(), "GitHub aún no ha contestado");
    // Llega a media sesión: no se ve hasta terminar, y la sesión sigue.
    announced(&mut w);
    assert!(!w.shows("disponible") && w.app.toast.as_ref().is_none_or(|t| !t.0.contains("999")));
    gemini.answer(&mut ws, "¿Cuántos años tienes de experiencia?", "Cuatro.");
    w.wait("la respuesta", |a| !a.meeting.answers.is_empty());
    w.app.end_session();
    assert!(w.shows(NOTICE));
}

#[test]
fn without_network_or_with_the_limit_reached_nothing_is_shown() {
    let (mut w, count) = open(Default::default(), |_| {
        plain(
            "403 Forbidden",
            "application/json",
            r#"{"tag_name":"v999.0.0"}"#,
        )
    });
    w.wait("la consulta", |_| count.load(Ordering::SeqCst) == 1);
    settle(&mut w);
    assert!(!w.shows("disponible") && w.app.toast.is_none());
    drop(w);

    // Nadie contesta en esa dirección.
    let mut w = Window::open_on(System::fake(nowhere()), |_| {
        settings::save_config(&settings::Config {
            onboarded: true,
            ..Default::default()
        });
    });
    settle(&mut w);
    assert!(!w.shows("disponible") && w.app.toast.is_none());
}

#[test]
fn the_notice_fits_in_the_smallest_window_in_both_languages() {
    for lang in [Lang::Es, Lang::En] {
        let (mut w, _) = open(Default::default(), |_| release("1000.100.100"));
        announced(&mut w);
        w.app.lang = lang;
        assert_eq!(w.size, MIN_SIZE);
        let texts = w.texts();
        let at = |key: &str| -> Rect {
            let text = lang.tr(key).replace("{v}", "1000.100.100");
            let found = texts.iter().find(|(t, _)| *t == text);
            found
                .unwrap_or_else(|| panic!("falta «{text}» en {:?}", names(&texts)))
                .1
        };
        let notice = at("Version {v} available");
        let (get, dismiss) = (at("Download"), at("Dismiss"));
        assert!(notice.top() > at("Shortcuts").bottom());
        assert!(get.top() > notice.bottom() && dismiss.left() > get.right());
        assert!(get.bottom() < at("Not connected").top());
        assert!(notice.right() < 188.0 && dismiss.right() < 188.0);
        // Dos botones de 78: el segundo, con su anillo de foco, no pisa el borde del recuadro (188).
        let centers = (get.center().x, dismiss.center().x);
        assert!(
            (centers.0 - 59.0).abs() < 1.0 && (centers.1 - 141.0).abs() < 1.0,
            "{centers:?}"
        );
    }
}

#[test]
fn the_notice_is_used_with_the_keyboard() {
    let (mut w, _) = open(Default::default(), |_| release("999.0.0"));
    announced(&mut w);
    let key = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    // Las seis entradas del menú, Descargar y Descartar.
    for _ in 0..8 {
        w.frame(vec![key(Key::Tab)]);
    }
    w.frame(vec![key(Key::Enter)]);
    assert!(!w.shows("disponible"));
    assert_eq!(settings::load_prefs().dismissed_version, "999.0.0");
}

#[test]
fn erasing_everything_also_forgets_the_notice() {
    let (mut w, _) = open(Default::default(), |_| release("999.0.0"));
    announced(&mut w);
    w.click("Descartar");
    let ctx = w.ctx.clone();
    w.app.erase_all(&ctx);
    assert!(w.app.new_version().is_none());
    assert!(settings::load_prefs().dismissed_version.is_empty());
    assert!(!w.data.dir.join("preferences.json").exists());
}

#[test]
fn an_answer_that_arrives_after_erasing_everything_is_dropped() {
    let (mut w, count) = open(Default::default(), |_| {
        vec![(release("999.0.0").remove(0).0, 400)]
    });
    w.wait("la consulta", |_| count.load(Ordering::SeqCst) == 1);
    let ctx = w.ctx.clone();
    w.app.erase_all(&ctx);
    // GitHub contesta ahora, con la app recién borrada.
    for _ in 0..4 {
        settle(&mut w);
    }
    assert!(w.app.new_version().is_none());
    w.app.finish_onboarding();
    assert!(!w.shows("disponible"));
}

#[test]
fn the_emergency_erase_also_forgets_the_notice() {
    let (mut w, _) = open(Default::default(), |_| release("999.0.0"));
    announced(&mut w);
    w.click("Descartar");
    assert!(w.data.dir.join("preferences.json").exists());
    assert!(settings::erase_everything(), "lo que hace el atajo");
    assert!(!w.data.dir.join("preferences.json").exists());
    assert!(settings::load_prefs().dismissed_version.is_empty());
}

#[test]
fn preferences_from_an_older_version_or_damaged_still_announce() {
    // Sin cifrar y sin los campos nuevos, como los guardaba una versión anterior; y un archivo ilegible.
    for saved in [r#"{"theme":"light","fontSize":20}"#, "{\"theme\":"] {
        let (releases, _) = http_server(|_| release("999.0.0"));
        let mut system = System::fake(nowhere());
        system.releases = releases;
        let mut w = Window::open_on(system, |data| {
            std::fs::write(data.dir.join("preferences.json"), saved).unwrap();
            settings::save_config(&settings::Config {
                onboarded: true,
                ..Default::default()
            });
        });
        announced(&mut w);
        assert!(w.shows(NOTICE), "{saved}");
    }
}
