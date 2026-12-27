//! Historial de sesiones: un archivo cifrado por sesión.
use crate::{clock::now_ms, secure, store};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Turn {
    pub timestamp: u64,
    pub transcription: String,
    pub ai_response: String,
    /// `transcription` es solo lo que se pidió (un botón o un mensaje escrito): no se oyó nada. Las
    /// versiones anteriores no lo anotaban.
    pub asked_only: bool,
    /// Lo que dijo la persona por el micrófono. Va en su propio turno, sin lo oído ni la respuesta.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub user_said: String,
}

impl Turn {
    /// ¿Lo dijo la persona por el micrófono?
    pub fn is_own(&self) -> bool {
        !self.user_said.is_empty()
    }
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct ScreenAnalysis {
    pub timestamp: u64,
    pub prompt: String,
    pub response: String,
    pub model: String,
}

/// Lo que queda al terminar una sesión, escrito por la IA con lo que se oyó.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Summary {
    pub title: String,
    pub text: String,
    /// En una práctica, qué fue bien.
    #[serde(alias = "strengths")]
    pub decisions: Vec<String>,
    /// En una práctica, qué mejorar.
    #[serde(alias = "improvements")]
    pub tasks: Vec<String>,
    /// Borrador del mensaje para los demás.
    pub follow_up: String,
    /// La sesión era tan larga que no se envió entera.
    pub partial: bool,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Session {
    pub session_id: String,
    pub created_at: u64,
    pub last_updated: u64,
    pub profile: Option<String>,
    pub custom_prompt: Option<String>,
    /// Idioma de las respuestas ("es" o "en"); vacío en las sesiones de versiones anteriores.
    pub language: String,
    /// Fue una práctica: el nombre de la persona simulada. Lo que ella dice va como lo oído.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub practice: Option<String>,
    /// Lo oído, con su respuesta si la tuvo.
    pub conversation_history: Vec<Turn>,
    pub screen_analysis_history: Vec<ScreenAnalysis>,
    pub summary: Option<Summary>,
}

impl Session {
    pub fn new(profile: &str, custom_prompt: &str) -> Self {
        let now = now_ms();
        Self {
            session_id: now.to_string(),
            created_at: now,
            last_updated: now,
            profile: Some(profile.to_string()),
            custom_prompt: Some(custom_prompt.to_string()),
            ..Default::default()
        }
    }

    pub fn add_turn(&mut self, heard: &str, answer: &str) {
        let last = self.conversation_history.last();
        self.last_updated = now_ms().max(last.map_or(0, |turn| turn.timestamp));
        self.conversation_history.push(Turn {
            timestamp: self.last_updated,
            transcription: heard.trim().into(),
            ai_response: answer.trim().into(),
            ..Default::default()
        });
    }

    /// El último turno contesta a una pregunta que se oyó en el momento `at`: no puede ser anterior, aunque el
    /// reloj no haya avanzado.
    pub fn answered_after(&mut self, at: u64) {
        if let Some(turn) = self.conversation_history.last_mut() {
            turn.timestamp = turn.timestamp.max(at);
            self.last_updated = self.last_updated.max(at);
        }
    }

    /// Lo que dijo la persona, en el momento `at` de lo oído. Lo ya anotado no se repite.
    pub fn add_user_words(&mut self, at: u64, text: &str) {
        let turns = &mut self.conversation_history;
        if turns.iter().any(|t| t.is_own() && t.timestamp == at) {
            return;
        }
        // Lo anotado antes ocurrió antes, aunque la app lo leyera más tarde.
        for turn in turns.iter_mut().rev().take_while(|t| t.timestamp > at) {
            turn.timestamp = at;
        }
        turns.push(Turn {
            timestamp: at,
            user_said: text.trim().into(),
            ..Default::default()
        });
    }

    /// En una práctica: lo que dijo la persona y lo que le contestó la IA. Cualquiera de los dos puede faltar.
    pub fn add_exchange(&mut self, said: &str, reply: &str) {
        if !said.trim().is_empty() {
            let last = self.conversation_history.last();
            let at = now_ms().max(last.map_or(0, |turn| turn.timestamp + 1));
            self.last_updated = at;
            self.add_user_words(at, said);
        }
        if !reply.trim().is_empty() {
            self.add_turn(reply, "");
        }
    }

