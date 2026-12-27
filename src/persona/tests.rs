use super::compose::{layers, Layer, View};
use super::lips::{self, Mix, CLOSED};
use super::motion::{pose, Pose, BLINK};
use super::rig::{self, rig as rig_of, Images, Sheet, SHAPES};
use super::sound::{listen, RATE, WINDOW};
use super::*;
use crate::testing::{paint as frame, screen};
use eframe::egui::Pos2;
use image::RgbImage;
use std::sync::OnceLock;

const BOTH: [Persona; 2] = [Persona::Woman, Persona::Man];

fn scene(persona: Persona, lips: Lips, time: f64) -> Scene {
    let activity = if lips.talk() > 0.5 {
        Activity::Speaking
    } else {
        Activity::Listening
    };
    Scene {
        persona,
        activity,
        lips,
        time,
        reduced: false,
    }
}

fn quiet(persona: Persona, time: f64) -> Scene {
    scene(persona, Lips::default(), time)
}

fn talking(persona: Persona, time: f64) -> Scene {
    scene(persona, Lips::fixed(Shape::Mid), time)
}

fn pose_of(scene: &Scene) -> Pose {
    pose(scene, rig_of(scene.persona).unwrap())
}

/// Instantes repartidos por dos minutos, sin coincidir con el ritmo de ninguna animación.
fn moments() -> impl Iterator<Item = f64> {
    (0..12_000).map(|i| f64::from(i) * 0.0101)
}

fn still_pose(persona: Persona) -> Pose {
    pose_of(&Scene {
        reduced: true,
        ..quiet(persona, 0.0)
    })
}

/// Pinta la figura en una imagen, como lo haría la tarjeta gráfica: triángulos con la imagen de su
/// capa, cada uno encima de lo anterior.
fn render(images: &Images, pose: &Pose, view: &View) -> RgbImage {
    let under = RgbImage::new(view.size.x as u32, view.size.y as u32);
    let layers = layers(rig_of(pose.persona).unwrap(), view, pose);
    draw(images, &layers, &under)
}

/// Pinta esas capas encima de una imagen.
fn draw(images: &Images, layers: &[Layer], under: &RgbImage) -> RgbImage {
    let (width, height) = under.dimensions();
    let size = Vec2::new(width as f32, height as f32);
    let mut pixels: Vec<_> = under.pixels().map(|p| p.0.map(f32::from)).collect();
    for layer in layers {
        let sheet = match layer.sheet {
            Sheet::Room => &images.room,
            Sheet::Figure => &images.figure,
            Sheet::Mouths => &images.mouths,
            Sheet::Lids => &images.lids,
        };
        let texel = |x: i64, y: i64| {
            let x = x.clamp(0, i64::from(sheet.width()) - 1) as u32;
            let y = y.clamp(0, i64::from(sheet.height()) - 1) as u32;
            sheet.get_pixel(x, y).0.map(f32::from)
        };
        for triangle in layer.mesh.triangles() {
            let v = triangle.map(|i| layer.mesh.vertices[i as usize]);
            let edge = |p: Pos2, q: Pos2, x: f32, y: f32| {
                (q.x - p.x) * (y - p.y) - (q.y - p.y) * (x - p.x)
            };
            let area = edge(v[0].pos, v[1].pos, v[2].pos.x, v[2].pos.y);
            if area.abs() < 1e-6 {
                continue;
            }
            let bounds = Rect::from_points(&v.map(|v| v.pos))
                .intersect(Rect::from_min_size(Pos2::ZERO, size - Vec2::splat(0.01)));
            if bounds.is_negative() {
                continue;
            }
            for y in bounds.top() as u32..=bounds.bottom() as u32 {
                for x in bounds.left() as u32..=bounds.right() as u32 {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let w = [
                        edge(v[1].pos, v[2].pos, px, py) / area,
                        edge(v[2].pos, v[0].pos, px, py) / area,
                        edge(v[0].pos, v[1].pos, px, py) / area,
                    ];
                    // El borde común de dos triángulos es solo de uno, como en la tarjeta gráfica.
                    let inside = (0..3).all(|k| {
                        let (p, q) = (v[(k + 1) % 3].pos, v[(k + 2) % 3].pos);
                        w[k] > 0.0 || (w[k] == 0.0 && (p.y, p.x) < (q.y, q.x))
                    });
                    if !inside {
                        continue;
                    }
                    let blend = |f: &dyn Fn(usize) -> f32| (0..3).map(|k| w[k] * f(k)).sum::<f32>();
                    let u = blend(&|k| v[k].uv.x) * sheet.width() as f32 - 0.5;
                    let t = blend(&|k| v[k].uv.y) * sheet.height() as f32 - 0.5;
                    let opacity = blend(&|k| f32::from(v[k].color.a())) / 255.0;
                    let (fx, fy) = (u - u.floor(), t - t.floor());
                    let (cx, cy) = (u.floor() as i64, t.floor() as i64);
                    let mut color = [0.0; 4];
                    for (c, value) in color.iter_mut().enumerate() {
                        let row = |y: i64| texel(cx, y)[c] * (1.0 - fx) + texel(cx + 1, y)[c] * fx;
                        *value = (row(cy) * (1.0 - fy) + row(cy + 1) * fy) * opacity;
                    }
                    let pixel = &mut pixels[(y * width + x) as usize];
                    for c in 0..3 {
                        pixel[c] = color[c] + pixel[c] * (1.0 - color[3] / 255.0);
                    }
                }
            }
        }
    }
    RgbImage::from_fn(width, height, |x, y| {
        image::Rgb(pixels[(y * width + x) as usize].map(|v| v.round().clamp(0.0, 255.0) as u8))
    })
}

/// Las imágenes de la persona para verla en [`SIDE`] píxeles, preparadas una sola vez.
fn small_images(persona: Persona) -> &'static Images {
    static IMAGES: [OnceLock<Images>; 2] = [OnceLock::new(), OnceLock::new()];
    IMAGES[persona as usize]
        .get_or_init(|| Images::load(persona, rig::level(SIDE / 1254.0)).unwrap())
}

