//! Componentes de interfaz compartidos: cada elemento visual se define aquí una vez.
mod buttons;
mod choices;
mod icons;
mod layout;
mod style;
mod text;

pub use self::{buttons::*, choices::*, icons::*, layout::*, style::*, text::*};

use crate::theme::Palette;
use eframe::egui::{
    self, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Vec2,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_with_more_content_shows_it_without_hovering() {
        let ctx = egui::Context::default();
        style(&ctx, &crate::theme::palette("dark"));
        let scroll = ctx.global_style().spacing.scroll;
        assert!(scroll.dormant_handle_opacity >= 0.4);
    }

    /// Un fotograma sin ventana: las texturas no tienen dónde cargarse.
    fn run(
        ctx: &egui::Context,
        input: egui::RawInput,
        add: impl FnMut(&mut egui::Ui),
    ) -> egui::FullOutput {
        let mut output = ctx.run_ui(input, add);
        output.textures_delta.clear();
        output
    }

    /// Interfaz sin ventana: las fuentes de la app y una pantalla del tamaño pedido.
    fn headless(size: Vec2) -> (egui::Context, egui::RawInput, Palette) {
        let ctx = egui::Context::default();
        setup(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        };
        run(&ctx, input.clone(), |_| {});
        (ctx, input, crate::theme::palette("dark"))
    }

    /// ¿Se ha pintado un aro de foco (trazo de 2 puntos, sin relleno)?
    fn has_ring(shape: &egui::Shape) -> bool {
        match shape {
            egui::Shape::Rect(r) => r.stroke.width == 2.0 && r.fill == Color32::TRANSPARENT,
            egui::Shape::Vec(list) => list.iter().any(has_ring),
            _ => false,
        }
    }

    #[test]
    fn tab_scrolls_the_page_to_the_focused_control() {
        let (ctx, input, p) = headless(Vec2::new(200.0, 100.0));
        let mut control = Rect::NOTHING;
        let mut tab = input.clone();
        tab.events.push(egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        // El desplazamiento es animado: se dejan pasar fotogramas.
        for frame in std::iter::once(tab).chain(std::iter::repeat_n(input, 60)) {
            run(&ctx, frame, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add_space(400.0);
                    control = icon_button(ui, &p, ICON_CLOSE, 28.0).rect;
                });
            });
        }
        assert!(control.bottom() <= 100.0, "{control:?}");
    }

    #[test]
    fn hand_painted_controls_show_the_keyboard_focus() {
        type Widget = fn(&mut egui::Ui, &Palette) -> egui::Response;
        let widgets: [(&str, Widget); 6] = [
            ("segmented", |ui, p| {
                segmented(ui, p, &mut 1, &[(1, "a"), (2, "b")]);
                ui.response()
            }),
            ("button", |ui, p| button(ui, p, None, "Probar", false, None)),
            ("toggle", |ui, p| toggle(ui, p, &mut true)),
            ("icon", |ui, p| icon_button(ui, p, ICON_CLOSE, 28.0)),
            ("primary", |ui, p| {
                icon_primary_button(ui, p, ICON_SEND, 40.0)
            }),
            ("combo", |ui, p| {
                combo(ui, p, "salt", "a", 120.0, &[(true, "a".into())]);
                ui.response()
            }),
        ];
        for (name, widget) in widgets {
            let (ctx, input, p) = headless(Vec2::new(560.0, 420.0));
            let without = run(&ctx, input.clone(), |ui| {
                widget(ui, &p);
            });
            assert!(!without.shapes.iter().any(|s| has_ring(&s.shape)), "{name}");
            // El primer Tab lleva el foco al primer control.
            let mut press = input.clone();
            press.events.push(egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
            run(&ctx, press, |ui| {
                widget(ui, &p);
            });
            let focused = run(&ctx, input.clone(), |ui| {
                widget(ui, &p);
            });
            assert!(focused.shapes.iter().any(|s| has_ring(&s.shape)), "{name}");
        }
    }

    #[test]
    fn a_long_dropdown_stays_inside_the_window() {
        let (ctx, input, p) = headless(Vec2::new(560.0, 420.0));
        let options: Vec<(bool, String)> =
            (0..100).map(|i| (i == 0, format!("Perfil {i}"))).collect();
        let mut popup = egui::Id::NULL;
        let mut frame = || {
            run(&ctx, input.clone(), |ui| {
                popup = ui.make_persistent_id("profiles");
                combo(ui, &p, "profiles", "Perfil 0", 200.0, &options);
            });
            popup
        };
        let id = frame();
        egui::Popup::open_id(&ctx, id);
        for _ in 0..3 {
            frame();
        }
        let area = ctx
            .memory(|m| m.area_rect(id))
            .expect("el menú está abierto");
        assert!(area.min.y >= 0.0 && area.max.y <= 420.0, "{area:?}");
    }
}
