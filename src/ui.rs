//! Estilo y componentes de interfaz reutilizables (tipografía, tarjetas, interruptores, etc.).
use crate::theme::Palette;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Rect,
    RichText, Sense, Stroke, StrokeKind, TextStyle, Vec2,
};
use std::sync::Arc;

// Iconos de la fuente "Segoe Fluent Icons" / "Segoe MDL2 Assets" (incluidas en Windows 10/11).
pub const ICON_HOME: &str = "\u{E80F}";
pub const ICON_CONNECT: &str = "\u{E774}";
pub const ICON_WARN: &str = "\u{E7BA}";
pub const ICON_AI: &str = "\u{E82F}";
pub const ICON_HISTORY: &str = "\u{E81C}";
pub const ICON_SETTINGS: &str = "\u{E713}";
pub const ICON_KEYBOARD: &str = "\u{E765}";
pub const ICON_MINIMIZE: &str = "\u{E921}";
pub const ICON_CLOSE: &str = "\u{E8BB}";
pub const ICON_BACK: &str = "\u{E72B}";
pub const ICON_LEFT: &str = "\u{E76B}";
pub const ICON_RIGHT: &str = "\u{E76C}";
pub const ICON_SEND: &str = "\u{E724}";
pub const ICON_CAMERA: &str = "\u{E722}";
pub const ICON_PLAY: &str = "\u{E768}";
pub const ICON_DELETE: &str = "\u{E74D}";
pub const ICON_UP: &str = "\u{E74A}";
pub const ICON_PROFILE: &str = "\u{E77B}";
pub const ICON_EDIT: &str = "\u{E70F}";
pub const ICON_VIEW: &str = "\u{E7B3}";
pub const ICON_HIDE: &str = "\u{ED1A}";
pub const ICON_CHEVRON: &str = "\u{E70D}";
pub const ICON_ATTACH: &str = "\u{E723}";
pub const ICON_DOC: &str = "\u{E8A5}";
pub const ICON_CHECK: &str = "\u{E73E}";
pub const ICON_COPY: &str = "\u{E8C8}";
pub const ICON_PAUSE: &str = "\u{E769}";

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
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
            .get_mut(&FontFamily::Proportional)
            .unwrap()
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
        let r = CornerRadius::same(8);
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
        style.visuals.hyperlink_color = Color32::from_rgb(96, 165, 250);
        style.spacing.slider_width = 160.0;
        style.visuals.slider_trailing_fill = true;
        style.visuals.handle_shape = egui::style::HandleShape::Circle;
        style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.muted);
        style.visuals.widgets.active.bg_stroke = Stroke::new(1.0, p.secondary);
        style.visuals.window_corner_radius = CornerRadius::same(12);
        style.visuals.menu_corner_radius = CornerRadius::same(10);
        style.visuals.popup_shadow = egui::Shadow {
            offset: [0, 6],
            blur: 20,
            spread: 0,
            color: Color32::from_black_alpha(90),
        };
    });
}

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
        .corner_radius(12.0)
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
                ui.label(RichText::new(d).size(12.0).color(p.muted));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
    });
}

pub fn divider(ui: &mut egui::Ui, p: &Palette) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, p.border);
}