/// La persona entera, en un cuadrado de 418 píxeles: un tercio de la foto.
fn portrait(pose: &Pose) -> RgbImage {
    let images = small_images(pose.persona);
    let rig = rig_of(pose.persona).unwrap();
    let view = View::of(Rect::from_min_size(Pos2::ZERO, Vec2::splat(SIDE)), rig).unwrap();
    render(images, pose, &view)
}

const SIDE: f32 = 418.0;

/// Diferencia media entre dos imágenes en una zona, con las medidas en píxeles de la foto.
fn difference(a: &RgbImage, b: &RgbImage, zone: Rect) -> f32 {
    let scale = a.width() as f32 / 1254.0;
    let (mut sum, mut count) = (0.0, 0.0);
    for y in (zone.top() * scale) as u32..(zone.bottom() * scale) as u32 {
        for x in (zone.left() * scale) as u32..(zone.right() * scale) as u32 {
            for c in 0..3 {
                sum +=
                    (f32::from(a.get_pixel(x, y).0[c]) - f32::from(b.get_pixel(x, y).0[c])).abs();
                count += 1.0;
            }
        }
    }
    sum / count
}

/// Una vocal: la vibración de la garganta filtrada por sus resonancias.
fn vowel(formants: [f32; 3], pitch: f32, seconds: f32) -> Vec<i16> {
    let mut sound: Vec<f32> = Vec::new();
    let mut phase = 0.0;
    for _ in 0..(seconds * RATE) as usize {
        phase += pitch / RATE;
        let pulse = if phase >= 1.0 { 1.0 } else { 0.0 };
        phase = phase.fract();
        sound.push(pulse);
    }
    // El pulso de la garganta pierde fuerza en los agudos.
    let mut last = 0.0;
    for s in &mut sound {
        last = *s * 0.1 + last * 0.9;
        *s = last;
    }
    for formant in formants {
        let width = 60.0 + formant * 0.05;
        let r = (-std::f32::consts::PI * width / RATE).exp();
        let b = 2.0 * r * (std::f32::consts::TAU * formant / RATE).cos();
        let (mut one, mut two) = (0.0, 0.0);
        for s in &mut sound {
            let out = *s * (1.0 - r) + b * one - r * r * two;
            (one, two) = (out, one);
            *s = out;
        }
    }
    let peak = sound.iter().fold(1e-9_f32, |m, s| m.max(s.abs()));
    sound.iter().map(|s| (s / peak * 9000.0) as i16).collect()
}

const A: [f32; 3] = [780.0, 1350.0, 2700.0];
const E: [f32; 3] = [450.0, 2100.0, 2800.0];
const I: [f32; 3] = [290.0, 2450.0, 3100.0];
const O: [f32; 3] = [480.0, 950.0, 2600.0];
const U: [f32; 3] = [320.0, 750.0, 2500.0];

/// Ruido agudo y flojo, como el de una s.
fn hiss(seconds: f32) -> Vec<i16> {
    let mut seed = 1_u32;
    let mut last = 0.0;
    (0..(seconds * RATE) as usize)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (seed >> 16) as f32 / 32_768.0 - 1.0;
            let high = noise - last;
            last = noise;
            (high * 600.0) as i16
        })
        .collect()
}

/// La boca tras oír ese sonido entero, fotograma a fotograma.
fn mouths(pcm: &[i16]) -> Vec<Mix> {
    let mut lips = Lips::default();
    (WINDOW..=pcm.len())
        .step_by(RATE as usize / 30)
        .map(|end| {
            let time = end as f64 / f64::from(RATE);
            lips.follow(Activity::Speaking, &pcm[end - WINDOW..end], time);
            lips.mix()
        })
        .collect()
}

fn main_shape(mix: &Mix) -> Shape {
    Shape::ALL[lips::main_shape(mix)]
}

#[test]
fn each_held_vowel_gets_its_mouth_with_low_and_high_voices() {
    for pitch in [105.0, 150.0, 210.0] {
        for (name, formants, expected) in [
            ("a", A, Shape::Open),
            ("e", E, Shape::Mid),
            ("i", I, Shape::I),
            ("o", O, Shape::O),
            ("u", U, Shape::U),
        ] {
            let last = *mouths(&vowel(formants, pitch, 0.6)).last().unwrap();
            // Con una voz muy aguda la o y la u apenas se distinguen: basta con labios redondos.
            let close = |a: Shape, b: Shape| {
                let round = |s| matches!(s, Shape::O | Shape::U);
                a == b || pitch > 200.0 && round(a) && round(b)
            };
            assert!(
                close(main_shape(&last), expected),
                "{name} a {pitch} Hz: {last:?}"
            );
        }
    }
}

#[test]
fn a_hiss_shows_the_teeth_and_silence_closes_the_mouth() {
    let last = *mouths(&hiss(0.5)).last().unwrap();
    assert_eq!(main_shape(&last), Shape::F, "{last:?}");

    // Habla y calla: la boca se cierra y se queda cerrada, aunque quede un ruido de fondo mínimo.
    let mut sound = vowel(A, 120.0, 0.4);
    sound.extend((0..12_000).map(|i| if i % 2 == 0 { 40 } else { -40 }));
    let last = *mouths(&sound).last().unwrap();
    assert!(last[0] > 0.98, "{last:?}");
    assert_eq!(*mouths(&[0; 24_000]).last().unwrap(), CLOSED);
}

#[test]
fn a_hum_between_vowels_brings_the_lips_together() {
    // «ama»: la m suena a la mitad y sin nada por encima de la vibración de la garganta.
    let mut sound = vowel(A, 120.0, 0.6);
    let open = mouths(&sound).last().unwrap()[Shape::Open as usize];
    let hum =
        (0..4800).map(|i| (900.0 * (std::f32::consts::TAU * 220.0 * i as f32 / RATE).sin()) as i16);
    sound.extend(hum);
    let last = *mouths(&sound).last().unwrap();
    assert!(open > 0.9 && last[0] > 0.8, "{last:?}");
}

