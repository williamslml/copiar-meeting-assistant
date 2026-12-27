//! De la voz a la boca: elige la forma de los labios por la fuerza y el timbre de lo que se oye.
use super::rig::{Shape, SHAPES};
use super::sound::{self, Sound};
use super::Activity;

/// Por debajo de esta fuerza no hay voz.
const SILENCE: f32 = 0.004;
/// Lo que tarda la boca en abrirse, en cerrarse y en pasar de escuchar a hablar, en segundos.
const OPENING: f32 = 0.03;
const CLOSING: f32 = 0.04;
const TURNING: f32 = 0.35;
/// Lo que se promedia la forma que pide la voz: de una ventana a la siguiente cambia mucho más
/// deprisa que unos labios de verdad, y sin esto la boca tiembla.
const STEADY: f32 = 0.05;
/// Lo que una forma manda como mínimo antes de dar paso a otra: dos fotogramas.
const HOLD: f32 = 0.04;
/// Lo que se adelanta la voz que oye la boca, 64 ms: media ventana y lo que tardan los labios.
const AHEAD: usize = sound::WINDOW * 3 / 2;

/// Cuánto hay de cada forma, en el orden de [`Shape`]. Suman 1.
pub type Mix = [f32; SHAPES];

pub const CLOSED: Mix = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];

/// Las vocales: sus dos resonancias en Hz, cuánto varían de una voz a otra, y las formas por las que
/// pasa la boca según lo fuerte que suenan.
struct Vowel {
    formants: [f32; 2],
    spread: [f32; 2],
    path: &'static [(f32, Shape)],
}

/// Los labios solo se cierran en redondo con una u clara: floja, casi siempre es una consonante.
const SMALL_ROUND: &[(f32, Shape)] = &[(0.0, Shape::Closed), (0.7, Shape::Slight), (1.0, Shape::U)];

const VOWELS: [Vowel; 6] = [
    Vowel {
        formants: [720.0, 1420.0], // a
        spread: [0.24, 0.28],
        path: &[
            (0.0, Shape::Closed),
            (0.3, Shape::Slight),
            (0.6, Shape::Mid),
            (1.0, Shape::Open),
        ],
    },
    Vowel {
        formants: [460.0, 2150.0], // e
        spread: [0.24, 0.22],
        path: &[
            (0.0, Shape::Closed),
            (0.35, Shape::Slight),
            (1.0, Shape::Mid),
        ],
    },
    Vowel {
        formants: [300.0, 2500.0], // i
        spread: [0.24, 0.24],
        path: &[(0.0, Shape::Closed), (0.4, Shape::F), (1.0, Shape::I)],
    },
    Vowel {
        formants: [490.0, 1020.0], // o
        spread: [0.24, 0.24],
        path: &[
            (0.0, Shape::Closed),
            (0.4, Shape::Slight),
            (0.7, Shape::U),
            (1.0, Shape::O),
        ],
    },
    Vowel {
        formants: [320.0, 780.0], // u
        spread: [0.24, 0.26],
        path: SMALL_ROUND,
    },
    Vowel {
        formants: [340.0, 1600.0], // la u inglesa, más adelantada
        spread: [0.2, 0.13],
        path: SMALL_ROUND,
    },
];

/// La boca en un instante. Se mueve con [`Lips::follow`], una vez por fotograma.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lips {
    mix: Mix,
    /// La forma que pide la voz, ya promediada: hacia ella va `mix`.
    target: Mix,
    /// Lo que lleva mandando la forma principal, en segundos y hasta [`HOLD`].
    held: f32,
    /// La fuerza reciente de la voz: lo alto o bajo que suene no cambia cuánto se abre la boca.
    loudest: f32,
    talk: f32,
    /// Cuándo se movió por última vez, en el reloj de la interfaz.
    moved: Option<f64>,
}

impl Default for Lips {
    fn default() -> Self {
        Self {
            mix: CLOSED,
            target: CLOSED,
            held: HOLD,
            loudest: 0.05,
            talk: 0.0,
            moved: None,
        }
    }
}

impl Lips {
    /// Acerca la boca a lo que suena en el instante `time`, en segundos del reloj de la interfaz, el
    /// mismo de [`Scene::time`](super::Scene::time). `heard` es la voz que se está oyendo, PCM mono a
    /// 24 kHz, cortada con [`around`] para que los labios no lleguen tarde.
    /// Quien escucha no mueve los labios, aunque llegue voz.
    pub fn follow(&mut self, activity: Activity, heard: &[i16], time: f64) {
        // El tiempo se mide aquí: el `stable_dt` de egui no es el real si el fotograma anterior no
        // pidió repintar de inmediato, y la boca iría a media velocidad.
        let mut dt = 0.0;
        if time.is_finite() {
            dt = (time - self.moved.unwrap_or(time)).clamp(0.0, 1.0) as f32;
            self.moved = Some(time);
        }
        let speaking = activity == Activity::Speaking;
        let mut target = CLOSED;
        if speaking {
            let sound = sound::listen(heard);
            self.loudest = (self.loudest * (-dt / 4.0).exp())
                .max(sound.level)
                .max(0.03);
            target = shape(&sound, self.loudest);
        }
        approach(&mut self.target, &target, dt, STEADY);
        let time = if self.target[0] < self.mix[0] {
            OPENING
        } else {
            CLOSING
        };
        let mut next = self.mix;
        approach(&mut next, &self.target, dt, time);
        self.turn_to(next, dt);
        let talk = if speaking { 1.0 } else { 0.0 };
        self.talk += (talk - self.talk) * (1.0 - (-dt / TURNING).exp());
    }

