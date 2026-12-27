//! Lo propio de una práctica: la IA habla con voz, la persona puede cortarla y, si nadie habla, la IA lo nota.
use super::super::protocol::spoken;
use super::{next_id, Connection, Instant, Outcome, Request, State};
use crate::audio::Speech;
use crate::events::MICROPHONE_RATE;
use crate::heard::{BACK, SILENCE, UNHEARD};
use crate::turns::{Out, Turns};
use serde_json::Value;

/// Cuántas veces seguidas le pregunta a la persona si sigue ahí antes de esperar callada: cada una gasta cuota.
const MAX_NUDGES: u32 = 3;

/// Medio segundo de silencio del micrófono, en bytes.
const LEAD_IN: usize = MICROPHONE_RATE as usize;

impl Connection<'_> {
    fn speech(&self) -> Option<Speech> {
        let voice = self.state.params.voice.as_ref();
        voice.map(|voice| voice.speech.clone())
    }

    /// La persona empieza a hablar: antes va un momento de silencio, como en una llamada abierta. Pegado al
    /// principio del sonido, Gemini no oía un «sí» suelto (comprobado con 3.1).
    pub(super) async fn lead_in(&mut self) -> Result<(), Outcome> {
        if self.hearing || self.state.params.voice.is_none() {
            return Ok(());
        }
        self.noticed = false;
        let quiet = self.audio(Some(&[0; LEAD_IN]));
        self.send_or_drop(quiet).await
    }

    /// Lo que trae un mensaje para que suene, con sus palabras.
    pub(super) fn speak(&mut self, content: &Value) {
        let Some(speech) = self.speech() else { return };
        let text = |path: &str| content.pointer(path).and_then(Value::as_str);
        let flag = |name: &str| content.get(name).and_then(Value::as_bool) == Some(true);
        // El texto, antes que la voz del mismo mensaje: dice a partir de dónde se lee.
        if let Some(words) = text("/outputTranscription/text") {
            speech.words(words);
            self.quiet_until = None;
        }
        for pcm in spoken(content) {
            speech.voice(&pcm);
            self.quiet_until = None;
        }
        if text("/inputTranscription/text").is_some_and(|t| t.contains(char::is_alphanumeric)) {
            self.nudges = 0;
        }
        if flag("generationComplete") {
            speech.whole();
        }
        if flag("turnComplete") {
            speech.told();
        }
    }

    /// La persona habló encima: la IA calla y su intervención queda en lo que se llegó a oír.
    pub(super) fn spoken_over(&mut self) {
        if let Some(speech) = self.speech() {
            let heard = speech.cut();
            speech.told();
            self.turns.heard_until(&heard);
        }
    }

    /// Le toca a la persona. Se cuenta desde que la IA deja de oírse.
    pub(super) fn wait_for_person(&mut self) {
        if let Some(voice) = &self.state.params.voice {
            self.quiet_until = Some(Instant::now() + voice.speech.remaining() + voice.wait);
            self.unheard = false;
        }
    }

    /// La persona acaba de hablar. Si en un momento no consta qué dijo, se le pide que lo repita: Gemini
    /// no siempre oye un «sí» suelto (comprobado con 3.1). Si avisó de que oía una voz, la respuesta suele venir
    /// de camino aunque tarde, y pedírselo la cortaría: se espera el doble.
    pub(super) fn wait_to_be_heard(&mut self) {
        if let Some(voice) = &self.state.params.voice {
            let wait = voice.wait / 3 * if self.noticed { 2 } else { 1 };
            self.quiet_until = Some(Instant::now() + voice.speech.remaining() + wait);
            self.unheard = true;
        }
    }

    /// Gemini avisa cuando empieza a oír una voz, mucho antes de decir qué entendió.
    pub(super) fn notice_voice(&mut self, message: &Value) {
        let kind = message.pointer("/voiceActivity/type");
        if kind.and_then(Value::as_str) != Some("ACTIVITY_START") {
            return;
        }
        self.noticed = true;
        if self.unheard {
            self.wait_to_be_heard();
        }
    }

    /// ¿Se puede cambiar de conexión sin perder nada? En una práctica, tampoco mientras la persona habla ni
    /// hasta que conste qué dijo: la conexión siguiente no recibe el audio que ya se envió a esta.
    pub(super) fn can_leave(&self) -> bool {
        let speaking = self.hearing || self.reacting.is_some() || self.unheard;
        self.turns.between_turns() && !(speaking && self.state.params.voice.is_some())
    }

    /// Nadie ha hablado en un rato, o lo que dijo la persona se quedó sin respuesta.
    pub(super) async fn nobody_speaks(&mut self) -> Result<(), Outcome> {
        if self.reply_deadline.is_some() {
            self.wait_for_person(); // ya se le pidió algo: contestará a eso
            return Ok(());
        }
        let unheard = std::mem::take(&mut self.unheard);
        if unheard && !self.turns.pending_speech().is_empty() {
            self.wait_for_person(); // sí se le oyó: la respuesta está al llegar
            return Ok(());
        }
        let said = self.turns.take_speech();
        if said.is_empty() && self.nudges >= MAX_NUDGES {
            // Google cierra a los 120 s una conexión por la que no se envía nada.
            self.wait_for_person();
            let still_here = self.audio(None);
            return self.send_or_drop(still_here).await;
        }
        self.quiet_until = None;
        let request = if said.is_empty() {
            self.nudges += 1;
            Request::told(if unheard { UNHEARD } else { SILENCE })
        } else {
            Request {
                spoken: true,
                ..Request::told(&said)
            }
        };
        self.state.waiting.request = Some(request.clone());
        self.ask(&request).await?;
        self.wait_for_person(); // por si tampoco contesta a esto
        Ok(())
    }
}

impl Request {
    fn told(text: &str) -> Self {
        Self {
            id: next_id(),
            label: text.into(),
            text: text.into(),
            frame: None,
            spoken: false,
        }
    }
}

impl State {
    /// La conexión terminó mientras la IA hablaba: calla, y su intervención queda en lo que se llegó a oír.
    pub fn break_off(&self, turns: &mut Turns) {
        let Some(voice) = &self.params.voice else {
            return;
        };
        if let Some(heard) = voice.speech.break_off() {
            turns.heard_until(&heard);
        }
    }

    /// Lo que se preguntó por escrito sin llegar a contestarse vuelve con lo que la persona dijo después: se
    /// anota o se pregunta entero.
    pub fn reclaim_asked_in_writing(&mut self, turns: &mut Turns) {
        if self.params.voice.is_some() {
            self.waiting.request.take_if(|r| r.spoken);
            turns.reclaim_spoken();
        }
    }

    /// Lo que dijo la persona en una práctica y nadie va a contestar va al historial y a la memoria. En una
    /// reunión lo guarda la memoria de lo oído.
    pub fn keep_unanswered(&mut self, said: String) {
        if self.params.voice.is_none() || said.is_empty() {
            return;
        }
        self.deliver(vec![Out::Done {
            id: next_id(),
            question: said.clone(),
            answer: String::new(),
            request: String::new(),
            said,
        }]);
    }

    /// La llamada se cortó a mitad de una práctica: al volver, la IA repite lo que hubiera pendiente.
    pub fn call_back(&mut self) {
        let waiting = &mut self.waiting;
        let pending = waiting.request.is_some() || waiting.carried.is_some();
        if self.params.voice.is_some() && !pending {
            waiting.request = Some(Request::told(BACK));
        }
    }
}
