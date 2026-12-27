//! Comenzar: los dos pasos previos a la reunión, o qué hacer si aún no hay conexión.
use super::frame::TOP_BAR_H;
use crate::{
    app::{App, TestState, View, LAST_STEP},
    ui::*,
};
use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Stroke, Vec2};

const STEPS: [&str; LAST_STEP as usize + 1] = ["Session", "Context"];

impl App {
    pub(super) fn home_ui(&mut self, ui: &mut egui::Ui) {
        if self.test != TestState::Ok {
            return self.disconnected_ui(ui);
        }
        const HEADER_H: f32 = 62.0;
        const FOOTER_H: f32 = 64.0;
        let full = ui.max_rect();
        let width = 580.0_f32.min(full.width());
        let left = full.center().x - width / 2.0;
        let band = |top: f32, bottom: f32| {
            Rect::from_min_max(Pos2::new(left, top), Pos2::new(left + width, bottom))
        };
        let header = band(full.min.y, full.min.y + HEADER_H);
        let practice = self.home.practice;
        let top = if practice {
            full.min.y
        } else {
            header.max.y + 6.0
        };
        let body = band(top, full.max.y - FOOTER_H);
        let footer = band(full.max.y - FOOTER_H + 10.0, full.max.y);

        if !practice {
            self.stepper(ui, header);
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            let salt = if practice {
                "lobby_scroll"
            } else {
                "home_scroll"
            };
            scroll_flush(ui, self.win_right, salt, |ui| {
                if practice {
                    self.lobby_ui(ui);
                } else if self.home.step == 0 {
                    let card = ui.scope(|ui| self.session_card(ui)).response;
                    self.home.step_height = card.rect.height();
                } else {
                    self.context_step(ui);
                }
            });
        });
        ui.scope_builder(egui::UiBuilder::new().max_rect(footer), |ui| {
            ui.horizontal(|ui| {
                let layout = egui::Layout::right_to_left(egui::Align::Center);
                ui.with_layout(layout, |ui| {
                    if practice {
                        self.lobby_buttons(ui);
                    } else {
                        self.step_buttons(ui);
                    }
                });
            });
        });
    }

    fn context_step(&mut self, ui: &mut egui::Ui) {
        let cards = ui.scope(|ui| {
            self.instructions_card(ui);
            ui.add_space(12.0);
            self.attachments_card(ui);
        });
        // El cuadro de instrucciones crece o encoge hasta que este paso mida lo mismo que el primero.
        let missing = self.home.step_height - cards.response.rect.height();
        let height = (self.home.instructions_height + missing).max(100.0);
        if (height - self.home.instructions_height).abs() > 0.5 {
            self.home.instructions_height = height;
            ui.ctx().request_repaint();
        }
    }

    fn step_buttons(&mut self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        if self.home.step < LAST_STEP {
            if button(ui, &pal, None, lang.tr("Next"), true, Some(150.0)).clicked() {
                self.home.step += 1;
            }
        } else {
            let start = lang.tr("Start session");
            if button(ui, &pal, Some(ICON_PLAY), start, true, Some(200.0)).clicked() {
                self.start_session();
            }
            self.practice_button(ui);
            if button(ui, &pal, None, lang.tr("Back"), false, Some(110.0)).clicked() {
                self.home.step -= 1;
            }
        }
    }

    fn practice_button(&mut self, ui: &mut egui::Ui) {
        let practice = self.lang.tr("Practice first");
        let about = "The AI plays the other person, with voice, before the real meeting";
        let resp = button(ui, &self.pal, Some(ICON_VIDEO), practice, false, None)
            .on_hover_text(self.lang.tr(about));
        if resp.clicked() {
            self.home.practice = true;
        }
    }

    /// Sin conexión: solo se muestra este estado vacío.
    fn disconnected_ui(&mut self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        let (icon, title, about, tint) = match &self.test {
            TestState::Testing => (
                ICON_CONNECT,
                lang.tr("Verifying connection..."),
                "",
                pal.secondary,
            ),
            TestState::Err(_) => (
                ICON_WARN,
                lang.tr("Could not connect"),
                lang.tr("Check your key in the Connection menu."),
                pal.amber,
            ),
            _ => (
                ICON_CONNECT,
                lang.tr("Connect your Gemini key"),
                lang.tr("Paste it in the Connection menu and test it to continue."),
                pal.secondary,
            ),
        };
        // Centrado en el panel (a la derecha del menú) y a media altura bajo la cabecera.
        // El bloque va del círculo (36 px por encima de `c`) al botón Simular (211 px por debajo).
        let window = ui.ctx().content_rect();
        let c = Pos2::new(
            ui.max_rect().center().x,
            (window.min.y + TOP_BAR_H + window.max.y) / 2.0 - 88.0,
        );
        let painter = ui.painter();
        painter.circle_filled(c, 36.0, pal.elevated);
        painter.circle_stroke(c, 36.0, Stroke::new(1.0, pal.border));
        let write = |dy: f32, text: &str, font: FontId, ink| {
            let at = c + Vec2::new(0.0, dy);
            painter.text(at, Align2::CENTER_CENTER, text, font, ink);
        };
        write(0.0, icon, icon_font(26.0), tint);
        write(62.0, title, semibold(18.0), pal.text);
        if !about.is_empty() {
            write(90.0, about, FontId::proportional(13.5), pal.muted);
        }
        let centred_button = |ui: &mut egui::Ui, dy: f32, text: &str, primary: bool| {
            let size = Vec2::new(190.0, 38.0);
            let rect = Rect::from_center_size(c + Vec2::new(0.0, dy), size);
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                button(ui, &pal, None, text, primary, Some(size.x))
            })
            .inner
        };
        if centred_button(ui, 142.0, lang.tr("Go to Connection"), true).clicked() {
            self.view = View::Connection;
        }
        let simulate = centred_button(ui, 192.0, lang.tr("Simulate"), false)
            .on_hover_text(lang.tr("Preview the session window with sample data"));
        if simulate.clicked() {
            self.start_simulation();
        }
    }

    fn stepper(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let width = rect.width() / STEPS.len() as f32;
        let center = |i: usize| Pos2::new(rect.min.x + width * (i as f32 + 0.5), rect.min.y + 16.0);
        for i in 0..STEPS.len() {
            if i + 1 < STEPS.len() {
                let gap = Vec2::new(22.0, 0.0);
                let done = i < usize::from(self.home.step);
                let ink = if done {
                    self.pal.accent
                } else {
                    self.pal.border
                };
                ui.painter().line_segment(
                    [center(i) + gap, center(i + 1) - gap],
                    Stroke::new(2.0, ink),
                );
            }
            if self.step_mark(ui, i, center(i)) {
                self.home.step = i as u8;
            }
        }
    }

    /// El círculo de un paso y su nombre. Devuelve si se pulsó.
    fn step_mark(&self, ui: &mut egui::Ui, i: usize, c: Pos2) -> bool {
        const RADIUS: f32 = 14.0;
        let pal = self.pal;
        let circle = Rect::from_center_size(c, Vec2::splat(2.0 * RADIUS));
        let id = ui.make_persistent_id(("step", i));
        let resp = ui
            .interact(circle.expand(6.0), id, Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        focus_ring(ui, &pal, &resp, circle, RADIUS);
        let painter = ui.painter();
        let number = (i + 1).to_string();
        let current = i == usize::from(self.home.step);
        let (text, font, ink) = if current {
            painter.circle_filled(c, RADIUS, pal.accent);
            (number.as_str(), semibold(13.0), pal.bg)
        } else if i < usize::from(self.home.step) {
            painter.circle_filled(c, RADIUS, pal.hover);
            painter.circle_stroke(c, RADIUS, Stroke::new(1.5, pal.accent));
            (ICON_CHECK, icon_font(12.0), pal.text)
        } else {
            painter.circle_stroke(c, RADIUS, Stroke::new(1.5, pal.border));
            (number.as_str(), FontId::proportional(13.0), pal.muted)
        };
        painter.text(c, Align2::CENTER_CENTER, text, font, ink);
        let (font, ink) = if current {
            (semibold(12.5), pal.text)
        } else {
            (FontId::proportional(12.5), pal.muted)
        };
        painter.text(
            c + Vec2::new(0.0, 28.0),
            Align2::CENTER_CENTER,
            self.lang.tr(STEPS[i]),
            font,
            ink,
        );
        resp.clicked()
    }
}