    /// Un turno de un botón o de un mensaje escrito, sin nada oído.
    pub fn add_asked(&mut self, asked: &str, answer: &str) {
        self.add_turn(asked, answer);
        if let Some(turn) = self.conversation_history.last_mut() {
            turn.asked_only = true;
        }
    }

    /// La sesión con lo que nadie contestó, cada cosa en su momento. Lo que dijo la persona de seguido, sin
    /// nadie en medio, forma un solo turno.
    pub fn with_unanswered<'a>(&self, heard: impl Iterator<Item = (u64, &'a str)>) -> Self {
        let mut whole = self.clone();
        whole
            .conversation_history
            .extend(heard.map(|(timestamp, text)| Turn {
                timestamp,
                transcription: text.into(),
                ..Default::default()
            }));
        whole.conversation_history.sort_by_key(|t| t.timestamp);
        whole.conversation_history.dedup_by(|next, turn| {
            let same = next.is_own() && turn.is_own();
            if same {
                turn.user_said.push(' ');
                turn.user_said.push_str(&next.user_said);
            }
            same
        });
        whole
    }

    pub fn title(&self) -> Option<&str> {
        let title = self.summary.as_ref()?.title.as_str();
        (!title.is_empty()).then_some(title)
    }

    pub fn add_screen(&mut self, prompt: String, response: &str, model: String) {
        self.last_updated = now_ms();
        self.screen_analysis_history.push(ScreenAnalysis {
            timestamp: self.last_updated,
            prompt,
            response: response.trim().into(),
            model,
        });
    }
}

fn history_dir() -> PathBuf {
    store::config_dir().join("history")
}

fn seal_history(dir: &Path) {
    let history = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path());
    for path in history.filter(|p| p.extension().is_some_and(|x| x == "json")) {
        let sealing = store::history_lock();
        secure::seal_existing(&path);
        drop(sealing);
        // Deja pasar a quien espera para guardar o borrar: el candado no respeta el turno.
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

pub fn save_session(s: &Session) {
    let _history = store::history_lock();
    secure::save_json(
        &history_dir().join(format!("{}.json", s.session_id)),
        s,
        true,
    );
}

pub fn load_sessions() -> Vec<Session> {
    load_sessions_from(&history_dir())
}

/// Una sola sesión, si sigue en el disco.
pub fn load_session(id: &str) -> Option<Session> {
    let mut session: Session = secure::peek_json(&history_dir().join(format!("{id}.json")))?;
    session.session_id = id.to_string();
    Some(session)
}

/// Un título que ya tiene otra sesión lleva un número: "Presupuesto (2)". La más antigua queda sin él.
fn tell_titles_apart(sessions: &mut [Session]) {
    let mut taken = HashSet::new();
    for session in sessions.iter_mut().rev() {
        if let Some(summary) = &mut session.summary {
            tell_apart(&mut summary.title, &mut taken);
        }
    }
}

/// Pone a `title` el primer número libre si ya está en `taken`, que va en minúsculas, y lo añade.
fn tell_apart(title: &mut String, taken: &mut HashSet<String>) {
    if title.is_empty() {
        return;
    }
    let plain = title.clone();
    let mut n = 2;
    while !taken.insert(title.to_lowercase()) {
        *title = format!("{plain} ({n})");
        n += 1;
    }
}

/// Pone el resumen a la sesión `i` de la lista. Los títulos que ya se ven no cambian: el nuevo se distingue.
pub fn set_summary(sessions: &mut [Session], i: usize, mut summary: Summary) {
    let others = sessions.iter().enumerate().filter(|(k, _)| *k != i);
    let titles = others.filter_map(|(_, s)| s.title());
    let mut taken = titles.map(str::to_lowercase).collect();
    tell_apart(&mut summary.title, &mut taken);
    sessions[i].summary = Some(summary);
}

fn load_sessions_from(dir: &Path) -> Vec<Session> {
    let mut out: Vec<Session> = fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "json"))
                .filter_map(|p| {
                    // El id es el nombre del archivo: es el que se usa para borrarlo y volver a guardarlo.
                    let mut session = secure::peek_json(&p).or_else(|| set_aside_if_damaged(&p))?;
                    session.session_id = p.file_stem()?.to_string_lossy().into_owned();
                    Some(session)
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|s| std::cmp::Reverse(s.created_at));
    tell_titles_apart(&mut out);
    out
}

/// Apartar un archivo dañado lo escribe de nuevo: con el candado, no reaparece uno recién borrado.
fn set_aside_if_damaged(path: &Path) -> Option<Session> {
    let _history = store::history_lock();
    secure::load_json(path)
}

