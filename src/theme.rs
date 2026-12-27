use eframe::egui::{self, Color32};

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub text: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub light: bool,
    pub elevated: Color32,
    pub hover: Color32,
    pub secondary: Color32,
    pub muted: Color32,
    pub red: Color32,
    pub green: Color32,
    pub amber: Color32,
}

/// Colgar y el micrófono silenciado: el mismo rojo en los dos temas, con el icono en `ON_PICTURE`.
pub const HANG_UP: Color32 = Color32::from_rgb(0xb9, 0x1c, 0x1c);
/// Lo que se escribe sobre una imagen oscurecida.
pub const ON_PICTURE: Color32 = Color32::WHITE;

/// Redondeo de los controles.
pub const CONTROL_RADIUS: f32 = 8.0;
/// Redondeo de las tarjetas y las ventanas que se abren dentro.
pub const CARD_RADIUS: f32 = 12.0;

pub const THEMES: [(&str, &str); 2] = [("dark", "Dark"), ("light", "Light")];

fn hex(s: &str) -> Color32 {
    let v = u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0);
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Color intermedio: con `t` en 0 es `a` y en 1, `b`.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

pub fn palette(key: &str) -> Palette {
    let (bg, text, border, accent) = match key {
        "light" => ("#ffffff", "#1a1a1a", "#e0e0e0", "#000000"),
        _ => ("#101010", "#e0e0e0", "#2a2a2a", "#ffffff"),
    };
    let (bg, text, border, accent) = (hex(bg), hex(text), hex(border), hex(accent));
    let light =
        (0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32) / 255.0 > 0.5;
    // Todo color de texto llega a 4,5:1 sobre `bg` y `elevated` (docs/guidelines/design.md).
    let (faded, red, green, amber) = if light {
        (0.36, "#b91c1c", "#166534", "#92400e")
    } else {
        (0.42, "#f87171", "#22c55e", "#f59e0b")
    };
    Palette {
        bg,
        text,
        border,
        accent,
        light,
        elevated: mix(bg, text, 0.07),
        hover: mix(bg, text, 0.12),
        secondary: mix(text, bg, 0.35),
        muted: mix(text, bg, faded),
        red: hex(red),
        green: hex(green),
        amber: hex(amber),
    }
}

pub fn apply(ctx: &egui::Context, p: &Palette) {
    let mut v = if p.light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = p.bg;
    v.extreme_bg_color = p.elevated;
    v.override_text_color = Some(p.text);
    // El texto de ayuda de los campos: el gris propio de egui no llega a 4,5:1 en el tema claro.
    v.weak_text_color = Some(p.muted);
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, p.border);
    v.widgets.inactive.weak_bg_fill = p.elevated;
    v.widgets.hovered.bg_fill = p.hover;
    v.widgets.hovered.weak_bg_fill = p.hover;
    v.widgets.active.bg_fill = p.hover;
    v.widgets.active.weak_bg_fill = p.hover;
    v.selection.bg_fill = mix(p.bg, p.accent, 0.5);
    // Con el tema fijado, egui no pasa a sus colores de fábrica cuando Windows usa el contrario.
    ctx.set_theme(if p.light {
        egui::Theme::Light
    } else {
        egui::Theme::Dark
    });
    ctx.set_visuals(v);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Contraste WCAG entre dos colores opacos (de 1 a 21).
    fn contrast(a: Color32, b: Color32) -> f32 {
        let linear = |v: u8| {
            let c = v as f32 / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        let luminance =
            |c: Color32| 0.2126 * linear(c.r()) + 0.7152 * linear(c.g()) + 0.0722 * linear(c.b());
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn every_text_colour_is_readable_on_both_themes() {
        for (key, _) in THEMES {
            let p = palette(key);
            let inks = [
                ("text", p.text),
                ("secondary", p.secondary),
                ("muted", p.muted),
                ("red", p.red),
                ("green", p.green),
                ("amber", p.amber),
            ];
            for (name, ink) in inks {
                for back in [p.bg, p.elevated] {
                    let c = contrast(ink, back);
                    assert!(c >= 4.5, "{key}: {name} sobre {back:?} da {c:.2}:1");
                }
            }
        }
    }

    #[test]
    fn the_hint_inside_a_field_is_readable_on_both_themes() {
        for (key, _) in THEMES {
            let p = palette(key);
            let ctx = egui::Context::default();
            apply(&ctx, &p);
            let hint = ctx.global_style().visuals.weak_text_color();
            let c = contrast(hint, p.elevated);
            assert!(hint.a() == 255 && c >= 4.5, "{key}: {hint:?} da {c:.2}:1");
        }
    }
}
