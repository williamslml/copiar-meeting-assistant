//! Botones de un clic: respuestas automáticas, cuándo se mira la pantalla y las acciones rápidas.
use super::PAD;
use crate::{
    app::{App, MicrophoneState},
    i18n::Lang,
    prompts::{self, QuickAction, QUICK_ACTIONS},
    theme::Palette,
    ui::*,
    vision::ScreenMode,
};
use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Vec2,
};
use std::ops::Range;

const GAP: f32 = 6.0;
const ROW_H: f32 = 30.0;
const RADIUS: f32 = ROW_H / 2.0;

#[derive(Clone, Copy)]
enum Pill {
    Auto,
    View,
    Microphone(MicrophoneState),
    Quick(&'static QuickAction),
}

impl Pill {
    /// El del micrófono solo está si se activó en los ajustes.
    fn all(microphone: Option<MicrophoneState>) -> impl Iterator<Item = Self> {
        [Self::Auto, Self::View]
            .into_iter()
            .chain(microphone.map(Self::Microphone))
            .chain(QUICK_ACTIONS.iter().map(Self::Quick))
    }

    fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::Auto => lang.tr("Auto"),
            Self::View => lang.tr("Screen"),
            Self::Microphone(state) => lang.tr(microphone_label(state)),
            Self::Quick(action) => lang.tr(action.label),
        }
    }

    /// Lo que ocupa además del texto.
    fn around_text(self) -> f32 {
        match self {
            Self::Auto => 36.0,
            Self::View | Self::Microphone(_) => 40.0,
            Self::Quick(_) => 18.0,
        }
    }
}

fn font() -> FontId {
    FontId::proportional(12.5)
}

impl App {
    /// Las coloca encima de `bottom`. Devuelve dónde empiezan.
    pub(super) fn pills(&mut self, ui: &mut egui::Ui, full: Rect, bottom: f32) -> f32 {
        let session = self.prefs.microphone && self.live.is_some(); // en la simulación no hay qué abrir
        let microphone = session.then(|| self.microphone_state());
        let items: Vec<(Pill, f32)> = Pill::all(microphone)
            .map(|pill| {
                let text = text_width(ui, pill.label(self.lang), font());
                (pill, text + pill.around_text())
            })
            .collect();
        let widths: Vec<f32> = items.iter().map(|(_, width)| *width).collect();
        let rows = split_rows(&widths, full.width() - 2.0 * PAD);
        let top = bottom - 12.0 - (rows.len() as f32 * (ROW_H + GAP) - GAP);
        let mut clicked = None;
        let mut y = top;
        for row in rows {
            let mut x = full.min.x + PAD;
            for i in row {
                let (pill, width) = items[i];
                let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(width, ROW_H));
                if self.pill(ui, i, pill, rect) {
                    clicked = Some(pill);
                }
                x += width + GAP;
            }
            y += ROW_H + GAP;
        }
        match clicked {
            Some(Pill::Auto) => self.toggle_realtime(),
            Some(Pill::View) => self.cycle_screen_mode(),
            Some(Pill::Microphone(_)) => self.toggle_microphone(),
            Some(Pill::Quick(action)) => {
                // La instrucción va en el idioma en el que se va a responder.
                let prefs = &self.prefs;
                let language =
                    prompts::answer_language(&prefs.selected_language, &prefs.answer_language);
                self.quick_ask(self.lang.tr(action.label), action.prompt(language));
            }
            None => {}
        }
        top
    }

    fn pill(&self, ui: &mut egui::Ui, i: usize, pill: Pill, rect: Rect) -> bool {
        let pal = self.pal;
        let resp = ui
            .interact(rect, ui.make_persistent_id(("pill", i)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        focus_ring(ui, &pal, &resp, rect, RADIUS);
        let label = pill.label(self.lang);
        let painter = ui.painter();
        let write = |dx: f32| {
            let at = Pos2::new(rect.min.x + dx, rect.center().y);
            painter.text(at, Align2::LEFT_CENTER, label, font(), pal.text);
        };
        let resp = match pill {
            Pill::Auto => {
                let on = self.prefs.realtime;
                paint_auto(painter, &pal, rect, on, resp.hovered());
                write(28.0);
                resp.on_hover_text(
                    self.lang
                        .tr("Answers automatically when the other person stops talking"),
                )
            }
            Pill::View => {
                let mode = ScreenMode::from_pref(&self.prefs.screen_mode);
                paint_screen(painter, &pal, rect, mode, &resp);
                write(32.0);
                resp.on_hover_text(screen_tip(mode, self.lang))
            }
            Pill::Microphone(state) => {
                paint_microphone(painter, &pal, rect, state, &resp);
                write(32.0);
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
                resp.on_hover_text(self.lang.tr(microphone_tip(state)))
            }
            Pill::Quick(_) => {
                let t = ui
                    .ctx()
                    .animate_bool_with_time(resp.id, resp.hovered(), 0.12);
                painter.rect_filled(rect, RADIUS, pal.elevated);
                if t > 0.0 {
                    painter.rect_filled(rect, RADIUS, pal.hover.gamma_multiply(t));
                }
                outline(painter, rect, edge(&pal, &resp));
                let middle = rect.center();
                painter.text(middle, Align2::CENTER_CENTER, label, font(), pal.text);
                resp
            }
        };
        resp.clicked()
    }
}

fn outline(painter: &Painter, rect: Rect, color: Color32) {
    painter.rect_stroke(rect, RADIUS, Stroke::new(1.0, color), StrokeKind::Inside);
}

fn edge(p: &Palette, resp: &Response) -> Color32 {
    if resp.hovered() {
        p.muted
    } else {
        p.border
    }
}

/// Siempre dice con palabras si está abierto: el color solo lo refuerza.
fn microphone_label(state: MicrophoneState) -> &'static str {
    match state {
        MicrophoneState::Off => "Mic off",
        MicrophoneState::Opening => "Opening mic...",
        MicrophoneState::Open => "Mic open",
        MicrophoneState::Paused => "Mic paused",
        MicrophoneState::Missing => "No mic",
        MicrophoneState::Denied => "Mic blocked",
    }
}