#[test]
fn the_mouth_moves_at_the_same_time_as_the_voice() {
    let voice = vowel(A, 120.0, 0.5);
    let mut sound = vec![0; 12_000];
    sound.extend(&voice);
    sound.extend([0; 12_000]);
    // Cuánto después de ese instante está la boca a medio abrir o a medio cerrar, en milisegundos.
    let late = |from: usize, open: bool| {
        let mut lips = Lips::default();
        (0..sound.len())
            .step_by(120)
            .find(|now| {
                let time = *now as f64 / f64::from(RATE);
                lips.follow(Activity::Speaking, around(&sound, *now), time);
                *now + 2400 >= from && (lips.mix()[0] < 0.5) == open
            })
            .map_or(f32::MAX, |now| (now as f32 - from as f32) / RATE * 1000.0)
    };
    let (opens, closes) = (late(12_000, true), late(12_000 + voice.len(), false));
    assert!(
        opens.abs() <= 40.0 && closes.abs() <= 90.0,
        "abre a los {opens} ms y cierra a los {closes} ms"
    );
}

/// Con el reloj y los repintados de egui, como en la ventana: un fotograma cada 33 ms, pedido con
/// `request_repaint_after`, que no cuenta como repintado inmediato.
#[test]
fn at_the_pace_of_the_window_the_mouth_still_arrives_on_time() {
    let mut sound = vec![0; 12_000];
    sound.extend(vowel(A, 120.0, 0.5));
    sound.extend([0; 12_000]);
    // La voz empieza a los 0,5 s y acaba al segundo; el primer fotograma, en cualquier momento.
    for first in [0.0, 0.008, 0.016, 0.025] {
        let ctx = egui::Context::default();
        let mut lips = Lips::default();
        let mut turns = Vec::new();
        for i in 0..45 {
            let input = egui::RawInput {
                time: Some(first + f64::from(i) * FRAME.as_secs_f64()),
                ..screen(Vec2::splat(100.0))
            };
            frame(&ctx, input, |ui| {
                let time = ui.input(|i| i.time);
                let was_open = lips.mix()[0] < 0.5;
                let now = (time * f64::from(RATE)) as usize;
                lips.follow(Activity::Speaking, around(&sound, now), time);
                if (lips.mix()[0] < 0.5) != was_open {
                    turns.push(time);
                }
                ui.ctx().request_repaint_after(FRAME);
            });
        }
        let [opens, closes] = turns[..] else {
            panic!("se abre y se cierra una vez: {turns:?}");
        };
        let late = [opens - 0.5, closes - 1.0].map(|s| s * 1000.0);
        assert!(
            late[0].abs() <= 40.0 && late[1].abs() <= 90.0,
            "abre y cierra a los {late:?} ms"
        );
    }
}

#[test]
fn when_the_voice_runs_out_there_is_nothing_left_to_hear() {
    let voice: Vec<i16> = (0..3000).collect();
    assert_eq!(around(&voice, 0).len(), WINDOW);
    assert!(around(&voice, 0)[0] >= 0 && around(&voice, 1000)[0] >= 1000);
    assert!(around(&voice, 1500).len() < WINDOW);
    for (voice, now) in [(&voice[..], 3000), (&voice, usize::MAX), (&[], 0)] {
        assert!(around(voice, now).is_empty());
    }
}

/// Sílabas cortas y distintas, como al hablar seguido: una vocal con su principio y su final
/// suaves, y entre vocales una s, una m o casi nada.
fn chatter() -> Vec<i16> {
    let hum = (0..1300)
        .map(|i| (900.0 * (std::f32::consts::TAU * 220.0 * i as f32 / RATE).sin()) as i16)
        .collect::<Vec<_>>();
    let consonants = [hiss(0.05), hum, vec![0; 900]];
    let vowels = [A, I, O, E, U, E, A, O, I];
    let mut speech = Vec::new();
    for i in 0..60 {
        let seconds = 0.07 + 0.015 * (i * 7 % 5) as f32;
        let sound = vowel(
            vowels[i % vowels.len()],
            115.0 + (i * 5 % 40) as f32,
            seconds,
        );
        let long = sound.len() as f32;
        speech.extend(sound.iter().enumerate().map(|(n, s)| {
            let edge = (std::f32::consts::PI * n as f32 / long).sin().sqrt();
            (f32::from(*s) * edge) as i16
        }));
        speech.extend(&consonants[i * 2 % 3]);
    }
    speech
}

#[test]
fn with_fast_speech_the_mouth_does_not_tremble() {
    let mixes = mouths(&chatter());
    let shapes: Vec<Shape> = mixes.iter().map(main_shape).collect();
    let runs: Vec<&[Shape]> = shapes.chunk_by(|a, b| a == b).collect();
    let changes = (runs.len() - 1) as f32 / (mixes.len() as f32 / 30.0);
    // Ni tiembla ni se queda quieta.
    assert!(
        (4.0..=10.0).contains(&changes),
        "{changes} formas por segundo"
    );
    // La primera es la boca cerrada de antes de hablar, y la última se corta al acabar.
    let brief = runs[1..runs.len() - 1]
        .iter()
        .filter(|r| r.len() < 2)
        .count();
    assert_eq!(brief, 0, "formas de un solo fotograma: {runs:?}");
    for shape in [Shape::Closed, Shape::I, Shape::F] {
        assert!(shapes.contains(&shape), "nunca pone {shape:?}");
    }
}

#[test]
fn how_loud_the_voice_is_does_not_change_the_mouth_but_a_soft_syllable_opens_less() {
    let voice = vowel(A, 120.0, 0.5);
    let softer = |by: i16| voice.iter().map(|s| s / by).collect::<Vec<_>>();
    let open = |pcm: &[i16]| mouths(pcm).last().unwrap()[Shape::Open as usize];
    assert!((open(&voice) - open(&softer(2))).abs() < 0.1);
    let mut sound = voice.clone();
    sound.extend(softer(5));
    assert!(open(&sound) < open(&voice) - 0.3);
}

#[test]
fn the_mouth_never_jumps_and_is_always_a_whole_mix() {
    let mut speech = Vec::new();
    for formants in [A, U, I, O, E, A] {
        speech.extend(vowel(formants, 130.0, 0.12));
        speech.extend(hiss(0.06));
    }
    let mixes = mouths(&speech);
    for pair in mixes.windows(2) {
        let change: f32 = (0..SHAPES)
            .map(|k| (pair[0][k] - pair[1][k]).abs())
            .sum::<f32>()
            / 2.0;
        assert!(change < 0.55, "salta: {pair:?}");
    }
    for mix in &mixes {
        assert!(
            (mix.iter().sum::<f32>() - 1.0).abs() < 1e-3 && mix.iter().all(|w| *w >= 0.0),
            "{mix:?}"
        );
    }
    let used = |shape: Shape| mixes.iter().any(|m| main_shape(m) == shape);
    assert!(
        used(Shape::Open) && used(Shape::U) && used(Shape::F),
        "siempre la misma boca"
    );
}

