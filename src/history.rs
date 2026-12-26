//! Historial de sesiones: un archivo cifrado por sesión.
use crate::{clock::now_ms, secure, store};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Turn {
    pub timestamp: u64,
    pub transcription: String,
    pub ai_response: String,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct ScreenAnalysis {
    pub timestamp: u64,
    pub prompt: String,
    pub response: String,
    pub model: String,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Session {
    pub session_id: String,
    pub created_at: u64,
    pub last_updated: u64,
    pub profile: Option<String>,
    pub custom_prompt: Option<String>,
    pub conversation_history: Vec<Turn>,
    pub screen_analysis_history: Vec<ScreenAnalysis>,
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
        self.last_updated = now_ms();
        self.conversation_history.push(Turn {
            timestamp: self.last_updated,
            transcription: heard.trim().into(),
            ai_response: answer.trim().into(),
        });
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
        assert_eq!(load_sessions_from(&dir).len(), 1);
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