fn microphone_tip(state: MicrophoneState) -> &'static str {
    match state {
        MicrophoneState::Off => "The microphone is off. Click to turn it on.",
        MicrophoneState::Opening => "Opening the microphone. Click to turn it off.",
        MicrophoneState::Open => "Your microphone is open and what you say is sent to Google. Click to turn it off.",
        MicrophoneState::Paused => "While paused, nothing you say is sent. Click to turn it off.",
        MicrophoneState::Missing => "No microphone available. The session goes on; connect one and it will be used.",
        MicrophoneState::Denied => "Windows is blocking the microphone. Allow it in Windows Settings > Privacy > Microphone, for desktop apps too.",
    }
}

fn paint_microphone(
    painter: &Painter,
    p: &Palette,
    rect: Rect,
    state: MicrophoneState,
    resp: &Response,
) {
    let (icon, tint) = match state {
        MicrophoneState::Off => (ICON_MIC_OFF, p.muted),
        MicrophoneState::Open => (ICON_MIC, p.red),
        MicrophoneState::Opening | MicrophoneState::Paused => (ICON_MIC, p.muted),
        MicrophoneState::Missing | MicrophoneState::Denied => (ICON_MIC_OFF, p.amber),
    };
    let fill = if state == MicrophoneState::Open {
        let [r, g, b, _] = p.red.to_array();
        Color32::from_rgba_unmultiplied(r, g, b, 36)
    } else if resp.hovered() {
        p.hover
    } else {
        p.elevated
    };
    painter.rect_filled(rect, RADIUS, fill);
    let border = if state == MicrophoneState::Open {
        p.red
    } else {
        edge(p, resp)
    };
    outline(painter, rect, border);
    let at = Pos2::new(rect.min.x + 17.0, rect.center().y);
    painter.text(at, Align2::CENTER_CENTER, icon, icon_font(13.0), tint);
}

