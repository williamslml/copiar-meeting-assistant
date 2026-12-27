//! Datos y opciones de ejemplo para revisar la interfaz sin una sesión real (variables `COPIAR_…`).
use super::*;
use crate::{clock::now_ms, dev::dev_var, events};

impl App {
    pub(super) fn apply_dev_options(&mut self, ctx: &egui::Context) {
        if let Some(theme) = dev_var("COPIAR_THEME") {
            self.prefs.theme = theme;
            self.apply_theme(ctx);
        }
        if dev_var("COPIAR_CONNECTED").is_some() {
            self.show_connected();
        }
        if let Some(step) = dev_var("COPIAR_STEP") {
            self.home.step = step.parse().unwrap_or(0);
        }
        if let Some(view) = dev_var("COPIAR_VIEW") {
            self.config.onboarded = view != "onboarding";
            self.view = self.dev_view(&view);
        }
    }

    fn show_connected(&mut self) {
        self.test = TestState::Ok;
        self.models = ["a", "b", "c"]
            .map(|m| format!("modelo-de-ejemplo-{m}"))
            .into();
        self.config.gemini_live_model = self.models[0].clone();
        if let Some(done) = dev_var("COPIAR_PREP") {
            self.evals.progress = Some((done.parse().unwrap_or(0), 12));
        }
        let tested = [
            (4, 850, ""),
            (3, 1400, ""),
            (0, 0, "el modelo no admite respuestas de audio"),
        ];
        self.evals.results = self
            .models
            .iter()
            .zip(tested)
            .map(|(model, (correct, latency_ms, error))| evals::Eval {
                model: model.clone(),
                version: evals::TEST_VERSION,
                compatible: error.is_empty(),
                correct,
                total: 4,
                hears: error.is_empty(),
                sees: error.is_empty(),
                latency_ms,
                error: error.into(),
                replies: Vec::new(),
            })
            .collect();
    }

    fn dev_view(&mut self, name: &str) -> View {
        let demo = dev_var("COPIAR_DEMO").is_some();
        match name {
            "connection" => View::Connection,
            "history" | "history_detail" => {
                self.history.list = if demo {
                    sessions()
                } else {
                    history::load_sessions()
                };
                self.history.selected = (demo && name == "history_detail").then_some(0);
                View::History
            }
            "settings" => View::Settings,
            "profiles" => {
                if demo {
                    self.profiles = custom_profiles();
                    if dev_var("COPIAR_EDIT").is_some() {
                        self.profile.form = Some(ProfileForm::default());
                    }
                }
                View::Profiles
            }
            "help" => View::Help,
            #[cfg(debug_assertions)]
            "persona" => View::PersonaPreview,
            "live" => {
                self.meeting.answers.put(events::next_id(), "", "**Respuesta de ejemplo**\n\n- Primer punto importante\n- Segundo punto con `codigo`\n\nUn párrafo con más texto para ver el interlineado y el ajuste de línea de la interfaz.".into());
                View::Assistant
            }
            _ => View::Home,
        }
    }
}

fn custom_profiles() -> Vec<profiles::CustomProfile> {
    [
        ("1", "Soporte técnico", "Eres agente de soporte técnico. Responde con pasos cortos y claros."),
        ("2", "Clase de inglés", "Ayúdame a responder en inglés, con frases sencillas y naturales, y explica en español las palabras difíciles que aparezcan en la conversación."),
    ]
    .map(|(id, name, instructions)| profiles::CustomProfile {
        id: id.into(),
        name: name.into(),
        instructions: instructions.into(),
    })
    .into()
}

pub fn sessions() -> Vec<history::Session> {
    let mut summarized = session(2, 1500, "sales", 5, 0);
    summarized.summary = Some(history::Summary {
        title: "Experiencia con proyectos en la nube".into(),
        text: "Preguntaron por la experiencia migrando aplicaciones a la nube.".into(),
        tasks: vec!["Enviar la propuesta el viernes".into()],
        follow_up: "Hola, [nombre]:\n\nGracias por la llamada de hoy.".into(),
        ..Default::default()
    });
    vec![
        session(1, 12, "interview", 3, 1),
        summarized,
        session(3, 4000, "meeting", 0, 0),
        practice(),
    ]
}

fn practice() -> history::Session {
    let mut s = history::Session {
        practice: Some("Laura".into()),
        conversation_history: Vec::new(),
        ..session(4, 5000, "interview", 0, 0)
    };
    s.add_exchange("", "Hola, soy Laura. ¿Por qué le interesa este puesto?");
    s.add_exchange(
        "Me interesa el equipo de pagos.",
        "Entiendo. ¿Qué ha hecho en pagos?",
    );
    s.add_exchange("Reduje los errores de cobro un 20 por ciento.", "");
    s.summary = Some(history::Summary {
        title: "Entrevista para el equipo de pagos".into(),
        text: "Contestaste con calma y con un dato concreto. Te faltó explicar cómo lo lograste."
            .into(),
        decisions: vec!["Diste una cifra al hablar de los errores de cobro.".into()],
        tasks: vec!["Cuenta qué hiciste tú: «Para bajar los errores, primero [acción]».".into()],
        ..Default::default()
    });
    s
}

fn session(id: u64, minutes_ago: u64, profile: &str, turns: u64, screens: u64) -> history::Session {
    let now = now_ms();
    let start = now - minutes_ago * 60_000;
    history::Session {
        session_id: id.to_string(),
        created_at: start,
        last_updated: now,
        profile: Some(profile.into()),
        custom_prompt: Some("Soy ingeniero de software con 5 años de experiencia.".into()),
        conversation_history: (0..turns)
            .map(|i| history::Turn {
                timestamp: start + i * 30_000,
                transcription: format!("¿Puedes contarme sobre tu experiencia con proyectos en la nube? ({i})"),
                ai_response: "**Resumen breve**\n\n- Migré aplicaciones a la nube durante 4 años\n- Reduje costos en un **30 %**".into(),
                ..Default::default()
            })
            .collect(),
        language: "es".into(),
        summary: None,
        practice: None,
        screen_analysis_history: (0..screens)
            .map(|i| history::ScreenAnalysis {
                timestamp: start + i * 45_000,
                prompt: "Pantalla".into(),
                response: "La pantalla muestra un ejercicio de código. Usa un mapa para contar frecuencias.".into(),
                model: "modelo-de-ejemplo".into(),
            })
            .collect(),
    }
}
