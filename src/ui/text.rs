//! Textos: los tamaños que se repiten y los que se pintan a mano.
use super::style::semibold;
use crate::theme::Palette;
use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::Pos2;
use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText, Stroke, StrokeKind, Vec2};

pub fn say(
    ui: &mut egui::Ui,
    text: impl Into<String>,
    size: f32,
    color: Color32,
) -> egui::Response {
    ui.label(RichText::new(text).size(size).color(color))
}

/// Aclaración bajo un título o un control.
pub fn hint(ui: &mut egui::Ui, p: &Palette, text: &str) -> egui::Response {
    say(ui, text, 12.0, p.muted)
}

/// Nombre de un campo, encima de él.
pub fn caption(ui: &mut egui::Ui, p: &Palette, text: &str) -> egui::Response {
    say(ui, text, 12.5, p.secondary)
}

/// Dos líneas: el nombre y, debajo, una descripción que se recorta si no cabe.
pub fn name_and_about(ui: &mut egui::Ui, p: &Palette, name: &str, name_size: f32, about: &str) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.add(egui::Label::new(RichText::new(name).font(semibold(name_size))).truncate());
        ui.add(egui::Label::new(RichText::new(about).size(12.0).color(p.muted)).truncate());
    });
}

pub fn text_width(ui: &egui::Ui, text: &str, font: FontId) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_string(), font, Color32::WHITE)
        .size()
        .x
}

/// Margen interior de los campos de texto.
pub fn field_margin() -> egui::Margin {
    egui::Margin::symmetric(12, 9)
}

/// Campo que, al recibir el foco, se desplaza hasta quedar a la vista.
pub fn field(ui: &mut egui::Ui, edit: egui::TextEdit<'_>, width: f32) -> egui::Response {
    let response = ui.add(edit.margin(field_margin()).desired_width(width));
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    response
}

/// Con el botón derecho, el campo de una clave ofrece pegar: quien no usa Ctrl+V lo busca ahí. Lo pegado
/// sustituye a lo que hubiera: va oculto con puntos y no se vería que las dos se mezclan.
pub fn paste_menu(edit: &egui::Response, label: &str, length: usize) {
    // Bajo el campo, no donde esté el puntero: si sale de la ventana en ese instante, no se vería.
    let menu = egui::Popup::context_menu(edit).anchor(edit);
    menu.show(|ui| {
        if ui.button(label).clicked() {
            edit.request_focus(); // lo pegado va al campo que tenga el foco
            let mut state = egui::TextEdit::load_state(ui.ctx(), edit.id).unwrap_or_default();
            let all = CCursorRange::two(CCursor::new(0), CCursor::new(length));
            state.cursor.set_char_range(Some(all));
            state.store(ui.ctx(), edit.id);
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            ui.close();
        }
    });
}

/// Texto en una sola línea; si no cabe en `max_width`, termina en "…".
pub fn one_line(
    ui: &egui::Ui,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping {
        max_width: max_width.max(0.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    ui.painter().layout_job(job)
}

/// Lo que se dibuja en una tecla: las flechas como flechas, que se leen igual en cualquier idioma.
fn key_cap(part: &str) -> &str {
    match part {
        "Up" => "↑",
        "Down" => "↓",
        "Left" => "←",
        "Right" => "→",
        other => other,
    }
}

/// Dibuja un atajo ("Ctrl+Shift+E") como teclas, alineado a la derecha.
pub fn paint_keycaps(ui: &egui::Ui, p: &Palette, right: f32, cy: f32, combo: &str) {
    let parts: Vec<&str> = combo.split('+').map(key_cap).collect();
    let font = FontId::proportional(12.0);
    let widths: Vec<f32> = parts
        .iter()
        .map(|t| {
            (ui.painter()
                .layout_no_wrap(t.to_string(), font.clone(), p.text)
                .size()
                .x
                + 16.0)
                .max(26.0)
        })
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + 6.0 * (parts.len().saturating_sub(1)) as f32;
    let mut x = right - total;
    for (t, w) in parts.iter().zip(widths) {
        let r = Rect::from_min_size(Pos2::new(x, cy - 12.0), Vec2::new(w, 24.0));
        ui.painter().rect_filled(r, 6.0, p.hover);
        ui.painter()
            .rect_stroke(r, 6.0, Stroke::new(1.0, p.border), StrokeKind::Inside);
        ui.painter()
            .text(r.center(), Align2::CENTER_CENTER, *t, font.clone(), p.text);
        x += w + 6.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrow_keys_are_drawn_as_arrows() {
        assert_eq!(["Ctrl", "Shift", "Up"].map(key_cap), ["Ctrl", "Shift", "↑"]);
        assert_eq!(
            ["Down", "Left", "Right", "E"].map(key_cap),
            ["↓", "←", "→", "E"]
        );
    }
}
