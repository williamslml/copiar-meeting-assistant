//! La práctica, como una videollamada: la persona simulada en grande, quien practica en una esquina y los
//! controles abajo.
mod controls;
mod lobby;

use super::frame::TOP_BAR_H;
use crate::{
    app::{App, CallState, MicrophoneState},
    persona::{self, Activity, Scene},
    profiles,
    theme::ON_PICTURE,
    ui::*,
};
use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};

const PAD: f32 = 14.0;
const RADIUS: f32 = 14.0;
/// Más apaisado que esto, la cara quedaría demasiado cerca.
const WIDEST: f32 = 2.1;
/// Líneas de subtítulos que se ven a la vez.
const CAPTION_LINES: usize = 3;
const RING: f32 = 3.0;

/// Fondo de lo que se escribe encima de la imagen: el texto se lee igual en los dos temas.
fn shade(alpha: u8) -> Color32 {
    Color32::from_black_alpha(alpha)
}

impl App {
    pub(super) fn call_ui(&mut self, ui: &mut egui::Ui, full: Rect) {
        self.call_header(ui, full);
        let controls = Rect::from_min_max(
            Pos2::new(full.min.x, full.max.y - controls::HEIGHT),
            full.max,
        );
        let room = Rect::from_min_max(
            Pos2::new(full.min.x + PAD, full.min.y + TOP_BAR_H),
            Pos2::new(full.max.x - PAD, controls.min.y),
        );
        let width = room.width().min(room.height() * WIDEST);
        let stage = Rect::from_center_size(room.center(), Vec2::new(width, room.height()));
        let state = self.call_state();
        self.partner_tile(ui, stage, state);
        let own = self.own_tile(ui, stage);
        if self.prefs.practice_captions {
            self.captions(ui, stage, own, state);
        }
        self.call_controls(ui, controls);
    }

    /// Que es una práctica con IA se lee siempre, pase lo que pase en la llamada.
    fn call_header(&self, ui: &mut egui::Ui, full: Rect) {
        let (pal, lang) = (self.pal, self.lang);
        let bar = Rect::from_min_size(full.min, Vec2::new(full.width(), TOP_BAR_H));
        let left = Pos2::new(bar.min.x + PAD, bar.center().y);
        let mark = lang.tr("Practice with AI");
        let galley = ui
            .painter()
            .layout_no_wrap(mark.to_string(), semibold(12.0), pal.bg);
        let size = galley.size() + Vec2::new(20.0, 8.0);
        let pill = Rect::from_min_size(left - Vec2::new(0.0, size.y / 2.0), size);
        ui.painter()
            .rect_filled(pill, pill.height() / 2.0, pal.accent);
        let at = pill.center() - galley.size() / 2.0;
        ui.painter().galley(at, galley, pal.bg);
        let profile = profiles::label(&self.profiles, &self.prefs.selected_profile, lang);
        ui.painter().text(
            Pos2::new(pill.max.x + 10.0, left.y),
            Align2::LEFT_CENTER,
            profile,
            FontId::proportional(13.0),
            pal.secondary,
        );
        self.window_buttons(ui, bar);
    }

    fn partner_tile(&mut self, ui: &mut egui::Ui, stage: Rect, state: CallState) {
        let (pal, lang) = (self.pal, self.lang);
        let time = ui.input(|i| i.time);
        let Some(call) = self.call_mut() else { return };
        let partner = call.partner;
        let speaking = state == CallState::Speaking;
        let activity = if speaking {
            Activity::Speaking
        } else {
            Activity::Listening
        };
        let (voice, at) = call.speech.around_now();
        let sound = persona::around(&voice, at);
        call.lips.follow(activity, sound, time);
        let scene = Scene {
            persona: partner.persona,
            activity,
            lips: call.lips,
            time,
            reduced: call.reduced,
        };
        let level = loudness(sound);
        let trouble = self.trouble(state, partner.name);
        // Lo que se lee encima de la imagen es también lo que se anuncia.
        let doing = match &trouble {
            Some((title, about)) if about.is_empty() => title.clone(),
            Some((title, about)) => format!("{title}. {about}"),
            None => activity.text(lang),
        };
        persona::show(ui, stage, &scene, &doing, lang);
        let painter = ui.painter().with_clip_rect(stage);
        if let Some((title, about)) = trouble {
            cover(&painter, stage, title, about);
        }
        persona::round_corners(ui.painter(), stage, RADIUS, pal.bg);
        if speaking {
            speaking_ring(ui.painter(), stage, RADIUS, pal.green);
        }
        let doing = match state {
            CallState::Speaking => lang.tr("Speaking"),
            CallState::Listening => lang.tr("Listening"),
            _ => "",
        };
        let name = format!("{} · {}", partner.name, lang.tr("AI"));
        name_chip(&painter, stage, &name, doing, speaking.then_some(level));
    }