/// Interruptor tipo iOS con animación.
pub fn toggle(ui: &mut egui::Ui, p: &Palette, on: &mut bool) -> egui::Response {
    let size = Vec2::new(CONTROL_W, 34.0); // mismo tamaño que los desplegables
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.15);
    let track_off = p.hover;
    let track_on = p.accent;
    let lerp = |a: Color32, b: Color32| {
        Color32::from_rgb(
            (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8,
            (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8,
            (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8,
        )
    };
    ui.painter()
        .rect_filled(rect, 17.0, lerp(track_off, track_on));
    ui.painter()
        .rect_stroke(rect, 17.0, Stroke::new(1.0, p.border), StrokeKind::Inside);
    let knob_x = rect.min.x + 17.0 + t * (size.x - 34.0);
    let knob_color = if *on { p.bg } else { p.secondary };
    ui.painter()
        .circle_filled(egui::Pos2::new(knob_x, rect.center().y), 12.0, knob_color);
    focus_ring(ui, p, &resp, rect, 17.0);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Control segmentado (p. ej. English | Español). Devuelve true si cambió la selección.
pub fn segmented<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    p: &Palette,
    current: &mut T,
    options: &[(T, &str)],
) -> bool {
    let mut changed = false;
    egui::Frame::NONE
        .fill(p.bg)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(9.0)
        .inner_margin(3.0)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            // `horizontal` se invierte dentro de una fila de derecha a izquierda: se compensa
            // para que las opciones siempre se lean en el orden dado.
            let rtl = ui.layout().prefer_right_to_left();
            // Todos los botones del grupo miden lo mismo: el del texto más largo, con un mínimo común.
            let btn_w = options
                .iter()
                .map(|(_, l)| {
                    ui.painter()
                        .layout_no_wrap(l.to_string(), FontId::proportional(13.0), p.text)
                        .size()
                        .x
                        + 22.0
                })
                .fold(96.0_f32, f32::max);
            let ordered: Vec<&(T, &str)> = if rtl {
                options.iter().rev().collect()
            } else {
                options.iter().collect()
            };
            ui.horizontal(|ui| {
                for (value, label) in ordered {
                    let selected = *current == *value;
                    let text = RichText::new(*label).size(13.0).color(if selected {
                        p.text
                    } else {
                        p.secondary
                    });
                    let btn = egui::Button::new(text)
                        .fill(if selected {
                            p.hover
                        } else {
                            Color32::TRANSPARENT
                        })
                        .stroke(Stroke::NONE)
                        .corner_radius(7.0)
                        .min_size(Vec2::new(btn_w, 26.0));
                    let resp = ui.add(btn);
                    // Con relleno y borde propios, egui no deja ver cuál tiene el foco.
                    focus_ring(ui, p, &resp, resp.rect, 7.0);
                    if resp.clicked() && !selected {
                        *current = *value;
                        changed = true;
                    }
                }
            });
        });
    changed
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
    let (fill, fg) = if primary {
        (p.accent, p.bg)
    } else {
        (p.elevated, p.text)
    };
    let size = Vec2::new(width.unwrap_or(0.0), 38.0);
    let galley_w = {
        let f = FontId::proportional(14.0);
        ui.painter()
            .layout_no_wrap(text.to_string(), f, fg)
            .size()
            .x
            + if icon.is_some() { 26.0 } else { 0.0 }
            + 32.0
    };
    let size = Vec2::new(size.x.max(galley_w), size.y);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hovered = resp.hovered();
    let mut f = fill;
    if hovered {
        let k = if primary { 0.88 } else { 1.0 };
        f = if primary {
            Color32::from_rgb(
                (f.r() as f32 * k) as u8,
                (f.g() as f32 * k) as u8,
                (f.b() as f32 * k) as u8,
            )
        } else {
            p.hover
        };
    }
    ui.painter().rect_filled(rect, 10.0, f);
    if !primary {
        ui.painter()
            .rect_stroke(rect, 10.0, Stroke::new(1.0, p.border), StrokeKind::Inside);
    }
    let text_w = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::proportional(14.0), fg)
        .size()
        .x;
    if let Some(ic) = icon {
        let total = text_w + 26.0;
        let x = rect.center().x - total / 2.0;
        ui.painter().text(
            egui::Pos2::new(x + 8.0, rect.center().y),
            Align2::CENTER_CENTER,
            ic,
            icon_font(15.0),
            fg,
        );
        ui.painter().text(
            egui::Pos2::new(x + 26.0, rect.center().y),
            Align2::LEFT_CENTER,
            text,
            semibold(14.0),
            fg,
        );
    } else {
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            text,
            semibold(14.0),
            fg,
        );
    }
    focus_ring(ui, p, &resp, rect, 10.0);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Botón de icono cuadrado y discreto.
pub fn icon_button(
    ui: &mut egui::Ui,
    p: &Palette,
    icon: &str,
    size: f32,
    enabled: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let active = enabled && resp.hovered();
    if active {
        ui.painter().rect_filled(rect, 8.0, p.hover);
    }
    let color = if enabled { p.text } else { p.muted };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        icon,
        icon_font(size * 0.46),
        color,
    );
    focus_ring(ui, p, &resp, rect, 8.0);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Recorta el texto con "…" para que no pase del ancho indicado (letra de 14 puntos).
fn fit(ui: &egui::Ui, text: &str, max_w: f32) -> String {
    let width = |t: &str| {
        ui.painter()
            .layout_no_wrap(t.to_string(), FontId::proportional(14.0), Color32::WHITE)
            .size()
            .x
    };
    if width(text) <= max_w {
        return text.to_string();
    }
    let mut short: String = text.to_string();
    while !short.is_empty() && width(&format!("{}…", short.trim_end())) > max_w {
        short.pop();
    }
    format!("{}…", short.trim_end())
}

/// Texto centrado y, si la hay, su etiqueta en forma de píldora a la derecha (el conjunto queda centrado).
fn paint_option(
    ui: &egui::Ui,
    p: &Palette,
    center: egui::Pos2,
    text: &str,
    tag: Option<&str>,
    color: Color32,
    max_w: f32,
) {
    let font = FontId::proportional(14.0);
    let tag_galley = tag.map(|t| {
        ui.painter()
            .layout_no_wrap(t.to_string(), semibold(11.0), p.bg)
    });
    let pill_w = tag_galley.as_ref().map_or(0.0, |g| g.size().x + 16.0);
    let gap = if tag_galley.is_some() { 8.0 } else { 0.0 };
    let shown = fit(ui, text, max_w - pill_w - gap);
    let galley = ui.painter().layout_no_wrap(shown, font, color);
    let left = center.x - (galley.size().x + gap + pill_w) / 2.0;
    let text_w = galley.size().x;
    ui.painter().galley(
        egui::Pos2::new(left, center.y - galley.size().y / 2.0),
        galley,
        color,
    );
    if let Some(g) = tag_galley {
        let pill = Rect::from_min_size(
            egui::Pos2::new(left + text_w + gap, center.y - 9.0),
            Vec2::new(pill_w, 18.0),
        );
        ui.painter().rect_filled(pill, 9.0, p.accent);
        ui.painter().galley(
            egui::Pos2::new(
                pill.center().x - g.size().x / 2.0,
                pill.center().y - g.size().y / 2.0,
            ),
            g,
            p.bg,
        );
    }
}

