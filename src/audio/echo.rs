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
/// Cuántas veces más fuerte que su eco tiene que sonar algo para ser la persona. Medido: el eco varía de un
/// bloque a otro, pero se queda por debajo de 2,5 veces su nivel medio.
const OVER_ECHO: f32 = 3.0;
/// Por debajo de esto (media de los cuadrados) la salida está callada.
const QUIET: f32 = 1e-8;
/// Un hueco mayor que este entre dos bloques es que no llegó audio, y no un retraso.
const GAP_MS: u64 = 100;

/// Lo último que se oyó por un lado, colocado en el tiempo.
#[derive(Default)]
struct Track {
    samples: VecDeque<f32>,
    /// Posición de la muestra que sigue a la última, contada desde 1970.
    end: u64,
    previous: f32,
}

impl Track {
    /// Añade un bloque que acaba de terminar de llegar.
    fn push(&mut self, block: &[i16], now_ms: u64) {
        let step = (block.len() / BLOCK).max(1);
        let mut out = Vec::with_capacity(BLOCK);
        for group in block.chunks_exact(step) {
            let mean = group.iter().map(|&s| f32::from(s)).sum::<f32>() / step as f32 / 32_768.0;
            // La diferencia entre muestras resalta lo que distingue a una voz de otra.
            out.push(mean - self.previous);
            self.previous = mean;
        }
        let expected = self.end + out.len() as u64;
        let now = now_ms * PER_MS;
        if now.abs_diff(expected) > GAP_MS * PER_MS {
            let silent = now.saturating_sub(expected).min(KEPT as u64) as usize;
            self.samples.extend(std::iter::repeat_n(0.0, silent));
            self.end = now;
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
    pub fn heard(&self, block: &[i16], now_ms: u64) {
        self.lock().push(block, now_ms);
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
    fn confirmed(&self) -> bool {
        self.seen - self.since >= CONFIRMED_AFTER
    }

    fn again(&mut self, delay: i64, gain: f32, at: u64) {
        self.delay = delay;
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
}

impl EchoFilter {
    pub fn new(output: Reference) -> Self {
        Self {
            output,
            microphone: Track::default(),
            waiting: VecDeque::new(),
            speakers: None,
        }
    }

    /// Entra un bloque y sale el de hace medio segundo, en silencio si era eco. Nada mientras no lo haya.
    pub fn pass(&mut self, block: &[i16], now_ms: u64) -> Option<Vec<i16>> {
        self.microphone.push(block, now_ms);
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

    fn is_echo(&mut self, end: u64) -> bool {
        const MARGIN: u64 = (AROUND * BLOCK) as u64;
        let start = end - BLOCK as u64;
        let (from, to) = (start - MARGIN, end + MARGIN);
        // Lo que sonó, con sitio para el eco más adelantado y el más retrasado.
        let first = from - LATEST as u64;
        let output = self
            .output
            .lock()
            .between(first, to + EARLIEST.unsigned_abs());
        if level(&output).powi(2) < QUIET {
            return false;
        }
        let said = self.microphone.between(from, to);
        let sounded = |from: u64, len: usize, delay: i64| {
            let at = ((from - first) as i64 - delay).max(0) as usize;
            level(&output[at.min(output.len())..(at + len).min(output.len())])
        };
        let alike = likeness(&said, &output);
        let (likely, delay) = best(&alike, EARLIEST..=LATEST);
        let gain = |delay| level(&said) / sounded(from, said.len(), delay).max(f32::MIN_POSITIVE);
        self.speakers
            .take_if(|s| end.saturating_sub(s.seen) > REMEMBERED);
        if let Some(known) = &mut self.speakers {
            let near = (known.delay - SAME_DELAY)..=(known.delay + SAME_DELAY);
            let (still, close) = best(&alike, near);
            if still >= SAME_ECHO {
                known.again(close, gain(close), end);
            } else if likely >= ECHO && known.confirmed() {
                known.again(delay, gain(delay), end); // Windows entregó el audio con otro retraso
            } else if likely >= ECHO {
                self.speakers = None;
            }
        }
        if self.speakers.is_none() && likely >= ECHO {
            self.speakers = Some(Speakers {
                delay,
                gain: gain(delay),
                since: end,
                seen: end,
            });
        }
        let Some(known) = self.speakers.as_ref().filter(|s| s.confirmed()) else {
            return likely >= ECHO;
        };
        // Lo más fuerte que sonó entonces y un poco antes, por los rebotes de la sala.
        let loudest = (0..3)
            .map(|back| sounded(start - back * BLOCK as u64, BLOCK, known.delay))
            .fold(0.0, f32::max);
        let own = level(&self.microphone.between(start, end));
        own < OVER_ECHO * known.gain * loudest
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
        let reference = Reference::default();
        let mut filter = EchoFilter::new(reference.clone());
        let (output, microphone) = (pcm(output, 2), pcm(microphone, 3));
        let mut now = 1_700_000_000_000;
        let mut out = Vec::new();
        for (sounded, said) in output.chunks(OUT).zip(microphone.chunks(MIC)) {
            now += 100;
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
