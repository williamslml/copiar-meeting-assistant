//! La voz de la IA en una práctica, entre que llega de Gemini y que suena: la cola que vacía la salida de
//! audio, por dónde va lo que se oye y qué palabras se han oído ya.
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Muestras por segundo de la voz que envía Gemini.
pub const SPEECH_RATE: usize = 24_000;
/// Lo que se junta antes de empezar a sonar (200 ms): un trozo que tarda en llegar no se nota.
const CUSHION: usize = SPEECH_RATE / 5;
/// Lo que espera como mucho a sonar (2 min). Una intervención dura segundos: más es un fallo del servicio.
const MOST: usize = 120 * SPEECH_RATE;
/// Lo ya sonado que se conserva (1 s): de ahí salen los labios.
const KEPT: usize = SPEECH_RATE;
/// Cuánto sube el volumen en cada muestra al empezar y cuánto queda de la última al callar: unos 5 ms. Sin
/// eso, un corte suena como un chasquido.
const RISE: f32 = 1.0 / 240.0;
const FALL: f32 = 0.97;

/// La voz de una práctica, compartida entre la conexión, la salida de audio y la pantalla.
#[derive(Clone, Default)]
pub struct Speech(Arc<Mutex<Line>>);

#[derive(Default)]
struct Line {
    samples: Vec<i16>,
    /// Número de la primera de `samples`, contando desde el principio de la práctica.
    first: usize,
    /// La siguiente que se le da a la salida.
    next: usize,
    /// Entre `next` y la siguiente: la salida va a otra velocidad.
    between: f32,
    playing: bool,
    gain: f32,
    last: f32,
    /// Una muestra y cuándo se oye.
    clock: Option<(usize, Instant)>,
    /// Lo que dice, con su intervención y la muestra tras la que se dice.
    words: Vec<(usize, u64, String)>,
    /// La intervención que se está recibiendo.
    turn: u64,
    /// De ella ya se oyó algo.
    begun: bool,
    /// De ella ya llegó toda la voz.
    whole: bool,
    /// Ya está en el historial: lo que llegue es otra.
    told: bool,
}

impl Line {
    fn end(&self) -> usize {
        self.first + self.samples.len()
    }

    /// Lo que llega es de una intervención nueva si la anterior ya se cerró.
    fn receive(&mut self) {
        if std::mem::take(&mut self.told) {
            self.turn += 1;
            self.begun = false;
            let sounding = self.turn - 1;
            self.words.retain(|(_, turn, _)| *turn >= sounding);
        }
        self.whole = false;
    }

    /// La muestra que se oye en ese instante.
    fn sounding(&self, now: Instant) -> usize {
        let Some((at, when)) = self.clock else {
            return self.next;
        };
        let samples = |time: Duration| (time.as_secs_f64() * SPEECH_RATE as f64) as usize;
        if now >= when {
            (at + samples(now - when)).min(self.next)
        } else {
            at.saturating_sub(samples(when - now))
        }
    }

    /// Lo que se ha oído de una intervención.
    fn heard_of(&self, turn: u64, now: Instant) -> String {
        let sounding = self.sounding(now);
        // Hasta que no suena nada de ella, no se ha dicho nada.
        let started = |at: usize| at < sounding;
        let words = self.words.iter().filter(|(_, t, _)| *t == turn);
        let heard: String = words
            .filter(|(at, ..)| started(*at))
            .map(|(.., text)| text.as_str())
            .collect();
        heard.trim().to_string()
    }

