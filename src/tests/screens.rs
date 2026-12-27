//! Todas las pantallas, en los dos temas e idiomas.
use super::window::*;
use crate::{app::*, attachments, i18n::Lang, profiles, settings, status::Status};
use eframe::egui::{Shape, Vec2};

/// Nombre, tamaño de la ventana, cómo se llega y un texto que debe verse.
type Screen = (&'static str, Vec2, fn(&mut App), &'static str);

// Cada función deja sus pantallas listas para verlas, siempre con los mismos datos.

fn history(app: &mut App) {
    app.history.list = demo_sessions();
    for (i, s) in app.history.list.iter_mut().enumerate() {
        s.created_at = 1_700_000_000_000 + i as u64 * 86_400_000;
        for t in &mut s.conversation_history {
            t.timestamp = s.created_at;
        }
        for a in &mut s.screen_analysis_history {
            a.timestamp = s.created_at;
        }
    }
    app.view = View::History;
}
fn connected(app: &mut App) {
    app.test = TestState::Ok;
    app.models = vec!["modelo-a".into(), "modelo-b".into()];
    app.config.gemini_live_model = "modelo-a".into();
}
fn live(app: &mut App) {
    let answers = &mut app.meeting.answers;
    answers.put(1, "¿Qué experiencia tienes?", "Primera".into());
    answers.put(2, "¿Y en la nube?", "**Resumen**\n\n- Uno\n- `dos`".into());
    app.view = View::Assistant;
}

/// Una sesión de verdad, que se queda conectando.
fn live_with_microphone(app: &mut App) {
    connected(app);
    app.creds.api_key = "k-uno".into();
    app.transcription_model = Some("transcribe".into());
    app.prefs.microphone = true;
    app.start_session();
    live(app);
}

fn home_screens() -> Vec<Screen> {
    vec![
        (
            "bienvenida",
            MIN_SIZE,
            |a| a.config.onboarded = false,
            "Comenzar",
        ),
        (
            "inicio-sin-clave",
            MIN_SIZE,
            |_| {},
            "Conecta tu clave de Gemini",
        ),
        (
            "inicio-verificando",
            MIN_SIZE,
            |a| a.test = TestState::Testing,
            "Verificando conexión...",
        ),
        (
            "inicio-error",
            MIN_SIZE,
            |a| a.test = TestState::Err("x".into()),
            "No se pudo conectar",
        ),
        (
            "inicio-paso-1",
            Vec2::new(1000.0, 640.0),
            connected,
            "Perfil",
        ),
        (
            "inicio-paso-2",
            Vec2::new(1000.0, 640.0),
            |a| {
                connected(a);
                a.home.step = 1;
                a.attachments = vec![attachments::Attachment {
                    name: "curriculum.pdf".into(),
                    text: "Hola".into(),
                    bytes: 2048,
                    ..Default::default()
                }];
            },
            "Instrucciones personalizadas",
        ),
        (
            "practica-con-quien",
            MIN_SIZE,
            |a| {
                connected(a);
                a.home.practice = true;
            },
            "Elige con quién practicar",
        ),
    ]
}

fn connection_screens() -> Vec<Screen> {
    vec![
        (
            "conexion",
            MIN_SIZE,
            |a| a.view = View::Connection,
            "Cómo conectar",
        ),
        (
            "conexion-claves",
            Vec2::new(1000.0, 900.0),
            |a| {
                connected(a);
                a.view = View::Connection;
                a.creds.extra = vec![
                    settings::ExtraKey {
                        name: "Trabajo".into(),
                        ..Default::default()
                    },
                    Default::default(),
                ];
                a.keys.open = Some(0);
                a.evals.progress = Some((3, 12));
            },
            "Trabajo",
        ),
    ]
}

