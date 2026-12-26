//! Contabilidad de turnos de una sesión en vivo: qué se oyó, qué se pidió, qué se está respondiendo
//! y cuándo termina cada cosa. No hace red, así que cada caso difícil se puede probar.
//!
//! El orden de Gemini es: texto oído → texto de la respuesta → `generationComplete` (texto terminado)
//! → `turnComplete` (termina su audio, que puede tardar muchos segundos). En ese hueco puede llegar
//! otra pregunta, hablada o de un botón, y no debe perderse ni mezclarse con la anterior.
use crate::events;

#[derive(Debug, PartialEq)]
pub enum Out {
    /// Lo que se va oyendo.
    Heard(String),
    /// Texto de una respuesta; el mismo `id` actualiza la misma tarjeta.
    Show {
        id: u64,
        /// La petición a la que contesta, si la hubo.
        request: Option<u64>,
        text: String,
    },
    /// Turno terminado: se guarda en el historial.
    Done {
        id: u64,
        question: String,
        answer: String,
    },
}

/// Algo que pidió la persona: su número y su nombre (botón o mensaje).
struct Asked {
    id: u64,
    label: String,
}

#[derive(Default)]
pub struct Turns {
    /// Lo oído para la pregunta que se va a responder (o se está respondiendo).
    heard: String,
    /// Lo oído mientras ya se escribía la respuesta: es la pregunta siguiente.
    next_heard: String,
    answer: String,
    id: u64,
    shown: bool,
    /// La petición que se está atendiendo.
    asked: Option<Asked>,
    /// Petición hecha mientras aún se escribía otra respuesta.
    next_asked: Option<Asked>,
    /// Falta el `turnComplete` de un turno cuyo texto ya se cerró: no debe borrar nada nuevo.
    closing: bool,
    /// La petición se hizo con una frase aún sin responder: el primer turno mudo es el de esa frase.
    asked_over_speech: bool,
    /// La respuesta empezó sin haber llegado todavía lo oído (Google no garantiza el orden).
    blind: bool,
    realtime: bool,
}

/// ¿Se muestra la respuesta? Siempre si la pidió el usuario; si no, solo en modo automático y cuando
/// se oyó algo real (evita responder a ruido o a silencios).
pub(crate) fn should_show(asked: bool, realtime: bool, heard: &str) -> bool {
    asked || (realtime && heard.chars().filter(|c| c.is_alphanumeric()).count() >= 4)
}

impl Turns {
    /// Todo lo oído que aún no pertenece a un turno cerrado.
    pub fn pending_speech(&self) -> String {
        format!("{}{}", self.heard, self.next_heard)
            .trim()
            .to_string()
    }

    /// Retira lo oído que aún no tiene respuesta: se va a preguntar por escrito.
    pub fn take_speech(&mut self) -> String {
        let said = self.pending_speech();
        self.heard.clear();
        self.next_heard.clear();
        said
    }

    /// ¿No hay nada a medias? (momento seguro para cambiar de conexión)
    pub fn idle(&self) -> bool {
        self.answer.is_empty() && self.asked.is_none()
    }

    pub fn request(&mut self, id: u64, label: String) {
        let asked = Some(Asked { id, label });
        if self.answer.is_empty() {
            self.asked_over_speech = !self.heard.trim().is_empty();
            self.asked = asked;
        } else {
            self.next_asked = asked;
        }
    }

    /// ¿Lo que se está escribiendo responde a esta petición (y no hay otra más nueva esperando)?
    pub fn answering(&self, id: u64) -> bool {
        self.next_asked.is_none() && self.asked.as_ref().is_some_and(|a| a.id == id)
    }