    /// Da la voz que toca a una salida de `rate` muestras por segundo. La primera se oirá en `when`.
    fn fill(&mut self, out: &mut [f32], rate: f32, when: Instant) {
        let end = self.end();
        let waiting = end - self.next;
        self.playing |= waiting >= CUSHION || (self.whole && waiting > 0);
        self.begun |= self.playing;
        // Callada, vale el reloj de lo último que sonó: hasta que se oiga entero, sigue hablando.
        if self.playing {
            self.clock = Some((self.next, when));
        }
        // shortcut: interpolación lineal; por debajo de 24 kHz (unos audífonos con el micrófono en uso) las
        // eses pierden limpieza. Si se nota, un filtro antes de bajar.
        let step = SPEECH_RATE as f32 / rate;
        for sample in out {
            self.playing &= self.next < end;
            if self.playing {
                let i = self.next - self.first;
                let now = f32::from(self.samples[i]);
                let then = f32::from(*self.samples.get(i + 1).unwrap_or(&self.samples[i]));
                self.gain = (self.gain + RISE).min(1.0);
                self.last = (now + (then - now) * self.between) / 32_768.0 * self.gain;
                self.between += step;
                self.next = (self.next + self.between as usize).min(end);
                self.between = self.between.fract();
            } else {
                self.gain = 0.0;
                self.last *= FALL;
            }
            *sample = self.last;
        }
    }
}

impl Speech {
    fn line(&self) -> MutexGuard<'_, Line> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Llega un trozo de voz: PCM de 16 bits mono.
    pub fn voice(&self, pcm: &[u8]) {
        let mut line = self.line();
        line.receive();
        let old = line.next.saturating_sub(line.first + KEPT);
        if old > KEPT {
            line.samples.drain(..old);
            line.first += old;
        }
        let room = MOST.saturating_sub(line.end() - line.next);
        let (samples, _) = pcm.as_chunks::<2>();
        let samples = samples.iter().take(room);
        line.samples.extend(samples.map(|b| i16::from_le_bytes(*b)));
    }

    /// Llegan las palabras de lo que se está recibiendo.
    pub fn words(&self, text: &str) {
        let mut line = self.line();
        line.receive();
        let word = (line.end(), line.turn, text.to_string());
        line.words.push(word);
    }

    /// Ya llegó toda la voz de esta intervención.
    pub fn whole(&self) {
        self.line().whole = true;
    }

    /// La intervención terminó y ya está anotada.
    pub fn told(&self) {
        let mut line = self.line();
        line.whole = true;
        line.told = true;
    }

    /// La persona habló encima: calla ya. Devuelve lo que se llegó a oír de lo que estaba diciendo.
    pub fn cut(&self) -> String {
        let now = Instant::now();
        let mut line = self.line();
        let heard = line.heard_of(line.turn, now);
        let sounding = line.sounding(now);
        line.words.retain(|(at, ..)| *at < sounding);
        let kept = line.next - line.first;
        line.samples.truncate(kept);
        line.whole = true;
        heard
    }

    /// La llamada se corta. Si estaba a mitad de algo, calla y queda anotado hasta ahí: devuelve lo que se
    /// llegó a oír. Lo ya terminado se sigue oyendo hasta el final.
    pub fn break_off(&self) -> Option<String> {
        if self.line().told {
            return None;
        }
        let heard = self.cut();
        self.told();
        Some(heard)
    }

    /// ¿Está hablando? También en las pausas entre frases, mientras le quede algo por decir.
    pub fn is_speaking(&self) -> bool {
        let line = self.line();
        let to_hear = line.sounding(Instant::now()) < line.next;
        to_hear || line.playing && line.next < line.end() || line.begun && !line.whole
    }

    /// Lo que falta por oír.
    pub fn remaining(&self) -> Duration {
        let line = self.line();
        let left = line.end() - line.sounding(Instant::now()).min(line.end());
        Duration::from_secs_f64(left as f64 / SPEECH_RATE as f64)
    }

    /// Lo que se ha oído hasta ahora de la intervención que suena, para los subtítulos.
    pub fn heard(&self) -> String {
        let now = Instant::now();
        let line = self.line();
        let sounding = line.sounding(now);
        let last = line.words.iter().rev().find(|(at, ..)| *at < sounding);
        last.map_or_else(String::new, |(_, turn, _)| line.heard_of(*turn, now))
    }

    /// Lo que se ha oído y aún no está en el historial: la práctica termina a mitad.
    pub fn untold(&self) -> String {
        let line = self.line();
        if line.told {
            return String::new();
        }
        line.heard_of(line.turn, Instant::now())
    }