#[test]
fn whoever_listens_keeps_the_lips_still_even_if_there_is_sound() {
    let voice = vowel(A, 120.0, 0.2);
    let mut lips = Lips::default();
    for i in 0..60 {
        lips.follow(Activity::Listening, &voice, f64::from(i) / 30.0);
        assert_eq!((lips.mix(), lips.talk()), (CLOSED, 0.0));
    }
    // Y al dejar de hablar pasa a escuchar poco a poco, sin un salto de la cabeza.
    let mut lips = Lips::fixed(Shape::Open);
    for time in [0.0, 1.0 / 30.0] {
        lips.follow(Activity::Listening, &[], time);
    }
    assert!(lips.talk() > 0.85 && lips.talk() < 1.0);
}

#[test]
fn odd_sounds_do_not_break_the_mouth() {
    let loud = vec![i16::MIN; 5000];
    for pcm in [&[][..], &[7], &[0; 300], &loud, &hiss(0.01)] {
        let mut lips = Lips::default();
        for time in [0.03, 0.03, -1.0, f64::NAN, f64::INFINITY, 1e300, 0.0, 0.1] {
            lips.follow(Activity::Speaking, pcm, time);
            assert!(
                lips.mix().iter().all(|w| (0.0..=1.0).contains(w)),
                "{:?}",
                lips.mix()
            );
            assert!((0.0..=1.0).contains(&lips.talk()));
        }
    }
    // Un instante que no vale no deja la boca parada.
    let mut lips = Lips::default();
    for time in [0.0, f64::NAN, 0.5] {
        lips.follow(Activity::Speaking, &vowel(A, 120.0, 0.05), time);
    }
    assert!(lips.mix()[0] < 0.5, "{:?}", lips.mix());
    let sound = listen(&loud);
    assert!(sound.level > 0.9 && sound.formants.iter().all(|f| f.is_finite()));
}

#[test]
fn at_rest_it_is_the_photo_without_a_trace_of_the_layers() {
    for persona in BOTH {
        let rest = portrait(&still_pose(persona));
        // Con la boca cerrada casi del todo se pinta el recorte de la boca: no se debe ver.
        let mut almost = still_pose(persona);
        almost.mouth[0] = 0.994;
        almost.mouth[1] = 0.006;
        let face = rig::rect(rig_of(persona).unwrap().mouth.rect);
        let patched = portrait(&almost);
        let trace = difference(&rest, &patched, face);
        assert!(
            trace < 1.5,
            "{persona:?}: se nota el recorte de la boca, {trace}"
        );
        // Y lo mismo al empezar a cerrar los ojos.
        let mut almost = still_pose(persona);
        almost.blink = 0.01;
        let eyes = rig::rect(rig_of(persona).unwrap().eyes.rect);
        let trace = difference(&rest, &portrait(&almost), eyes);
        assert!(
            trace < 1.5,
            "{persona:?}: se nota el recorte de los ojos, {trace}"
        );
    }
}

#[test]
fn every_mouth_looks_different_and_changes_nothing_else() {
    for persona in BOTH {
        let mouth = rig::rect(rig_of(persona).unwrap().mouth.rect);
        let shot = |shape: Shape| {
            portrait(&Pose {
                mouth: Lips::fixed(shape).mix(),
                ..still_pose(persona)
            })
        };
        let shots = Shape::ALL.map(shot);
        for (i, a) in shots.iter().enumerate() {
            for b in &shots[..i] {
                assert!(
                    difference(a, b, mouth) > 0.8,
                    "{persona:?}: dos bocas iguales"
                );
            }
            // Los ojos y el pelo ni se enteran.
            let above = Rect::from_min_max(Pos2::ZERO, Pos2::new(1254.0, mouth.top()));
            assert_eq!(difference(a, &shots[0], above), 0.0, "{persona:?}");
        }
    }
}

/// De qué forma son los dientes que se ven: el interior se pinta al final, en ocho filas, y se mira el
/// centro de la sexta, que es de los de abajo.
fn teeth_of(rig: &rig::Rig, mouth: &Layer) -> usize {
    let [left, right] = rig.mouth.corners;
    let width = right - left + 1;
    let vertices = &mouth.mesh.vertices;
    let uv = vertices[vertices.len() - 3 * width + width / 2].uv;
    (uv.y * 2.0) as usize * 4 + (uv.x * 4.0) as usize
}

#[test]
fn between_two_mouths_only_one_set_of_teeth_shows() {
    let teeth = [Shape::Slight, Shape::Mid, Shape::Open, Shape::I, Shape::F];
    for persona in BOTH {
        let rig = rig_of(persona).unwrap();
        let view = View::of(Rect::from_min_size(Pos2::ZERO, Vec2::splat(SIDE)), rig).unwrap();
        let mouth_of = |mix: Mix| {
            let pose = Pose {
                mouth: mix,
                ..still_pose(persona)
            };
            let mouth = layers(rig, &view, &pose).swap_remove(2);
            assert_eq!(mouth.sheet, Sheet::Mouths);
            mouth
        };
        let [left, right] = rig.mouth.corners;
        let width = right - left + 1;
        // El interior se pinta al final: cuatro filas para los dientes de arriba y cuatro para los de abajo.
        let inside = 8 * width;
        let skin = mouth_of(Lips::fixed(Shape::Mid).mix()).mesh.vertices.len() - inside;
        for a in teeth {
            for b in teeth.into_iter().filter(|b| *b != a) {
                let mut mix = [0.0; SHAPES];
                (mix[a as usize], mix[b as usize]) = (0.4, 0.6);
                let mouth = mouth_of(mix);
                let vertices = &mouth.mesh.vertices;
                assert_eq!(vertices.len(), 2 * skin + inside, "{a:?}-{b:?}");
                let center = vertices[vertices.len() - 3 * width + width / 2];
                assert_eq!(teeth_of(rig, &mouth), b as usize, "{persona:?} {a:?}-{b:?}");
                assert!(center.color.a() > 230, "{persona:?} {a:?}-{b:?}");
            }
        }
    }
}

