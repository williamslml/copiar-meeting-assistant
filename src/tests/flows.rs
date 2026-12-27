//! Los flujos principales sobre la app entera, sin ventana, bandeja, atajos, audio ni pantalla reales.
use super::window::*;
use crate::events::{Ev, SessionEnd};
use crate::testing::{http_server, plain, refuse};
use crate::ui::{ICON_HIDE, ICON_VIEW};
use crate::{app::*, gemini, history, models, settings, status::Status};
use eframe::egui::{self, Theme};
use serde_json::json;
use std::time::{Duration, Instant};

#[test]
fn the_menu_opens_each_screen() {
    let mut w = Window::ready(nowhere());
    for (entry, title) in [
        ("Perfiles", "Mis perfiles"),
        ("Conexión", "Claves de API"),
        (
            "Historial",
            "Aún no hay sesiones. Inicia una desde Comenzar.",
        ),
        ("Configuración", "Captura"),
        ("Atajos", "Mover ventana arriba"),
        ("Comenzar", "Idioma de la reunión"),
    ] {
        w.click(entry);
        w.wait("el historial", |a| !a.history.loading);
        assert!(w.shows(title), "{entry}: no se ve «{title}»");
    }
}

#[test]
fn the_eye_is_inside_the_key_field_and_the_field_is_as_wide_as_the_button() {
    let mut w = Window::ready(nowhere());
    w.app.creds.api_key.clear();
    w.click("Conexión");
    let shapes = w.shapes();
    let texts = texts_in(&shapes);
    let text = |name: &str| texts.iter().find(|(t, _)| t == name).unwrap().1;
    // El recuadro más pequeño que rodea un texto es el de su control.
    let around = |name: &str| {
        let inner = text(name).center();
        shapes
            .iter()
            .filter_map(|s| match s {
                egui::Shape::Rect(r) if r.rect.contains(inner) => Some(r.rect),
                _ => None,
            })
            .min_by(|a, b| a.area().total_cmp(&b.area()))
            .unwrap()
    };
    let (field, button) = (around("Pega tu clave aquí"), around("Probar conexión"));
    assert!(
        (field.left() - button.left()).abs() < 1.5 && (field.right() - button.right()).abs() < 1.5,
        "campo {field:?}, botón {button:?}"
    );
    assert!(field.contains_rect(text(ICON_VIEW)), "el ojo queda fuera");
    w.click(ICON_VIEW);
    assert!(w.app.keys.show, "el ojo muestra la clave");
    w.click(ICON_HIDE);
    assert!(!w.app.keys.show, "y la vuelve a ocultar");
}

#[test]
fn a_key_can_be_pasted_with_the_right_button_and_a_missing_one_is_pointed_out_until_it_is_written()
{
    let mut w = Window::ready(nowhere());
    w.size.y = 1_100.0;
    w.app.creds.api_key.clear();
    w.app.test = TestState::Idle;
    w.click("Conexión");
    w.click("Probar conexión");
    for _ in 0..30 {
        w.frame(Vec::new());
    }
    assert!(w.shows("Pega primero tu clave."), "el aviso no se va solo");

    w.app.add_extra_key();
    let mut places = Vec::new();
    for _ in 0..2 {
        // Cada vez, el primer campo vacío: al rellenar uno, los demás se mueven.
        let texts = w.texts();
        let empty = texts.iter().find(|(t, _)| t == "Pega tu clave aquí");
        let field = empty.unwrap().1.center();
        places.push(field);
        w.press_at(field, egui::PointerButton::Secondary);
        w.frame(vec![egui::Event::PointerGone]);
        let texts = w.texts();
        let paste = texts.iter().find(|(t, _)| t == "Pegar").unwrap().1.center();
        let out = w.press_at(paste, egui::PointerButton::Primary);
        let asked = &out.viewport_output[&egui::ViewportId::ROOT].commands;
        assert!(asked.contains(&egui::ViewportCommand::RequestPaste));
        assert!(!w.shows("Pegar"), "el menú se cierra");
        w.frame(vec![egui::Event::Paste("k-pegada".into())]);
    }
    assert_eq!(w.app.creds.api_key, "k-pegada");
    assert_eq!(w.app.creds.extra[0].api_key, "k-pegada");
    // La clave nueva sustituye a la que hubiera.
    w.press_at(places[0], egui::PointerButton::Secondary);
    w.click("Pegar");
    w.frame(vec![egui::Event::Paste("k-nueva".into())]);
    assert_eq!(w.app.creds.api_key, "k-nueva");
    assert!(!w.shows("Pega primero tu clave."));
}