/// Borra una sesión del historial, y lo que dejara un guardado a medias; `false` si sigue en el disco.
pub fn delete_session(id: &str) -> bool {
    let _history = store::history_lock();
    let path = history_dir().join(format!("{id}.json"));
    store::remove_retrying(&secure::temporary(&path)) && store::remove_retrying(&path)
}

/// Cifra en segundo plano lo que una versión anterior guardó en claro. El historial puede ser
/// enorme (con antivirus, minutos): no retiene la primera ventana.
pub fn seal_old_files() {
    let dir = history_dir();
    std::thread::spawn(move || seal_history(&dir));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_deleted_session_leaves_nothing_behind() {
        let _data = crate::testing::app_data();
        let session = Session::new("interview", "");
        save_session(&session);
        // Un guardado que se quedó a medias.
        let half = history_dir().join(format!("{}.tmp", session.session_id));
        fs::write(&half, "x").unwrap();
        assert!(delete_session(&session.session_id));
        assert_eq!(fs::read_dir(history_dir()).unwrap().count(), 0);
    }
    use crate::testing::TempDir;

    #[test]
    fn a_session_is_named_after_its_file_not_after_what_it_says() {
        let dir = TempDir::new();
        let saved = Session {
            session_id: r"..\..\fuera".into(),
            created_at: 1,
            ..Default::default()
        };
        for name in ["111.json", "111 - copia.json"] {
            assert!(secure::save_json(&dir.join(name), &saved, false));
        }
        let mut ids: Vec<String> = load_sessions_from(&dir)
            .into_iter()
            .map(|s| s.session_id)
            .collect();
        ids.sort();
        assert_eq!(ids, ["111", "111 - copia"]);
    }

    #[test]
    fn a_session_without_a_field_still_shows() {
        let dir = TempDir::new();
        let old = r#"{"sessionId":"1","conversationHistory":[{"timestamp":1,"transcription":"a"}],
            "screenAnalysisHistory":[{"timestamp":2,"prompt":"p","response":"r"}]}"#;
        fs::write(dir.join("1.json"), old).unwrap();
        let sessions = load_sessions_from(&dir);
        assert_eq!(sessions.len(), 1);
        assert!(sessions[0].summary.is_none() && sessions[0].language.is_empty());
        let turn = &sessions[0].conversation_history[0];
        assert!(!turn.asked_only && turn.user_said.is_empty());
    }

    #[test]
    fn what_nobody_answered_goes_in_its_moment() {
        let turn = |timestamp, heard: &str, answer: &str| Turn {
            timestamp,
            transcription: heard.into(),
            ai_response: answer.into(),
            ..Default::default()
        };
        let session = Session {
            conversation_history: vec![turn(20, "dos", "2"), turn(40, "cuatro", "4")],
            ..Default::default()
        };
        let whole = session.with_unanswered([(10, "uno"), (30, "tres")].into_iter());
        let heard = whole.conversation_history.iter();
        let heard: Vec<_> = heard.map(|t| t.transcription.as_str()).collect();
        assert_eq!(heard, ["uno", "dos", "tres", "cuatro"]);
        assert_eq!(whole.conversation_history[2].ai_response, "");
    }

    fn titled(title: &str) -> Session {
        Session {
            summary: Some(Summary {
                title: title.into(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn a_repeated_title_is_told_apart_from_the_oldest_on() {
        // De la más reciente a la más antigua, como en la lista.
        let mut sessions = ["Plan", "plan", "Plan (2)", "Otra", "", "", "Plan"].map(titled);
        tell_titles_apart(&mut sessions);
        let titles = sessions.each_ref().map(|s| s.title().unwrap_or("-"));
        assert_eq!(
            titles,
            ["Plan (4)", "plan (3)", "Plan (2)", "Otra", "-", "-", "Plan"]
        );
        // Volver a mirarlos no los cambia.
        let before = sessions.clone().map(|s| s.summary);
        tell_titles_apart(&mut sessions);
        assert!(sessions.map(|s| s.summary) == before);
    }

    #[test]
    fn a_new_summary_does_not_rename_the_other_sessions() {
        let mut sessions = ["Plan (2)", "Plan", ""].map(titled);
        let new = |title| titled(title).summary.unwrap();
        set_summary(&mut sessions, 2, new("plan"));
        set_summary(&mut sessions, 1, new("Plan")); // su propio título sigue libre
        let titles = sessions.each_ref().map(|s| s.title().unwrap_or("-"));
        assert_eq!(titles, ["Plan (2)", "Plan", "plan (3)"]);
    }

    #[test]
    fn the_summary_is_kept_encrypted_with_its_session() {
        let _data = crate::testing::app_data();
        let mut session = titled("Presupuesto secreto");
        session.session_id = "7".into();
        save_session(&session);
        let file = fs::read(history_dir().join("7.json")).unwrap();
        assert!(file.starts_with(b"DPAPI1"));
        assert_eq!(load_session("7").unwrap().summary, session.summary);
        assert!(load_session("8").is_none());
    }

    #[test]
    fn what_the_person_says_goes_in_its_own_turn() {
        let mut s = Session::new("sales", "");
        s.add_turn("¿Cuánto cuesta?", "Diez.");
        let asked = s.last_updated;
        // La app leyó la respuesta tarde: lo dicho después sigue yendo después.
        s.add_user_words(asked - 5, " Cuesta diez. ");
        s.add_user_words(asked - 4, "Al mes.");
        s.add_user_words(asked - 4, "Al mes."); // ya anotado
        s.add_turn("¿Y al año?", "Cien.");
        let whole = s.with_unanswered([(asked - 6, "Hola.")].into_iter());
        assert_eq!(
            said(&whole),
            [
                ("", "Hola."),
                ("", "¿Cuánto cuesta?"),
                ("Cuesta diez. Al mes.", ""),
                ("", "¿Y al año?")
            ]
        );
        // Un turno normal se guarda como siempre: lo leen también las versiones anteriores.
        let json = serde_json::to_string(&s.conversation_history[0]).unwrap();
        assert!(!json.contains("user_said"), "{json}");
    }

    #[test]
    fn a_practice_keeps_who_said_what_in_order_and_is_marked_as_one() {
        let _data = crate::testing::app_data();
        let mut s = Session::new("interview", "");
        s.practice = Some("Laura".into());
        s.add_exchange("", "Hola. ¿Por qué este puesto?");
        s.add_exchange("Por el equipo.", "¿Qué equipo?");
        s.add_exchange("El de", " ");
        save_session(&s.with_unanswered(std::iter::empty()));
        let back = load_session(&s.session_id).unwrap();
        assert_eq!(back.practice.as_deref(), Some("Laura"));
        assert_eq!(
            said(&back),
            [
                ("", "Hola. ¿Por qué este puesto?"),
                ("Por el equipo.", ""),
                ("", "¿Qué equipo?"),
                ("El de", "")
            ]
        );
        // Una sesión real se guarda como siempre, y una antigua no es una práctica.
        let real = serde_json::to_string(&Session::new("interview", "")).unwrap();
        assert!(!real.contains("practice"), "{real}");
        let old: Session = serde_json::from_str(r#"{"sessionId":"1"}"#).unwrap();
        assert!(old.practice.is_none());
    }

    fn said(s: &Session) -> Vec<(&str, &str)> {
        let turns = s.conversation_history.iter();
        turns
            .map(|t| (t.user_said.as_str(), t.transcription.as_str()))
            .collect()
    }

    #[test]
    fn what_the_person_says_is_joined_only_if_nobody_spoke_in_between() {
        let mut s = Session::default();
        for (at, text) in [(10, "Uno."), (20, "Dos."), (40, "Tres.")] {
            s.add_user_words(at, text);
        }
        let whole = s.with_unanswered([(30, "Ajá.")].into_iter());
        assert_eq!(
            said(&whole),
            [("Uno. Dos.", ""), ("", "Ajá."), ("Tres.", "")]
        );
        // Lo que se anota no cambia: al guardar otra vez, sale lo mismo.
        assert_eq!(s.conversation_history.len(), 3);
    }

    #[test]
    fn a_session_erased_while_old_files_are_sealed_stays_erased() {
        let dir = TempDir::new();
        let file = dir.join("1.json");
        fs::write(&file, r#"{"sessionId":"1"}"#).unwrap();
        let lock = store::history_lock();
        let sealing = {
            let dir = dir.to_path_buf();
            std::thread::spawn(move || seal_history(&dir))
        };
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(
            fs::read(&file).unwrap().starts_with(b"{"),
            "no esperó su turno"
        );
        fs::remove_file(&file).unwrap();
        drop(lock);
        sealing.join().unwrap();
        assert!(!file.exists());
    }
}