/// Desplegable con el texto centrado (tanto el valor elegido como las opciones).
/// `options`: (seleccionada, texto). Devuelve el índice de la opción elegida.
pub fn combo(
    ui: &mut egui::Ui,
    p: &Palette,
    salt: &str,
    selected: &str,
    width: f32,
    options: &[(bool, String)],
) -> Option<usize> {
    combo_tagged(ui, p, salt, selected, width, options, None)
}

/// Igual que `combo`, con una etiqueta tipo píldora junto a una de las opciones: (posición, texto).
pub fn combo_tagged(
    ui: &mut egui::Ui,
    p: &Palette,
    salt: &str,
    selected: &str,
    width: f32,
    options: &[(bool, String)],
    tag: Option<(usize, &str)>,
) -> Option<usize> {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.painter()
        .rect_filled(rect, 8.0, if resp.hovered() { p.hover } else { p.bg });
    ui.painter()
        .rect_stroke(rect, 8.0, Stroke::new(1.0, p.border), StrokeKind::Inside);
    focus_ring(ui, p, &resp, rect, 8.0);
    // La etiqueta acompaña al valor elegido solo si ese valor es el etiquetado.
    let chosen_tag = tag
        .filter(|(i, _)| options.get(*i).is_some_and(|o| o.0))
        .map(|t| t.1);
    paint_option(
        ui,
        p,
        rect.center(),
        selected,
        chosen_tag,
        p.text,
        width - 38.0,
    );
    ui.painter().text(
        egui::Pos2::new(rect.max.x - 12.0, rect.center().y),
        Align2::CENTER_CENTER,
        ICON_CHEVRON,
        icon_font(9.0),
        p.secondary,
    );
    let mut chosen = None;
    egui::Popup::menu(&resp)
        .id(ui.make_persistent_id(salt))
        .width(width)
        .show(|ui| {
            ui.set_min_width(width - 12.0);
            // Con muchas opciones se desplaza en vez de salirse de la ventana.
            let max_height = (ui.ctx().content_rect().height() - 32.0).max(64.0);
            egui::ScrollArea::vertical()
                .max_height(max_height)
                .show(ui, |ui| {
                    for (i, (is_sel, label)) in options.iter().enumerate() {
                        // Se pinta a mano para que el texto quede centrado.
                        let (r, item) =
                            ui.allocate_exact_size(Vec2::new(width - 12.0, 32.0), Sense::click());
                        if *is_sel || item.hovered() || item.has_focus() {
                            ui.painter().rect_filled(r, 6.0, p.hover);
                        }
                        paint_option(
                            ui,
                            p,
                            r.center(),
                            label,
                            tag.filter(|t| t.0 == i).map(|t| t.1),
                            if *is_sel { p.text } else { p.secondary },
                            width - 20.0,
                        );
                        if item
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            chosen = Some(i);
                            ui.close();
                        }
                    }
                });
        });
    chosen
}

/// Ancho común de los desplegables y los interruptores de las filas de configuración.
pub const CONTROL_W: f32 = 150.0;

/// Selector desplegable de una opción entre varias (mismo aspecto y ancho en todas las filas).
/// Devuelve true si cambió la selección.
pub fn select<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    p: &Palette,
    salt: &str,
    current: &mut T,
    options: &[(T, &str)],
) -> bool {
    let shown = options
        .iter()
        .find(|(v, _)| *v == *current)
        .map(|(_, l)| *l)
        .unwrap_or("");
    let opts: Vec<(bool, String)> = options
        .iter()
        .map(|(v, l)| (*v == *current, l.to_string()))
        .collect();
    match combo(ui, p, salt, shown, CONTROL_W, &opts) {
        Some(i) => {
            let changed = options[i].0 != *current;
            *current = options[i].0;
            changed
        }
        None => false,
    }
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

/// Botón principal solo con icono (para ventanas estrechas).
pub fn icon_primary_button(
    ui: &mut egui::Ui,
    p: &Palette,
    icon: &str,
    width: f32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 38.0), Sense::click());
    let fill = if resp.hovered() {
        Color32::from_rgb(
            (p.accent.r() as f32 * 0.88) as u8,
            (p.accent.g() as f32 * 0.88) as u8,
            (p.accent.b() as f32 * 0.88) as u8,
        )
    } else {
        p.accent
    };
    ui.painter().rect_filled(rect, 10.0, fill);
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
                    control = icon_button(ui, &p, ICON_CLOSE, 28.0, true).rect;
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
            ("icon", |ui, p| icon_button(ui, p, ICON_CLOSE, 28.0, true)),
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
