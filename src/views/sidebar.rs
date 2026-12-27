//! Lo que rodea a las pantallas: menú lateral, cabecera y botones de la ventana.
use super::{
    frame::{SIDEBAR_W, TOP_BAR_H},
    icon_texture, paint_texture,
};
use crate::{
    app::{App, TestState, View},
    appicon,
    logo::Part,
    theme::{mix, CONTROL_RADIUS},
    ui::*,
};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
    ViewportCommand,
};

const NAV: [(View, &str, &str); 6] = [
    (View::Home, "Get started", ICON_HOME),
    (View::Profiles, "Profiles", ICON_PROFILE),
    (View::Connection, "Connection", ICON_CONNECT),
    (View::History, "History", ICON_HISTORY),
    (View::Settings, "Settings", ICON_SETTINGS),
    (View::Help, "Shortcuts", ICON_KEYBOARD),
];
/// El rojo con el que Windows marca el botón de cerrar.
const CLOSE_RED: Color32 = Color32::from_rgb(232, 17, 35);

impl App {
    pub(super) fn sidebar_ui(&mut self, ui: &mut egui::Ui, sidebar: Rect) {
        let corner = CornerRadius {
            sw: 12, // algo más que la esquina de la ventana, para no asomar
            ..CornerRadius::ZERO
        };
        let fill = mix(self.pal.bg, self.pal.elevated, 0.5);
        ui.painter().rect_filled(sidebar, corner, fill);
        ui.painter().line_segment(
            [
                Pos2::new(sidebar.max.x, sidebar.min.y + 8.0),
                Pos2::new(sidebar.max.x, sidebar.max.y - 8.0),
            ],
            Stroke::new(1.0, self.pal.border),
        );
        let mut y = sidebar.min.y + 12.0;
        for (view, label, icon) in NAV {
            let rect = Rect::from_min_size(
                Pos2::new(sidebar.min.x + 12.0, y),
                Vec2::new(SIDEBAR_W - 24.0, 40.0),
            );
            if self.nav_entry(ui, rect, view, label, icon) {
                self.open_view(view);
            }
            y += 44.0;
        }
        self.new_version_notice(ui, sidebar);
        self.connection_light(ui, Pos2::new(sidebar.min.x + 28.0, sidebar.max.y - 40.0));
    }