    pub fn input(&mut self, text: &str) -> Vec<Out> {
        if text.trim().is_empty() {
            return Vec::new();
        }
        if self.answer.is_empty() {
            self.heard.push_str(text);
            vec![Out::Heard(self.heard.trim().to_string())]
        } else if self.blind && !self.shown && self.asked.is_none() {
            // Lo oído llegó después del comienzo de su propia respuesta.
            self.heard.push_str(text);
            let mut out = vec![Out::Heard(self.heard.trim().to_string())];
            if should_show(false, self.realtime, &self.heard) {
                self.shown = true;
                out.push(self.show());
            }
            out
        } else {
            self.next_heard.push_str(text);
            vec![Out::Heard(self.next_heard.trim().to_string())]
        }
    }

    pub fn output(&mut self, text: &str, realtime: bool) -> Vec<Out> {
        if self.answer.is_empty() {
            self.id = events::next_id();
            self.blind = self.heard.trim().is_empty();
        }
        self.realtime = realtime;
        self.answer.push_str(text);
        // Una tarjeta ya visible se completa aunque se apague Auto a mitad.
        if !self.shown && !should_show(self.asked.is_some(), realtime, &self.heard) {
            return Vec::new();
        }
        self.shown = true;
        vec![self.show()]
    }

    fn show(&self) -> Out {
        Out::Show {
            id: self.id,
            request: self.asked.as_ref().map(|a| a.id),
            text: self.answer.clone(),
        }
    }

    fn finish(&mut self) -> Vec<Out> {
        let mut out = Vec::new();
        // En el historial queda lo pedido; lo oído se añade solo si es habla y no un ruido suelto.
        let heard = self.heard.trim();
        let question = match &self.asked {
            Some(asked) if should_show(false, true, heard) => format!("{} — {heard}", asked.label),
            Some(asked) => asked.label.clone(),
            None => heard.to_string(),
        };
        if self.shown && !question.trim().is_empty() && !self.answer.trim().is_empty() {
            out.push(Out::Done {
                id: self.id,
                question: question.trim().to_string(),
                answer: self.answer.trim().to_string(),
            });
        }
        self.answer.clear();
        self.shown = false;
        self.heard = std::mem::take(&mut self.next_heard);
        self.asked = self.next_asked.take();
        self.asked_over_speech = self.asked.is_some() && !self.heard.trim().is_empty();
        out
    }

    pub fn generation_complete(&mut self) -> Vec<Out> {
        // Un turno mudo no tiene texto que cerrar: lo resuelve `turn_complete`.
        if self.answer.is_empty() {
            return Vec::new();
        }
        self.closing = true;
        self.finish()
    }

    /// El servidor cortó la respuesta porque entró otra pregunta: se guarda lo respondido hasta aquí.
    pub fn interrupted(&mut self) -> Vec<Out> {
        // El `turnComplete` que sigue es el del turno cortado: aunque aún no hubiera texto, no debe
        // borrar lo oído ni lo pedido.
        self.closing = true;
        if self.answer.is_empty() {
            return Vec::new();
        }
        self.finish()
    }

