//! La respuesta que se lee, la pregunta que la provocó y cómo pasar de una a otra.
use super::{top_bar, PAD};
use crate::{app::App, i18n::Lang, md, status::Status, ui::*};
use eframe::egui::{self, FontId, Pos2, Rect, RichText, Vec2};

const TOOLS_H: f32 = 30.0;
/// Silencio tras el que se avisa de que no llega audio.
const NO_AUDIO_MS: u64 = 15_000;

impl App {
    /// La pregunta detectada (izquierda) y los botones de la respuesta (derecha).
    /// Devuelve dónde termina la fila.
    pub(super) fn answer_tools(&mut self, ui: &mut egui::Ui, full: Rect) -> f32 {
        let top = full.min.y + top_bar::HEIGHT + 12.0;
        let middle = top + TOOLS_H / 2.0;
        let left = full.min.x + PAD + 6.0;
        let right = self.answer_buttons(ui, Pos2::new(full.max.x - PAD, middle));
        let answer = self.meeting.answers.current();
        if let Some(answer) = answer.filter(|a| !a.question.is_empty()) {
            let text = format!("{}: {}", self.lang.tr("Heard"), answer.question);
            let font = FontId::proportional(12.5);
            let room = (right - left).max(40.0);
            let line = one_line(ui, &text, font, self.pal.muted, room);
            let at = Pos2::new(left, middle - line.size().y / 2.0);
            ui.painter().galley(at, line, self.pal.muted);
        }
        top + TOOLS_H
    }

    /// Anterior, posición, siguiente y copiar, pegados a `right`. Devuelve dónde empiezan.
    fn answer_buttons(&mut self, ui: &mut egui::Ui, right: Pos2) -> f32 {
        if self.meeting.answers.is_empty() {
            return right.x;
        }
        let (pal, lang) = (self.pal, self.lang);
        let clicked = |ui: &mut egui::Ui, x: f32, id, icon, tip, enabled| {
            let button = IconAt {
                id,
                icon,
                tip,
                color: pal.text,
                enabled,
            };
            let rect = Rect::from_center_size(Pos2::new(x, right.y), Vec2::splat(30.0));
            button.show(ui, &pal, rect).clicked()
        };
        let mut x = right.x - 15.0;
        if clicked(ui, x, "copy_btn", ICON_COPY, lang.tr("Copy"), true) {
            if let Some(answer) = self.meeting.answers.current() {
                ui.ctx().copy_text(answer.text.clone());
                self.show_toast(lang.tr("Copied"));
            }
        }
        x -= 34.0;
        let more = self.meeting.answers.has_next();
        if clicked(
            ui,
            x,
            "next_btn",
            ICON_RIGHT,
            lang.tr("Next response"),
            more,
        ) {
            self.meeting.answers.next();
        }
        x -= 8.0;
        let answers = &self.meeting.answers;
        let count = format!("{} / {}", answers.position() + 1, answers.len());
        let font = FontId::proportional(12.5);
        let count = ui.painter().layout_no_wrap(count, font, pal.secondary);
        let size = count.size();
        let at = Pos2::new(x - size.x, right.y - size.y / 2.0);
        ui.painter().galley(at, count, pal.secondary);
        x -= size.x + 8.0 + 15.0;
        let more = self.meeting.answers.has_previous();
        let tip = lang.tr("Previous response");
        if clicked(ui, x, "prev_btn", ICON_LEFT, tip, more) {
            self.meeting.answers.previous();
        }
        x - 15.0 - 10.0
    }

    pub(super) fn answer_ui(&mut self, ui: &mut egui::Ui, area: Rect) {
        let scroll = std::mem::take(&mut self.pending_scroll);
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            // Cada respuesta empieza arriba: el desplazamiento de una no se arrastra a la siguiente.
            let salt = format!("live_scroll_{}", self.meeting.answers.position());
            scroll_flush(ui, self.win_right, &salt, |ui| {
                // El texto no se selecciona al arrastrar: arrastrar mueve la ventana.
                ui.style_mut().interaction.selectable_labels = false;
                if scroll != 0.0 {
                    ui.scroll_with_delta(Vec2::new(0.0, scroll));
                }
                match self.meeting.answers.current() {
                    Some(answer) => md::show(ui, &answer.text, self.prefs.font_size, &self.pal),
                    None => self.nothing_yet(ui, area.height()),
                }
            });
        });
    }

    fn nothing_yet(&self, ui: &mut egui::Ui, height: f32) {
        let (pal, lang) = (self.pal, self.lang);
        ui.add_space(height * 0.22);
        ui.vertical_centered(|ui| {
            let icon = RichText::new(ICON_AI).font(icon_font(30.0));
            ui.label(icon.color(pal.muted));
            ui.add_space(8.0);
            let status = self.meeting.status;
            let problem = status.is_problem();
            let color = if problem { pal.amber } else { pal.muted };
            say(ui, empty_message(status, lang), 15.0, color);
            let silent = self
                .capture()
                .is_some_and(|c| no_audio_hint(problem, c.is_paused(), c.silent_for_ms()));
            if silent {
                ui.add_space(10.0);
                say(
                    ui,
                    lang.tr(
                        "No system audio detected. Play something or check your output device.",
                    ),
                    13.0,
                    pal.amber,
                );
            }
        });
    }
}

/// Qué se lee cuando aún no hay respuestas: "Escuchando" solo si de verdad se escucha.
fn empty_message(status: Status, lang: Lang) -> String {
    if status.is_problem() || status == Status::Connecting {
        status.text(lang)
    } else {
        Status::Listening.text(lang)
    }
}

/// ¿Se avisa de que no llega audio? Con otro problema en pantalla, ese aviso solo despista.
fn no_audio_hint(problem: bool, paused: bool, silent_ms: u64) -> bool {
    !problem && !paused && silent_ms > NO_AUDIO_MS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_connection_is_not_reported_as_missing_audio() {
        assert!(no_audio_hint(false, false, 20_000));
        assert!(!no_audio_hint(true, false, 20_000));
        assert!(!no_audio_hint(false, true, 20_000));
        assert!(!no_audio_hint(false, false, 1_000));
    }

    #[test]
    fn the_empty_area_shows_the_problem_instead_of_listening() {
        let retry = Status::Reconnecting { attempt: 1, max: 3 };
        for status in [Status::Error("x"), Status::Closed, retry] {
            assert!(status.is_problem());
            assert_eq!(empty_message(status, Lang::En), status.text(Lang::En));
        }
        assert_eq!(empty_message(Status::Sent, Lang::Es), "Escuchando...");
        assert_eq!(empty_message(Status::Connecting, Lang::En), "Connecting...");
        assert!(!Status::Connecting.is_problem());
    }
}
