//! La barra de la llamada: tiempo, micrófono, subtítulos y colgar.
use super::PAD;
use crate::{
    app::{App, CallState, MicrophoneState},
    theme::{HANG_UP, ON_PICTURE},
    ui::*,
};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

pub(super) const HEIGHT: f32 = 84.0;
const BUTTON: Vec2 = Vec2::new(56.0, 40.0);
const HANG_UP_W: f32 = 76.0;
const GAP: f32 = 26.0;

struct Control<'a> {
    id: &'a str,
    icon: &'a str,
    /// Lo que se lee debajo y lo que se oye.
    name: &'a str,
    tip: &'a str,
    fill: Color32,
    ink: Color32,
    /// Para los que se quedan pulsados.
    on: Option<bool>,
    enabled: bool,
}

impl App {
    pub(super) fn call_controls(&mut self, ui: &mut egui::Ui, bar: Rect) {
        let (pal, lang) = (self.pal, self.lang);
        let state = self.microphone_state();
        // Terminada la llamada no hay nada que silenciar: solo queda colgar.
        let over = matches!(self.call_state(), CallState::Ended(_));
        let muted = state == MicrophoneState::Off;
        let blocked = matches!(state, MicrophoneState::Missing | MicrophoneState::Denied);
        let microphone = Control {
            id: "call_mic",
            icon: if muted || blocked {
                ICON_MIC_OFF
            } else {
                ICON_MIC
            },
            name: if muted {
                lang.tr("Unmute")
            } else {
                lang.tr("Mute")
            },
            tip: lang.tr(microphone_about(state)),
            fill: if muted || blocked {
                HANG_UP
            } else {
                pal.elevated
            },
            ink: if muted || blocked {
                ON_PICTURE
            } else {
                pal.text
            },
            on: None,
            enabled: !over,
        };
        let shown = self.prefs.practice_captions;
        let captions = Control {
            id: "call_captions",
            icon: ICON_CAPTIONS,
            name: lang.tr("Captions"),
            tip: if shown {
                lang.tr("Hide the captions")
            } else {
                lang.tr("Show the captions")
            },
            fill: if shown { pal.accent } else { pal.elevated },
            ink: if shown { pal.bg } else { pal.text },
            on: Some(shown),
            enabled: !over,
        };
        let hang_up = Control {
            id: "call_hang_up",
            icon: ICON_HANG_UP,
            name: lang.tr("Hang up"),
            tip: lang.tr("End the practice and save it in History"),
            fill: HANG_UP,
            ink: ON_PICTURE,
            on: None,
            enabled: true,
        };
        let total = 2.0 * BUTTON.x + HANG_UP_W + 2.0 * GAP;
        let top = bar.min.y + 14.0;
        let mut x = bar.center().x - total / 2.0;
        let mut pressed = [false; 3];
        let widths = [BUTTON.x, BUTTON.x, HANG_UP_W];
        for (i, control) in [microphone, captions, hang_up].into_iter().enumerate() {
            let rect = Rect::from_min_size(Pos2::new(x, top), Vec2::new(widths[i], BUTTON.y));
            pressed[i] = self.control(ui, rect, control);
            x += widths[i] + GAP;
        }
        self.call_time(ui, bar, top + BUTTON.y / 2.0);
        match pressed {
            [true, ..] => self.toggle_microphone(),
            [_, true, _] => {
                self.prefs.practice_captions = !shown;
                self.save_prefs();
            }
            [.., true] => self.hang_up(&ui.ctx().clone()),
            _ => {}
        }
    }

    fn control(&self, ui: &mut egui::Ui, rect: Rect, mut c: Control<'_>) -> bool {
        let pal = self.pal;
        let sense = if c.enabled {
            Sense::click()
        } else {
            (c.fill, c.ink) = (pal.elevated, pal.muted);
            Sense::hover()
        };
        // El nombre de debajo también se pulsa.
        let whole = Rect::from_min_max(rect.min, rect.max + Vec2::new(0.0, 20.0));
        let resp = ui.interact(whole, ui.make_persistent_id(c.id), sense);
        let radius = rect.height() / 2.0;
        let painter = ui.painter();
        painter.rect_filled(rect, radius, c.fill);
        if c.enabled && resp.hovered() {
            let light = Color32::from_white_alpha(if pal.light { 40 } else { 22 });
            painter.rect_filled(rect, radius, light);
        }
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, pal.border),
            StrokeKind::Inside,
        );
        let middle = rect.center();
        painter.text(
            middle,
            Align2::CENTER_CENTER,
            c.icon,
            icon_font(17.0),
            c.ink,
        );
        painter.text(
            Pos2::new(middle.x, rect.max.y + 12.0),
            Align2::CENTER_CENTER,
            c.name,
            FontId::proportional(12.0),
            pal.secondary,
        );
        focus_ring(ui, &pal, &resp, rect, radius);
        resp.widget_info(|| match c.on {
            Some(on) => egui::WidgetInfo::selected(egui::Role::Switch, c.enabled, on, c.name),
            None => egui::WidgetInfo::labeled(egui::Role::Button, c.enabled, c.name),
        });
        if !c.enabled {
            return false;
        }
        resp.on_hover_text(c.tip)
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    }

    /// Cuánto lleva la llamada y, si se cambió de clave, cuál se usa.
    fn call_time(&self, ui: &egui::Ui, bar: Rect, y: f32) {
        let pal = self.pal;
        let left = Pos2::new(bar.min.x + PAD + 4.0, y);
        let time = self.elapsed();
        let font = semibold(15.0);
        let drawn = ui
            .painter()
            .text(left, Align2::LEFT_CENTER, time, font, pal.text);
        if let Some(key) = &self.meeting.key_in_use {
            let room = bar.center().x - 2.0 * BUTTON.x - GAP - drawn.max.x - 24.0;
            let small = FontId::proportional(12.0);
            let text = one_line(ui, key, small, pal.secondary, room);
            let at = Pos2::new(drawn.max.x + 12.0, y - text.size().y / 2.0);
            ui.painter().galley(at, text, pal.secondary);
        }
    }
}

/// En qué está el micrófono de la llamada (clave de texto para `i18n`).
pub(super) fn microphone_about(state: MicrophoneState) -> &'static str {
    match state {
        MicrophoneState::Off => "Muted",
        MicrophoneState::Opening => "Opening mic...",
        MicrophoneState::Open | MicrophoneState::Paused => "Mic open",
        MicrophoneState::Missing => "No mic",
        MicrophoneState::Denied => "Mic blocked",
    }
}
