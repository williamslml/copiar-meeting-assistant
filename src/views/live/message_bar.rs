//! Barra inferior: escribir una pregunta o capturar la pantalla.
use super::PAD;
use crate::{app::App, ui::*};
use eframe::egui::{self, Key, Margin, Pos2, Rect, Stroke, StrokeKind, Vec2};

const HEIGHT: f32 = 48.0;
/// Por debajo de este ancho, el botón de capturar se queda en su icono.
const COMPACT_BELOW: f32 = 640.0;

impl App {
    /// Devuelve dónde empieza la barra.
    pub(super) fn message_bar(&mut self, ui: &mut egui::Ui, full: Rect) -> f32 {
        let compact = full.width() < COMPACT_BELOW;
        let capture_w = if compact { HEIGHT } else { 150.0 };
        let top = full.max.y - PAD - HEIGHT;
        let capture = Rect::from_min_size(
            Pos2::new(full.max.x - PAD - capture_w, top),
            Vec2::new(capture_w, HEIGHT),
        );
        let input = Rect::from_min_max(
            Pos2::new(full.min.x + PAD, top),
            Pos2::new(capture.min.x - 8.0, capture.max.y),
        );
        self.message_field(ui, input);
        self.capture_button(ui, capture, compact);
        top
    }

    fn message_field(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let (pal, lang) = (self.pal, self.lang);
        ui.painter().rect_filled(rect, 14.0, pal.elevated);
        let edge = Stroke::new(1.0, pal.border);
        ui.painter()
            .rect_stroke(rect, 14.0, edge, StrokeKind::Inside);
        let send = IconAt {
            id: "send_btn",
            icon: ICON_SEND,
            tip: lang.tr("Send"),
            color: pal.text,
            enabled: !self.text_input.trim().is_empty(),
        };
        let center = Pos2::new(rect.max.x - 24.0, rect.center().y);
        let send_rect = Rect::from_center_size(center, Vec2::splat(34.0));
        if send.show(ui, &pal, send_rect).clicked() {
            self.send_text();
        }
        let edit = Rect::from_min_max(
            Pos2::new(rect.min.x + 6.0, rect.min.y + 4.0),
            Pos2::new(send_rect.min.x - 4.0, rect.max.y - 4.0),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(edit), |ui| {
            let resp = ui.add_sized(
                edit.size(),
                egui::TextEdit::singleline(&mut self.text_input)
                    .hint_text(lang.tr("Type a message..."))
                    .margin(Margin::symmetric(10, 12))
                    .frame(egui::Frame::NONE)
                    .align(egui::Align2::LEFT_CENTER),
            );
            if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                self.send_text();
                resp.request_focus();
            }
        });
    }

    fn capture_button(&mut self, ui: &mut egui::Ui, rect: Rect, compact: bool) {
        let (pal, lang) = (self.pal, self.lang);
        let analyzing = self.meeting.analyzing();
        let label = if analyzing {
            lang.tr("Analyzing...")
        } else {
            lang.tr("Capture screen")
        };
        let width = rect.width();
        let inner = Rect::from_center_size(rect.center(), Vec2::new(width, 40.0));
        let resp = ui
            .scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                if compact {
                    icon_primary_button(ui, &pal, ICON_CAMERA, width)
                } else {
                    button(ui, &pal, Some(ICON_CAMERA), label, true, Some(width))
                }
            })
            .inner
            .on_hover_text(lang.tr("Analyze screen"));
        if resp.clicked() && !analyzing {
            self.analyze_screen();
        }
    }
}