#[test]
fn the_teeth_change_without_a_jump_between_frames() {
    let mixes = mouths(&chatter());
    for persona in BOTH {
        // Solo la boca, a un sexto del tamaño de la foto: basta para la diferencia media.
        let images = small_images(persona);
        let scale = SIDE / 1254.0 / 2.0;
        let rig = rig_of(persona).unwrap();
        let mouth = rig::rect(rig.mouth.rect);
        let view = View {
            corner: mouth.min,
            scale,
            origin: Pos2::ZERO,
            size: (mouth.size() * scale).floor(),
        };
        // Lo de debajo no cambia de un fotograma a otro: se pinta una vez.
        let rest = render(images, &still_pose(persona), &view);
        let mouth_of = |mouth: Mix| {
            let pose = Pose {
                mouth,
                ..still_pose(persona)
            };
            let mut layers = layers(rig, &view, &pose);
            layers.retain(|l| l.sheet == Sheet::Mouths);
            layers
        };
        let shot = |mouth: Mix| draw(images, &mouth_of(mouth), &rest);
        let change = |a: &RgbImage, b: &RgbImage| {
            let sum: f32 = a
                .iter()
                .zip(b.iter())
                .map(|(a, b)| f32::from(a.abs_diff(*b)))
                .sum();
            sum / a.len() as f32
        };
        let widest = change(&shot(CLOSED), &shot(Lips::fixed(Shape::Open).mix()));
        // Solo puede saltar donde cambian los dientes, o donde aparecen o se van.
        let teeth = |mouth: Mix| mouth_of(mouth).last().map(|l| teeth_of(rig, l));
        let changes: Vec<_> = mixes[..90]
            .windows(2)
            .filter(|m| teeth(m[0]) != teeth(m[1]))
            .collect();
        assert!(changes.len() > 5, "{persona:?}: {} cambios", changes.len());
        let step = changes
            .iter()
            .map(|m| change(&shot(m[0]), &shot(m[1])))
            .fold(0.0, f32::max);
        assert!(step < widest * 0.5, "{persona:?}: salta {step} de {widest}");
    }
}

#[test]
fn the_edges_of_the_mouth_patch_do_not_show() {
    for persona in BOTH {
        let mouth = rig::rect(rig_of(persona).unwrap().mouth.rect);
        let rest = portrait(&still_pose(persona));
        for shape in Shape::ALL {
            let shot = portrait(&Pose {
                mouth: Lips::fixed(shape).mix(),
                ..still_pose(persona)
            });
            // Justo por dentro del borde del recorte, la imagen es casi la de la foto.
            for edge in [
                Rect::from_min_size(mouth.min, Vec2::new(mouth.width(), 10.0)),
                Rect::from_min_size(
                    mouth.left_bottom() - Vec2::new(0.0, 10.0),
                    Vec2::new(mouth.width(), 10.0),
                ),
                Rect::from_min_size(mouth.min, Vec2::new(10.0, mouth.height())),
                Rect::from_min_size(
                    mouth.right_top() - Vec2::new(10.0, 0.0),
                    Vec2::new(10.0, mouth.height()),
                ),
            ] {
                let step = difference(&rest, &shot, edge);
                assert!(
                    step < 2.0,
                    "{persona:?} {shape:?}: el borde se nota, {step}"
                );
            }
        }
    }
}

#[test]
fn it_blinks_at_irregular_intervals() {
    for persona in BOTH {
        let mut starts = Vec::new();
        let mut closed = false;
        for t in moments() {
            let now = pose_of(&quiet(persona, t)).blink > 0.5;
            if now && !closed {
                starts.push(t);
            }
            closed = now;
        }
        assert!(
            starts.len() > 20 && starts.len() < 60,
            "{} parpadeos en dos minutos",
            starts.len()
        );
        let gaps: Vec<f64> = starts.windows(2).map(|w| w[1] - w[0]).collect();
        let (short, long) = gaps
            .iter()
            .fold((f64::MAX, 0.0_f64), |(a, b), g| (a.min(*g), b.max(*g)));
        assert!(long - short > 2.0, "siempre cada {short}–{long} s");
        // Cada parpadeo llega a cerrar el ojo del todo.
        let reach = |start: f64| {
            (0..30)
                .map(move |i| pose_of(&quiet(persona, start + f64::from(i) * BLINK / 30.0)).blink)
        };
        assert!(starts.iter().all(|s| reach(*s).fold(0.0, f32::max) > 0.99));
    }
    let blinks = |persona| -> Vec<bool> {
        moments()
            .map(|t| pose_of(&quiet(persona, t)).blink > 0.5)
            .collect()
    };
    assert_ne!(
        blinks(Persona::Woman),
        blinks(Persona::Man),
        "parpadean a la vez"
    );
}

#[test]
fn closed_eyes_hide_the_whites() {
    for persona in BOTH {
        let rig = rig_of(persona).unwrap();
        let shut = portrait(&Pose {
            blink: 1.0,
            ..still_pose(persona)
        });
        let open = portrait(&still_pose(persona));
        for eye in &rig.eyes.each {
            let points = eye.upper.iter().chain(&eye.lower).map(|p| Pos2::from(*p));
            let inside =
                Rect::from_points(&points.collect::<Vec<_>>()).shrink2(Vec2::new(8.0, 8.0));
            assert!(difference(&open, &shut, inside) > 15.0, "{persona:?}");
        }
    }
}

