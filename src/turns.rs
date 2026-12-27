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
        /// Lo que pidió la persona (vacío si no pidió nada) y lo que dijo la otra: `question` los junta.
        request: String,
        said: String,
    },
}

/// Algo que pidió la persona: su número y su nombre (botón o mensaje).
struct Asked {
    id: u64,
    label: String,
    /// No lo pidió la persona: es lo que se oyó, preguntado por escrito.
    spoken: bool,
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
    /// El modelo contesta a lo que dijo la persona por el micrófono, que no era para él: no se muestra.
    unasked: bool,
    /// El modelo calló y falta el `turnComplete` de ese turno mudo.
    mute: bool,
}

/// ¿Se muestra la respuesta? Siempre si la pidió el usuario; si no, solo en modo automático y cuando
/// se oyó algo real (evita responder a ruido o a silencios).
pub(crate) fn should_show(asked: bool, realtime: bool, heard: &str) -> bool {
    asked || (realtime && heard.chars().filter(|c| c.is_alphanumeric()).count() >= 4)
}

/// Lo pedido y lo oído en una línea.
fn both(label: &str, said: &str) -> String {
    let join = if label.is_empty() || said.is_empty() {
        ""
    } else {
        " — "
    };
    format!("{label}{join}{said}")
}

impl Turns {
    /// Todo lo oído que aún no pertenece a un turno cerrado.
    pub fn pending_speech(&self) -> String {
        format!("{}{}", self.heard, self.next_heard)
            .trim()
            .to_string()
    }

