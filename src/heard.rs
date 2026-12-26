//! Memoria de lo que se ha oído en la reunión, compartida entre la sesión y el resto de la app.
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Memoria de lo que se ha oído en la reunión (transcripción), compartida entre la sesión y el resto de la app.
#[derive(Default)]
pub struct Heard {
    turns: VecDeque<(Instant, String)>,
    current: String,
}

pub type SharedHeard = Arc<Mutex<Heard>>;

impl Heard {
    /// Texto del turno que se está oyendo ahora (se reemplaza en cada actualización).
    pub fn set_current(&mut self, text: &str) {
        self.current = text.trim().to_string();
    }

    /// Cierra el turno actual y lo guarda en la memoria.
    pub fn finish_turn(&mut self) {
        let text = std::mem::take(&mut self.current);
        if !text.trim().is_empty() {
            self.turns.push_back((Instant::now(), text));
            while self.turns.len() > 60 {
                self.turns.pop_front();
            }
        }
    }

    /// Deshace el cierre del último turno, si era este: lo que se oyó sigue en curso.
    pub fn reopen_turn(&mut self, text: &str) {
        let said = text.trim();
        let Some((_, last)) = self.turns.back_mut() else {
            return;
        };
        // El turno cerrado puede traer delante una pregunta anterior, ya contestada.
        let Some(before) = last.strip_suffix(said).filter(|_| !said.is_empty()) else {
            return;
        };
        let before = before.trim_end().to_string();
        if before.is_empty() {
            self.turns.pop_back();
        } else {
            *last = before;
        }
        self.current = said.to_string();
    }

    /// Lo oído en los últimos `secs` segundos (incluye lo que se está oyendo ahora).
    pub fn recent(&self, secs: u64) -> String {
        let limit = Duration::from_secs(secs);
        let mut parts: Vec<&str> = self
            .turns
            .iter()
            .filter(|(t, _)| t.elapsed() <= limit)
            .map(|(_, s)| s.as_str())
            .collect();
        if !self.current.is_empty() {
            parts.push(&self.current);
        }
        parts.join(" ")
    }

    /// Transcripción reciente para incluir en un prompt (lo más nuevo al final, máximo `max_chars`).
    pub fn transcript(&self, max_chars: usize) -> String {
        let mut lines: Vec<&str> = self.turns.iter().map(|(_, s)| s.as_str()).collect();
        if !self.current.is_empty() {
            lines.push(&self.current);
        }
        let mut out: Vec<&str> = Vec::new();
        let mut used = 0usize;
        for l in lines.iter().rev() {
            let n = l.chars().count() + 1;
            if used + n > max_chars && !out.is_empty() {
                break;
            }
            used += n;
            out.push(l);
        }
        out.reverse();
        out.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reopened_turn_is_not_counted_twice() {
        let mut h = Heard::default();
        h.set_current("cuál es tu experiencia");
        h.finish_turn();
        h.reopen_turn("otra cosa");
        h.reopen_turn("cuál es tu experiencia");
        h.set_current("cuál es tu experiencia con Python");
        h.finish_turn();
        assert_eq!(h.transcript(1000), "cuál es tu experiencia con Python");
        // Cerrado junto con una pregunta anterior: solo se reabre el final.
        h.set_current("primera pregunta y la segunda");
        h.finish_turn();
        h.reopen_turn("y la segunda");
        h.set_current("y la segunda entera");
        h.finish_turn();
        assert!(h
            .transcript(1000)
            .ends_with("primera pregunta\ny la segunda entera"));
        // Cerrado junto con una pregunta anterior: solo se reabre el final.
        h.set_current("primera pregunta y la segunda");
        h.finish_turn();
        h.reopen_turn("y la segunda");
        h.set_current("y la segunda entera");
        h.finish_turn();
        assert!(h
            .transcript(1000)
            .ends_with("primera pregunta\ny la segunda entera"));
    }

    #[test]
    fn keeps_turns_and_the_one_in_progress() {
        let mut h = Heard::default();
        h.set_current("¿Cuál es tu experiencia?");
        h.finish_turn();
        h.set_current("Y cuéntame de tu último proyecto");
        let r = h.recent(60);
        assert!(r.contains("experiencia") && r.contains("último proyecto"));
        // un turno vacío no se guarda
        h.set_current("   ");
        h.finish_turn();
        assert_eq!(h.transcript(1000).lines().count(), 1);
    }

    #[test]
    fn transcript_respects_the_limit_and_keeps_the_newest() {
        let mut h = Heard::default();
        for i in 0..10 {
            h.set_current(&format!("frase número {i}"));
            h.finish_turn();
        }
        let t = h.transcript(40);
        assert!(t.contains("número 9") && !t.contains("número 0"));
        assert!(t.chars().count() <= 60);
    }
}