#[test]
fn a_session_is_heard_answered_saved_and_ended() {
    let (gemini, google) = Gemini::new();
    let mut w = Window::ready(google);
    assert!(!w.shows("Empezar"), "antes se pasa por el contexto");
    w.click("Siguiente");
    w.click("Empezar");
    let (mut ws, key, _) = gemini.connect();
    assert_eq!(key, "k-uno");
    w.wait("la conexión", |a| a.meeting.status == Status::Connected);
    gemini.answer(
        &mut ws,
        "¿Cuántos años tienes de experiencia?",
        "Cuatro años.",
    );
    w.wait("la respuesta guardada", |a| {
        a.meeting
            .record
            .as_ref()
            .is_some_and(|s| s.conversation_history.len() == 1)
    });
    assert!(w.shows("Cuatro años."));
    w.app.end_session();
    assert!(w.app.live.is_none() && w.app.view == View::Home);
    let saved = w.saved_sessions();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].conversation_history[0].ai_response, "Cuatro años.");
}

#[test]
fn ending_halfway_keeps_the_answer_being_written() {
    let (gemini, google) = Gemini::new();
    let mut w = Window::ready(google);
    w.app.start_session();
    let (mut ws, ..) = gemini.connect();
    w.wait("la conexión", |a| a.meeting.status == Status::Connected);
    w.app.quick_ask("Resumir", "Resume");
    assert_eq!(gemini.read(&mut ws)["realtimeInput"]["text"], "Resume");
    gemini.say(
        &mut ws,
        json!({ "serverContent": { "outputTranscription": { "text": "A medias" } } }),
    );
    w.wait("el principio de la respuesta", |a| {
        !a.meeting.answers.is_empty()
    });
    w.app.end_session();
    let saved = w.saved_sessions();
    assert_eq!(saved[0].conversation_history[0].ai_response, "A medias");
}

#[test]
fn a_request_sent_as_backup_survives_the_loss_of_the_session() {
    let mut w = Window::ready(nowhere());
    w.app.start_session();
    w.app.vision_models = vec!["modelo".into()];
    w.app.analyze_screen(); // aún sin conexión: va por HTTP
    assert!(w.app.meeting.analyzing());
    let ctx = w.ctx.clone();
    let lost = Ev::ReconnectFailed(SessionEnd::Network);
    w.app.handle_event(&ctx, lost);
    assert!(w.app.meeting.analyzing(), "la respuesta aún puede llegar");
}

#[test]
fn an_automatic_answer_does_not_free_the_screen_button() {
    let (gemini, google) = Gemini::new();
    let mut w = Window::ready(google);
    w.app.start_session();
    let (mut ws, ..) = gemini.connect();
    w.wait("la conexión", |a| a.meeting.status == Status::Connected);
    w.app.analyze_screen();
    // Mientras se captura, el modelo contesta a lo que se había oído.
    gemini.answer(&mut ws, "¿Cuántos años tienes de experiencia?", "Cuatro.");
    w.wait("la automática", |a| !a.meeting.answers.is_empty());
    assert!(w.app.meeting.analyzing(), "aún falta la de la pantalla");
    assert!(gemini.read(&mut ws)["realtimeInput"]["video"].is_object());
    assert!(gemini.read(&mut ws)["realtimeInput"]["text"].is_string());
    gemini.say(
        &mut ws,
        json!({ "serverContent": { "outputTranscription": { "text": "Una tabla." } } }),
    );
    w.wait("la de la pantalla", |a| a.meeting.answers.len() == 2);
    assert!(!w.app.meeting.analyzing());
}

