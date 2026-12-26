//! La ventana de la reunión: estado arriba, la respuesta en el centro y qué pedir abajo.
mod answer;
mod message_bar;
mod pills;
mod status_chip;
mod top_bar;

use crate::app::App;
use eframe::egui::{self, Rect};

/// Margen de los lados de la ventana.
const PAD: f32 = 18.0;

impl App {
    pub(super) fn live_ui(&mut self, ui: &mut egui::Ui, full: Rect) {
        if self.top_bar(ui, full) {
            self.end_session();
            return;
        }
        let tools = self.answer_tools(ui, full);
        let bottom = self.message_bar(ui, full);
        let pills = self.pills(ui, full, bottom);
        let area = Rect::from_min_max(
            egui::pos2(full.min.x + PAD + 6.0, tools + 8.0),
            egui::pos2(full.max.x - PAD - 6.0, pills - 8.0),
        );
        self.answer_ui(ui, area);
    }
}