    /// La voz alrededor de lo que se oye ahora, y en qué muestra de ella va: lo que necesitan los labios.
    pub fn around_now(&self) -> (Vec<i16>, usize) {
        const EACH_SIDE: usize = 4_096;
        let line = self.line();
        let now = line.sounding(Instant::now()).max(line.first) - line.first;
        let from = now.saturating_sub(EACH_SIDE);
        let to = (now + EACH_SIDE).min(line.samples.len());
        (line.samples[from.min(to)..to].to_vec(), now - from)
    }

    /// Como `Line::fill`, para la salida de audio.
    pub fn fill(&self, out: &mut [f32], rate: f32, when: Instant) {
        self.line().fill(out, rate, when);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pcm(samples: usize, value: i16) -> Vec<u8> {
        std::iter::repeat_n(value.to_le_bytes(), samples)
            .flatten()
            .collect()
    }

    /// Lo que suena en `samples` muestras de una salida de 24 kHz, que ya se oyó.
    fn play(speech: &Speech, samples: usize) -> Vec<f32> {
        let mut out = vec![0.0; samples];
        let heard = Instant::now() - Duration::from_secs_f64(samples as f64 / SPEECH_RATE as f64);
        speech.fill(&mut out, SPEECH_RATE as f32, heard);
        out
    }

    /// El salto más grande entre dos muestras seguidas.
    fn jump(sound: &[f32]) -> f32 {
        let pairs = sound.windows(2).map(|w| (w[1] - w[0]).abs());
        pairs.fold(0.0, f32::max)
    }

    #[test]
    fn it_waits_for_a_cushion_and_then_sounds_whole_and_in_order() {
        let speech = Speech::default();
        speech.voice(&pcm(CUSHION - 1, 16_000));
        assert!(play(&speech, 480).iter().all(|s| *s == 0.0));
        assert!(!speech.is_speaking());
        speech.voice(&pcm(1, 16_000));
        let sound = play(&speech, 480);
        assert!(speech.is_speaking());
        assert!(sound[0].abs() < 0.01 && (sound[479] - 16_000.0 / 32_768.0).abs() < 1e-3);
        assert!(jump(&sound) < 0.01, "empieza sin chasquido");
        // Una intervención más corta que el colchón también suena.
        let short = Speech::default();
        short.voice(&pcm(100, 16_000));
        short.whole();
        assert!(play(&short, 100).iter().any(|s| *s > 0.1));
    }

    #[test]
    fn a_gap_in_the_network_or_a_cut_does_not_click() {
        let speech = Speech::default();
        speech.voice(&pcm(CUSHION, 30_000));
        let mut sound = play(&speech, CUSHION + 2_000); // se queda sin voz a mitad
        assert_eq!(speech.remaining(), Duration::ZERO);
        assert!(speech.is_speaking(), "sigue siendo su turno");
        speech.voice(&pcm(CUSHION * 2, 30_000));
        sound.extend(play(&speech, 1_000));
        speech.cut();
        sound.extend(play(&speech, 1_000));
        assert!(jump(&sound) < 0.04, "{}", jump(&sound));
        assert!(sound.last().unwrap().abs() < 1e-6, "calla");
        assert!(!speech.is_speaking());
    }

    #[test]
    fn it_keeps_its_pace_on_any_output() {
        for rate in [16_000.0f32, 44_100.0, 48_000.0] {
            let speech = Speech::default();
            speech.voice(&pcm(SPEECH_RATE * 2, 1_000));
            let mut out = vec![0.0; rate as usize];
            speech.fill(&mut out, rate, Instant::now());
            let next = speech.line().next;
            assert!(next.abs_diff(SPEECH_RATE) < 8, "{rate}: {next}");
        }
    }

    #[test]
    fn what_waits_is_bounded_and_what_sounded_is_dropped() {
        let speech = Speech::default();
        for _ in 0..130 {
            speech.voice(&pcm(SPEECH_RATE, 1));
        }
        assert_eq!(speech.line().samples.len(), MOST);
        for _ in 0..119 {
            play(&speech, SPEECH_RATE);
        }
        speech.voice(&pcm(SPEECH_RATE, 1));
        assert!(speech.line().samples.len() <= 4 * SPEECH_RATE);
    }

    #[test]
    fn the_position_heard_counts_the_delay_of_the_output() {
        let speech = Speech::default();
        speech.voice(&pcm(SPEECH_RATE, 1));
        let now = Instant::now();
        let mut out = vec![0.0; 4_800];
        speech.fill(
            &mut out,
            SPEECH_RATE as f32,
            now + Duration::from_millis(100),
        );
        let line = speech.line();
        // Hasta dentro de 100 ms no se oye la primera, y 50 ms después va por la 1200.
        assert_eq!(line.sounding(now), 0);
        assert_eq!(line.sounding(now + Duration::from_millis(150)), 1_200);
        assert_eq!(line.sounding(now + Duration::from_secs(9)), 4_800);
    }

    /// Una salida de verdad pide sonido sin parar, y siempre para dentro de un momento.
    #[test]
    fn it_stops_speaking_when_the_last_sample_is_heard_even_if_the_output_goes_on() {
        let speech = Speech::default();
        speech.voice(&pcm(4_800, 1));
        speech.told();
        let start = Instant::now();
        let mut out = [0.0; 2_400];
        for block in 0..4 {
            let due = Duration::from_millis(100 * block);
            std::thread::sleep(due.saturating_sub(start.elapsed()));
            speech.fill(
                &mut out,
                SPEECH_RATE as f32,
                start + due + Duration::from_millis(60),
            );
            assert_eq!(speech.is_speaking(), block < 3, "{block}");
        }
        assert_eq!(speech.remaining(), Duration::ZERO);
    }

    #[test]
    fn only_the_words_already_heard_are_shown_and_kept_after_a_cut() {
        let speech = Speech::default();
        speech.words("Hola, ");
        speech.voice(&pcm(SPEECH_RATE, 1));
        speech.words("¿qué tal ");
        speech.voice(&pcm(SPEECH_RATE, 1));
        speech.words("todo?");
        assert_eq!((speech.heard(), speech.untold()), Default::default());
        play(&speech, SPEECH_RATE / 2);
        assert_eq!(speech.heard(), "Hola,");
        play(&speech, SPEECH_RATE);
        assert_eq!(speech.heard(), "Hola, ¿qué tal");
        assert_eq!(speech.untold(), "Hola, ¿qué tal", "si se cuelga ahora");
        assert_eq!(speech.cut(), "Hola, ¿qué tal");
        speech.told();
        assert_eq!(speech.untold(), "");
        // La siguiente no arrastra nada de la cortada.
        speech.words("Entiendo.");
        speech.voice(&pcm(CUSHION, 1));
        play(&speech, CUSHION);
        assert_eq!(speech.heard(), "Entiendo.");
    }

    #[test]
    fn the_words_stay_until_their_voice_ends_even_if_the_turn_is_already_closed() {
        let speech = Speech::default();
        speech.words("Uno.");
        speech.voice(&pcm(SPEECH_RATE, 1));
        speech.told();
        play(&speech, 2_400);
        assert_eq!(
            (speech.heard().as_str(), speech.untold().as_str()),
            ("Uno.", "")
        );
        assert!(speech.is_speaking());
        speech.words("Dos.");
        speech.voice(&pcm(SPEECH_RATE, 1));
        assert_eq!(speech.heard(), "Uno.");
        play(&speech, SPEECH_RATE);
        assert_eq!(speech.heard(), "Dos.");
    }

    #[test]
    fn the_lips_get_the_voice_around_what_sounds() {
        let speech = Speech::default();
        let ramp: Vec<u8> = (0..20_000i16).flat_map(i16::to_le_bytes).collect();
        speech.voice(&ramp);
        play(&speech, 10_000);
        let (voice, at) = speech.around_now();
        assert!((9_990..=10_000).contains(&voice[at]), "{}", voice[at]);
        assert!(voice.len() > at + 1_536, "con lo que viene después");
        speech.cut();
        let (voice, at) = speech.around_now();
        assert!(
            voice.len() <= at + 1,
            "tras un corte no queda nada que decir"
        );
    }
}
