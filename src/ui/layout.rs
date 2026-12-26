//! Cómo se coloca el contenido: tarjetas, filas, separadores y desplazamiento.
use super::{style::semibold, text::hint};
use crate::theme::{Palette, CARD_RADIUS};
use eframe::egui::{self, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};

/// Ancho común de los desplegables y los interruptores de las filas de configuración.
pub const CONTROL_W: f32 = 150.0;

/// Aro alrededor del control que tiene el foco del teclado: los pintados a mano no traen ninguno.
pub fn focus_ring(ui: &egui::Ui, p: &Palette, resp: &egui::Response, rect: Rect, rounding: f32) {
    // Al llegar con Tab a un control fuera de la vista, la página se desplaza hasta él.
    if resp.gained_focus() {
        resp.scroll_to_me(None);
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            rounding + 2.0,
            Stroke::new(2.0, p.accent),
            StrokeKind::Outside,
        );
    }
}

pub fn card<R>(ui: &mut egui::Ui, p: &Palette, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::NONE
        .fill(p.elevated)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CARD_RADIUS)
        .inner_margin(egui::Margin::symmetric(18, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

pub fn card_title(ui: &mut egui::Ui, p: &Palette, text: &str) {
    ui.label(RichText::new(text).font(semibold(12.0)).color(p.secondary));
    ui.add_space(2.0);
}

/// Fila de ajuste: título (y descripción) a la izquierda, control a la derecha.
pub fn setting_row(
    ui: &mut egui::Ui,
    p: &Palette,
    title: &str,
    desc: Option<&str>,
    control: impl FnOnce(&mut egui::Ui),
) {
    ui.horizontal(|ui| {
        ui.set_min_height(38.0);
        let left_max = (ui.available_width() - CONTROL_W - 30.0).max(150.0);
        ui.vertical(|ui| {
            ui.set_max_width(left_max); // si falta sitio, el texto pasa a otra línea en vez de quedar tapado
            ui.spacing_mut().item_spacing.y = 1.0;
            if desc.is_none() {
                ui.add_space(8.0); // centra el título solo, a la altura del control
            }
            ui.label(RichText::new(title).font(FontId::proportional(14.0)));
            if let Some(d) = desc {
                hint(ui, p, d);
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
    });
}

pub fn divider(ui: &mut egui::Ui, p: &Palette) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, p.border);
}

/// Área con scroll que llega hasta el borde derecho de la ventana (la barra queda al ras);
/// el contenido conserva el ancho y el margen originales.
pub fn scroll_flush<R>(
    ui: &mut egui::Ui,
    win_right: f32,
    salt: &str,
    add: impl FnOnce(&mut egui::Ui) -> R,
) {
    let r = ui.available_rect_before_wrap();
    let wide = Rect::from_min_max(r.min, egui::Pos2::new(win_right.max(r.max.x), r.max.y));
    let content_w = r.width();
    ui.scope_builder(egui::UiBuilder::new().max_rect(wide), |ui| {
        egui::ScrollArea::vertical()
            .id_salt(salt)
            .auto_shrink([false, false])
            .scroll_source(
                egui::scroll_area::ScrollSource::MOUSE_WHEEL
                    | egui::scroll_area::ScrollSource::SCROLL_BAR,
            )
            .show(ui, |ui| {
                ui.set_max_width(content_w);
                add(ui)
            });
    });
}

/// Barra de avance: el fondo siempre se ve (al empezar está vacía, no un punto suelto).
/// `done` va de 0 a 1.
pub fn progress_bar(ui: &mut egui::Ui, p: &Palette, size: Vec2, done: f32) {
    let (bar, _) = ui.allocate_exact_size(size, Sense::hover());
    let radius = size.y / 2.0;
    ui.painter().rect_filled(bar, radius, p.hover);
    let width = bar.width() * done.clamp(0.0, 1.0);
    if width > 0.0 {
        ui.painter().rect_filled(
            Rect::from_min_size(bar.min, Vec2::new(width.max(size.y), size.y)),
            radius,
            p.green,
        );
    }
}
