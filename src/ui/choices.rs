//! Controles para elegir: interruptor, segmentos y desplegables.
use super::*;
use crate::theme::mix;

/// Interruptor tipo iOS con animación.
pub fn toggle(ui: &mut egui::Ui, p: &Palette, on: &mut bool) -> egui::Response {
    let size = Vec2::new(CONTROL_W, 34.0); // mismo tamaño que los desplegables
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.15);
    ui.painter()
        .rect_filled(rect, 17.0, mix(p.hover, p.accent, t));
    ui.painter()
        .rect_stroke(rect, 17.0, Stroke::new(1.0, p.border), StrokeKind::Inside);
    let knob_x = rect.min.x + 17.0 + t * (size.x - 34.0);
    let knob_color = if *on { p.bg } else { p.secondary };
    ui.painter()
        .circle_filled(egui::Pos2::new(knob_x, rect.center().y), 12.0, knob_color);
    focus_ring(ui, p, &resp, rect, 17.0);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Lo que ocupa un segmento con ese texto.
pub fn segment_width(ui: &egui::Ui, label: &str) -> f32 {
    text_width(ui, label, FontId::proportional(13.0)) + 22.0
}

/// Uno de los botones de un grupo del que solo se elige uno.
pub fn segment(
    ui: &mut egui::Ui,
    p: &Palette,
    label: &str,
    selected: bool,
    size: Vec2,
) -> egui::Response {
    let (fill, ink) = if selected {
        (p.hover, p.text)
    } else {
        (Color32::TRANSPARENT, p.secondary)
    };
    let resp = ui.add(
        egui::Button::new(RichText::new(label).size(13.0).color(ink))
            .fill(fill)
            .stroke(Stroke::NONE)
            .corner_radius(7.0)
            .min_size(size),
    );
    // Con relleno y borde propios, egui no deja ver cuál tiene el foco.
    focus_ring(ui, p, &resp, resp.rect, 7.0);
    resp
}

/// Marco de un grupo de segmentos.
pub fn segment_group(p: &Palette) -> egui::Frame {
    egui::Frame::NONE
        .fill(p.bg)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(9.0)
        .inner_margin(3.0)
}

/// Control segmentado (p. ej. English | Español). Devuelve true si cambió la selección.
pub fn segmented<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    p: &Palette,
    current: &mut T,
    options: &[(T, &str)],
) -> bool {
    let mut changed = false;
    segment_group(p).show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        // `horizontal` se invierte dentro de una fila de derecha a izquierda: se compensa
        // para que las opciones siempre se lean en el orden dado.
        let rtl = ui.layout().prefer_right_to_left();
        // Todos los botones del grupo miden lo mismo: el del texto más largo, con un mínimo común.
        let btn_w = options
            .iter()
            .map(|(_, l)| segment_width(ui, l))
            .fold(96.0_f32, f32::max);
        let ordered: Vec<&(T, &str)> = if rtl {
            options.iter().rev().collect()
        } else {
            options.iter().collect()
        };
        ui.horizontal(|ui| {
            for (value, label) in ordered {
                let selected = *current == *value;
                let resp = segment(ui, p, label, selected, Vec2::new(btn_w, 26.0));
                if resp.clicked() && !selected {
                    *current = *value;
                    changed = true;
                }
            }
        });
    });
    changed
}

/// Recorta el texto con "…" para que no pase del ancho indicado (letra de 14 puntos).
fn fit(ui: &egui::Ui, text: &str, max_w: f32) -> String {
    let width = |t: &str| text_width(ui, t, FontId::proportional(14.0));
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
