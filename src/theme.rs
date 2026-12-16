use eframe::egui::{self, Color32};

#[derive(Clone)]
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
}

pub const THEMES: [(&str, &str); 2] = [("dark", "Dark"), ("light", "Light")];

fn hex(s: &str) -> Color32 {
    let v = u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0);
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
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
    Palette {
        bg,
        text,
        border,
        accent,
        light,
        elevated: mix(bg, text, 0.07),
        hover: mix(bg, text, 0.12),
        secondary: mix(text, bg, 0.35),
        muted: mix(text, bg, 0.6),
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
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, p.border);
    v.widgets.inactive.bg_fill = p.elevated;
    v.widgets.inactive.weak_bg_fill = p.elevated;
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, p.border);
    v.widgets.hovered.bg_fill = p.hover;
    v.widgets.hovered.weak_bg_fill = p.hover;
    v.widgets.active.bg_fill = p.hover;
    v.widgets.active.weak_bg_fill = p.hover;
    v.selection.bg_fill = mix(p.bg, p.accent, 0.5);
    ctx.set_visuals(v);
}