#[test]
fn a_dropped_connection_comes_back_and_the_session_goes_on() {
    let (gemini, google) = Gemini::new();
    let mut w = Window::ready(google);
    w.app.start_session();
    let (ws, ..) = gemini.connect();
    w.wait("la conexión", |a| a.meeting.status == Status::Connected);
    drop(ws);
    w.wait("el aviso", |a| {
        matches!(a.meeting.status, Status::Reconnecting { .. })
    });
    let (mut ws, key, _) = gemini.connect();
    assert_eq!(key, "k-uno");
    w.wait("la reconexión", |a| {
        a.meeting.status == Status::Reconnected
    });
    gemini.answer(&mut ws, "¿Sigues ahí conmigo ahora?", "Aquí sigo.");
    w.wait("la respuesta", |a| {
        a.meeting
            .answers
            .current()
            .is_some_and(|x| x.text == "Aquí sigo.")
    });
}

#[test]
fn a_spent_key_gives_way_to_the_next_one_and_says_so() {
    let (gemini, google) = Gemini::new();
    let mut w = Window::ready(google);
    w.app.creds.extra = vec![settings::ExtraKey {
        name: "Trabajo".into(),
        api_key: "k-dos".into(),
        model: String::new(),
    }];
    w.app.start_session();
    let (mut ws, ..) = gemini.connect();
    w.wait("la conexión", |a| a.meeting.status == Status::Connected);
    gemini
        .rt
        .block_on(refuse(&mut ws, "You exceeded your current quota"));
    let (_ws, key, _) = gemini.connect();
    assert_eq!(key, "k-dos");
    w.wait("el cambio de clave", |a| {
        a.meeting.key_in_use.as_deref() == Some("Trabajo")
    });
    assert!(w.shows("Trabajo"));
}

/// Empieza una sesión con el perfil elegido, contesta algo, hace `meanwhile` y cambia de clave.
/// Devuelve las instrucciones con las que se abre la conexión nueva.
fn instructions_after_a_switch(w: &mut Window, gemini: &Gemini, meanwhile: fn(&mut App)) -> String {
    w.app.creds.extra = vec![settings::ExtraKey {
        name: "Trabajo".into(),
        api_key: "k-dos".into(),
        model: String::new(),
    }];
    w.app.start_session();
    let (mut ws, ..) = gemini.connect();
    w.wait("la conexión", |a| a.meeting.status == Status::Connected);
    gemini.answer(&mut ws, "¿Cuánto tardaría todo esto?", "Dos semanas.");
    w.wait("la respuesta guardada", |a| {
        a.meeting
            .record
            .as_ref()
            .is_some_and(|s| s.conversation_history.len() == 1)
    });
    meanwhile(&mut w.app);
    gemini
        .rt
        .block_on(refuse(&mut ws, "You exceeded your current quota"));
    let (_ws, _, setup) = gemini.connect();
    w.app.end_session();
    let text = &setup["setup"]["systemInstruction"]["parts"][0]["text"];
    text.as_str().expect("instrucciones").to_string()
}

#[test]
fn the_resent_conversation_names_the_other_side_of_each_profile() {
    let (gemini, google) = Gemini::new();
    let mut w = Window::ready(google);
    for (profile, other) in [
        ("interview", "Interviewer"),
        ("sales", "Prospect"),
        ("meeting", "Participant"),
        ("presentation", "Audience"),
        ("negotiation", "Other side"),
        ("exam", "Question"),
    ] {
        w.app.prefs.selected_profile = profile.into();
        let instructions = instructions_after_a_switch(&mut w, &gemini, |_| {});
        let expected =
            format!("[{other}]: ¿Cuánto tardaría todo esto?\n[Your answer]: Dos semanas.");
        assert!(
            instructions.contains(&expected),
            "{profile}: {instructions}"
        );
    }
}

