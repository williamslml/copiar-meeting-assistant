//! Memoria de lo que se ha oído en la reunión, compartida entre la sesión y el resto de la app.
use crate::clock::now_ms;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Memoria de lo que se ha oído en la reunión (transcripción), compartida entre la sesión y el resto de la app.
/// Se conserva entera: lo que nadie contestó también va al historial.
#[derive(Default)]
pub struct Heard {
    turns: Vec<Said>,
    current: String,
}

/// Un turno ya cerrado.
struct Said {
    since: Instant,
    /// La hora con la que va al historial.
    timestamp: u64,
    text: String,
    /// Ya tiene respuesta: está en el historial con ella.
    answered: bool,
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
            self.turns.push(Said {
                since: Instant::now(),
                timestamp: now_ms(),
                text,
                answered: false,
            });
        }
    }

    /// La sesión termina mientras se contesta a `said`, que puede seguir en curso: se cierra con su
    /// respuesta. Lo que se dijo después sigue en curso.
    pub fn close_answered(&mut self, said: &str) {
        let said = said.trim();
        let after = self.current.strip_prefix(said);
        if let Some(after) = after.filter(|_| !said.is_empty()) {
            let after = after.trim().to_string();
            self.current = said.to_string();
            self.finish_turn();
            self.current = after;
        }
        self.answered(said);
    }

    /// ¿Hay un turno cerrado que dice justo esto?
    pub fn said(&self, text: &str) -> bool {
        self.turns.iter().any(|t| t.text == text.trim())
    }

    /// Se contestó a `said`: los turnos cerrados que lo formaron ya no quedan sin respuesta. Lo que está en
    /// curso no se toca: aunque diga lo mismo, es la frase siguiente.
    pub fn answered(&mut self, said: &str) {
        /// Lo que une dos frases contestadas a la vez.
        const JOIN: &str = " — ";
        let mut rest = said.trim();
        if rest.is_empty() {
            return;
        }
        for turn in self.turns.iter_mut().rev().filter(|t| !t.answered) {
            if rest == turn.text {
                turn.answered = true;
                return;
            }
            let before = rest.strip_suffix(turn.text.as_str());
            if let Some(before) = before.and_then(|b| b.strip_suffix(JOIN)) {
                turn.answered = true;
                rest = before;
            }
        }
    }

    /// Cuántos turnos se han cerrado.
    pub fn closed(&self) -> usize {
        self.turns.len()
    }

    /// Los turnos cerrados que nadie contestó, con su hora. Un signo suelto no es algo que se dijera.
    pub fn unanswered(&self) -> impl Iterator<Item = (u64, &str)> {
        let left = self.turns.iter().filter(|t| !t.answered);
        left.filter(|t| t.text.contains(char::is_alphanumeric))
            .map(|t| (t.timestamp, t.text.as_str()))
    }

    /// Deshace el cierre del último turno, si era este: lo que se oyó sigue en curso.
    pub fn reopen_turn(&mut self, text: &str) {
        let said = text.trim();
        let Some(last) = self.turns.last_mut() else {
            return;
        };
        // El turno cerrado puede traer delante una pregunta anterior, ya contestada.
        let Some(before) = last.text.strip_suffix(said).filter(|_| !said.is_empty()) else {
            return;
        };
        let before = before.trim_end().to_string();
        if before.is_empty() {
            self.turns.pop();
        } else {
            last.text = before;
        }
        self.current = said.to_string();
    }

    /// Lo oído en los últimos `secs` segundos (incluye lo que se está oyendo ahora).
    pub fn recent(&self, secs: u64) -> String {
        let limit = Duration::from_secs(secs);
        let mut parts: Vec<&str> = self
            .turns
            .iter()
            .filter(|t| t.since.elapsed() <= limit)
            .map(|t| t.text.as_str())
            .collect();
        if !self.current.is_empty() {
            parts.push(&self.current);
        }
        parts.join(" ")
    }

    /// Transcripción reciente para incluir en un prompt (lo más nuevo al final, máximo `max_chars`).
    pub fn transcript(&self, max_chars: usize) -> String {
        let mut lines: Vec<&str> = self.turns.iter().map(|t| t.text.as_str()).collect();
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

    fn hear(h: &mut Heard, text: &str) {
        h.set_current(text);
        h.finish_turn();
    }

    fn left(h: &Heard) -> Vec<&str> {
        h.unanswered().map(|(_, text)| text).collect()
    }

    #[test]
    fn a_long_meeting_is_kept_whole() {
        let mut h = Heard::default();
        for i in 0..500 {
            hear(&mut h, &format!("frase {i}"));
        }
        assert_eq!((h.closed(), left(&h).len()), (500, 500));
        assert_eq!(left(&h)[0], "frase 0");
        assert!(h.unanswered().all(|(at, _)| at > 0));
    }

    #[test]
    fn only_what_nobody_answered_is_left() {
        let mut h = Heard::default();
        hear(&mut h, "¿me oyes?");
        hear(&mut h, "sí");
        hear(&mut h, "...");
        hear(&mut h, "¿me oyes?");
        h.answered("¿me oyes?");
        assert_eq!(left(&h), ["¿me oyes?", "sí"], "se contestó la última");
        // «así» termina en «sí», pero no es la misma frase.
        hear(&mut h, "es así");
        h.answered("es así");
        h.answered("");
        assert_eq!(left(&h), ["¿me oyes?", "sí"]);
        // Dos frases contestadas a la vez, con otra suelta en medio.
        for text in ["es caro", "un momento", "y lento"] {
            hear(&mut h, text);
        }
        h.answered("es caro — y lento");
        assert_eq!(left(&h), ["¿me oyes?", "sí", "un momento"]);
    }

    #[test]
    fn what_is_said_after_the_question_being_answered_is_left() {
        let mut h = Heard::default();
        h.set_current("¿cuánto cuesta? Y otra cosa");
        h.close_answered("¿cuánto cuesta?");
        h.finish_turn();
        assert_eq!(left(&h), ["Y otra cosa"]);
        assert_eq!(h.transcript(1000), "¿cuánto cuesta?\nY otra cosa");
    }

    #[test]
    fn a_question_repeated_while_it_is_answered_is_another_turn() {
        for next in ["¿me oyes?", "¿me oyes? Y el plazo"] {
            let mut h = Heard::default();
            hear(&mut h, "¿me oyes?");
            h.set_current(next);
            h.answered("¿me oyes?");
            assert!(left(&h).is_empty(), "la original ya tiene respuesta");
            h.finish_turn();
            assert_eq!((h.closed(), left(&h)), (2, vec![next]));
            h.answered(next);
            assert!(left(&h).is_empty() && h.said(next));
        }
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
