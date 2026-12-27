//! Vista previa de la persona animada del modo práctica. Solo existe en el binario de depuración
//! (`COPIAR_VIEW=persona`).
//!
//! - `COPIAR_PERSONA=<woman|man>:<tamaño>:<gestos>:<segundos>`: una sola persona, una vez por gesto a
//!   ese tamaño (`360` o `640x360`), detenida en ese instante. Los gestos, separados por comas: una boca (`Open`, `U`…),
//!   `listen`, o `talk`, que habla y se mueve.
//! - `COPIAR_PERSONA_WAV=<archivo>`: la voz que sigue la boca, WAV PCM de 16 bits mono a 24 kHz.
use crate::{
    app::App,
    dev::dev_var,
    persona::{self, Activity, Lips, Persona, Scene, Shape},
    platform,
    ui::*,
};
use eframe::egui::{self, Rect, Vec2};
use std::sync::Arc;

const SMALL: f32 = 96.0;
const GAP: f32 = 16.0;
const RATE: f64 = 24_000.0;

#[derive(Clone)]
struct Preview {
    speaking: bool,
    still: bool,
    lips: Lips,
    voice: Arc<Vec<i16>>,
}

/// La voz del archivo, o una de mentira: vocales con pausas.
fn sample_voice() -> Vec<i16> {
    if let Some(wav) = dev_var("COPIAR_PERSONA_WAV").and_then(|path| std::fs::read(path).ok()) {
        let start = wav
            .windows(4)
            .position(|w| w == b"data")
            .map_or(0, |i| i + 8);
        return wav[start.min(wav.len())..]
            .as_chunks()
            .0
            .iter()
            .map(|b| i16::from_le_bytes(*b))
            .collect();
    }
    let formants = [
        (780.0, 1400.0),
        (460.0, 2150.0),
        (490.0, 1000.0),
        (300.0, 2500.0),
        (320.0, 780.0),
    ];
    (0..(4.0 * RATE) as usize)
        .map(|i| {
            let t = i as f64 / RATE;
            let (one, two) = formants[(t / 0.18) as usize % formants.len()];
            let syllable = (t / 0.18 * std::f64::consts::PI).sin().abs();
            let voice: f64 = (1..30)
                .map(|n| {
                    let hz = 130.0 * f64::from(n);
                    let near = |f: f64| 1.0 / (1.0 + ((hz - f) / 90.0).powi(2));
                    (std::f64::consts::TAU * hz * t).sin() * (near(one) + 0.4 * near(two))
                })
                .sum();
            let speaking = if t % 4.0 < 3.0 { syllable } else { 0.0 };
            (voice * speaking * 7000.0) as i16
        })
        .collect()
}

/// Lo que oye la boca en ese instante, con la voz en bucle.
fn heard(voice: &[i16], time: f64) -> &[i16] {
    let length = voice.len() as f64 / RATE;
    persona::around(voice, (time.rem_euclid(length) * RATE) as usize)
}

/// Quién, a qué tamaño, con qué gestos y en qué instante, según `COPIAR_PERSONA`.
fn asked() -> Option<(Persona, Vec2, String, f64)> {
    let asked = dev_var("COPIAR_PERSONA")?;
    let mut parts = asked.split(':');
    let who = if parts.next()? == "man" {
        Persona::Man
    } else {
        Persona::Woman
    };
    let size = parts.next()?;
    let (width, height) = size.split_once('x').unwrap_or((size, size));
    let size = Vec2::new(width.parse().ok()?, height.parse().ok()?);
    let gestures = parts.next()?.to_string();
    Some((
        who,
        size,
        gestures,
        parts.next().and_then(|t| t.parse().ok()).unwrap_or(1.0),
    ))
}

impl App {
    pub(super) fn persona_preview_ui(&mut self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        let id = ui.scope_id().with("persona_preview");
        let kept = ui.data(|d| d.get_temp::<Preview>(id));
        let mut state = kept.unwrap_or_else(|| Preview {
            speaking: true,
            still: false,
            lips: Lips::default(),
            voice: Arc::new(sample_voice()),
        });
        let time = ui.input(|i| i.time);
        let activity = |speaking| {
            if speaking {
                Activity::Speaking
            } else {
                Activity::Listening
            }
        };
        let area = ui.available_rect_before_wrap();

        if let Some((persona, size, gestures, at)) = asked() {
            let talk = gestures == "talk";
            state
                .lips
                .follow(activity(talk), heard(&state.voice, time), time);
            let columns = ((area.width() / size.x) as usize).max(1);
            for (i, gesture) in gestures.split(',').enumerate() {
                let shape = Shape::ALL.into_iter().find(|s| format!("{s:?}") == gesture);
                let scene = Scene {
                    persona,
                    activity: activity(talk || shape.is_some()),
                    lips: shape.map_or(state.lips, Lips::fixed),
                    time: if talk { time } else { at },
                    reduced: false,
                };
                let place = Vec2::new((i % columns) as f32, (i / columns) as f32) * size;
                let rect = Rect::from_min_size(area.min + place, size);
                persona::show(ui, rect, &scene, &scene.activity.text(lang), lang);
            }
            ui.data_mut(|d| d.insert_temp(id, state));
            return;
        }

        ui.horizontal(|ui| {
            let modes = [(true, lang.tr("Speaking")), (false, lang.tr("Listening"))];
            segmented(ui, &pal, &mut state.speaking, &modes);
            ui.add_space(GAP);
            toggle(ui, &pal, &mut state.still);
            say(ui, lang.tr("Reduce motion"), 13.0, pal.text);
        });
        ui.add_space(12.0);
        state
            .lips
            .follow(activity(state.speaking), heard(&state.voice, time), time);
        let area = ui.available_rect_before_wrap();
        let width = (area.width() - SMALL - 2.0 * GAP) / 2.0;
        for (i, persona) in [Persona::Woman, Persona::Man].into_iter().enumerate() {
            let scene = Scene {
                persona,
                activity: activity(state.speaking),
                lips: state.lips,
                time,
                reduced: state.still || platform::reduced_motion(),
            };
            let step = i as f32;
            let big = Rect::from_min_size(
                area.min + Vec2::new(step * (width + GAP), 0.0),
                Vec2::new(width, area.height().min(width)),
            );
            let small = Rect::from_min_size(
                area.min + Vec2::new(2.0 * (width + GAP), step * (SMALL + GAP)),
                Vec2::splat(SMALL),
            );
            for rect in [big, small] {
                persona::show(ui, rect, &scene, &scene.activity.text(lang), lang);
                persona::round_corners(ui.painter(), rect, CARD_RADIUS, pal.bg);
            }
        }
        ui.data_mut(|d| d.insert_temp(id, state));
    }
}