#[test]
fn an_own_profile_keeps_its_neutral_label_even_if_deleted_halfway() {
    let (gemini, google) = Gemini::new();
    let mut w = Window::ready(google);
    for meanwhile in [|_: &mut App| {}, |app: &mut App| app.delete_profile(0)] {
        w.app.profiles = vec![crate::profiles::CustomProfile {
            id: "1".into(),
            name: "Soporte".into(),
            instructions: "Eres agente de soporte.".into(),
        }];
        w.app.prefs.selected_profile = "custom-1".into();
        let instructions = instructions_after_a_switch(&mut w, &gemini, meanwhile);
        assert!(
            instructions.contains("[Other person]: ¿Cuánto tardaría todo esto?"),
            "{instructions}"
        );
        assert!(!instructions.contains("[Interviewer]"));
    }
    assert_eq!(w.app.prefs.selected_profile, "interview", "se borró");
}

#[test]
fn erasing_everything_leaves_nothing_on_disk_nor_on_screen() {
    let (gemini, google) = Gemini::new();
    let mut w = Window::ready(google);
    w.app.start_session();
    let (mut ws, ..) = gemini.connect();
    w.wait("la conexión", |a| a.meeting.status == Status::Connected);
    gemini.answer(&mut ws, "¿Cuántos años tienes de experiencia?", "Cuatro.");
    w.wait("la respuesta", |a| !a.meeting.answers.is_empty());
    w.app.prefs.custom_prompt = "Mi currículum".into();
    w.app.prefs_dirty = Some(Instant::now());
    w.app.creds_dirty = Some(Instant::now());
    let ctx = w.ctx.clone();
    w.app.erase_all(&ctx);
    for _ in 0..20 {
        w.frame(Vec::new());
        std::thread::sleep(Duration::from_millis(50)); // más que la pausa de guardado
    }
    assert!(w.saved_sessions().is_empty());
    assert!(settings::load_credentials().api_key.is_empty());
    assert!(settings::load_prefs().custom_prompt.is_empty());
    assert!(w.app.meeting.answers.is_empty() && w.app.creds.api_key.is_empty());
    let left = file_names(&w.data.dir);
    assert_eq!(left, ["config.json"], "solo los ajustes de fábrica");
}

/// Los nombres de todos los archivos de la carpeta.
fn file_names(dir: &std::path::Path) -> Vec<String> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        if entry.path().is_dir() {
            out.extend(file_names(&entry.path()));
        } else {
            out.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    out
}

#[test]
fn a_question_answered_as_backup_is_kept_with_what_was_said() {
    let mut w = Window::ready(nowhere());
    w.app.start_session();
    let ctx = w.ctx.clone();
    for (with_screen, prompt) in [(false, "Resumir"), (true, "Pantalla")] {
        let answer = Ev::Analysis {
            id: 1,
            with_screen,
            prompt: prompt.into(),
            response: "Tres puntos.".into(),
            model: "modelo".into(),
        };
        w.app.handle_event(&ctx, answer);
    }
    w.app.end_session();
    let saved = &w.saved_sessions()[0];
    assert_eq!(saved.conversation_history[0].transcription, "Resumir");
    assert_eq!(saved.conversation_history.len(), 1);
    assert_eq!(saved.screen_analysis_history.len(), 1);
}

#[test]
fn testing_the_key_loads_the_models_and_remembers_it() {
    let body = r#"{"models":[{"name":"models/gemini-9-flash-live","supportedGenerationMethods":["bidiGenerateContent"]},{"name":"models/gemini-9-flash","supportedGenerationMethods":["generateContent"]}]}"#;
    let (http, _) = http_server(move |_| plain("200 OK", "application/json", body));
    let mut w = Window::open(gemini::Endpoint { http, ..nowhere() });
    w.app.config.onboarded = true;
    w.app.creds.api_key = " k-uno ".into();
    w.app.view = View::Connection;
    w.click("Probar conexión");
    w.wait("la lista de modelos", |a| a.test == TestState::Ok);
    assert_eq!(w.app.models, ["gemini-9-flash-live"]);
    assert_eq!(w.app.vision_models, ["gemini-9-flash"]);
    assert_eq!(settings::load_credentials().api_key.trim(), "k-uno");
    assert_eq!(models::load_models().unwrap().live, ["gemini-9-flash-live"]);
}