#[test]
fn listening_looks_different_from_speaking() {
    for persona in BOTH {
        let path = |scene: fn(Persona, f64) -> Scene, f: fn(&Pose) -> f32| -> f32 {
            let values: Vec<f32> = moments()
                .step_by(10)
                .map(|t| f(&pose_of(&scene(persona, t))))
                .collect();
            values.windows(2).map(|w| (w[1] - w[0]).abs()).sum()
        };
        // Al hablar mueve más las cejas y los ojos; al escuchar, la boca está cerrada.
        assert!(path(talking, |p| p.brows) > path(quiet, |p| p.brows) * 1.5);
        assert!(path(talking, |p| p.gaze.x) > path(quiet, |p| p.gaze.x));
        assert!(moments()
            .step_by(50)
            .all(|t| pose_of(&quiet(persona, t)).mouth == CLOSED));
        // Y de vez en cuando asiente: la cara baja y vuelve en menos de un segundo.
        let nods = moments()
            .step_by(20)
            .filter(|t| {
                let y = |t: f64| {
                    let p = pose_of(&quiet(persona, t));
                    p.head.y + p.turn.y
                };
                y(*t) - y(t - 0.6) > 5.0 && y(*t) - y(t + 0.6) > 5.0
            })
            .count();
        assert!(nods > 0, "{persona:?} nunca asiente");
    }
}

#[test]
fn it_breathes_and_moves_all_the_time_but_little_and_without_jumps() {
    for persona in BOTH {
        for scene in [quiet, talking] {
            let frames: Vec<Pose> = (0..3600)
                .map(|i| pose_of(&scene(persona, f64::from(i) / 30.0)))
                .collect();
            let range = |f: fn(&Pose) -> f32| {
                let (low, high) = frames
                    .iter()
                    .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(f(p)), b.max(f(p))));
                high - low
            };
            assert!(range(|p| p.breath) > 0.9, "no respira");
            assert!(
                range(|p| p.roll) > 0.01 && range(|p| p.head.x) > 3.0,
                "la cabeza no se mueve"
            );
            assert!(range(|p| p.gaze.x) > 2.0, "los ojos no se mueven");
            for p in &frames {
                assert!(
                    p.roll.abs() < 0.09 && p.head.length() < 22.0 && p.turn.length() < 24.0,
                    "{p:?}"
                );
            }
            for pair in frames.windows(2) {
                let step = (pair[1].head - pair[0].head + pair[1].turn - pair[0].turn).length();
                assert!(step < 8.0, "la cabeza salta {step} px");
                assert!((pair[1].roll - pair[0].roll).abs() < 0.02);
            }
        }
    }
}

#[test]
fn the_room_and_the_edges_stay_put_while_the_person_moves() {
    for persona in BOTH {
        let rest = portrait(&still_pose(persona));
        let moved = Pose {
            head: Vec2::new(12.0, 8.0),
            turn: Vec2::new(12.0, 8.0),
            roll: 0.05,
            breath: 1.0,
            ..still_pose(persona)
        };
        let moved = portrait(&moved);
        let zone =
            |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
        for still in [
            zone(0.0, 0.0, 200.0, 700.0),
            zone(1060.0, 0.0, 190.0, 690.0),
            zone(0.0, 1249.0, 1250.0, 4.0),
        ] {
            assert!(
                difference(&rest, &moved, still) < 0.2,
                "{persona:?} {still:?}"
            );
        }
        assert!(difference(&rest, &moved, zone(450.0, 300.0, 380.0, 400.0)) > 4.0);
    }
}

#[test]
fn with_reduced_motion_it_stays_still_and_only_tells_speaking_from_listening() {
    for persona in BOTH {
        let still = |scene: Scene| {
            pose_of(&Scene {
                reduced: true,
                ..scene
            })
        };
        let first = still(talking(persona, 0.0));
        for t in moments().step_by(97) {
            assert_eq!(still(talking(persona, t)), first, "se mueve a los {t} s");
        }
        assert_ne!(still(quiet(persona, 3.0)).mouth, first.mouth);
    }
}

/// Lo que la app pinta en un fotograma con la persona en ese recuadro, y cuándo pide el siguiente.
fn shown(
    ctx: &egui::Context,
    rect: Rect,
    scene: &Scene,
) -> (Vec<egui::epaint::ClippedShape>, Duration) {
    let paint = || {
        frame(ctx, screen(Vec2::splat(800.0)), |ui| {
            show(ui, rect, scene, "", Lang::Es);
        })
    };
    // Los dos primeros fotogramas de una ventana siempre piden otro: cuenta el tercero.
    paint();
    paint();
    let output = paint();
    let wait = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    (output.shapes, wait)
}

/// Pinta hasta que las imágenes están preparadas.
fn wait_for_images(ctx: &egui::Context, rect: Rect, scene: &Scene) {
    let start = std::time::Instant::now();
    let ready = |shape: &egui::epaint::ClippedShape| matches!(shape.shape, egui::Shape::Mesh(_));
    while !shown(ctx, rect, scene).0.iter().any(ready) {
        assert!(
            start.elapsed() < Duration::from_secs(120),
            "las imágenes no llegan"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn while_the_images_load_the_box_is_plain_and_the_app_does_not_wait() {
    let ctx = egui::Context::default();
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(96.0));
    let scene = talking(Persona::Woman, 1.0);
    let (shapes, _) = shown(&ctx, rect, &scene);
    assert!(shapes
        .iter()
        .any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.rect == rect)));
    wait_for_images(&ctx, rect, &scene);
    // Al cambiar de tamaño se sigue viendo con las que había, sin volver al recuadro vacío.
    let larger = Rect::from_min_size(Pos2::ZERO, Vec2::splat(300.0));
    let (shapes, _) = shown(&ctx, larger, &scene);
    assert!(shapes
        .iter()
        .any(|s| matches!(s.shape, egui::Shape::Mesh(_))));
}

#[test]
fn the_memory_of_the_images_is_released_and_they_come_back_if_needed() {
    let ctx = egui::Context::default();
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(96.0));
    let used = || {
        let textures = ctx.tex_manager();
        let textures = textures.read();
        textures
            .allocated()
            .filter(|(_, t)| t.name.starts_with("persona-"))
            .count()
    };
    for persona in BOTH {
        wait_for_images(&ctx, rect, &talking(persona, 1.0));
    }
    assert_eq!(used(), 8, "cuatro imágenes por persona");
    release(&ctx);
    assert_eq!(used(), 0);
    release(&ctx);

    // Soltarlas mientras se preparan tampoco las deja en la memoria.
    let images = Images::load(Persona::Woman, 0.1).unwrap();
    rig::keep(&ctx, Persona::Woman, 0.1, &images);
    assert_eq!(used(), 0);
    let scene = talking(Persona::Woman, 1.0);
    wait_for_images(&ctx, rect, &scene);
    assert_eq!(used(), 4);
}

