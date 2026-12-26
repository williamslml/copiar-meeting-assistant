//! Las respuestas de la sesión y cuál se está leyendo.

pub struct Answer {
    id: u64,
    pub question: String,
    pub text: String,
}

#[derive(Default)]
pub struct Answers {
    list: Vec<Answer>,
    shown: usize,
}

impl Answers {
    /// Actualiza la respuesta con ese identificador o agrega una nueva.
    pub fn put(&mut self, id: u64, question: &str, text: String) {
        match self.list.iter_mut().find(|a| a.id == id) {
            Some(answer) => answer.text = text,
            None => self.add(id, question, text),
        }
    }

    /// Quien estaba en la última pasa a la nueva; quien releía otra se queda en ella.
    fn add(&mut self, id: u64, question: &str, text: String) {
        let on_latest = !self.has_next();
        self.list.push(Answer {
            id,
            question: question.to_string(),
            text,
        });
        if on_latest {
            self.shown = self.list.len() - 1;
        }
    }

    pub fn get(&self, id: u64) -> Option<&Answer> {
        self.list.iter().find(|a| a.id == id)
    }

    pub fn current(&self) -> Option<&Answer> {
        self.list.get(self.shown)
    }

    /// Posición de la que se lee, desde 0.
    pub fn position(&self) -> usize {
        self.shown
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn has_previous(&self) -> bool {
        self.shown > 0
    }

    pub fn has_next(&self) -> bool {
        self.shown + 1 < self.list.len()
    }

    pub fn previous(&mut self) {
        self.shown = self.shown.saturating_sub(1);
    }

    pub fn next(&mut self) {
        if self.has_next() {
            self.shown += 1;
        }
    }

    pub(super) fn last(&mut self) {
        self.shown = self.list.len().saturating_sub(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_answer_does_not_interrupt_who_is_rereading() {
        let mut answers = Answers::default();
        answers.put(1, "a", "uno".into());
        answers.put(2, "b", "dos".into());
        assert_eq!(answers.current().unwrap().text, "dos");
        answers.previous();
        answers.put(3, "c", "tres".into());
        assert_eq!(answers.current().unwrap().text, "uno");
        answers.next();
        answers.next();
        answers.next();
        assert_eq!(answers.position(), 2);
    }

    #[test]
    fn the_same_answer_grows_in_its_place() {
        let mut answers = Answers::default();
        answers.put(1, "a", "Ho".into());
        answers.put(1, "otra", "Hola".into());
        assert_eq!(answers.len(), 1);
        let answer = answers.get(1).unwrap();
        assert_eq!(
            (answer.question.as_str(), answer.text.as_str()),
            ("a", "Hola")
        );
    }
}
