//! El marco de la app: la ventana, la barra lateral y la pantalla que toca.
use crate::{app::*, attachments, persona, platform, theme::Palette};
use eframe::egui::{self, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use std::time::Duration;

pub const SIDEBAR_W: f32 = 200.0;

/// Alto de la cabecera (icono a la izquierda, minimizar y cerrar a la derecha).
pub const TOP_BAR_H: f32 = 44.0;

const RESIZE_MARGIN: f32 = 8.0;

/// Las esquinas son más fáciles de agarrar que los bordes.
const RESIZE_CORNER: f32 = 18.0;

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    /// Minimizada, eframe solo llama aquí: atender los eventos (también el borrado de emergencia)
    /// no puede depender de que la ventana se pinte.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.tick(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        platform::remember_window(frame);
        if std::mem::take(&mut self.files.pick) {
            // Con dueño, el diálogo sale delante de la app (que está siempre visible) y no detrás.
            let kinds = [attachments::convert::KINDS, &["txt", "md", "csv"]].concat();
            let dialog = rfd::FileDialog::new()
                .add_filter("PDF, Word, Excel, PowerPoint, TXT, MD, CSV", &kinds)
                .add_filter("*", &["*"])
                .set_parent(&*frame);
            self.choose_files(|| dialog.pick_files());
        }
        self.paint(ui);
        if self.export_asked() {
            let dialog = rfd::FileDialog::new()
                .add_filter("Markdown", &["md"])
                .set_title(self.lang.tr("Save session"))
                .set_parent(&*frame);
            self.choose_where(|name| dialog.set_file_name(name).save_file());
        }
    }
}

impl App {
    /// Un fotograma de toda la ventana.
    pub fn paint(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.prepare_frame(&ctx);
        let full = ui.max_rect();
        self.win_right = full.max.x;
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let radius = if maximized { 0.0 } else { 10.0 };

        ui.painter().rect_filled(full, radius, self.pal.bg);
        ui.painter().rect_stroke(
            full,
            radius,
            Stroke::new(1.0, self.pal.border),
            StrokeKind::Inside,
        );

        // En la sesión se puede mover la ventana arrastrando desde cualquier zona libre;
        // en las demás pantallas, desde la barra superior.
        let bar = Rect::from_min_size(full.min, Vec2::new(full.width(), TOP_BAR_H));
        let calling = self.view == View::Practice;
        let drag_zone = if (self.is_live() || calling) && !self.onboarding() {
            full
        } else {
            bar
        };
        let drag = ui.interact(
            drag_zone,
            ui.make_persistent_id("top_bar"),
            // Sin foco de teclado: arrastrar la ventana solo se hace con el ratón.
            Sense::CLICK | Sense::DRAG,
        );
        if drag.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }

        if self.onboarding() {
            self.window_buttons(ui, full);
            self.onboarding_ui(ui, full);
        } else if self.is_live() {
            self.live_ui(ui, full);
        } else if calling {
            self.call_ui(ui, full);
        } else {
            self.page_ui(ui, full);
        }

        self.draw_toast(ui, full);

        if !maximized {
            paint_resize_grip(ui, full, &self.pal);
            resize_grips(&ctx, full);
        }
    }

    /// Una pantalla con su menú lateral y su cabecera.
    fn page_ui(&mut self, ui: &mut egui::Ui, full: Rect) {
        let header = Rect::from_min_size(full.min, Vec2::new(full.width(), TOP_BAR_H));
        let sidebar = Rect::from_min_max(
            Pos2::new(full.min.x, header.max.y),
            Pos2::new(full.min.x + SIDEBAR_W, full.max.y),
        );
        ui.painter().line_segment(
            [sidebar.right_top(), sidebar.right_bottom()],
            Stroke::new(1.0, self.pal.border),
        );
        self.sidebar_ui(ui, sidebar);
        self.header_ui(ui, header);
        let body = Rect::from_min_max(
            Pos2::new(sidebar.max.x + 28.0, header.max.y + 14.0),
            Pos2::new(full.max.x - 28.0, full.max.y - 20.0),
        );
        if !self.shows_persona() {
            persona::release(ui.ctx());
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            match self.view {
                View::Home | View::Assistant | View::Practice => self.home_ui(ui),
                View::Connection => self.connection_ui(ui),
                View::History => self.history_ui(ui),
                View::Settings => self.settings_ui(ui),
                View::Help => self.shortcuts_ui(ui),
                View::Profiles => self.profiles_ui(ui),
                #[cfg(debug_assertions)]
                View::PersonaPreview => self.persona_preview_ui(ui),
            }
        });
    }

    /// ¿Se ve a alguna de las personas en esta pantalla? Si no, sus imágenes sobran en la memoria.
    fn shows_persona(&self) -> bool {
        #[cfg(debug_assertions)]
        if self.view == View::PersonaPreview {
            return true;
        }
        self.view == View::Home && self.home.practice
    }

    fn draw_toast(&mut self, ui: &mut egui::Ui, full: Rect) {
        let Some((msg, t)) = &self.toast else { return };
        let age = t.elapsed().as_secs_f32();
        let lasts = toast_seconds(msg);
        if age > lasts {
            self.toast = None;
            return;
        }
        ui.ctx().request_repaint_after(Duration::from_millis(60));
        let alpha = ((lasts - age) / 0.4).clamp(0.0, 1.0);
        paint_toast(ui.painter(), full, msg, &self.pal, alpha);
    }
}