    fn nav_entry(
        &self,
        ui: &mut egui::Ui,
        r: Rect,
        view: View,
        label: &'static str,
        icon: &str,
    ) -> bool {
        let pal = self.pal;
        let resp = ui
            .interact(r, ui.make_persistent_id(("nav", label)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        focus_ring(ui, &pal, &resp, r, 10.0);
        let selected = self.view == view;
        let lit = resp.hovered() || selected;
        let t = ui
            .ctx()
            .animate_bool_with_time(resp.id.with("hover"), lit, 0.12);
        if t > 0.0 {
            let strength = if selected { 1.0 } else { 0.7 };
            ui.painter().rect_filled(
                r,
                10.0,
                pal.hover.gamma_multiply(strength).gamma_multiply(t),
            );
        }
        if selected {
            let mark = Rect::from_center_size(
                Pos2::new(r.min.x + 2.0, r.center().y),
                Vec2::new(3.0, 18.0),
            );
            ui.painter().rect_filled(mark, 2.0, pal.accent);
        }
        let (ink, font) = if selected {
            (pal.text, semibold(14.0))
        } else {
            (pal.secondary, FontId::proportional(14.0))
        };
        let at = |dx: f32| Pos2::new(r.min.x + dx, r.center().y);
        ui.painter()
            .text(at(22.0), Align2::CENTER_CENTER, icon, icon_font(16.0), ink);
        ui.painter().text(
            at(44.0),
            Align2::LEFT_CENTER,
            self.lang.tr(label),
            font,
            ink,
        );
        resp.clicked()
    }

    fn open_view(&mut self, view: View) {
        self.view = view;
        // Un borrado a medio confirmar no puede seguir esperando al volver.
        self.confirm_delete_all = false;
        self.confirm_microphone = false;
        self.history.confirm_row = None;
        self.history.confirm_item = None;
        self.profile.confirm_delete = None;
        if view == View::History {
            self.open_history();
        }
    }

    /// Aviso de versión nueva, sobre el estado de la conexión: cabe también en la ventana mínima.
    fn new_version_notice(&mut self, ui: &mut egui::Ui, sidebar: Rect) {
        let (pal, lang) = (self.pal, self.lang);
        let Some(version) = self.new_version().map(str::to_string) else {
            return;
        };
        let rect = Rect::from_min_size(
            Pos2::new(sidebar.min.x + 12.0, sidebar.max.y - 130.0),
            Vec2::new(SIDEBAR_W - 24.0, 70.0),
        );
        ui.painter().rect(
            rect,
            CONTROL_RADIUS,
            pal.bg,
            Stroke::new(1.0, pal.border),
            StrokeKind::Inside,
        );
        let inside = egui::UiBuilder::new().max_rect(rect.shrink(8.0));
        ui.scope_builder(inside, |ui| {
            let title = lang.tr("Version {v} available").replace("{v}", &version);
            say(ui, title, 12.5, pal.text);
            ui.horizontal(|ui| {
                // Con el relleno habitual de los botones, el segundo se saldría del recuadro.
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.spacing_mut().button_padding = Vec2::new(6.0, 4.0);
                let size = Vec2::new(78.0, 26.0);
                if segment(ui, &pal, lang.tr("Download"), true, size).clicked() {
                    self.open_new_version(&version);
                }
                if segment(ui, &pal, lang.tr("Dismiss"), false, size).clicked() {
                    self.dismiss_version(version);
                }
            });
        });
    }

    /// Estado de la conexión (siempre visible).
    fn connection_light(&self, ui: &egui::Ui, at: Pos2) {
        let (dot, label) = match &self.test {
            TestState::Ok => (self.pal.green, self.lang.tr("Connected")),
            TestState::Err(_) => (self.pal.red, self.lang.tr("Disconnected")),
            TestState::Testing => (self.pal.amber, self.lang.tr("Verifying connection...")),
            TestState::Idle => (self.pal.muted, self.lang.tr("Not connected")),
        };
        ui.painter().circle_filled(at, 4.0, dot);
        ui.painter().text(
            at + Vec2::new(14.0, 0.0),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(13.0),
            self.pal.text,
        );
    }

    /// Cabecera: el icono y el nombre a la izquierda; minimizar y cerrar a la derecha.
    pub(super) fn header_ui(&mut self, ui: &mut egui::Ui, header: Rect) {
        let pal = self.pal;
        // El mismo icono que se muestra en la barra de tareas.
        let (style, _) = appicon::shown(&self.prefs);
        if self.header_icon.as_ref().is_none_or(|(s, _)| *s != style) {
            self.header_icon = Some((style, icon_texture(ui.ctx(), style)));
        }
        let middle = |dx: f32| Pos2::new(header.min.x + dx, header.center().y);
        if let Some((_, texture)) = &self.header_icon {
            let rect = Rect::from_center_size(middle(28.0), Vec2::splat(28.0));
            paint_texture(ui, texture, rect);
        }
        // La marca, o el nombre del programa si se eligió otro icono.
        if style == appicon::Style::Brand {
            let width = 84.0;
            let height = self.logo.height(Part::Wordmark, width);
            let top = middle(52.0 + width / 2.0) - Vec2::new(0.0, height / 2.0);
            self.logo
                .paint(ui.painter(), top, width, Part::Wordmark, pal.text);
        } else {
            ui.painter().text(
                middle(52.0),
                Align2::LEFT_CENTER,
                style.label(self.lang),
                semibold(14.0),
                pal.text,
            );
        }
        ui.painter().line_segment(
            [header.left_bottom(), header.right_bottom()],
            Stroke::new(1.0, pal.border),
        );
        self.window_buttons(ui, header);
    }

    pub(super) fn window_buttons(&self, ui: &mut egui::Ui, full: Rect) {
        let pal = self.pal;
        let size = Vec2::new(46.0, TOP_BAR_H - 2.0);
        let rounded = CornerRadius {
            ne: 11,
            ..CornerRadius::ZERO
        };
        let minimize = ViewportCommand::Minimized(true);
        let buttons = [
            (
                ICON_MINIMIZE,
                minimize,
                pal.hover,
                pal.text,
                CornerRadius::ZERO,
            ),
            (
                ICON_CLOSE,
                ViewportCommand::Close,
                CLOSE_RED,
                Color32::WHITE,
                rounded,
            ),
        ];
        let mut x = full.max.x - size.x * buttons.len() as f32;
        for (icon, command, fill, lit_ink, corner) in buttons {
            let r = Rect::from_min_size(Pos2::new(x, full.min.y + 1.0), size);
            let resp = ui.interact(r, ui.make_persistent_id(("winbtn", icon)), Sense::click());
            focus_ring(ui, &pal, &resp, r.shrink(4.0), 4.0);
            let mut ink = pal.text;
            if resp.hovered() {
                ui.painter().rect_filled(r, corner, fill);
                ink = lit_ink;
            }
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                icon,
                icon_font(10.0),
                ink,
            );
            if resp.clicked() {
                ui.ctx().send_viewport_cmd(command);
            }
            x += size.x;
        }
    }
}
