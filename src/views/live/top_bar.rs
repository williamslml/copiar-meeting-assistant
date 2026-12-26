//! Barra superior: volver, estado, tamaño del texto, pausa y ocultar.
use super::PAD;
use crate::{app::App, platform, ui::*};
use eframe::egui::{self, Align2, Pos2, Rect, RichText, Sense, Stroke, Vec2};

pub(super) const HEIGHT: f32 = 58.0;
const BUTTON: f32 = 38.0;
const FONT_STEP: f32 = 2.0;

impl App {
    /// Devuelve si se pidió terminar la sesión.
    pub(super) fn top_bar(&mut self, ui: &mut egui::Ui, full: Rect) -> bool {
        let (pal, lang) = (self.pal, self.lang);
        let bar = Rect::from_min_size(full.min, Vec2::new(full.width(), HEIGHT));
        let (left, right) = (bar.min.x + PAD, bar.max.x - PAD);
        ui.painter().line_segment(
            [Pos2::new(left, bar.max.y), Pos2::new(right, bar.max.y)],
            Stroke::new(1.0, pal.border),
        );
        let middle = bar.center().y;
        let at = |x: f32| Rect::from_center_size(Pos2::new(x, middle), Vec2::splat(BUTTON));
        let button = |id, icon, tip, color| IconAt {
            id,
            icon,
            tip,
            color,
            enabled: true,
        };

        let back = button("end_session", ICON_BACK, lang.tr("End session"), pal.text);
        if back.show(ui, &pal, at(left + BUTTON / 2.0)).clicked() {
            return true;
        }

        // De derecha a izquierda: ocultar, pausa y tamaño del texto.
        let mut x = right - BUTTON / 2.0;
        let hide = button("hide_btn", ICON_HIDE, lang.tr("Hide"), pal.text);
        if hide.show(ui, &pal, at(x)).clicked() {
            platform::toggle_window();
        }
        x -= BUTTON + 8.0;
        let paused = self.capture().is_some_and(|c| c.is_paused());
        let pause = if paused {
            let tip = lang.tr("Resume listening");
            button("pause_btn", ICON_PLAY, tip, pal.amber)
        } else {
            let tip = lang.tr("Pause listening");
            button("pause_btn", ICON_PAUSE, tip, pal.text)
        };
        if pause.show(ui, &pal, at(x)).clicked() {
            if let Some(capture) = self.capture() {
                capture.toggle_pause();
            }
        }
        x -= BUTTON + 8.0;
        self.text_size_menu(ui, at(x));

        let chip = Pos2::new(left + BUTTON + 14.0, middle);
        self.status_chip(ui, chip, x - BUTTON / 2.0 - 14.0 - chip.x);
        false
    }

    fn text_size_menu(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let pal = self.pal;
        let resp = ui
            .interact(rect, ui.make_persistent_id("aa_btn"), Sense::click())
            .on_hover_text(self.lang.tr("Text size"))
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        focus_ring(ui, &pal, &resp, rect, CONTROL_RADIUS);
        if resp.hovered() {
            ui.painter().rect_filled(rect, CONTROL_RADIUS, pal.hover);
        }
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            "Aa",
            semibold(14.0),
            pal.text,
        );
        egui::Popup::menu(&resp)
            .id(ui.make_persistent_id("aa_menu"))
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.horizontal(|ui| {
                    let size = Vec2::new(40.0, 30.0);
                    let step = |ui: &mut egui::Ui, text: &str| {
                        ui.add(egui::Button::new(text).min_size(size)).clicked()
                    };
                    let smaller = step(ui, "A−");
                    let now = format!("{:.0} px", self.prefs.font_size);
                    ui.label(RichText::new(now).color(pal.secondary));
                    let bigger = step(ui, "A+");
                    if smaller {
                        self.change_text_size(-FONT_STEP);
                    } else if bigger {
                        self.change_text_size(FONT_STEP);
                    }
                });
            });
    }
}