/// Cuánto se ve un aviso: da tiempo a leerlo.
fn toast_seconds(msg: &str) -> f32 {
    const PER_CHARACTER: f32 = 0.06;
    (msg.chars().count() as f32 * PER_CHARACTER).clamp(1.8, 10.0)
}

/// Dibuja el aviso centrado cerca del pie y devuelve el sitio que ocupa.
fn paint_toast(painter: &egui::Painter, full: Rect, msg: &str, pal: &Palette, alpha: f32) -> Rect {
    let font = egui::FontId::proportional(13.0);
    // Un aviso largo pasa a varias líneas en vez de salirse de la ventana.
    let g = painter.layout(msg.to_string(), font, pal.text, full.width() - 64.0);
    let size = Vec2::new(g.size().x + 32.0, (g.size().y + 16.0).max(34.0));
    let rect = Rect::from_center_size(Pos2::new(full.center().x, full.max.y - 96.0), size);
    painter.rect_filled(rect, 17.0, pal.hover.gamma_multiply(alpha));
    painter.rect_stroke(
        rect,
        17.0,
        Stroke::new(1.0, pal.border.gamma_multiply(alpha)),
        StrokeKind::Inside,
    );
    painter.galley(
        Pos2::new(rect.min.x + 16.0, rect.center().y - g.size().y / 2.0),
        g,
        pal.text.gamma_multiply(alpha),
    );
    rect
}

/// Marca discreta en la esquina inferior derecha que indica que se puede estirar la ventana.
fn paint_resize_grip(ui: &egui::Ui, full: Rect, pal: &Palette) {
    let hovering = ui
        .ctx()
        .pointer_hover_pos()
        .is_some_and(|p| p.x > full.max.x - RESIZE_CORNER && p.y > full.max.y - RESIZE_CORNER);
    let color = if hovering {
        pal.text
    } else {
        pal.secondary.gamma_multiply(0.8)
    };
    for k in [5.0_f32, 9.0, 13.0] {
        ui.painter().line_segment(
            [
                Pos2::new(full.max.x - k - 2.0, full.max.y - 3.0),
                Pos2::new(full.max.x - 3.0, full.max.y - k - 2.0),
            ],
            Stroke::new(1.3, color),
        );
    }
}

fn resize_grips(ctx: &egui::Context, full: Rect) {
    use egui::viewport::ResizeDirection as D;
    let Some(p) = ctx.pointer_hover_pos() else {
        return;
    };
    let (m, c) = (RESIZE_MARGIN, RESIZE_CORNER);
    let (near_l, near_r, near_t, near_b) = (
        p.x < full.min.x + c,
        p.x > full.max.x - c,
        p.y < full.min.y + c,
        p.y > full.max.y - c,
    );
    let left = p.x < full.min.x + m || (near_l && (near_t || near_b));
    let right = p.x > full.max.x - m || (near_r && (near_t || near_b));
    let top = p.y < full.min.y + m || (near_t && (near_l || near_r));
    let bottom = p.y > full.max.y - m || (near_b && (near_l || near_r));
    let (dir, cursor) = match (left, right, top, bottom) {
        (true, _, true, _) => (D::NorthWest, egui::CursorIcon::ResizeNwSe),
        (_, true, true, _) => (D::NorthEast, egui::CursorIcon::ResizeNeSw),
        (true, _, _, true) => (D::SouthWest, egui::CursorIcon::ResizeNeSw),
        (_, true, _, true) => (D::SouthEast, egui::CursorIcon::ResizeNwSe),
        (true, ..) => (D::West, egui::CursorIcon::ResizeHorizontal),
        (_, true, ..) => (D::East, egui::CursorIcon::ResizeHorizontal),
        (_, _, true, _) => (D::North, egui::CursorIcon::ResizeVertical),
        (_, _, _, true) => (D::South, egui::CursorIcon::ResizeVertical),
        _ => return,
    };
    ctx.set_cursor_icon(cursor);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{paint, screen};
    use crate::{i18n::Lang, shortcuts, theme};

    #[test]
    fn a_long_notice_lasts_long_enough_to_be_read() {
        assert_eq!(toast_seconds("Copiado"), 1.8);
        assert!(toast_seconds(&"a".repeat(100)) > 5.0);
        assert_eq!(toast_seconds(&"a".repeat(5_000)), 10.0);
    }

    #[test]
    fn a_long_notice_stays_inside_the_smallest_window() {
        let ctx = egui::Context::default();
        // La ventana de sesión más pequeña.
        let full = Rect::from_min_size(Pos2::ZERO, LIVE_MIN_SIZE);
        let keys: Vec<String> = shortcuts::default_keybinds().into_values().collect();
        let msg = busy_shortcuts_message(Lang::Es, &keys);
        let mut rect = Rect::NOTHING;
        paint(&ctx, screen(full.size()), |ui| {
            rect = paint_toast(ui.painter(), full, &msg, &theme::palette("dark"), 1.0);
        });
        assert!(full.contains_rect(rect), "{rect:?}");
    }
}