    /// Lo oído mientras se escribe la respuesta: el final de `pending_speech` que es la pregunta siguiente.
    pub fn next_speech(&self) -> &str {
        self.next_heard.trim()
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

    /// Tampoco hay habla sin responder.
    pub fn between_turns(&self) -> bool {
        self.idle() && self.pending_speech().is_empty()
    }

    /// Se le contó lo que dijo la persona cerrando el turno: lo que conteste no lo pidió nadie.
    pub fn told_own_words(&mut self) {
        self.unasked = true;
    }

    /// ¿Se le puede contar algo sin cortar ni confundir ningún turno?
    pub fn free(&self) -> bool {
        self.between_turns() && !self.unasked && !self.mute
    }

    pub fn request(&mut self, id: u64, label: String) {
        self.ask(id, label, false);
    }

    /// Lo que dijo la otra persona, preguntado por escrito.
    pub fn request_spoken(&mut self, id: u64, said: String) {
        self.ask(id, said, true);
    }

    fn ask(&mut self, id: u64, label: String, spoken: bool) {
        let asked = Some(Asked { id, label, spoken });
        if self.answer.is_empty() {
            self.asked_over_speech = !self.heard.trim().is_empty();
            self.asked = asked;
        } else {
            self.next_asked = asked;
        }
    }

    /// ¿Lo que se está escribiendo responde a esta petición (y no hay otra más nueva esperando)?
    pub fn answering(&self, id: u64) -> bool {
        !self.unasked
            && self.next_asked.is_none()
            && self.asked.as_ref().is_some_and(|a| a.id == id)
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
        if self.unasked {
            return Vec::new(); // lo que se oiga o se pida mientras tanto espera su propia respuesta
        }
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
        let (label, spoken) = match &self.asked {
            Some(asked) => (asked.label.trim(), asked.spoken),
            None => ("", false),
        };
        let noise = self.asked.is_some() && !should_show(false, true, heard);
        let heard = if noise { "" } else { heard };
        let question = both(label, heard);
        let (request, said) = if spoken {
            (String::new(), question.clone())
        } else {
            (label.to_string(), heard.to_string())
        };
        if self.shown && !question.is_empty() && !self.answer.trim().is_empty() {
            out.push(Out::Done {
                id: self.id,
                question,
                answer: self.answer.trim().to_string(),
                request,
                said,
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
            self.mute = true;
            return Vec::new();
        }
        self.closing = true;
        self.finish()
    }

    /// El servidor cortó la respuesta porque entró otra pregunta: se guarda lo respondido hasta aquí.
    pub fn interrupted(&mut self) -> Vec<Out> {
        self.mute = false;
        // Con otro turno aún por cerrar, el cortado es ese y no la respuesta a lo que dijo la persona.
        self.unasked &= self.closing;
        // El `turnComplete` que sigue es el del turno cortado: aunque aún no hubiera texto, no debe
        // borrar lo oído ni lo pedido.
        self.closing = true;
        if self.answer.is_empty() {
            return Vec::new();
        }
        self.finish()
    }

    pub fn turn_complete(&mut self) -> Vec<Out> {
        self.mute = false;
        if std::mem::take(&mut self.closing) || std::mem::take(&mut self.unasked) {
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

    /// La persona dijo algo por el micrófono, el modelo lo contesta y a mitad llega otra cosa.
    #[test]
    fn an_answer_to_what_the_person_said_is_never_taken_for_another() {
        type Meanwhile = fn(&mut Turns);
        let speech: Meanwhile = |t| drop(t.input("¿cuánto cuesta el plan?"));
        let button: Meanwhile = |t| t.request(1, "Resumir".into());
        for (meanwhile, question) in [(speech, "¿cuánto cuesta el plan?"), (button, "Resumir")] {
            for cut in [false, true] {
                for started in [false, true] {
                    let mut t = Turns::default();
                    t.told_own_words();
                    if started {
                        assert!(t.output("París", true).is_empty());
                    }
                    meanwhile(&mut t);
                    assert!(!t.answering(1));
                    assert!(t.output(" es la capital.", true).is_empty());
                    if cut {
                        assert!(t.interrupted().is_empty());
                    } else {
                        assert!(t.generation_complete().is_empty());
                    }
                    assert!(t.turn_complete().is_empty());
                    assert!(matches!(
                        &t.output("Diez.", true)[..],
                        [Out::Show { text, .. }] if text == "Diez."
                    ));
                    assert_eq!(done(&t.generation_complete()), Some((question, "Diez.")));
                }
            }
        }
    }

    #[test]
    fn the_end_of_the_previous_turn_is_not_the_end_of_the_answer_nobody_asked_for() {
        for cut in [false, true] {
            let mut t = Turns::default();
            t.input("¿Qué tal?");
            t.output("Bien.", true);
            t.generation_complete(); // su audio sigue sonando
            t.told_own_words();
            if cut {
                t.interrupted();
            }
            t.turn_complete(); // el del turno anterior
            assert!(!t.free());
            assert!(t.output("París.", true).is_empty());
            t.generation_complete();
            t.turn_complete();
            assert!(t.free());
        }
        // Tampoco se le cuenta nada entre los dos avisos de un turno mudo: el segundo parecería el suyo.
        let mut t = Turns::default();
        t.generation_complete();
        assert!(!t.free());
        t.turn_complete();
        assert!(t.free());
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
    fn a_finished_turn_tells_what_was_said_from_what_was_requested() {
        // Lo oído, el botón, y si el botón es en realidad lo oído preguntado por escrito.
        for (heard, asked, question, request, said) in [
            ("es muy caro", None, "es muy caro", "", "es muy caro"),
            ("", Some(("Resumir", false)), "Resumir", "Resumir", ""),
            (
                "es muy caro",
                Some(("Resumir", false)),
                "Resumir — es muy caro",
                "Resumir",
                "es muy caro",
            ),
            ("", Some(("es caro", true)), "es caro", "", "es caro"),
            (
                "y lento",
                Some(("es caro", true)),
                "es caro — y lento",
                "",
                "es caro — y lento",
            ),
        ] {
            let mut t = Turns::default();
            t.input(heard);
            match asked {
                Some((label, true)) => t.request_spoken(1, label.into()),
                Some((label, false)) => t.request(1, label.into()),
                None => {}
            }
            t.output("Vale.", true);
            let out = t.generation_complete();
            let [Out::Done {
                question: q,
                request: r,
                said: s,
                ..
            }] = &out[..]
            else {
                panic!("{out:?}")
            };
            assert_eq!((&q[..], &r[..], &s[..]), (question, request, said));
        }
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