#[test]
fn nothing_is_drawn_outside_its_box_and_the_box_is_always_full() {
    let ctx = egui::Context::default();
    for persona in BOTH {
        let small = Rect::from_min_size(Pos2::ZERO, Vec2::splat(96.0));
        wait_for_images(&ctx, small, &talking(persona, 2.0));
    }
    for side in [96.0, 360.0, 720.0] {
        for size in [
            Vec2::splat(side),
            Vec2::new(side, side * 9.0 / 16.0),
            Vec2::new(side * 0.6, side),
            Vec2::new(side, side * 0.3),
        ] {
            let rect = Rect::from_min_size(Pos2::new(40.0, 30.0), size);
            for persona in BOTH {
                let (shapes, _) = shown(&ctx, rect, &talking(persona, 2.0));
                let meshes: Vec<_> = shapes
                    .iter()
                    .filter(|s| matches!(s.shape, egui::Shape::Mesh(_)))
                    .collect();
                assert!(meshes.len() >= 3, "fondo, figura y boca");
                assert!(meshes.iter().all(|m| rect.contains_rect(m.clip_rect)));
                let egui::Shape::Mesh(room) = &meshes[0].shape else {
                    unreachable!()
                };
                assert!(room.calc_bounds().contains_rect(rect), "{size:?}");
                // La habitación no se estira ni se enseña más allá de su borde.
                assert!(
                    room.vertices
                        .iter()
                        .all(|v| (-1e-4..=1.0001).contains(&v.uv.x)
                            && (-1e-4..=1.0001).contains(&v.uv.y)),
                    "{size:?}"
                );
            }
        }
    }
}

#[test]
fn the_whole_face_fits_in_square_and_widescreen_boxes() {
    for persona in BOTH {
        let body = rig::body(persona);
        for size in [
            Vec2::splat(300.0),
            Vec2::new(640.0, 360.0),
            Vec2::new(300.0, 400.0),
        ] {
            let view = View::of(
                Rect::from_min_size(Pos2::ZERO, size),
                rig_of(persona).unwrap(),
            )
            .unwrap();
            let seen = Rect::from_min_size(view.corner, size / view.scale);
            let head = Rect::from_center_size(body.face - Vec2::new(0.0, 30.0), body.head * 2.0);
            assert!(seen.contains_rect(head), "{persona:?} {size:?}: {seen:?}");
        }
    }
}

/// Casi cuadrados, los límites del recorte son iguales y el redondeo los puede cruzar: `clamp` se cerraría.
#[test]
fn almost_square_boxes_never_break_it_or_show_beyond_the_photo() {
    for persona in BOTH {
        let rig = rig_of(persona).unwrap();
        let photo = Rect::from_min_max(
            Pos2::new(rig.room[0], 0.0),
            Pos2::new(rig.room[1], rig.size),
        )
        .expand(0.01);
        for height in 90..=900 {
            for width in height..=height * 113 / 100 {
                let size = Vec2::new(width as f32, height as f32);
                let view = View::of(Rect::from_min_size(Pos2::ZERO, size), rig).unwrap();
                let seen = Rect::from_min_size(view.corner, size / view.scale);
                assert!(photo.contains_rect(seen), "{persona:?} {size:?}: {seen:?}");
            }
        }
    }
}

#[test]
fn it_only_asks_for_frames_while_it_moves_and_at_most_thirty_a_second() {
    let ctx = egui::Context::default();
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(200.0));
    let moving = talking(Persona::Woman, 1.0);
    assert_eq!(shown(&ctx, rect, &moving).1, FRAME);
    assert!(FRAME >= Duration::from_millis(33));
    let still = Scene {
        reduced: true,
        ..moving
    };
    let (_, wait) = shown(&ctx, rect, &still);
    assert!(
        wait > Duration::from_secs(1),
        "quieta y pide fotogramas: {wait:?}"
    );
    // Tampoco si no se ve.
    let away = Rect::from_min_size(Pos2::new(5000.0, 0.0), Vec2::splat(200.0));
    assert!(shown(&ctx, away, &moving).1 > Duration::from_secs(1));
}

#[test]
fn odd_boxes_and_times_do_not_break_it() {
    let ctx = egui::Context::default();
    let boxes = [
        Rect::ZERO,
        Rect::from_min_size(Pos2::ZERO, Vec2::new(0.4, 300.0)),
        Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, -5.0)),
        Rect::NOTHING,
        Rect::NAN,
        Rect::from_min_size(Pos2::ZERO, Vec2::new(f32::INFINITY, 100.0)),
        Rect::from_min_size(Pos2::new(1e6, 1e6), Vec2::splat(1.0)),
        Rect::from_min_size(Pos2::ZERO, Vec2::splat(4000.0)),
        Rect::from_min_size(Pos2::ZERO, Vec2::new(3000.0, 2.0)),
    ];
    for rect in boxes {
        for time in [f64::NAN, f64::INFINITY, -50.0, 0.0, 1e12] {
            for persona in BOTH {
                let scene = talking(persona, time);
                if let Some(view) = View::of(rect, rig_of(persona).unwrap()) {
                    for layer in layers(rig_of(persona).unwrap(), &view, &pose_of(&scene)) {
                        assert!(layer.mesh.is_valid());
                        assert!(layer
                            .mesh
                            .vertices
                            .iter()
                            .all(|v| v.pos.is_finite() && v.uv.is_finite()));
                    }
                }
                shown(&ctx, rect, &scene);
            }
        }
    }
}

#[test]
fn the_images_are_small_and_say_they_were_made_with_ai() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/persona");
    let mut total = 0;
    for who in ["woman", "man"] {
        for file in std::fs::read_dir(folder.join(who)).unwrap() {
            let path = file.unwrap().path();
            let bytes = std::fs::read(&path).unwrap();
            total += bytes.len();
            if path.extension().is_some_and(|e| e != "json") {
                let says = |text: &str| bytes.windows(text.len()).any(|w| w == text.as_bytes());
                assert!(says("trainedAlgorithmicMedia"), "{path:?}");
                assert!(
                    !says("Exif"),
                    "{path:?} lleva datos de la cámara o del equipo"
                );
            }
        }
    }
    assert!(total <= 3 * 1024 * 1024, "{total} bytes");
}