/// Verde y con el punto encendido cuando responde sola.
fn paint_auto(painter: &Painter, p: &Palette, rect: Rect, on: bool, hovered: bool) {
    let [r, g, b, _] = p.green.to_array();
    let (fill, edge, dot) = match (on, hovered) {
        (true, _) => {
            let tinted = Color32::from_rgba_unmultiplied(r, g, b, 36);
            (tinted, p.green, p.green)
        }
        (false, true) => (p.hover, p.border, p.muted),
        (false, false) => (p.elevated, p.border, p.muted),
    };
    painter.rect_filled(rect, RADIUS, fill);
    outline(painter, rect, edge);
    let at = Pos2::new(rect.min.x + 15.0, rect.center().y);
    painter.circle_filled(at, 4.0, dot);
}

fn paint_screen(painter: &Painter, p: &Palette, rect: Rect, mode: ScreenMode, resp: &Response) {
    let (icon, tint) = match mode {
        ScreenMode::Never => (ICON_HIDE, p.muted),
        ScreenMode::Always => (ICON_VIEW, p.green),
        ScreenMode::Auto => (ICON_VIEW, p.text),
    };
    let fill = if resp.hovered() { p.hover } else { p.elevated };
    painter.rect_filled(rect, RADIUS, fill);
    outline(painter, rect, edge(p, resp));
    let at = Pos2::new(rect.min.x + 17.0, rect.center().y);
    painter.text(at, Align2::CENTER_CENTER, icon, icon_font(13.0), tint);
}

/// Globo del botón Pantalla, en el idioma de la interfaz (no en el de las respuestas).
fn screen_tip(mode: ScreenMode, lang: Lang) -> &'static str {
    match mode {
        ScreenMode::Auto => lang.tr("Screen: sent only when it helps"),
        ScreenMode::Always => lang.tr("Screen: always sent when it changes"),
        ScreenMode::Never => lang.tr("Screen: not sent (audio only)"),
    }
}

/// Reparto en filas: una si caben todos; si no, dos equilibradas (nunca un botón suelto), y en una
/// ventana muy estrecha, las que hagan falta.
fn split_rows(widths: &[f32], room: f32) -> Vec<Range<usize>> {
    let span = |row: Range<usize>| {
        let gaps = GAP * row.len().saturating_sub(1) as f32;
        widths[row].iter().sum::<f32>() + gaps
    };
    let n = widths.len();
    if span(0..n) <= room {
        return std::iter::once(0..n).collect();
    }
    // El corte que deja más corta la fila más ancha.
    let widest = |cut: usize| span(0..cut).max(span(cut..n));
    let cut = (1..n).min_by(|&a, &b| widest(a).total_cmp(&widest(b)));
    if let Some(cut) = cut.filter(|&cut| widest(cut) <= room) {
        return vec![0..cut, cut..n];
    }
    let mut rows = Vec::new();
    let mut start = 0;
    for end in 1..=n {
        if end == n || span(start..end + 1) > room {
            rows.push(start..end);
            start = end;
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screen_tooltip_speaks_the_interface_language() {
        for mode in [ScreenMode::Auto, ScreenMode::Always, ScreenMode::Never] {
            assert!(screen_tip(mode, Lang::Es).starts_with("Pantalla:"));
            assert!(screen_tip(mode, Lang::En).starts_with("Screen:"));
        }
    }

    #[test]
    fn every_state_of_the_microphone_is_told_in_words() {
        use MicrophoneState::*;
        for state in [Off, Opening, Open, Paused, Missing, Denied] {
            for text in [microphone_label(state), microphone_tip(state)] {
                assert_ne!(Lang::Es.tr(text), text, "sin traducir");
            }
        }
        assert_eq!(Lang::Es.tr(microphone_label(Open)), "Micro abierto");
    }

    #[test]
    fn the_buttons_fit_in_as_few_balanced_rows_as_possible() {
        let widths = [50.0; 7];
        assert_eq!(split_rows(&widths, 400.0), vec![0..7; 1]);
        assert_eq!(split_rows(&widths, 230.0), [0..3, 3..7]);
        assert_eq!(split_rows(&widths, 110.0), [0..2, 2..4, 4..6, 6..7]);
        // Ni el más ancho cabe: cada uno en su fila, sin perder ninguno.
        assert_eq!(split_rows(&[90.0, 90.0], 40.0), [0..1, 1..2]);
    }
}
