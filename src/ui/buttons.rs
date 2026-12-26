//! Botones.
use super::{icons::icon_font, layout::focus_ring, style::semibold, text::text_width};
use crate::theme::{Palette, CONTROL_RADIUS};
use crate::{i18n::Lang, theme::mix};
use eframe::egui::{
    self, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Vec2,
};

/// Cuánto se oscurece el color de acento al pasar el cursor.
const HOVER_SHADE: f32 = 0.12;

fn accent_fill(p: &Palette, hovered: bool) -> Color32 {
    if hovered {
        mix(p.accent, Color32::BLACK, HOVER_SHADE)
    } else {
        p.accent
    }
}

/// Botón principal (relleno con el color de acento) o secundario.
pub fn button(
    ui: &mut egui::Ui,
    p: &Palette,
    icon: Option<&str>,
    text: &str,
    primary: bool,
    width: Option<f32>,
) -> egui::Response {
    const ICON_W: f32 = 26.0;
    let text_w = text_width(ui, text, FontId::proportional(14.0));
    let content_w = text_w + if icon.is_some() { ICON_W } else { 0.0 };
    let size = Vec2::new(width.unwrap_or(0.0).max(content_w + 32.0), 38.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let (fill, ink) = match (primary, resp.hovered()) {
        (true, hovered) => (accent_fill(p, hovered), p.bg),
        (false, true) => (p.hover, p.text),
        (false, false) => (p.elevated, p.text),
    };
    ui.painter().rect_filled(rect, 10.0, fill);
    if !primary {
        ui.painter()
            .rect_stroke(rect, 10.0, Stroke::new(1.0, p.border), StrokeKind::Inside);
    }
    let center = rect.center();
    let (text_at, align) = if let Some(icon) = icon {
        let left = center.x - content_w / 2.0;
        ui.painter().text(
            egui::Pos2::new(left + 8.0, center.y),
            Align2::CENTER_CENTER,
            icon,
            icon_font(15.0),
            ink,
        );
        (
            egui::Pos2::new(left + ICON_W, center.y),
            Align2::LEFT_CENTER,
        )
    } else {
        (center, Align2::CENTER_CENTER)
    };
    ui.painter().text(text_at, align, text, semibold(14.0), ink);
    focus_ring(ui, p, &resp, rect, 10.0);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Botón principal solo con icono (para ventanas estrechas).
pub fn icon_primary_button(
    ui: &mut egui::Ui,
    p: &Palette,
    icon: &str,
    width: f32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 38.0), Sense::click());
    ui.painter()
        .rect_filled(rect, 10.0, accent_fill(p, resp.hovered()));
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        icon,
        icon_font(16.0),
        p.bg,
    );
    focus_ring(ui, p, &resp, rect, 10.0);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Botón de icono cuadrado y discreto.
pub fn icon_button(ui: &mut egui::Ui, p: &Palette, icon: &str, size: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, CONTROL_RADIUS, p.hover);
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        icon,
        icon_font(size * 0.46),
        p.text,
    );
    focus_ring(ui, p, &resp, rect, CONTROL_RADIUS);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Botón de icono posicionado a mano (barras con diseño propio).
pub struct IconAt<'a> {
    pub id: &'a str,
    pub icon: &'a str,
    pub tip: &'a str,
    pub color: Color32,
    pub enabled: bool,
}

impl IconAt<'_> {
    pub fn show(self, ui: &mut egui::Ui, p: &Palette, rect: Rect) -> egui::Response {
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let resp = ui.interact(rect, ui.make_persistent_id(self.id), sense);
        if self.enabled && resp.hovered() {
            ui.painter().rect_filled(rect, CONTROL_RADIUS, p.hover);
        }
        focus_ring(ui, p, &resp, rect, CONTROL_RADIUS);
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            self.icon,
            icon_font(15.0),
            if self.enabled { self.color } else { p.border },
        );
        if !self.enabled {
            return resp;
        }
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, self.enabled, self.tip));
        resp.on_hover_text(self.tip)
            .on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

/// Lo que se contesta antes de borrar algo.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Confirm {
    Delete,
    Cancel,
}

impl Confirm {
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::Delete => lang.tr("Delete"),
            Self::Cancel => lang.tr("Cancel"),
        }
    }

    pub fn color(self, p: &Palette) -> Color32 {
        match self {
            Self::Delete => p.red,
            Self::Cancel => p.secondary,
        }
    }
}

/// «Borrar · Cancelar» al final de una fila de derecha a izquierda.
pub fn confirm_delete(ui: &mut egui::Ui, p: &Palette, lang: Lang, size: f32) -> Option<Confirm> {
    let mut answer = None;
    for choice in [Confirm::Cancel, Confirm::Delete] {
        let text = RichText::new(choice.label(lang))
            .size(size)
            .color(choice.color(p));
        let resp = ui.add(egui::Button::new(text).frame(false));
        focus_ring(ui, p, &resp, resp.rect, 6.0);
        if resp.clicked() {
            answer = Some(choice);
        }
    }
    answer
}