#[test]
fn the_smallest_and_largest_sizes_use_images_of_their_size() {
    for (needed, expected) in [
        (0.0, 0.0625),
        (96.0 / 1254.0, 0.088),
        (0.5, 0.5),
        (0.9, 1.0),
        (3.0, 1.0),
    ] {
        assert!(
            (rig::level(needed) - expected).abs() < 0.01,
            "{needed}: {}",
            rig::level(needed)
        );
    }
    assert!((0..200).all(|i| rig::level(i as f32 / 100.0) >= (i as f32 / 100.0).min(1.0) - 1e-3));
}

#[test]
fn the_description_says_it_is_a_person_simulated_by_ai_in_both_languages() {
    for persona in BOTH {
        let es = description(persona, &Activity::Speaking.text(Lang::Es), Lang::Es);
        let en = description(persona, &Activity::Listening.text(Lang::En), Lang::En);
        assert!(
            es.contains("simulad") && es.contains("IA") && es.ends_with("Hablando."),
            "{es}"
        );
        assert!(
            en.contains("simulated by AI") && en.ends_with("Listening."),
            "{en}"
        );
    }
}

#[test]
fn a_frame_is_cheap_to_build() {
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(360.0));
    let voice = vowel(A, 120.0, 0.1);
    for persona in BOTH {
        let rig = rig_of(persona).unwrap();
        let view = View::of(rect, rig).unwrap();
        let busy = Pose {
            blink: 0.5,
            mouth: [1.0 / SHAPES as f32; SHAPES],
            ..pose_of(&talking(persona, 1.0))
        };
        let points: usize = layers(rig, &view, &busy)
            .iter()
            .map(|l| l.mesh.vertices.len())
            .sum();
        assert!(points < 12_000, "{points} vértices");
        const FRAMES: u32 = 300;
        let mut lips = Lips::default();
        let start = std::time::Instant::now();
        for i in 0..FRAMES {
            let time = f64::from(i) / 30.0;
            lips.follow(Activity::Speaking, &voice, time);
            let scene = scene(persona, lips, time);
            std::hint::black_box(layers(rig, &view, &pose(&scene, rig)));
        }
        // Con `--nocapture` se ve el coste; no se exige un tiempo, que depende del equipo.
        println!(
            "{persona:?}: hasta {points} vértices, {:.0} µs por fotograma",
            start.elapsed().as_secs_f64() * 1e6 / f64::from(FRAMES)
        );
    }
}

/// Con `COPIAR_SHAPES=<carpeta>` deja la cara de las dos personas en PNG, al tamaño de la foto.
#[test]
fn the_people_can_be_saved_to_look_at_them() {
    let Some(dir) = crate::dev::dev_var("COPIAR_SHAPES").map(std::path::PathBuf::from) else {
        return;
    };
    for (who, persona) in [("mujer", Persona::Woman), ("hombre", Persona::Man)] {
        let images = Images::load(persona, 1.0).unwrap();
        let rest = still_pose(persona);
        let save = |name: &str, pose: &Pose, view: &View| {
            render(&images, pose, view)
                .save(dir.join(format!("persona-{who}-{name}.png")))
                .unwrap();
        };
        let crop = |from: [f32; 4]| View {
            corner: rig::rect(from).min,
            scale: 1.0,
            origin: Pos2::ZERO,
            size: rig::rect(from).size(),
        };
        let rig = rig_of(persona).unwrap();
        let (mouth, eyes) = (crop(rig.mouth.rect), crop(rig.eyes.rect));
        for shape in Shape::ALL {
            let mouth_pose = Pose {
                mouth: Lips::fixed(shape).mix(),
                ..rest
            };
            save(&format!("boca-{shape:?}"), &mouth_pose, &mouth);
        }
        // A medio camino entre dos bocas.
        for (a, b) in [
            (Shape::Closed, Shape::Slight),
            (Shape::Closed, Shape::Open),
            (Shape::Slight, Shape::Mid),
            (Shape::Mid, Shape::Open),
            (Shape::I, Shape::U),
            (Shape::Open, Shape::O),
            (Shape::U, Shape::O),
            (Shape::F, Shape::I),
        ] {
            let mut mix = [0.0; SHAPES];
            mix[a as usize] = 0.5;
            mix[b as usize] = 0.5;
            save(
                &format!("entre-{a:?}-{b:?}"),
                &Pose { mouth: mix, ..rest },
                &mouth,
            );
        }
        for blink in [0.0, 0.15, 0.3, 0.5, 0.7, 0.85, 1.0] {
            save(&format!("ojos-{blink}"), &Pose { blink, ..rest }, &eyes);
        }
        // Fotogramas seguidos hablando, con la voz de COPIAR_PERSONA_WAV o con vocales.
        let voice: Vec<i16> = crate::dev::dev_var("COPIAR_PERSONA_WAV").map_or_else(
            || {
                [A, I, O, E, U]
                    .iter()
                    .flat_map(|v| vowel(*v, 130.0, 0.12))
                    .collect()
            },
            |path| {
                let wav = std::fs::read(path).unwrap();
                wav[44..]
                    .as_chunks()
                    .0
                    .iter()
                    .map(|b| i16::from_le_bytes(*b))
                    .collect()
            },
        );
        let mut lips = Lips::default();
        let face = crop([
            mouth.corner.x - 110.0,
            eyes.corner.y - 60.0,
            mouth.corner.x + 400.0,
            850.0,
        ]);
        for (i, now) in (0..voice.len()).step_by(800).take(40).enumerate() {
            let time = 20.0 + i as f64 / 30.0;
            lips.follow(Activity::Speaking, around(&voice, now), time);
            if i >= 24 {
                let scene = scene(persona, lips, time);
                save(&format!("tira-{i}"), &pose_of(&scene), &face);
            }
        }
        let far = Pose {
            head: Vec2::new(14.0, 10.0),
            turn: Vec2::new(16.0, 12.0),
            roll: 0.055,
            brows: 1.0,
            breath: 1.0,
            gaze: Vec2::new(-4.0, -2.0),
            ..rest
        };
        let wide = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0));
        save("girada", &far, &View::of(wide, rig).unwrap());
        save("quieta", &rest, &View::of(wide, rig).unwrap());
    }
}
