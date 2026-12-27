//! El movimiento de la persona: una función pura de quién es, qué hace, su voz y el tiempo.
use super::lips::{Lips, Mix};
use super::rig::{Rig, Shape};
use super::{Activity, Persona, Scene};
use eframe::egui::Vec2;

/// Cómo está la persona en un instante. Las distancias van en píxeles de la foto.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub persona: Persona,
    /// Cuánto hay de cada forma de la boca.
    pub mouth: Mix,
    /// Párpados: 0 abiertos, 1 cerrados.
    pub blink: f32,
    /// Hacia dónde se desplaza el iris.
    pub gaze: Vec2,
    /// Desplazamiento de la cabeza entera, y lo que se adelanta además la cara al girarla.
    pub head: Vec2,
    pub turn: Vec2,
    /// Inclinación de la cabeza, en radianes.
    pub roll: f32,
    /// Cejas levantadas, de 0 a 1.
    pub brows: f32,
    /// Respiración, de 0 a 1.
    pub breath: f32,
}

/// Medidas por segundo de los movimientos de referencia.
const TRACK_RATE: f64 = 8.0;
/// Lo que dura un parpadeo, en segundos.
pub const BLINK: f64 = 0.3;

/// Número fijo entre 0 y 1 para cada índice: el azar de la animación, siempre el mismo.
fn hash(n: i64, salt: u32) -> f32 {
    let mut x = (n as u64 as u32)
        .wrapping_mul(0x9E37_79B1)
        .wrapping_add(salt.wrapping_mul(0x85EB_CA6B));
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

fn ease(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// Valor que deambula con suavidad entre -1 y 1, cambiando cada `period` segundos.
fn wander(t: f64, period: f64, salt: u32) -> f32 {
    let x = t / period;
    let i = x.floor();
    let f = ease((x - i) as f32);
    let (a, b) = (hash(i as i64, salt), hash(i as i64 + 1, salt));
    (a + (b - a) * f) * 2.0 - 1.0
}

/// Cierre de los párpados: a intervalos irregulares, baja rápido y sube más despacio. De vez en
/// cuando parpadea dos veces seguidas.
fn blink(t: f64, salt: u32) -> f32 {
    const PERIOD: f64 = 3.4;
    let one = |age: f64| {
        let x = (age / BLINK) as f32;
        match x {
            _ if !(0.0..1.0).contains(&x) => 0.0,
            _ if x < 0.3 => ease(x / 0.3),
            _ if x < 0.42 => 1.0,
            _ => 1.0 - ease((x - 0.42) / 0.58),
        }
    };
    let slot = (t / PERIOD).floor() as i64;
    [slot, slot - 1]
        .into_iter()
        .map(|k| {
            let age = t - (k as f64 + f64::from(hash(k, salt)) * 0.8) * PERIOD;
            let again = if hash(k, salt + 1) < 0.15 {
                one(age - BLINK * 1.2)
            } else {
                0.0
            };
            one(age).max(again)
        })
        .fold(0.0, f32::max)
}

/// La mirada va a saltos, como la de verdad: se queda en un punto y pasa al siguiente de golpe.
fn glance(t: f64, salt: u32) -> Vec2 {
    const HOLD: f64 = 1.3;
    let x = t / HOLD;
    let slot = x.floor();
    let to = |k: i64| {
        // Casi siempre mira a la cámara.
        if hash(k, salt) < 0.55 {
            return Vec2::ZERO;
        }
        Vec2::new(
            hash(k, salt + 1) * 2.0 - 1.0,
            (hash(k, salt + 2) * 2.0 - 1.0) * 0.5,
        )
    };
    let jump = ease((((x - slot) * HOLD / 0.07) as f32).min(1.0));
    let (from, to) = (to(slot as i64 - 1), to(slot as i64));
    from + (to - from) * jump
}

/// El movimiento de cabeza de referencia en ese instante: desplazamiento y grados. Se repite, pero
/// cada vuelta puede ir hacia el otro lado o del final al principio, para que no se reconozca.
fn track(track: &[[f32; 3]], t: f64, salt: u32) -> [f32; 3] {
    let Some(last) = track.len().checked_sub(1).filter(|last| *last > 0) else {
        return [0.0; 3];
    };
    let length = last as f64 / TRACK_RATE;
    let lap = (t / length).floor();
    let mut at = (t - lap * length) * TRACK_RATE;
    if hash(lap as i64, salt) < 0.5 {
        at = last as f64 - at;
    }
    let side = if hash(lap as i64, salt + 1) < 0.5 {
        -1.0
    } else {
        1.0
    };
    let i = (at.max(0.0) as usize).min(last - 1);
    let f = (at - i as f64).clamp(0.0, 1.0) as f32;
    let point = |k: usize| track[k.min(last)];
    let (a, b, c, d) = (
        point(i.saturating_sub(1)),
        point(i),
        point(i + 1),
        point(i + 2),
    );
    // Curva que pasa por las medidas sin esquinas (Catmull-Rom).
    let curve = |n: usize| {
        let (a, b, c, d) = (a[n], b[n], c[n], d[n]);
        b + 0.5 * f * (c - a + f * (2.0 * a - 5.0 * b + 4.0 * c - d + f * (3.0 * (b - c) + d - a)))
    };
    [curve(0) * side, curve(1), curve(2) * side]
}

/// La persona quieta: lo único que cambia es si habla o escucha.
fn still(scene: &Scene) -> Pose {
    let lips = match scene.activity {
        Activity::Speaking => Lips::fixed(Shape::Slight),
        Activity::Listening => Lips::default(),
    };
    Pose {
        persona: scene.persona,
        mouth: lips.mix(),
        blink: 0.0,
        gaze: Vec2::ZERO,
        head: Vec2::ZERO,
        turn: Vec2::ZERO,
        roll: 0.0,
        brows: 0.0,
        breath: 0.0,
    }
}

pub fn pose(scene: &Scene, rig: &Rig) -> Pose {
    if scene.reduced {
        return still(scene);
    }
    let t = if scene.time.is_finite() {
        scene.time
    } else {
        0.0
    };
    // Cada persona se mueve a su aire: si no, las dos parpadearían a la vez.
    let salt = match scene.persona {
        Persona::Woman => 110,
        Persona::Man => 470,
    };
    let talk = scene.lips.talk();
    let quiet = track(&rig.motion.listening, t, salt);
    let lively = track(&rig.motion.speaking, t, salt + 2);
    let [x, y, degrees] = [0, 1, 2].map(|n| quiet[n] + (lively[n] - quiet[n]) * talk);
    // Parte del movimiento medido es la cabeza que se desplaza y parte, la cara que gira.
    let turn = Vec2::new(x * 0.4, y * 0.45);
    let look = glance(t, salt + 4) * Vec2::new(3.2, 2.4) * (0.5 + 0.5 * talk);
    Pose {
        persona: scene.persona,
        mouth: scene.lips.mix(),
        blink: blink(t, salt + 8),
        // Los ojos compensan el giro: siguen mirando a quien tienen delante.
        gaze: (look - turn * 0.25).clamp(Vec2::splat(-4.5), Vec2::splat(4.5)),
        head: Vec2::new(
            x * 0.35 + wander(t, 3.7, salt + 10) * 1.6,
            y * 0.35 + wander(t, 2.9, salt + 11) * 1.0,
        ),
        turn,
        roll: (degrees * 0.65 + wander(t, 4.3, salt + 12) * 0.25).to_radians(),
        brows: ease(wander(t, 1.1, salt + 13).max(0.0)) * (0.25 + 0.75 * talk),
        breath: ((t * 1.6).sin() as f32 + 1.0) / 2.0,
    }
}
