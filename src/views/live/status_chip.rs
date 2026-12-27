//! La píldora de estado: medidor de audio, en qué está la sesión y cuánto lleva.
use crate::{app::App, status::Status, ui::*};
use eframe::egui::{self, Align2, FontId, Pos2, Rect, Stroke, StrokeKind, Vec2};
use std::time::Duration;

/// Lo que ocupan el medidor y los márgenes, además del texto.
const AROUND_TEXT: f32 = 88.0;
/// Cuánto se ve el aviso de que se acaba de enviar la pantalla.
const FRAME_NOTICE: Duration = Duration::from_secs(4);

impl App {
    /// `left` es el centro de su borde izquierdo y `room`, el ancho libre.
    pub(super) fn status_chip(&self, ui: &egui::Ui, left: Pos2, room: f32) {
        let pal = self.pal;
        let meeting = &self.meeting;
        let paused = self.capture().is_some_and(|c| c.is_paused());
        let level = (self.audio_level() * 9.0).clamp(0.0, 1.0);
        let tint = if paused {
            pal.muted
        } else if matches!(meeting.status, Status::Error(_)) {
            pal.red
        } else if level > 0.04 {
            pal.green
        } else if meeting.status.is_ready() {
            pal.secondary
        } else {
            pal.amber
        };
        let font = FontId::proportional(13.0);
        let mark = self.click_through.then(|| self.lang.tr("[click through]"));
        let label = status_label(&self.status_text(paused), &self.elapsed(), mark, |text| {
            text_width(ui, text, font.clone()) + AROUND_TEXT <= room.max(40.0)
        });
        let text = ui.painter().layout_no_wrap(label, font, pal.secondary);
        let looked = meeting
            .last_frame
            .is_some_and(|t| t.elapsed() < FRAME_NOTICE);
        let width = text.size().x + AROUND_TEXT + if looked { 26.0 } else { 0.0 };
        let chip = Rect::from_min_size(left - Vec2::new(0.0, 18.0), Vec2::new(width, 36.0));
        let painter = ui.painter();
        painter.rect_filled(chip, 18.0, pal.elevated);
        let edge = Stroke::new(1.0, pal.border);
        painter.rect_stroke(chip, 18.0, edge, StrokeKind::Inside);
        for (i, k) in [0.45_f32, 0.75, 1.0, 0.7, 0.4].into_iter().enumerate() {
            let at = Pos2::new(chip.min.x + 20.0 + i as f32 * 6.0, chip.center().y);
            let size = Vec2::new(3.0, 4.0 + level * 14.0 * k);
            painter.rect_filled(Rect::from_center_size(at, size), 1.5, tint);
        }
        let at = Pos2::new(chip.min.x + 60.0, chip.center().y - text.size().y / 2.0);
        painter.galley(at, text, pal.secondary);
        if looked {
            painter.text(
                Pos2::new(chip.max.x - 22.0, chip.center().y),
                Align2::CENTER_CENTER,
                ICON_CAMERA,
                icon_font(13.0),
                pal.green,
            );
        }
    }

    /// Tras cambiar de clave se ve también cuál está en uso.
    fn status_text(&self, paused: bool) -> String {
        let status = if paused {
            self.lang.tr("Paused").to_string()
        } else {
            self.meeting.status.text(self.lang)
        };
        match &self.meeting.key_in_use {
            Some(name) => format!("{status} · {name}"),
            None => status,
        }
    }

    pub(in crate::views) fn elapsed(&self) -> String {
        let started = self.live.as_ref().map(|live| live.started);
        let seconds = started
            .or(self.meeting.simulated)
            .map_or(0, |t| t.elapsed().as_secs());
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }

    fn audio_level(&self) -> f32 {
        if let Some(capture) = self.capture() {
            return capture.level();
        }
        self.meeting.simulated.map_or(0.0, |t| {
            0.06 + 0.05 * (t.elapsed().as_secs_f32() * 6.0).sin().abs()
        })
    }
}

/// Texto de la píldora de estado. Si no cabe todo, quita primero el tiempo y después recorta con "…":
/// el estado (y el aviso de clic a través) nunca desaparecen.
fn status_label(
    status: &str,
    time: &str,
    mark: Option<&str>,
    fits: impl Fn(&str) -> bool,
) -> String {
    const SEP: &str = "    ·    ";
    let tail = mark.map(|m| format!("{SEP}{m}")).unwrap_or_default();
    for candidate in [
        format!("{status}{SEP}{time}{tail}"),
        format!("{status}{tail}"),
    ] {
        if fits(&candidate) {
            return candidate;
        }
    }
    let mut kept: Vec<char> = status.chars().collect();
    while kept.len() > 1 {
        kept.pop();
        let candidate = format!("{}…{tail}", kept.iter().collect::<String>().trim_end());
        if fits(&candidate) {
            return candidate;
        }
    }
    mark.unwrap_or("…").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Simula el ancho: cabe lo que no pase de `max` caracteres.
    fn upto(max: usize) -> impl Fn(&str) -> bool {
        move |c: &str| c.chars().count() <= max
    }

    #[test]
    fn a_long_status_is_cut_but_never_disappears() {
        let error = "Error: the key is not valid. Check it in Connection and try again.";
        let label = status_label(error, "0:05", None, upto(30));
        assert!(label.starts_with("Error: the key"), "{label}");
        assert!(label.ends_with('…'), "{label}");
        assert_eq!(
            status_label("Listening", "0:05", None, upto(40)),
            "Listening    ·    0:05"
        );
        assert_eq!(
            status_label("Listening", "0:05", None, upto(12)),
            "Listening"
        );
    }

    #[test]
    fn click_through_stays_visible_before_the_time() {
        let label = status_label("Listening", "0:05", Some("[clic]"), upto(24));
        assert_eq!(label, "Listening    ·    [clic]");
        let label = status_label(
            "Reconnecting to the server",
            "0:05",
            Some("[clic]"),
            upto(20),
        );
        assert!(label.ends_with("[clic]"), "{label}");
        assert_eq!(
            status_label("Listening", "0:05", Some("[clic]"), upto(2)),
            "[clic]"
        );
    }
}