fn history_screens() -> Vec<Screen> {
    vec![
        (
            "historial-vacio",
            MIN_SIZE,
            |a| a.view = View::History,
            "Historial",
        ),
        (
            "historial",
            MIN_SIZE,
            history,
            "3 mensajes · 1 de pantalla · Entrevista",
        ),
        (
            "historial-buscar",
            MIN_SIZE,
            |a| {
                history(a);
                a.history.search = "EJERCICIO DE CODIGO".into();
            },
            "3 mensajes · 1 de pantalla · Entrevista",
        ),
        (
            "historial-sin-resultados",
            MIN_SIZE,
            |a| {
                history(a);
                a.history.search = "zanahoria".into();
            },
            "No hay sesiones que coincidan.",
        ),
        (
            "historial-borrar",
            MIN_SIZE,
            |a| {
                history(a);
                a.history.confirm_row = Some("1".into());
            },
            "Borrar",
        ),
        (
            "detalle",
            Vec2::new(1000.0, 640.0),
            |a| {
                history(a);
                a.history.selected = Some(0);
            },
            "Conversación (3)",
        ),
        (
            "detalle-resumen",
            Vec2::new(1000.0, 640.0),
            |a| {
                history(a);
                a.history.selected = Some(1);
                a.history.tab = HistoryTab::Summary;
            },
            "No se tomaron decisiones.",
        ),
        (
            "detalle-practica",
            Vec2::new(1000.0, 640.0),
            |a| {
                history(a);
                a.history.selected = Some(3);
                a.history.tab = HistoryTab::Summary;
            },
            "Qué mejorar",
        ),
        (
            "detalle-resumen-minima",
            MIN_SIZE,
            |a| {
                history(a);
                a.history.selected = Some(1);
                a.history.tab = HistoryTab::Summary;
            },
            "Experiencia con proyectos",
        ),
        (
            "detalle-sin-resumen",
            MIN_SIZE,
            |a| {
                history(a);
                a.history.selected = Some(0);
                a.history.tab = HistoryTab::Summary;
                a.prefs.session_summary = false;
            },
            "Crear resumen",
        ),
        (
            "detalle-resumen-fallo",
            MIN_SIZE,
            |a| {
                history(a);
                a.history.selected = Some(0);
                a.history.tab = HistoryTab::Summary;
                let why = "Quota exhausted. Try again later or choose another model.";
                a.summaries.insert("1".into(), Summarizing::Failed(why));
            },
            "Volver a intentar",
        ),
        (
            "detalle-resumen-nada",
            MIN_SIZE,
            |a| {
                history(a);
                a.history.selected = Some(2);
                a.history.tab = HistoryTab::Summary;
            },
            "no se oyó nada",
        ),
        (
            "detalle-pantalla",
            Vec2::new(1000.0, 640.0),
            |a| {
                history(a);
                a.history.selected = Some(0);
                a.history.tab = HistoryTab::Screen;
                a.history.confirm_item = Some((HistoryTab::Screen, 0));
            },
            "Pantalla (1)",
        ),
    ]
}

fn profile_screens() -> Vec<Screen> {
    vec![
        (
            "perfiles",
            Vec2::new(1000.0, 900.0),
            |a| {
                a.view = View::Profiles;
                a.profiles = vec![
                    profiles::CustomProfile {
                        id: "1".into(),
                        name: "Soporte".into(),
                        instructions: "Pasos cortos".into(),
                    },
                    profiles::CustomProfile {
                        id: "2".into(),
                        name: "Clase".into(),
                        instructions: "En inglés".into(),
                    },
                ];
                a.profile.confirm_delete = Some("2".into());
            },
            "Soporte",
        ),
        (
            "perfiles-editar",
            Vec2::new(1000.0, 900.0),
            |a| {
                a.view = View::Profiles;
                a.profile.form = Some(ProfileForm {
                    id: None,
                    name: "Nuevo".into(),
                    instructions: "Hola".into(),
                });
                a.profile.error = Some("Write a name and the instructions.");
            },
            "Guardar",
        ),
    ]
}