    pub fn turn_complete(&mut self) -> Vec<Out> {
        if std::mem::take(&mut self.closing) {
            return Vec::new();
        }
        if !self.answer.is_empty() {
            return self.finish();
        }
        // Turno en el que el modelo decidió callar: ni la frase ni la petición quedan pendientes.
        self.heard.clear();
        if !std::mem::take(&mut self.asked_over_speech) {
            self.asked = None;
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn done(out: &[Out]) -> Option<(&str, &str)> {
        out.iter().find_map(|o| match o {
            Out::Done {
                question, answer, ..
            } => Some((question.as_str(), answer.as_str())),
            _ => None,
        })
    }

    #[test]
    fn a_normal_spoken_turn() {
        let mut t = Turns::default();
        t.input("¿Qué es una variable?");
        assert!(matches!(
            t.output("Un nombre ", true)[..],
            [Out::Show { .. }]
        ));
        t.output("para un dato.", true);
        assert_eq!(
            done(&t.generation_complete()),
            Some(("¿Qué es una variable?", "Un nombre para un dato."))
        );
        assert!(t.turn_complete().is_empty());
        assert!(t.idle());
    }

    #[test]
    fn speech_taken_to_be_asked_in_writing_is_not_answered_twice() {
        let mut t = Turns::default();
        t.input("cuál es tu experiencia ");
        t.input("con Python");
        let said = t.take_speech();
        assert_eq!(said, "cuál es tu experiencia con Python");
        t.request(1, said);
        t.output("Mucha.", true);
        assert_eq!(
            done(&t.generation_complete()),
            Some(("cuál es tu experiencia con Python", "Mucha."))
        );
    }

    #[test]
    fn a_second_request_the_model_ignores_is_not_left_waiting() {
        let mut t = Turns::default();
        t.input("¿Qué es una variable?");
        t.request(1, "Resumir".into());
        t.output("Un nombre.", false);
        t.request(2, "Pantalla".into());
        t.generation_complete();
        t.turn_complete();
        assert!(!t.idle(), "falta la segunda");
        t.turn_complete(); // el modelo calla
        assert!(t.idle());
    }

    #[test]
    fn a_question_asked_while_the_model_audio_still_plays_is_kept() {
        let mut t = Turns::default();
        t.input("primera pregunta");
        t.output("primera respuesta", true);
        t.generation_complete();
        t.input("¿y la segunda?");
        t.turn_complete(); // el del primer turno
        assert!(matches!(
            t.output("segunda respuesta", true)[..],
            [Out::Show { .. }]
        ));
        assert_eq!(
            done(&t.generation_complete()),
            Some(("¿y la segunda?", "segunda respuesta"))
        );
    }

    #[test]
    fn a_button_pressed_right_after_an_answer_is_shown_even_in_manual_mode() {
        let mut t = Turns::default();
        t.request(1, "Resumir".into());
        t.output("uno", false);
        t.generation_complete();
        t.request(1, "Explicar".into());
        t.turn_complete(); // cierre del turno anterior: no debe borrar la petición nueva
        assert!(matches!(t.output("dos", false)[..], [Out::Show { .. }]));
        assert_eq!(done(&t.generation_complete()), Some(("Explicar", "dos")));
    }

    #[test]
    fn a_button_pressed_while_still_writing_is_answered_after_the_cut() {
        let mut t = Turns::default();
        t.request(1, "Resumir".into());
        t.output("a medias", false);
        t.request(1, "Explicar".into());
        assert_eq!(done(&t.interrupted()), Some(("Resumir", "a medias")));
        t.turn_complete();
        assert!(matches!(t.output("nueva", false)[..], [Out::Show { .. }]));
    }

    #[test]
    fn speech_that_arrives_before_the_interruption_belongs_to_the_new_question() {
        let mut t = Turns::default();
        t.input("pregunta vieja");
        t.output("respuesta vieja", true);
        t.input("pregunta nueva");
        assert_eq!(
            done(&t.interrupted()),
            Some(("pregunta vieja", "respuesta vieja"))
        );
        t.turn_complete();
        t.output("respuesta nueva", true);
        assert_eq!(
            done(&t.generation_complete()),
            Some(("pregunta nueva", "respuesta nueva"))
        );
    }

    #[test]
    fn noise_is_not_answered_and_silent_turns_are_forgotten() {
        let mut t = Turns::default();
        t.input("eh");
        assert!(t.output("¿Sí?", true).is_empty());
        assert!(t.generation_complete().is_empty());
        t.turn_complete();
        t.input("hola, un momento");
        t.turn_complete(); // el modelo calla
        assert_eq!(t.pending_speech(), "");
    }

    #[test]
    fn a_request_the_model_ignores_does_not_stay_pending() {
        let mut t = Turns::default();
        t.request(1, "Resumir".into());
        t.turn_complete();
        assert!(t.idle());
        t.input("charla de fondo");
        assert!(
            t.output("respuesta", false).is_empty(),
            "en manual no debe aparecer"
        );
        // pero si había una frase en curso, el primer turno mudo es el de la frase
        let mut t = Turns::default();
        t.input("un momento");
        t.request(1, "Resumir".into());
        t.turn_complete();
        assert!(matches!(t.output("x", false)[..], [Out::Show { .. }]));
    }

    #[test]
    fn speech_transcribed_after_the_answer_started_still_shows_it() {
        let mut t = Turns::default();
        assert!(t.output("Es un ", true).is_empty());
        assert!(t
            .input("¿Qué es un puntero?")
            .iter()
            .any(|o| matches!(o, Out::Show { .. })));
        t.output("dato.", true);
        assert_eq!(
            done(&t.generation_complete()),
            Some(("¿Qué es un puntero?", "Es un dato."))
        );
    }

    #[test]
    fn turning_auto_off_does_not_cut_the_answer_being_written() {
        let mut t = Turns::default();
        t.input("pregunta larga");
        t.output("primera parte, ", true);
        assert!(matches!(
            &t.output("y el resto", false)[..],
            [Out::Show { text, .. }] if text == "primera parte, y el resto"
        ));
    }

    #[test]
    fn a_cut_before_the_first_word_keeps_what_was_heard_and_asked() {
        // Seguía hablando cuando el modelo ya había empezado, aún sin texto.
        let mut t = Turns::default();
        t.input("¿Qué es un puntero?");
        t.interrupted();
        t.turn_complete();
        assert!(matches!(t.output("Es…", true)[..], [Out::Show { .. }]));
        // Dos botones seguidos, antes de la primera palabra del primero.
        let mut t = Turns::default();
        t.request(1, "Resumir".into());
        t.request(1, "Explicar".into());
        t.interrupted();
        t.turn_complete();
        assert!(matches!(t.output("x", false)[..], [Out::Show { .. }]));
    }

    #[test]
    fn a_silent_turn_that_reports_generation_complete_keeps_the_pending_request() {
        let mut t = Turns::default();
        t.input("un momento");
        t.request(1, "Resumir".into());
        t.generation_complete(); // el modelo calla ante la frase
        t.turn_complete();
        assert!(matches!(t.output("x", false)[..], [Out::Show { .. }]));
    }

    #[test]
    fn history_keeps_what_was_asked_and_adds_what_was_heard_only_if_it_is_speech() {
        let mut t = Turns::default();
        t.input("eh"); // ruido transcrito que ningún turno cerró
        t.request(1, "¿Cuánto es 2+2?".into());
        t.output("4", false);
        assert_eq!(
            done(&t.generation_complete()),
            Some(("¿Cuánto es 2+2?", "4"))
        );
        t.turn_complete();
        t.input("la capital de Perú");
        t.request(1, "Resumir".into());
        t.output("Lima", false);
        assert_eq!(
            done(&t.generation_complete()),
            Some(("Resumir — la capital de Perú", "Lima"))
        );
    }

    #[test]
    fn each_answer_keeps_its_own_card() {
        let mut t = Turns::default();
        t.request(1, "a".into());
        let first = t.output("x", false);
        t.generation_complete();
        t.turn_complete();
        t.request(1, "b".into());
        let second = t.output("y", false);
        let id = |o: &[Out]| match o[0] {
            Out::Show { id, .. } => id,
            _ => 0,
        };
        assert_ne!(id(&first), id(&second));
    }

    #[test]
    fn automatic_answers_need_real_speech_and_manual_mode_blocks_them() {
        // modo automático: solo si se oyó algo real
        assert!(should_show(false, true, "¿Cuál es tu experiencia?"));
        assert!(!should_show(false, true, ""));
        assert!(!should_show(false, true, " . , "));
        assert!(!should_show(false, true, "ok"));
        // modo manual: solo lo pedido con botones o mensajes
        assert!(!should_show(false, false, "¿Cuál es tu experiencia?"));
        assert!(should_show(true, false, ""));
        assert!(should_show(true, true, ""));
    }
}
