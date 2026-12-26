//! El icono y el nombre con los que se ve la app en Windows.
use super::{icon_texture, paint_texture};
use crate::{
    app::App,
    appicon::{self, Style, Target},
    ui::*,
};
use eframe::egui::{self, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, Vec2};

const TILE_H: f32 = 98.0;
const GAP: f32 = 8.0;

impl App {
    pub(super) fn icon_card(&mut self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        card_title(ui, &pal, lang.tr("App icon"));
        hint(
            ui,
            &pal,
            lang.tr("Change the icon and name shown in the taskbar and the notification area."),
        );
        ui.add_space(10.0);
        if self.icon_tiles.is_empty() {
            self.icon_tiles = appicon::available()
                .iter()
                .map(|&style| (style, icon_texture(ui.ctx(), style)))
                .collect();
        }
        if let Some(style) = self.icon_grid(ui) {
            self.prefs.app_icon = style.key().to_string();
            self.save_prefs();
            self.apply_icons(ui.ctx());
        }
        ui.add_space(8.0);
        divider(ui, &pal);
        let about = lang.tr("Taskbar: the app button. Tray: the notification area icon.");
        setting_row(ui, &pal, lang.tr("Show in"), Some(about), |ui| {
            let mut target = Target::from_key(&self.prefs.icon_target);
            let options = [
                (Target::Both, lang.tr("Both")),
                (Target::Taskbar, lang.tr("Taskbar")),
                (Target::Tray, lang.tr("Tray")),
            ];
            if select(ui, &pal, "icon_target", &mut target, &options) {
                self.prefs.icon_target = target.key().to_string();
                self.save_prefs();
                self.apply_icons(ui.ctx());
            }
        });
    }

    fn icon_grid(&self, ui: &mut egui::Ui) -> Option<Style> {
        let avail = ui.available_width();
        let columns = if avail >= 640.0 { 7 } else { 4 };
        let width = ((avail - GAP * (columns as f32 - 1.0)) / columns as f32)
            .floor()
            .clamp(64.0, 130.0);
        let mut picked = None;
        for row in self.icon_tiles.chunks(columns) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for (style, texture) in row {
                    if self.icon_tile(ui, *style, texture, width) {
                        picked = Some(*style);
                    }
                }
            });
            ui.add_space(GAP - 2.0);
        }
        picked
    }

    fn icon_tile(
        &self,
        ui: &mut egui::Ui,
        style: Style,
        texture: &TextureHandle,
        width: f32,
    ) -> bool {
        let pal = self.pal;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, TILE_H), Sense::click());
        focus_ring(ui, &pal, &resp, rect, 10.0);
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        // Sobre el fondo resaltado, el gris secundario no llega a 4,5:1.
        let (fill, edge, ink) = if style == Style::from_key(&self.prefs.app_icon) {
            (pal.hover, Stroke::new(1.5, pal.accent), pal.text)
        } else if resp.hovered() {
            let fill = pal.hover.gamma_multiply(0.6);
            (fill, Stroke::new(1.0, pal.border), pal.text)
        } else {
            (pal.bg, Stroke::new(1.0, pal.border), pal.secondary)
        };
        ui.painter().rect_filled(rect, 10.0, fill);
        ui.painter()
            .rect_stroke(rect, 10.0, edge, StrokeKind::Inside);
        let image = Pos2::new(rect.center().x, rect.min.y + 32.0);
        paint_texture(
            ui,
            texture,
            Rect::from_center_size(image, Vec2::splat(44.0)),
        );
        let name = ui.painter().layout(
            style.label(self.lang).to_string(),
            FontId::proportional(12.0),
            ink,
            width - 10.0,
        );
        let at = Pos2::new(
            rect.center().x - name.size().x / 2.0,
            rect.min.y + 62.0 + (30.0 - name.size().y).max(0.0) / 2.0,
        );
        ui.painter().galley(at, name, ink);
        resp.clicked()
    }
}