    /// Qué pasa mientras no hay llamada, y qué hacer.
    fn trouble(&self, state: CallState, name: &str) -> Option<(String, String)> {
        let lang = self.lang;
        Some(match state {
            CallState::Speaking | CallState::Listening => return None,
            CallState::Connecting => (
                lang.tr("Calling {name}...").replace("{name}", name),
                String::new(),
            ),
            CallState::Reconnecting => (
                self.meeting.status.text(lang),
                lang.tr("The call dropped. The practice goes on as soon as it is back.")
                    .to_string(),
            ),
            CallState::Ended(why) => {
                let saved = lang.tr("What was said is kept in History when you hang up.");
                let about = format!("{} {saved}", lang.tr(why));
                (lang.tr("The practice stopped").to_string(), about)
            }
        })
    }

    /// El recuadro de quien practica: sin cámara, con sus iniciales. Devuelve dónde quedó.
    fn own_tile(&self, ui: &mut egui::Ui, stage: Rect) -> Rect {
        let (pal, lang) = (self.pal, self.lang);
        let width = (stage.width() * 0.19).clamp(132.0, 250.0);
        let size = Vec2::new(width, width * 0.62);
        let corner = stage.max - Vec2::splat(12.0);
        let tile = Rect::from_min_max(corner - size, corner);
        let speaking = self.person_speaks();
        let painter = ui.painter();
        painter.rect_filled(tile, 10.0, pal.elevated);
        painter.rect_stroke(
            tile,
            10.0,
            Stroke::new(1.0, pal.border),
            StrokeKind::Outside,
        );
        let written = self.prefs.practice_name.trim();
        let name = if written.is_empty() {
            lang.tr("You")
        } else {
            written
        };
        let radius = tile.height() * 0.27;
        let face = tile.center() - Vec2::new(0.0, 9.0);
        painter.circle_filled(face, radius, pal.hover);
        painter.circle_stroke(face, radius, Stroke::new(1.0, pal.border));
        painter.text(
            face,
            Align2::CENTER_CENTER,
            initials(name),
            semibold(radius * 0.85),
            pal.text,
        );
        let state = self.microphone_state();
        let open = state == MicrophoneState::Open;
        let (icon, ink) = if open || state == MicrophoneState::Opening {
            (ICON_MIC, pal.text)
        } else {
            (ICON_MIC_OFF, pal.red)
        };
        let line = tile.max.y - 13.0;
        let at = Pos2::new(tile.min.x + 15.0, line);
        painter.text(at, Align2::CENTER_CENTER, icon, icon_font(12.0), ink);
        let doing = if speaking {
            lang.tr("Speaking")
        } else {
            lang.tr(controls::microphone_about(state))
        };
        let shown = if speaking || !open { doing } else { name };
        let small = FontId::proportional(12.0);
        let text = one_line(ui, shown, small, pal.text, tile.width() - 36.0);
        let at = Pos2::new(tile.min.x + 27.0, line - text.size().y / 2.0);
        ui.painter().galley(at, text, pal.text);
        if speaking {
            speaking_ring(ui.painter(), tile, 10.0, pal.green);
        }
        let label = format!("{} {doing}.", lang.tr("Your picture, without camera."));
        let resp = ui.interact(tile, ui.make_persistent_id("own_tile"), Sense::hover());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &label));
        resp.on_hover_text(label);
        tile
    }

    /// Lo que se oye, escrito: de la IA, solo lo que ya ha dicho; de la persona, lo que se le entendió.
    fn captions(&self, ui: &egui::Ui, stage: Rect, own: Rect, state: CallState) {
        let Some(call) = self.call() else { return };
        let said = call.said.trim();
        let text = match state {
            CallState::Speaking => call.speech.heard(),
            CallState::Listening if !said.is_empty() => {
                format!("{}: {said}", self.lang.tr("You"))
            }
            CallState::Listening => call.speech.heard(),
            _ => return,
        };
        if text.is_empty() {
            return;
        }
        let whole = text.clone(); // en pantalla solo caben las últimas líneas
                                  // Centrados bajo la cara si caben; si no, a la izquierda del recuadro pequeño.
        let left = stage.min.x + 12.0;
        let width = (own.min.x - 12.0 - left - 24.0).min(680.0);
        let font = FontId::proportional((stage.height() * 0.034).clamp(15.0, 22.0));
        let text = last_lines(&text, |text| {
            let text = text.to_string();
            ui.painter().layout(text, font.clone(), ON_PICTURE, width)
        });
        let size = text.size() + Vec2::new(24.0, 14.0);
        let middle = stage
            .center()
            .x
            .clamp(left + size.x / 2.0, own.min.x - 12.0 - size.x / 2.0);
        let bottom = stage.max.y - 48.0;
        let back = Rect::from_min_size(Pos2::new(middle - size.x / 2.0, bottom - size.y), size);
        ui.painter().rect_filled(back, 8.0, shade(190));
        ui.painter()
            .galley(back.min + Vec2::new(12.0, 7.0), text, ON_PICTURE);
        let read = ui.interact(back, ui.make_persistent_id("captions"), Sense::hover());
        read.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &whole));
    }
}

