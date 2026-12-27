//! El eco de los altavoces en el micrófono: se reconoce comparando lo que entra por el micrófono con lo
//! que suena por la salida, que ya se captura. Un bloque que es eco se cambia por silencio.
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

/// Muestras por segundo con las que se compara: de sobra para reconocer una voz.
const RATE: usize = 4_000;
const PER_MS: u64 = RATE as u64 / 1_000;
/// Lo que se recuerda de cada lado (3 s).
const KEPT: usize = 3 * RATE;
/// Lo que dura un bloque (100 ms).
const BLOCK: usize = RATE / 10;
/// Bloques que se miran a cada lado del que se juzga: con menos de un segundo, dos voces se parecen.
const AROUND: usize = 5;
/// Cuánto puede llegar el eco antes (los avisos de Windows no son puntuales) y después de sonar.
const EARLIEST: i64 = -(RATE as i64) * 15 / 100;
const LATEST: i64 = RATE as i64 * 4 / 10;
/// Parecido a partir del cual es eco, y el que basta con el retraso de siempre. Medido: en un portátil con
/// sus altavoces, casi siempre de 0,17 a 0,35; otra voz pasa de 0,15 menos de una vez de cada cien, por casualidad.
const ECHO: f32 = 0.15;
const SAME_ECHO: f32 = 0.08;
/// Dos ecos con el mismo retraso (4 ms arriba o abajo) y medio segundo entre ellos no son casualidad: el
/// micrófono oye los altavoces. Se da por cierto hasta medio minuto después del último.
const SAME_DELAY: i64 = RATE as i64 * 4 / 1_000;
const CONFIRMED_AFTER: u64 = RATE as u64 / 2;
const REMEMBERED: u64 = 30 * RATE as u64;
/// Otro retraso desplaza al confirmado si se repite tras esto: lo que se compara cada vez dura 1,1 s, y con
/// menos sería el mismo parecido casual contado dos veces.
const MOVED_AFTER: u64 = ((2 * AROUND + 1) * BLOCK) as u64;
/// Cuántas veces más fuerte que su eco tiene que sonar algo para ser la persona. Medido: el eco varía de un
/// bloque a otro, pero se queda por debajo de 2,5 veces su nivel medio.
const OVER_ECHO: f32 = 3.0;
/// Por debajo de esto (media de los cuadrados) la salida está callada.
const QUIET: f32 = 1e-8;
/// Con menos nivel que este, el micrófono no oye los altavoces y cualquier parecido es casual. Medido: al
/// empezar una frase, el nivel conocido del eco caía de 0,30 a 0,04 y la frase entera pasaba por voz.
const HUSHED: f32 = 5e-4;
/// Si entre la hora de un bloque y el final del anterior hay más que esto, no va pegado a él. Con la hora de
/// captura de Windows sobra (medido: no varía más de 1 ms); la de llegada, si es la única, baila más.
const GAP: u64 = 50 * PER_MS;

/// Lo último que se oyó por un lado, colocado en el tiempo.
#[derive(Default)]
struct Track {
    samples: VecDeque<f32>,
    /// Posición de la muestra que sigue a la última, contada desde 1970.
    end: u64,
    previous: f32,
}

impl Track {
    /// Añade un bloque que se terminó de captar a esa hora.
    fn push(&mut self, block: &[i16], until_ms: u64) {
        let step = (block.len() / BLOCK).max(1);
        let mut out = Vec::with_capacity(BLOCK);
        for group in block.chunks_exact(step) {
            let mean = group.iter().map(|&s| f32::from(s)).sum::<f32>() / step as f32 / 32_768.0;
            // La diferencia entre muestras resalta lo que distingue a una voz de otra.
            out.push(mean - self.previous);
            self.previous = mean;
        }
        let until = until_ms * PER_MS;
        let expected = self.end + out.len() as u64;
        self.end = until;
        if until > expected + GAP {
            // Windows no entrega nada cuando nada suena.
            let silent = (until - expected).min(KEPT as u64) as usize;
            self.samples.extend(std::iter::repeat_n(0.0, silent));
        } else if expected > until + GAP {
            // Tardó en llegar y en su sitio se puso silencio (`Resampler::idle`): ahí va esto.
            let late = usize::try_from(expected - until).unwrap_or(usize::MAX);
            self.samples
                .truncate(self.samples.len().saturating_sub(late));
        } else {
            self.end = expected;
        }
        self.samples.extend(out);
        let extra = self.samples.len().saturating_sub(KEPT);
        self.samples.drain(..extra);
    }

