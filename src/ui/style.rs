//! Tipografía, espacios y redondeos generales.
use crate::theme::{Palette, CARD_RADIUS, CONTROL_RADIUS, LINK};
use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
    Vec2,
};
use std::sync::Arc;

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

/// Carga Segoe UI (texto) y Segoe Fluent Icons (iconos) del sistema; si faltan, usa las fuentes de egui.
pub fn setup(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let dir = std::path::PathBuf::from(
        std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()),
    )
    .join("Fonts");
    let mut load = |name: &str, files: &[&str]| -> bool {
        for f in files {
            if let Ok(bytes) = std::fs::read(dir.join(f)) {
                fonts
                    .font_data
                    .insert(name.to_string(), Arc::new(FontData::from_owned(bytes)));
                return true;
            }
        }
        false
    };
    let has_text = load("segoe", &["segoeui.ttf"]);
    let has_semibold = load("segoe-semibold", &["seguisb.ttf", "segoeuib.ttf"]);
    let has_icons = load("icons", &["SegoeIcons.ttf", "segmdl2.ttf"]);
    if has_text {
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "segoe".into());
    }
    let base: Vec<String> = fonts.families[&FontFamily::Proportional].clone();
    let mut semi = base.clone();
    if has_semibold {
        semi.insert(0, "segoe-semibold".into());
    }
    fonts
        .families
        .insert(FontFamily::Name("semibold".into()), semi);
    let mut icons = base;
    if has_icons {
        icons.insert(0, "icons".into());
    }
    fonts
        .families
        .insert(FontFamily::Name("icons".into()), icons);
    ctx.set_fonts(fonts);
}

/// Tamaños, espaciados y redondeos generales.
pub fn style(ctx: &egui::Context, p: &Palette) {
    ctx.all_styles_mut(|style| {
        style.text_styles.insert(TextStyle::Heading, semibold(24.0));
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(14.0));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(14.0));
        style
            .text_styles
            .insert(TextStyle::Small, FontId::proportional(12.0));
        style
            .text_styles
            .insert(TextStyle::Monospace, FontId::monospace(13.0));
        style.spacing.item_spacing = Vec2::new(10.0, 8.0);
        style.spacing.button_padding = Vec2::new(14.0, 7.0);
        style.spacing.interact_size.y = 34.0;
        style.spacing.text_edit_width = 280.0;
        style.spacing.combo_width = 240.0;
        // La barra se ve sin pasar el cursor: avisa de que la pantalla sigue hacia abajo.
        style.spacing.scroll.dormant_handle_opacity = 0.5;
        let r = CornerRadius::same(CONTROL_RADIUS);
        for w in [
            &mut style.visuals.widgets.noninteractive,
            &mut style.visuals.widgets.inactive,
            &mut style.visuals.widgets.hovered,
            &mut style.visuals.widgets.active,
            &mut style.visuals.widgets.open,
        ] {
            w.corner_radius = r;
        }
        style.visuals.widgets.inactive.bg_fill = p.hover; // raíl de los deslizadores
        style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
        style.visuals.hyperlink_color = LINK;
        style.spacing.slider_width = 160.0;
        style.visuals.slider_trailing_fill = true;
        style.visuals.handle_shape = egui::style::HandleShape::Circle;
        style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.muted);
        style.visuals.widgets.active.bg_stroke = Stroke::new(1.0, p.secondary);
        style.visuals.window_corner_radius = CornerRadius::same(CARD_RADIUS);
        style.visuals.menu_corner_radius = CornerRadius::same(10);
        style.visuals.popup_shadow = egui::Shadow {
            offset: [0, 6],
            blur: 20,
            spread: 0,
            color: Color32::from_black_alpha(90),
        };
    });
}