    /// Pasa a esa mezcla, o se queda a las puertas si la forma que manda acaba de llegar: ninguna
    /// asoma un solo fotograma.
    fn turn_to(&mut self, next: Mix, dt: f32) {
        let lead = main_shape(&self.mix);
        self.held = (self.held + dt).min(HOLD);
        let mut step = 1.0_f32;
        if self.held < HOLD {
            for k in (0..SHAPES).filter(|k| next[*k] >= next[lead]) {
                let (now, then) = (self.mix[lead] - self.mix[k], next[k] - next[lead]);
                step = step.min(0.5 * now / (now + then).max(f32::EPSILON));
            }
        }
        for (now, to) in self.mix.iter_mut().zip(next) {
            *now += (to - *now) * step;
        }
        if main_shape(&self.mix) != lead {
            self.held = 0.0;
        }
    }

    /// Una boca quieta en esa forma, como si ya llevara un rato hablando.
    pub fn fixed(shape: Shape) -> Self {
        let mut mix = [0.0; SHAPES];
        mix[shape as usize] = 1.0;
        Self {
            mix,
            target: mix,
            talk: 1.0,
            ..Self::default()
        }
    }

    pub fn mix(&self) -> Mix {
        self.mix
    }

    /// De 0, escuchando, a 1, hablando; pasa de uno a otro poco a poco.
    pub fn talk(&self) -> f32 {
        self.talk
    }
}

/// La voz que hay que darle a [`Lips::follow`] cuando suena la muestra `now` de `voice`: la que
/// viene justo después, para que la boca vaya a la vez que el sonido. Tras la última, nada.
pub fn around(voice: &[i16], now: usize) -> &[i16] {
    let end = now.saturating_add(AHEAD);
    let start = end.saturating_sub(sound::WINDOW);
    &voice[start.min(voice.len())..end.min(voice.len())]
}

/// La forma que manda en la mezcla, por su número.
pub fn main_shape(mix: &Mix) -> usize {
    (1..SHAPES).fold(0, |best, k| if mix[k] > mix[best] { k } else { best })
}

fn approach(from: &mut Mix, to: &Mix, dt: f32, time: f32) {
    let step = 1.0 - (-dt / time).exp();
    for (now, to) in from.iter_mut().zip(to) {
        *now += (to - *now) * step;
    }
}

/// La forma de la boca para ese sonido, con `loudest` como la fuerza normal de esa voz.
fn shape(sound: &Sound, loudest: f32) -> Mix {
    let mut mix = [0.0; SHAPES];
    if sound.level <= SILENCE {
        return CLOSED;
    }
    let ramp = |from: f32, to: f32, x: f32| ((x - from) / (to - from)).clamp(0.0, 1.0);
    let loud = 20.0 * (sound.level / loudest).log10();
    // Una m o una n: suena menos que las vocales y casi solo la vibración de la voz.
    let body = 10.0 * (sound.body + 1e-9).log10();
    let hum = ramp(-9.0, -15.0, body) * ramp(-3.0, -7.0, loud);
    let force = ramp(-24.0, -5.0, loud) * (1.0 - hum);
    // Una f o una s: casi todo agudos.
    let hiss = ramp(0.12, 0.27, sound.hiss) * ramp(1.0, 0.5, sound.low);

    // Con una voz aguda, las dos resonancias de la o y la u se funden en una y la segunda que se
    // encuentra es otra. Se sabe porque casi no hay energía donde suenan la e y la i.
    let front = ramp(-36.0, -26.0, 10.0 * (sound.front + 1e-9).log10());
    let likely = VOWELS.each_ref().map(|v| {
        let away = |i: usize| ((sound.formants[i] / v.formants[i]).ln() / v.spread[i]).powi(2);
        let is_front = v.formants[1] > 1500.0;
        let second = if is_front { away(1) } else { away(1) * front };
        let weight = if is_front { front } else { 1.0 };
        weight * (-0.5 * (away(0) + second)).exp() + 1e-4
    });
    let total: f32 = likely.iter().sum();
    for (vowel, likely) in VOWELS.iter().zip(likely) {
        let amount = likely / total * (1.0 - hiss);
        for pair in vowel.path.windows(2) {
            let [(from, a), (to, b)] = [pair[0], pair[1]];
            if force <= to {
                let t = ramp(from, to, force);
                mix[a as usize] += amount * (1.0 - t);
                mix[b as usize] += amount * t;
                break;
            }
        }
    }
    let teeth = hiss * ramp(SILENCE, 2.0 * SILENCE, sound.level);
    mix[Shape::F as usize] += teeth;
    mix[Shape::Closed as usize] += hiss - teeth;
    mix
}