fn settings_screens() -> Vec<Screen> {
    vec![
        (
            "ajustes",
            Vec2::new(1000.0, 1800.0),
            |a| a.view = View::Settings,
            "Icono de la app",
        ),
        (
            "ajustes-minima",
            MIN_SIZE,
            |a| a.view = View::Settings,
            "Captura",
        ),
        (
            "ajustes-microfono",
            MIN_SIZE,
            |a| {
                a.view = View::Settings;
                a.confirm_microphone = true;
            },
            "Activar micrófono",
        ),
        (
            "ajustes-borrar",
            Vec2::new(1000.0, 1800.0),
            |a| {
                a.view = View::Settings;
                a.confirm_delete_all = true;
            },
            "No se puede deshacer.",
        ),
        (
            "atajos",
            Vec2::new(1000.0, 800.0),
            |a| a.view = View::Help,
            "Ctrl",
        ),
        (
            "atajos-capturando",
            Vec2::new(1000.0, 800.0),
            |a| {
                a.view = View::Help;
                a.capturing_keybind = Some("moveUp".into());
            },
            "Presiona las teclas...",
        ),
    ]
}

fn session_screens() -> Vec<Screen> {
    vec![
        ("sesion", Vec2::new(560.0, 420.0), live, "2 / 2"),
        (
            "sesion-micro",
            LIVE_MIN_SIZE,
            live_with_microphone,
            "Micro abierto",
        ),
        ("sesion-ancha", Vec2::new(1000.0, 640.0), live, "Capturar"),
        (
            "sesion-minima",
            LIVE_MIN_SIZE,
            |a| {
                live(a);
                a.meeting.answers = Answers::default();
                a.click_through = true;
                a.meeting.status = Status::Error("Something went wrong. Try again.");
            },
            "Error: Algo salió mal",
        ),
    ]
}

/// Todo lo pintado, en texto: sirve para comparar una pantalla antes y después de un cambio.
fn describe(shape: &Shape, out: &mut String) {
    match shape {
        Shape::Noop => {}
        Shape::Vec(list) => list.iter().for_each(|s| describe(s, out)),
        Shape::Text(t) => {
            let looks: Vec<_> = t
                .galley
                .job
                .sections
                .iter()
                .map(|s| (&s.format.font_id, s.format.color, s.format.background))
                .collect();
            out.push_str(&format!(
                "texto {:?} {:?} {:?} {:?} {} {looks:?}\n",
                t.galley.text(),
                t.visual_bounding_rect(),
                t.fallback_color,
                t.override_text_color,
                t.opacity_factor,
            ));
        }
        Shape::Mesh(m) => out.push_str(&format!("malla {:?}\n", m.calc_bounds())),
        other => out.push_str(&format!("{other:?}\n")),
    }
}

#[test]
fn every_screen_opens_in_both_themes_and_languages() {
    let dump = crate::dev::dev_var("COPIAR_SHAPES").map(std::path::PathBuf::from);
    // Acepta conexiones y no contesta nada.
    let mute = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let google = crate::gemini::Endpoint {
        live: format!("ws://{}", mute.local_addr().unwrap()),
        ..nowhere()
    };
    let screens = [
        home_screens(),
        connection_screens(),
        history_screens(),
        profile_screens(),
        settings_screens(),
        session_screens(),
    ];
    for (name, size, prepare, expected) in screens.into_iter().flatten() {
        for (theme, lang) in [("dark", Lang::Es), ("light", Lang::En)] {
            let mut w = Window::open(google.clone());
            w.app.config.onboarded = true;
            w.app.prefs.theme = theme.into();
            w.app.apply_theme(&w.ctx.clone());
            w.app.lang = lang;
            w.size = size;
            prepare(&mut w.app);
            let shapes = w.shapes();
            if lang == Lang::Es {
                let texts = texts_in(&shapes);
                assert!(
                    texts.iter().any(|(t, _)| t.contains(expected)),
                    "{name}: falta «{expected}» en {:?}",
                    names(&texts)
                );
            }
            if let Some(dir) = &dump {
                let mut text = String::new();
                shapes.iter().for_each(|s| describe(s, &mut text));
                std::fs::write(dir.join(format!("{name}-{theme}.txt")), text).unwrap();
            }
        }
    }
}