    /// Lo que se oyó entre dos posiciones; lo que falta es silencio.
    fn between(&self, from: u64, to: u64) -> Vec<f32> {
        let start = self.end - self.samples.len() as u64;
        (from..to)
            .map(|at| {
                let index = at.checked_sub(start).map(|i| i as usize);
                index.and_then(|i| self.samples.get(i)).copied()
            })
            .map(Option::unwrap_or_default)
            .collect()
    }
}

/// Lo que suena por la salida del equipo, compartido con quien escucha el micrófono.
#[derive(Clone, Default)]
pub struct Reference(Arc<Mutex<Track>>);

impl Reference {
    pub fn heard(&self, block: &[i16], until_ms: u64) {
        self.lock().push(block, until_ms);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Track> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Los altavoces, tal como los oye el micrófono.
struct Speakers {
    delay: i64,
    /// Nivel del eco respecto a lo que sonó.
    gain: f32,
    /// Posición del primer eco y del último.
    since: u64,
    seen: u64,
}

impl Speakers {
    fn found(delay: i64, gain: f32, at: u64) -> Self {
        Self {
            delay,
            gain,
            since: at,
            seen: at,
        }
    }

    fn confirmed(&self) -> bool {
        self.seen - self.since >= CONFIRMED_AFTER
    }

    fn again(&mut self, delay: i64, gain: f32, at: u64) {
        self.delay = delay;
        self.since = self.since.min(at); // la hora del equipo puede atrasarse
        self.seen = at;
        // Baja enseguida y sube despacio: si la persona habla encima, no cuenta como eco más fuerte.
        self.gain = gain.min(self.gain + 0.02 * (gain - self.gain));
    }
}

/// Quita del micrófono lo que salió por los altavoces. Retrasa el audio medio segundo: para juzgar un
/// bloque hay que oír también lo que le sigue.
pub struct EchoFilter {
    output: Reference,
    microphone: Track,
    /// Bloques que esperan su veredicto, con la posición en la que terminan.
    waiting: VecDeque<(u64, Vec<i16>)>,
    speakers: Option<Speakers>,
    /// Los mismos con otro retraso: Windows entregó el audio de otra forma, o es una casualidad.
    moved: Option<Speakers>,
    /// Desde cuándo se reconoce el eco con el micrófono casi en silencio: puede que bajara el volumen.
    hushed: Option<u64>,
}

impl EchoFilter {
    pub fn new(output: Reference) -> Self {
        Self {
            output,
            microphone: Track::default(),
            waiting: VecDeque::new(),
            speakers: None,
            moved: None,
            hushed: None,
        }
    }

    /// Entra un bloque, que se terminó de captar a esa hora, y sale el de hace medio segundo, en silencio si
    /// era eco. Nada mientras no lo haya.
    pub fn pass(&mut self, block: &[i16], until_ms: u64) -> Option<Vec<i16>> {
        self.microphone.push(block, until_ms);
        self.waiting
            .push_back((self.microphone.end, block.to_vec()));
        if self.waiting.len() <= AROUND {
            return None;
        }
        self.judge_next()
    }

    /// Los bloques que aún esperaban: ya no va a llegar lo que les sigue y se juzgan con lo que hay.
    pub fn drain(&mut self) -> Vec<Vec<i16>> {
        std::iter::from_fn(|| self.judge_next()).collect()
    }

    fn judge_next(&mut self) -> Option<Vec<i16>> {
        let (end, mut block) = self.waiting.pop_front()?;
        if self.is_echo(end) {
            block.fill(0);
        }
        Some(block)
    }

    /// Lo que se oyó y lo que sonó alrededor del bloque que termina en `end`, y dónde empieza cada uno.
    fn around(&self, end: u64) -> (u64, Vec<f32>, u64, Vec<f32>) {
        const MARGIN: u64 = (AROUND * BLOCK) as u64;
        let (from, to) = (end - BLOCK as u64 - MARGIN, end + MARGIN);
        // Lo que sonó, con sitio para el eco más adelantado y el más retrasado.
        let first = from - LATEST as u64;
        let last = to + EARLIEST.unsigned_abs();
        let output = self.output.lock().between(first, last);
        (from, self.microphone.between(from, to), first, output)
    }

    /// De un bloque que ya salió, contando desde el último: cuánto se parecía a lo que sonaba y el retraso,
    /// en ms, que se conoce del eco (el banco de `e2e`).
    #[cfg(test)]
    pub fn known_of(&self, back: usize) -> (f32, Option<i64>) {
        let next = self.waiting.front().map_or(self.microphone.end, |w| w.0);
        let (_, said, _, output) = self.around(next - ((1 + back) * BLOCK) as u64);
        let (likely, _) = best(&likeness(&said, &output), EARLIEST..=LATEST);
        let known = self.speakers.as_ref().filter(|s| s.confirmed());
        (likely, known.map(|s| s.delay / PER_MS as i64))
    }

    fn is_echo(&mut self, end: u64) -> bool {
        let start = end - BLOCK as u64;
        let (from, said, first, output) = self.around(end);
        if level(&output).powi(2) < QUIET {
            self.hushed = None;
            return false;
        }
        let sounded = |from: u64, len: usize, delay: i64| {
            let at = ((from - first) as i64 - delay).max(0) as usize;
            level(&output[at.min(output.len())..(at + len).min(output.len())])
        };
        let alike = likeness(&said, &output);
        let (likely, delay) = best(&alike, EARLIEST..=LATEST);
        let gain = |delay| level(&said) / sounded(from, said.len(), delay).max(f32::MIN_POSITIVE);
        self.speakers
            .take_if(|s| end.saturating_sub(s.seen) > REMEMBERED);
        let near = |delay| best(&alike, (delay - SAME_DELAY)..=(delay + SAME_DELAY));
        let learns = if level(&said) >= HUSHED {
            self.hushed = None;
            true
        } else {
            // Debería oírse, y el parecido claro sigue más de un segundo después: suena más bajo.
            let clear = |known: &Speakers| {
                let expected = known.gain * sounded(from, said.len(), known.delay);
                expected >= HUSHED && near(known.delay).0 >= ECHO
            };
            self.speakers.as_ref().is_some_and(clear)
                && end.saturating_sub(*self.hushed.get_or_insert(end)) >= MOVED_AFTER
        };
        if let Some(known) = self.speakers.as_mut().filter(|_| learns) {
            let (still, close) = near(known.delay);
            if still >= SAME_ECHO {
                // Un parecido justo con el micrófono casi en silencio es casual: con ese nivel, el eco
                // siguiente pasaría por voz. Si bajó el volumen, el parecido es claro.
                if still >= ECHO || gain(close) * 4.0 > known.gain {
                    known.again(close, gain(close), end);
                }
                if still >= ECHO {
                    self.moved = None; // sigue donde estaba: lo otro fue casualidad
                }
            } else if likely >= ECHO && known.confirmed() {
                match &mut self.moved {
                    Some(moved) if moved.delay.abs_diff(delay) <= SAME_DELAY as u64 => {
                        moved.again(delay, gain(delay), end);
                    }
                    moved => *moved = Some(Speakers::found(delay, gain(delay), end)),
                }
                self.speakers = self
                    .moved
                    .take_if(|moved| moved.seen - moved.since >= MOVED_AFTER)
                    .or(self.speakers.take());
            } else if likely >= ECHO {
                self.speakers = None;
            }
        }
        if learns && self.speakers.is_none() && likely >= ECHO {
            self.speakers = Some(Speakers::found(delay, gain(delay), end));
        }
        let Some(known) = self.speakers.as_ref().filter(|s| s.confirmed()) else {
            return likely >= ECHO;
        };
        // Mientras no se sepa si el retraso cambió, vale el eco de cualquiera de los dos.
        let moved = self.moved.as_ref();
        let moved = moved.filter(|moved| end.saturating_sub(moved.seen) < MOVED_AFTER);
        // El nivel que se le supone al otro puede ser el de la persona, si hablaba encima.
        let level_of = |echo: &Speakers| echo.gain.min(known.gain);
        let own = level(&self.microphone.between(start, end));
        [Some(known), moved].into_iter().flatten().any(|echo| {
            // Lo más fuerte que sonó entonces y un poco antes, por los rebotes de la sala.
            let loudest = (0..3)
                .map(|back| sounded(start - back * BLOCK as u64, BLOCK, echo.delay))
                .fold(0.0, f32::max);
            own < OVER_ECHO * level_of(echo) * loudest
        })
    }
}

/// Nivel medio (RMS).
fn level(samples: &[f32]) -> f32 {
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32).sqrt()
}

/// Tamaño de la transformada: caben las dos señales.
const SIZE: usize = 8_192;
type Complex = (f32, f32);

fn times((a, b): Complex, (c, d): Complex) -> Complex {
    (a * c - b * d, a * d + b * c)
}

/// Transformada rápida de Fourier en el sitio (radix 2). La inversa es la misma con el signo cambiado.
fn fourier(data: &mut [Complex], sign: f32) {
    let n = data.len();
    let shift = usize::BITS - n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> shift;
        if i < j {
            data.swap(i, j);
        }
    }
    let mut half = 1;
    while half < n {
        let angle = sign * std::f32::consts::PI / half as f32;
        let turns: Vec<Complex> = (0..half)
            .map(|k| (angle * k as f32).sin_cos())
            .map(|(sin, cos)| (cos, sin))
            .collect();
        for pair in data.chunks_exact_mut(2 * half) {
            let (low, high) = pair.split_at_mut(half);
            for ((a, b), turn) in low.iter_mut().zip(high).zip(&turns) {
                let moved = times(*b, *turn);
                *b = (a.0 - moved.0, a.1 - moved.1);
                *a = (a.0 + moved.0, a.1 + moved.1);
            }
        }
        half *= 2;
    }
}