/// Lo que tapa la imagen mientras no hay llamada.
fn cover(painter: &Painter, stage: Rect, title: String, about: String) {
    painter.rect_filled(stage, 0.0, shade(170));
    // Por encima del centro: abajo están el nombre y el recuadro de quien practica.
    let middle = stage.center() - Vec2::new(0.0, stage.height() * 0.1);
    painter.text(
        middle,
        Align2::CENTER_BOTTOM,
        title,
        semibold(20.0),
        ON_PICTURE,
    );
    let width = (stage.width() - 60.0).min(460.0);
    let mut job =
        egui::text::LayoutJob::simple(about, FontId::proportional(14.0), ON_PICTURE, width);
    job.halign = egui::Align::Center;
    let text = painter.layout_job(job);
    painter.galley(middle + Vec2::new(0.0, 8.0), text, ON_PICTURE);
}

/// El texto, quitando palabras del principio hasta que quepa: se lee lo último.
fn last_lines(
    text: &str,
    lay: impl Fn(&str) -> std::sync::Arc<egui::Galley>,
) -> std::sync::Arc<egui::Galley> {
    let mut rest = text;
    loop {
        let galley = lay(rest);
        if galley.rows.len() <= CAPTION_LINES {
            return galley;
        }
        // Una línea entera de golpe: palabra a palabra, el texto bailaría en cada fotograma.
        let first = galley.rows[0].char_count_including_newline();
        let cut = rest
            .char_indices()
            .nth(first.0)
            .map_or(rest.len(), |(i, _)| i);
        rest = rest[cut..].trim_start();
    }
}

/// Quién habla se ve por el borde, y además se lee en su nombre.
fn speaking_ring(painter: &Painter, rect: Rect, radius: f32, color: Color32) {
    painter.rect_stroke(rect, radius, Stroke::new(RING, color), StrokeKind::Inside);
}

fn name_chip(painter: &Painter, stage: Rect, name: &str, doing: &str, level: Option<f32>) {
    let font = semibold(13.0);
    let name = painter.layout_no_wrap(name.to_string(), font, ON_PICTURE);
    let small = FontId::proportional(12.0);
    let doing = painter.layout_no_wrap(doing.to_string(), small, ON_PICTURE);
    let gap = if doing.size().x > 0.0 { 10.0 } else { 0.0 };
    let bars = if level.is_some() { 24.0 } else { 0.0 };
    let width = 24.0 + bars + name.size().x + gap + doing.size().x;
    let corner = Pos2::new(stage.min.x + 12.0, stage.max.y - 12.0 - 28.0);
    let chip = Rect::from_min_size(corner, Vec2::new(width, 28.0));
    painter.rect_filled(chip, 8.0, shade(180));
    let mut x = chip.min.x + 12.0;
    if let Some(level) = level {
        for (i, share) in [0.6_f32, 1.0, 0.75].into_iter().enumerate() {
            let at = Pos2::new(x + 2.0 + i as f32 * 5.0, chip.center().y);
            let size = Vec2::new(3.0, 4.0 + 12.0 * share * level);
            painter.rect_filled(Rect::from_center_size(at, size), 1.5, ON_PICTURE);
        }
        x += bars - 4.0;
    }
    for (text, after) in [(name, gap), (doing, 0.0)] {
        let at = Pos2::new(x, chip.center().y - text.size().y / 2.0);
        x += text.size().x + after;
        painter.galley(at, text, ON_PICTURE);
    }
}

/// Lo fuerte que suena, de 0 a 1.
fn loudness(sound: &[i16]) -> f32 {
    let sum: f32 = sound
        .iter()
        .map(|s| (f32::from(*s) / 32_768.0).powi(2))
        .sum();
    let rms = (sum / sound.len().max(1) as f32).sqrt();
    (rms * 6.0).min(1.0)
}

/// "Ana María Pérez" → "AM"; «Tú» se queda como está.
fn initials(name: &str) -> String {
    let mut words = name.split_whitespace();
    let (Some(first), second) = (words.next(), words.next()) else {
        return String::new();
    };
    if second.is_none() && first.chars().count() <= 3 {
        return first.to_string();
    }
    let firsts = [Some(first), second].into_iter().flatten();
    firsts
        .filter_map(|word| word.chars().next())
        .flat_map(char::to_uppercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_initials_come_from_the_first_two_words() {
        for (name, shown) in [
            ("Ana María Pérez", "AM"),
            ("élida", "É"),
            ("  josé   ñáñez ", "JÑ"),
            ("Tú", "Tú"),
            ("You", "You"),
            ("", ""),
        ] {
            assert_eq!(initials(name), shown);
        }
    }
}