#[test]
fn a_saved_session_is_found_opened_and_deleted() {
    let mut w = Window::open_with(nowhere(), |_| {
        let mut s = demo_sessions().remove(0);
        s.session_id = "7".into();
        history::save_session(&s);
    });
    w.app.config.onboarded = true;
    w.click("Historial");
    w.wait("el historial", |a| a.history.list.len() == 1);
    w.app.history.selected = Some(0);
    assert!(w.shows("Detalle de la sesión"));
    w.app.history.selected = None;
    w.app.history.confirm_row = Some("7".into());
    w.click("Borrar");
    assert!(w.app.history.list.is_empty() && w.saved_sessions().is_empty());
}

#[test]
fn without_tray_or_shortcuts_the_app_works_and_says_which_do_not() {
    let (gemini, google) = Gemini::new();
    let mut w = Window::ready(google);
    w.app.start_session();
    let toast = w.app.toast.as_ref().map(|(text, _)| text.clone());
    assert!(toast.unwrap_or_default().contains("Ctrl+Shift+E"));
    let _connection = gemini.connect();
    w.wait("la conexión", |a| a.meeting.status == Status::Connected);
}

#[test]
fn a_typed_key_is_saved_after_a_pause_or_when_closing() {
    let mut w = Window::ready(nowhere());
    let saved = || settings::load_credentials().api_key;
    w.app.models = vec!["modelo".into()];
    let ctx = w.ctx.clone();
    w.app.creds.api_key = "k-nueva".into();
    w.app.main_key_typed(&ctx);
    assert!(w.app.models.is_empty() && w.app.test == TestState::Idle);
    assert_eq!(saved(), "", "aún se está escribiendo");
    w.wait("el guardado", |a| a.creds_dirty.is_none());
    assert_eq!(saved(), "k-nueva");

    w.app.creds.api_key = "k-otra".into();
    w.app.main_key_typed(&ctx);
    w.close();
    assert_eq!(saved(), "k-otra");
}

#[test]
fn extra_keys_are_saved_in_the_order_they_are_left() {
    let mut w = Window::ready(nowhere());
    let ctx = w.ctx.clone();
    for name in ["uno", "dos", "tres"] {
        w.app.add_extra_key();
        w.app.creds.extra.last_mut().unwrap().name = name.into();
    }
    assert_eq!(w.app.keys.open, Some(2));
    w.app.move_extra_key_up(&ctx, 2);
    w.app.remove_extra_key(&ctx, 0);
    assert_eq!(w.app.keys.open, None);
    let saved = settings::load_credentials().extra;
    let names: Vec<_> = saved.iter().map(|k| k.name.as_str()).collect();
    assert_eq!(names, ["tres", "dos"]);
}

#[test]
fn the_restored_notice_goes_away_with_the_screen() {
    let mut w = Window::ready(nowhere());
    let ctx = w.ctx.clone();
    w.app.view = View::Settings;
    w.app.restore_settings(&ctx);
    w.frame(Vec::new());
    assert_eq!(w.app.settings_msg, "Configuración restablecida");
    w.app.view = View::Home;
    w.frame(Vec::new());
    assert!(w.app.settings_msg.is_empty());
}

#[test]
fn the_chosen_theme_wins_over_the_one_in_windows() {
    let mut w = Window::ready(nowhere());
    let ctx = w.ctx.clone();
    for (chosen, windows) in [("dark", Theme::Light), ("light", Theme::Dark)] {
        w.app.prefs.theme = chosen.into();
        w.app.apply_theme(&ctx);
        w.windows_theme = Some(windows);
        w.frame(Vec::new());
        let shown = ctx.global_style().visuals.clone();
        assert_eq!(shown.override_text_color, Some(w.app.pal.text), "{chosen}");
        assert_eq!(shown.extreme_bg_color, w.app.pal.elevated, "{chosen}");
    }
}