fn spectrum(samples: &[f32]) -> Vec<Complex> {
    let mut data: Vec<Complex> = samples.iter().map(|s| (*s, 0.0)).collect();
    data.resize(SIZE, (0.0, 0.0));
    fourier(&mut data, -1.0);
    data
}

/// Cuánto se parece `said` a lo que sonó con cada retraso, de `LATEST` hacia atrás (de 0 a 1). Todas las
/// frecuencias pesan lo mismo (GCC-PHAT): así la sala y el ruido estorban poco.
fn likeness(said: &[f32], output: &[f32]) -> Vec<f32> {
    let mut both: Vec<Complex> = spectrum(said)
        .into_iter()
        .zip(spectrum(output))
        .map(|((a, b), sounded)| {
            let (re, im) = times((a, -b), sounded);
            let size = re.hypot(im).max(f32::MIN_POSITIVE);
            (re / size, im / size)
        })
        .collect();
    fourier(&mut both, 1.0);
    both.truncate((LATEST - EARLIEST) as usize + 1);
    both.iter().map(|(re, _)| re.abs() / SIZE as f32).collect()
}

/// El mayor parecido entre esos retrasos, y con cuál.
fn best(alike: &[f32], delays: std::ops::RangeInclusive<i64>) -> (f32, i64) {
    delays
        .filter_map(|delay| {
            let at = usize::try_from(LATEST - delay).ok()?;
            Some((*alike.get(at)?, delay))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::Ears;

    const OUT: usize = 2_400; // 100 ms a 24 kHz
    const MIC: usize = 1_600; // 100 ms a 16 kHz

    /// Una voz inventada: un tono que cambia de altura en cada sílaba, con soplo. `seed` la hace distinta.
    fn voice(seed: u32, seconds: usize) -> Vec<f32> {
        const HZ: usize = 48_000;
        let mut state = seed;
        let mut random = move || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as f32 / 8_388_608.0 - 1.0
        };
        let (mut phase, mut pitch, mut loud, mut breath) = (0.0f32, 150.0, 0.5, 0.0f32);
        (0..seconds * HZ)
            .map(|i| {
                if i % (HZ / 6) == 0 {
                    pitch = 170.0 + 90.0 * random();
                    loud = 0.55 + 0.45 * random();
                }
                phase = (phase + pitch / HZ as f32).fract();
                breath += (random() - breath) * 0.15;
                let tone: f32 = (1..9u8)
                    .map(|k| (std::f32::consts::TAU * phase * f32::from(k)).sin() / f32::from(k))
                    .sum();
                loud * (0.12 * tone + 0.25 * breath)
            })
            .collect()
    }

    /// El sonido tal como llega tras `delay_ms` y con los rebotes de una sala.
    fn in_a_room(sound: &[f32], delay_ms: usize, volume: f32) -> Vec<f32> {
        let bounces = [(0, 1.0), (7, 0.5), (19, -0.4), (43, 0.3), (71, -0.2)];
        (0..sound.len())
            .map(|i| {
                let heard = |ms: usize| i.checked_sub((delay_ms + ms) * 48).map(|j| sound[j]);
                let all = bounces.map(|(ms, part)| part * heard(ms).unwrap_or(0.0));
                volume * all.iter().sum::<f32>()
            })
            .collect()
    }

    fn pcm(sound: &[f32], every: usize) -> Vec<i16> {
        let sampled = sound.iter().step_by(every);
        sampled.map(|s| (s * 32_767.0) as i16).collect()
    }

    /// Pasa los dos sonidos a la vez por el filtro. Por cada bloque, si el micrófono se dejó pasar.
    fn passed(output: &[f32], microphone: &[f32]) -> Vec<bool> {
        passed_at(output, microphone, |block| 1_700_000_000_000 + 100 * block)
    }

    /// Lo mismo, con la hora a la que llega cada bloque.
    fn passed_at(output: &[f32], microphone: &[f32], clock: impl Fn(u64) -> u64) -> Vec<bool> {
        let reference = Reference::default();
        let mut filter = EchoFilter::new(reference.clone());
        let (output, microphone) = (pcm(output, 2), pcm(microphone, 3));
        let mut out = Vec::new();
        let blocks = output.chunks(OUT).zip(microphone.chunks(MIC));
        for (now, (sounded, said)) in (0..).map(clock).zip(blocks) {
            if sounded.iter().any(|&s| s != 0) {
                reference.heard(sounded, now); // sin sonido, Windows no entrega nada
            }
            if let Some(block) = filter.pass(said, now) {
                out.push(block.iter().any(|&s| s != 0));
            }
        }
        out
    }

    fn mixed(a: &[f32], b: &[f32]) -> Vec<f32> {
        a.iter().zip(b).map(|(a, b)| a + b).collect()
    }

    fn silence(seconds: usize) -> Vec<f32> {
        vec![0.0; seconds * 48_000]
    }

    fn share(passed: &[bool]) -> f32 {
        passed.iter().filter(|p| **p).count() as f32 / passed.len() as f32
    }

    #[test]
    fn the_other_voice_coming_out_of_the_speakers_is_not_the_person() {
        let other = voice(7, 6);
        for (delay, volume) in [(10, 0.5), (120, 0.3), (330, 0.05)] {
            let kept = passed(&other, &in_a_room(&other, delay, volume));
            // El primer medio segundo aún no tiene con qué compararse entero.
            assert_eq!(share(&kept[5..]), 0.0, "{delay} ms: {kept:?}");
        }
    }

    #[test]
    fn with_headphones_the_person_is_heard_even_over_the_other_voice() {
        let kept = passed(&voice(7, 6), &voice(99, 6));
        assert!(share(&kept) > 0.95, "{kept:?}");
    }

    #[test]
    fn the_person_is_heard_as_soon_as_the_speakers_go_quiet() {
        let other = [voice(7, 4), silence(4)].concat();
        let person = [silence(4), voice(99, 1), silence(3)].concat();
        let kept = passed(&other, &mixed(&in_a_room(&other, 120, 0.3), &person));
        assert_eq!(share(&kept[5..38]), 0.0, "{kept:?}");
        assert!(share(&kept[43..50]) > 0.99, "{kept:?}");
    }

    /// Quien contesta en cuanto callan los altavoces dejaba el filtro con un eco inventado, casi mudo: la
    /// frase siguiente de los altavoces pasaba por suya.
    #[test]
    fn the_next_phrase_of_the_speakers_is_still_an_echo_after_an_immediate_answer() {
        for next in [8, 21, 34, 55] {
            // Entre frases queda un soplo casi mudo, y la siguiente empieza poco a poco, como una de verdad.
            let hiss: Vec<f32> = voice(3, 4).iter().map(|s| s * 0.0005).collect();
            let grows = |i: usize| (i as f32 / 9_600.0).min(1.0).powi(3);
            let phrase = voice(next, 4).into_iter().enumerate();
            let phrase = phrase.map(|(i, s)| s * grows(i)).collect();
            let other = [voice(7, 3), hiss, phrase].concat();
            let person = [silence(3), voice(99, 2), silence(6)].concat();
            let kept = passed(&other, &mixed(&in_a_room(&other, 80, 0.3), &person));
            assert!(share(&kept[33..48]) > 0.99, "{next}: {kept:?}");
            assert_eq!(share(&kept[71..]), 0.0, "{next}: {kept:?}");
        }
    }

    /// El sonido, solo en esos bloques de 100 ms.
    fn only(blocks: std::ops::Range<usize>, sound: &[f32]) -> Vec<f32> {
        let sounds = |i: usize| blocks.contains(&(i / 4_800));
        let all = sound.iter().enumerate();
        all.map(|(i, s)| if sounds(i) { *s } else { 0.0 }).collect()
    }

    /// Lo que dijo la persona se parecía por casualidad a lo que acababa de sonar, con otro retraso. Bastaba
    /// una vez para olvidar el bueno, y el principio de la frase siguiente pasaba por suyo.
    #[test]
    fn a_chance_likeness_does_not_replace_the_delay_of_the_echo() {
        for next in [8, 21, 34, 55] {
            let other = [voice(7, 3), silence(1), voice(next, 3)].concat();
            let chance = only(31..34, &in_a_room(&other, 390, 2.0));
            let person = mixed(&chance, &only(36..41, &voice(99, 7)));
            let kept = passed(&other, &mixed(&in_a_room(&other, 80, 0.3), &person));
            assert!(share(&kept[36..40]) > 0.99, "{next}: {kept:?}");
            assert_eq!(share(&kept[41..]), 0.0, "{next}: {kept:?}");
        }
    }

    /// Un parecido justo, con el micrófono casi en silencio, no dice lo fuerte que suena el eco.
    #[test]
    fn a_doubtful_likeness_does_not_lower_the_level_of_the_echo() {
        for next in [8, 21, 34, 55] {
            let scaled = |sound: Vec<f32>, by: f32| sound.into_iter().map(move |s| s * by);
            let murmur = scaled(voice(3, 3), 0.02).collect();
            let other = [voice(7, 3), murmur, voice(next, 3)].concat();
            let echo = in_a_room(&other, 80, 0.3);
            let loud = mixed(&only(0..33, &echo), &only(60..90, &echo));
            let soft: Vec<f32> = scaled(only(33..60, &echo), 0.02).collect();
            let hum: Vec<f32> = scaled(only(33..60, &voice(99, 9)), 0.0005).collect();
            let kept = passed(&other, &mixed(&loud, &mixed(&soft, &hum)));
            assert_eq!(share(&kept[60..]), 0.0, "{next}: {kept:?}");
        }
    }

    /// Tampoco lo dice un parecido claro si el micrófono no oye casi nada, como al empezar una frase.
    #[test]
    fn a_microphone_almost_silent_does_not_lower_the_level_of_the_echo() {
        for next in [8, 21, 34, 55] {
            let murmur = voice(3, 3).into_iter().map(|s| s * 0.02).collect();
            let other = [voice(7, 3), murmur, voice(next, 3)].concat();
            let echo = in_a_room(&other, 80, 0.3);
            let loud = mixed(&only(0..33, &echo), &only(60..90, &echo));
            let faint: Vec<f32> = only(33..60, &echo).iter().map(|s| s * 0.05).collect();
            let kept = passed(&other, &mixed(&loud, &faint));
            assert_eq!(share(&kept[60..]), 0.0, "{next}: {kept:?}");
        }
    }

    /// Quien habla encima de un eco flojo se parece por casualidad a lo que suena, con otro retraso. Ni una vez
    /// ni dos, con el eco bueno en medio, son motivo para tomar su voz por el eco.
    #[test]
    fn a_chance_likeness_does_not_silence_who_speaks_over_the_echo() {
        for seed in [7, 20, 33] {
            let other = voice(seed, 9);
            let echo = in_a_room(&other, 80, 0.04);
            let alike = in_a_room(&other, 390, 1.0);
            let person = voice(99, 9);
            let once = mixed(&only(31..33, &alike), &only(35..55, &person));
            let again = mixed(&only(69..71, &alike), &only(73..88, &person));
            let kept = passed(&other, &mixed(&echo, &mixed(&once, &again)));
            assert!(share(&kept[36..54]) > 0.9, "{seed}: {kept:?}");
            assert_eq!(share(&kept[56..67]), 0.0, "{seed}: {kept:?}");
            assert!(share(&kept[74..]) > 0.9, "{seed}: {kept:?}");
        }
    }

    /// Con el volumen casi a cero se deja de exigir a la persona que hable más fuerte que el eco de antes.
    #[test]
    fn turning_the_volume_down_lets_the_person_be_heard() {
        for seed in [7, 20, 33] {
            let other = voice(seed, 9);
            let loud = only(0..30, &in_a_room(&other, 80, 0.3));
            let faint = only(30..90, &in_a_room(&other, 80, 0.004));
            let person = only(60..90, &voice(99, 9))
                .iter()
                .map(|s| s * 0.4)
                .collect::<Vec<_>>();
            let kept = passed(&other, &mixed(&mixed(&loud, &faint), &person));
            assert!(share(&kept[61..]) > 0.8, "{seed}: {kept:?}");
        }
    }

    /// Windows entrega el audio de otra forma: el retraso nuevo sustituye al viejo, y la frase siguiente se
    /// reconoce desde el principio.
    #[test]
    fn when_the_echo_really_moves_it_is_still_an_echo() {
        for next in [8, 21, 34, 55] {
            let other = [voice(7, 6), silence(1), voice(next, 3)].concat();
            let (before, after) = (in_a_room(&other, 380, 0.3), in_a_room(&other, 10, 0.3));
            let moved = mixed(&only(0..30, &before), &only(30..100, &after));
            let kept = passed(&other, &moved);
            assert_eq!(share(&kept[7..]), 0.0, "{next}: {kept:?}");
        }
    }

    /// Windows corrige la hora del equipo mientras se habla.
    #[test]
    fn a_clock_set_back_does_not_confuse_the_filter() {
        let other = voice(7, 9);
        let echo = in_a_room(&other, 80, 0.3);
        for back in [150, 3_600_000] {
            let late = |block| if block < 30 { back } else { 0 };
            let clock = |block| 1_700_000_000_000 + 100 * block + late(block);
            let kept = passed_at(&other, &echo, clock);
            assert_eq!(share(&kept[5..24]), 0.0, "{back} ms: {kept:?}");
            assert_eq!(share(&kept[40..]), 0.0, "{back} ms: {kept:?}");
        }
    }

    /// Con el equipo ocupado, el audio llega tarde y de golpe, y mientras tanto se pone silencio en su lugar.
    /// Se colocaba según llegaba: el micrófono y la salida dejaban de casar y un trozo de la voz de los
    /// altavoces pasaba por la persona, así que la IA se cortaba.
    #[test]
    fn audio_delivered_late_and_all_at_once_is_still_an_echo() {
        const EACH: usize = 2; // muestras de `voice` por cada una del dispositivo, a 24 kHz
        let to_device = |s: &[f32]| s.iter().step_by(EACH).copied().collect::<Vec<_>>();
        for seed in [7, 20, 33] {
            let other = voice(seed, 9);
            let echo = to_device(&in_a_room(&other, 80, 0.3));
            let other = to_device(&other);
            let (unsent, _sounds) = tokio::sync::mpsc::unbounded_channel();
            let (sent, mut passed) = tokio::sync::mpsc::unbounded_channel();
            let mut ears = Ears::new(unsent, sent, 1_200);
            for (i, (sounded, said)) in other.chunks(OUT).zip(echo.chunks(OUT)).enumerate() {
                if i > 20 && i % 10 == 0 {
                    ears.nothing_arrives(i % 4);
                }
                ears.hear(100 * i as u64, sounded, said);
            }
            let leaks = std::iter::from_fn(|| passed.try_recv().ok()).count();
            assert_eq!(leaks, 0, "{seed}");
        }
    }

    #[test]
    fn a_person_much_louder_than_the_echo_is_still_heard() {
        let other = voice(7, 6);
        let kept = passed(&other, &mixed(&in_a_room(&other, 120, 0.04), &voice(99, 6)));
        assert!(share(&kept) > 0.9, "{kept:?}");
    }

    #[test]
    fn a_silent_output_leaves_the_microphone_as_it_is() {
        let mut filter = EchoFilter::new(Reference::default());
        let block: Vec<i16> = (0..MIC as i16).collect();
        let mut out = Vec::new();
        for i in 0..8 {
            out.extend(filter.pass(&block, 1_700_000_000_000 + i * 100));
        }
        assert_eq!(out, vec![block; 3], "salen medio segundo después");
    }

    #[test]
    fn what_was_waiting_is_judged_when_nothing_else_will_come() {
        let other = voice(7, 6);
        for (said, own) in [(in_a_room(&other, 120, 0.3), false), (voice(99, 6), true)] {
            let reference = Reference::default();
            let mut filter = EchoFilter::new(reference.clone());
            let mut now = 1_700_000_000_000;
            for (sounded, said) in pcm(&other, 2).chunks(OUT).zip(pcm(&said, 3).chunks(MIC)) {
                now += 100;
                reference.heard(sounded, now);
                filter.pass(said, now);
            }
            let rest = filter.drain();
            assert_eq!(rest.len(), AROUND);
            let heard = |block: &Vec<i16>| block.iter().any(|&s| s != 0);
            assert!(rest.iter().all(|block| heard(block) == own), "{own}");
            assert!(filter.drain().is_empty());
        }
    }

    #[test]
    fn a_pause_in_what_sounds_does_not_shift_what_comes_next() {
        let mut track = Track::default();
        let start = 1_700_000_000_000;
        track.push(&[8_000; OUT], start);
        track.push(&[16_000; OUT], start + 600); // medio segundo sin entregar nada
        track.push(&[8_000; OUT], start + 730); // con retraso, pero seguido
        assert_eq!(track.end, (start + 700) * PER_MS);
        let jump = |ms: u64| {
            let at = (start + ms) * PER_MS;
            track.between(at, at + 1)[0].abs() > 0.1
        };
        assert!(jump(500) && jump(600), "cada bloque empieza donde sonó");
        assert!(!jump(300));
    }
}
