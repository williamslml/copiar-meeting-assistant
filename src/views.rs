use crate::{
    app::{App, TestState, View, SIDEBAR_W, TOP_BAR_H},
    i18n::Lang,
    keys,
    logo::Part,
    md, profiles, prompts, store,
    theme::THEMES,
    ui::{self, *},
};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Margin, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, Vec2,
};
use std::time::Duration;

const NAV: [(View, &str, &str); 6] = [
    (View::Home, "Get started", ICON_HOME),
    (View::Profiles, "Profiles", ICON_PROFILE),
    (View::Connection, "Connection", ICON_CONNECT),
    (View::History, "History", ICON_HISTORY),
    (View::Settings, "Settings", ICON_SETTINGS),
    (View::Help, "Shortcuts", ICON_KEYBOARD),
];

const MEETING_LANGS: [(&str, &str); 2] = [("en-US", "English"), ("es-US", "Español")];
const QUALITIES: [(&str, &str); 3] = [
    ("high", "High quality"),
    ("medium", "Medium quality"),
    ("low", "Low quality"),
];
/// Lo que se pulsó en los botones de una reunión del historial.
enum ItemAction {
    None,
    Copy,
    Delete,
}

/// Acciones rápidas de la sesión: (etiqueta ES, etiqueta EN, instrucción ES, instrucción EN).
pub(crate) const QUICK_ACTIONS: [(&str, &str, &str, &str); 5] = [
    ("Responder", "Reply", "Según lo que se ha hablado hasta ahora (y lo que se ve en pantalla solo si ayuda), dime exactamente qué debo responder. Sé breve y directo.", "Based on what has been said so far (and the screen only if it helps), tell me exactly what I should reply. Be brief and direct."),
    ("Resumir", "Summarize", "Resume la conversación hasta ahora en 3 viñetas cortas.", "Summarize the conversation so far in 3 short bullet points."),
    ("Explicar", "Explain", "Explica con palabras simples el último punto que se mencionó (usa la pantalla solo si ayuda).", "Explain the last point that was mentioned in simple words (use the screen only if it helps)."),
    ("Acortar", "Shorten", "Dame una versión más corta de tu última respuesta.", "Give me a shorter version of your last answer."),
    ("Preguntas", "Questions", "Sugiere 3 preguntas de seguimiento que podría hacer.", "Suggest 3 follow-up questions I could ask."),
];

fn field_margin() -> Margin {
    Margin::symmetric(12, 9)
}

impl App {
    fn t(&self, s: &'static str) -> &'static str {
        self.lang.tr(s)
    }

    fn page_title(&self, ui: &mut egui::Ui, title: &str, subtitle: Option<&str>) {
        ui.label(RichText::new(title).font(semibold(24.0)));
        if let Some(s) = subtitle {
            ui.label(RichText::new(s).size(13.0).color(self.pal.muted));
        }
        ui.add_space(14.0);
    }

    // ---------- Marco de la ventana ----------
    pub fn sidebar_ui(&mut self, ui: &mut egui::Ui, sidebar: Rect) {
        let mix = |a: u8, b: u8| ((a as u16 + b as u16) / 2) as u8; // barra lateral: mezcla opaca del fondo y la superficie
        let bg = Color32::from_rgb(
            mix(self.pal.bg.r(), self.pal.elevated.r()),
            mix(self.pal.bg.g(), self.pal.elevated.g()),
            mix(self.pal.bg.b(), self.pal.elevated.b()),
        );
        ui.painter().rect_filled(
            sidebar,
            CornerRadius {
                nw: 0,
                sw: 12,
                ne: 0,
                se: 0,
            },
            bg,
        );
        ui.painter().line_segment(
            [
                Pos2::new(sidebar.max.x, sidebar.min.y + 8.0),
                Pos2::new(sidebar.max.x, sidebar.max.y - 8.0),
            ],
            Stroke::new(1.0, self.pal.border),
        );

        let mut y = sidebar.min.y + 12.0;
        for (view, label, icon) in NAV {
            let r = Rect::from_min_size(
                Pos2::new(sidebar.min.x + 12.0, y),
                Vec2::new(SIDEBAR_W - 24.0, 40.0),
            );
            let resp = ui
                .interact(r, ui.make_persistent_id(("nav", label)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            focus_ring(ui, &self.pal, &resp, r, 10.0);
            let selected = self.view == view;
            let t = ui.ctx().animate_bool_with_time(
                resp.id.with("hover"),
                resp.hovered() || selected,
                0.12,
            );
            if t > 0.0 {
                let base = if selected {
                    self.pal.hover
                } else {
                    self.pal.hover.gamma_multiply(0.7)
                };
                ui.painter().rect_filled(r, 10.0, base.gamma_multiply(t));
            }
            if selected {
                ui.painter().rect_filled(
                    Rect::from_center_size(
                        Pos2::new(r.min.x + 2.0, r.center().y),
                        Vec2::new(3.0, 18.0),
                    ),
                    2.0,
                    self.pal.accent,
                );
            }
            let color = if selected {
                self.pal.text
            } else {
                self.pal.secondary
            };
            ui.painter().text(
                Pos2::new(r.min.x + 22.0, r.center().y),
                Align2::CENTER_CENTER,
                icon,
                icon_font(16.0),
                color,
            );
            ui.painter().text(
                Pos2::new(r.min.x + 44.0, r.center().y),
                Align2::LEFT_CENTER,
                self.t(label),
                if selected {
                    semibold(14.0)
                } else {
                    FontId::proportional(14.0)
                },
                color,
            );
            if resp.clicked() {
                self.view = view;
                // Un borrado a medio confirmar no puede seguir esperando al volver.
                self.confirm_delete_all = false;
                self.confirm_delete_row = None;
                self.confirm_delete_profile = None;
                self.confirm_delete_item = None;
                if view == View::History {
                    self.open_history();
                }
            }
            y += 44.0;
        }

        // Estado de la conexión (siempre visible)
        let (dot, label) = match &self.test {
            TestState::Ok => (self.pal.green, self.lang.tr("Connected")),
            TestState::Err(_) => (self.pal.red, self.lang.tr("Disconnected")),
            TestState::Testing => (self.pal.amber, self.lang.tr("Verifying connection...")),
            TestState::Idle => (self.pal.muted, self.lang.tr("Not connected")),
        };
        let by = sidebar.max.y - 40.0;
        ui.painter()
            .circle_filled(Pos2::new(sidebar.min.x + 28.0, by), 4.0, dot);
        ui.painter().text(
            Pos2::new(sidebar.min.x + 42.0, by),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(13.0),
            self.pal.text,
        );
    }

    /// Cabecera: solo el icono a la izquierda; minimizar y cerrar a la derecha.
    pub fn header_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, header: Rect) {
        // El mismo icono que se muestra en la barra de tareas.
        let (style, _) = crate::appicon::effective(
            crate::appicon::Style::from_key(&self.prefs.app_icon),
            crate::appicon::Target::from_key(&self.prefs.icon_target),
        );
        if self.header_icon.as_ref().is_none_or(|(s, _)| *s != style) {
            let img = egui::ColorImage::from_rgba_unmultiplied(
                [64, 64],
                &crate::appicon::rgba(style, 64),
            );
            self.header_icon = Some((
                style,
                ctx.load_texture("header-icon", img, egui::TextureOptions::LINEAR),
            ));
        }
        if let Some((_, tex)) = &self.header_icon {
            let r = Rect::from_center_size(
                Pos2::new(header.min.x + 28.0, header.center().y),
                Vec2::splat(28.0),
            );
            ui.painter().image(
                tex.id(),
                r,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        // Nombre a la derecha del icono: la marca, o el del programa si se eligió otro icono.
        let name_x = header.min.x + 52.0;
        if style == crate::appicon::Style::Brand {
            let b = self.logo.bounds(Part::Wordmark);
            let w = 84.0;
            let h = b.height() * w / b.width();
            self.logo.paint(
                ui.painter(),
                Pos2::new(name_x + w / 2.0, header.center().y - h / 2.0),
                w,
                Part::Wordmark,
                self.pal.text,
            );
        } else {
            ui.painter().text(
                Pos2::new(name_x, header.center().y),
                Align2::LEFT_CENTER,
                style.label(self.lang),
                semibold(14.0),
                self.pal.text,
            );
        }
        ui.painter().line_segment(
            [
                Pos2::new(header.min.x, header.max.y),
                Pos2::new(header.max.x, header.max.y),
            ],
            Stroke::new(1.0, self.pal.border),
        );
        self.window_buttons(ui, ctx, header);
    }

    pub fn window_buttons(&self, ui: &mut egui::Ui, ctx: &egui::Context, full: Rect) {
        let w = 46.0;
        let mut x = full.max.x - w * 2.0;
        for kind in [0, 2] {
            let r = Rect::from_min_size(
                Pos2::new(x, full.min.y + 1.0),
                Vec2::new(w, TOP_BAR_H - 2.0),
            );
            let resp = ui.interact(r, ui.make_persistent_id(("winbtn", kind)), Sense::click());
            focus_ring(ui, &self.pal, &resp, r.shrink(4.0), 4.0);
            let is_close = kind == 2;
            if resp.hovered() {
                let corner = if is_close {
                    CornerRadius {
                        ne: 11,
                        ..Default::default()
                    }
                } else {
                    CornerRadius::ZERO
                };
                ui.painter().rect_filled(
                    r,
                    corner,
                    if is_close {
                        Color32::from_rgb(232, 17, 35)
                    } else {
                        self.pal.hover
                    },
                );
            }
            let icon = if is_close { ICON_CLOSE } else { ICON_MINIMIZE };
            let color = if resp.hovered() && is_close {
                Color32::WHITE
            } else {
                self.pal.text
            };
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                icon,
                icon_font(10.0),
                color,
            );
            if resp.clicked() {
                ctx.send_viewport_cmd(if is_close {
                    egui::ViewportCommand::Close
                } else {
                    egui::ViewportCommand::Minimized(true)
                });
            }
            x += w;
        }
    }

    pub fn main_view_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        match self.view {
            View::Home | View::Assistant => self.home_ui(ui),
            View::Connection => self.connection_ui(ui),
            View::History => self.history_ui(ui),
            View::Settings => self.settings_ui(ui, ctx),
            View::Help => self.help_ui(ui, ctx),
            View::Profiles => self.profiles_ui(ui),
        }
    }

    // ---------- Bienvenida ----------
    pub fn onboarding_ui(&mut self, ui: &mut egui::Ui, full: Rect) {
        let pal = self.pal.clone();
        let lang = self.lang;
        // Con la ventana baja se reducen el logo y las separaciones para que todo quepa.
        let short = full.height() < 580.0;
        let gap = |big: f32| if short { big * 0.4 } else { big };
        let body = Rect::from_center_size(
            full.center() + Vec2::new(0.0, 8.0),
            Vec2::new(
                480.0_f32.min(full.width() - 40.0),
                full.height() - if short { 56.0 } else { 90.0 },
            ),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(gap(24.0));
                let width = if short { 120.0 } else { 200.0 };
                let b = self.logo.bounds(Part::Full);
                let h = width * b.height() / b.width();
                let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
                self.logo.paint(ui.painter(), rect.center_top(), width, Part::Full, pal.text);
                ui.add_space(gap(18.0));
                ui.label(RichText::new(lang.tr("Your real-time AI copilot that listens, watches and gives you clarity and instant answers, adapting to any situation.")).size(15.0).color(pal.secondary));
                ui.add_space(gap(24.0));
                ui.label(RichText::new("Language / Idioma").size(12.0).color(pal.muted));
                let mut chosen = lang;
                ui.horizontal(|ui| {
                    ui.add_space((ui.available_width() - 208.0).max(0.0) / 2.0);
                    segmented(ui, &pal, &mut chosen, &[(Lang::En, "English"), (Lang::Es, "Español")]);
                });
                if chosen != lang {
                    self.set_lang(chosen);
                    self.prefs.selected_language = if chosen == Lang::Es { "es-US".into() } else { "en-US".into() };
                    self.save_prefs();
                }
                ui.add_space(gap(22.0));
                if button(ui, &pal, None, lang.tr("Get started"), true, Some(260.0)).clicked() {
                    self.config.onboarded = true;
                    store::save_config(&self.config);
                }
            });
        });
    }

    // ---------- Comenzar (por pasos) ----------
    fn home_ui(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal.clone();
        let lang = self.lang;
        let full = ui.max_rect();

        // Sin conexión: solo se muestra este estado vacío.
        if self.test != TestState::Ok {
            let (icon, title, sub, tint) = match &self.test {
                TestState::Testing => (
                    ICON_CONNECT,
                    lang.tr("Verifying connection..."),
                    "",
                    pal.secondary,
                ),
                TestState::Err(_) => (
                    ICON_WARN,
                    lang.tr("Could not connect"),
                    lang.tr("Check your key in the Connection menu."),
                    pal.amber,
                ),
                _ => (
                    ICON_CONNECT,
                    lang.tr("Connect your Gemini key"),
                    lang.tr("Paste it in the Connection menu and test it to continue."),
                    pal.secondary,
                ),
            };
            // Centrado en el panel (a la derecha del menú) y a media altura bajo la cabecera.
            // El bloque va del círculo (36 px por encima de `c`) al botón Simular (211 px por debajo).
            let window = ui.ctx().content_rect();
            let c = Pos2::new(
                full.center().x,
                (window.min.y + TOP_BAR_H + window.max.y) / 2.0 - 88.0,
            );
            ui.painter().circle_filled(c, 36.0, pal.elevated);
            ui.painter()
                .circle_stroke(c, 36.0, Stroke::new(1.0, pal.border));
            ui.painter()
                .text(c, Align2::CENTER_CENTER, icon, icon_font(26.0), tint);
            ui.painter().text(
                Pos2::new(c.x, c.y + 62.0),
                Align2::CENTER_CENTER,
                title,
                semibold(18.0),
                pal.text,
            );
            if !sub.is_empty() {
                ui.painter().text(
                    Pos2::new(c.x, c.y + 90.0),
                    Align2::CENTER_CENTER,
                    sub,
                    FontId::proportional(13.5),
                    pal.muted,
                );
            }
            let go_rect =
                Rect::from_center_size(Pos2::new(c.x, c.y + 142.0), Vec2::new(190.0, 38.0));
            let go = ui
                .scope_builder(egui::UiBuilder::new().max_rect(go_rect), |ui| {
                    button(
                        ui,
                        &pal,
                        None,
                        lang.tr("Go to Connection"),
                        true,
                        Some(190.0),
                    )
                    .clicked()
                })
                .inner;
            if go {
                self.view = View::Connection;
            }
            let sim_rect =
                Rect::from_center_size(Pos2::new(c.x, c.y + 192.0), Vec2::new(190.0, 38.0));
            let sim = ui
                .scope_builder(egui::UiBuilder::new().max_rect(sim_rect), |ui| {
                    button(ui, &pal, None, lang.tr("Simulate"), false, Some(190.0))
                        .on_hover_text(lang.tr("Preview the session window with sample data"))
                        .clicked()
                })
                .inner;
            if sim {
                self.start_simulation();
            }
            return;
        }

        let col_w = 580.0_f32.min(full.width());
        let left = full.center().x - col_w / 2.0;
        let header_h = 62.0;
        let footer_h = 64.0;
        let header = Rect::from_min_max(
            Pos2::new(left, full.min.y),
            Pos2::new(left + col_w, full.min.y + header_h),
        );
        let body = Rect::from_min_max(
            Pos2::new(left, header.max.y + 6.0),
            Pos2::new(left + col_w, full.max.y - footer_h),
        );
        let footer = Rect::from_min_max(
            Pos2::new(left, full.max.y - footer_h + 10.0),
            Pos2::new(left + col_w, full.max.y),
        );

        // Indicador de pasos
        self.stepper(ui, header);

        // Contenido del paso
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            scroll_flush(ui, self.win_right, "home_scroll", |ui| match self.step {
                0 => {
                    self.step_height = ui.scope(|ui| self.session_card(ui)).response.rect.height();
                }
                _ => {
                    let used = ui
                        .scope(|ui| {
                            self.instructions_card(ui);
                            ui.add_space(12.0);
                            self.attachments_card(ui);
                        })
                        .response
                        .rect
                        .height();
                    // El cuadro de instrucciones crece o encoge hasta que este paso mida lo mismo que el primero.
                    let diff = self.step_height - used;
                    let next = (self.instructions_height + diff).max(100.0);
                    if (next - self.instructions_height).abs() > 0.5 {
                        self.instructions_height = next;
                        ui.ctx().request_repaint();
                    }
                }
            });
        });

        // Navegación entre pasos
        ui.scope_builder(egui::UiBuilder::new().max_rect(footer), |ui| {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.step < 1 {
                        if button(ui, &pal, None, lang.tr("Next"), true, Some(150.0)).clicked() {
                            self.step += 1;
                        }
                        if button(ui, &pal, Some(ICON_PLAY), lang.tr("Start now"), false, None)
                            .clicked()
                        {
                            self.start_session();
                        }
                    } else {
                        if button(
                            ui,
                            &pal,
                            Some(ICON_PLAY),
                            lang.tr("Start session"),
                            true,
                            Some(200.0),
                        )
                        .clicked()
                        {
                            self.start_session();
                        }
                        if button(ui, &pal, None, lang.tr("Back"), false, Some(110.0)).clicked() {
                            self.step -= 1;
                        }
                    }
                });
            });
        });
    }

    fn stepper(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let pal = self.pal.clone();
        let lang = self.lang;
        let labels = [lang.tr("Session"), lang.tr("Context")];
        let n = labels.len();
        let seg = rect.width() / n as f32;
        for (i, label) in labels.iter().enumerate() {
            let cx = rect.min.x + seg * (i as f32 + 0.5);
            let cy = rect.min.y + 16.0;
            let done = (i as u8) < self.step;
            let current = i as u8 == self.step;
            if i + 1 < n {
                let nx = rect.min.x + seg * (i as f32 + 1.5);
                let line_color = if done { pal.accent } else { pal.border };
                ui.painter().line_segment(
                    [Pos2::new(cx + 22.0, cy), Pos2::new(nx - 22.0, cy)],
                    Stroke::new(2.0, line_color),
                );
            }
            let r = Rect::from_center_size(Pos2::new(cx, cy), Vec2::splat(28.0));
            let resp = ui
                .interact(
                    r.expand(6.0),
                    ui.make_persistent_id(("step", i)),
                    Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            focus_ring(ui, &pal, &resp, r, 14.0);
            if current {
                ui.painter().circle_filled(r.center(), 14.0, pal.accent);
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    format!("{}", i + 1),
                    semibold(13.0),
                    pal.bg,
                );
            } else if done {
                ui.painter().circle_filled(r.center(), 14.0, pal.hover);
                ui.painter()
                    .circle_stroke(r.center(), 14.0, Stroke::new(1.5, pal.accent));
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    ICON_CHECK,
                    icon_font(12.0),
                    pal.text,
                );
            } else {
                ui.painter()
                    .circle_stroke(r.center(), 14.0, Stroke::new(1.5, pal.border));
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    format!("{}", i + 1),
                    FontId::proportional(13.0),
                    pal.muted,
                );
            }
            ui.painter().text(
                Pos2::new(cx, cy + 28.0),
                Align2::CENTER_CENTER,
                *label,
                if current {
                    semibold(12.5)
                } else {
                    FontId::proportional(12.5)
                },
                if current { pal.text } else { pal.muted },
            );
            if resp.clicked() {
                self.step = i as u8;
            }
        }
    }

    // ---------- Conexión ----------
    fn connection_ui(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        self.page_title(
            ui,
            lang.tr("Connection"),
            Some(lang.tr("Your key stays on this computer and is only sent to Google.")),
        );
        scroll_flush(ui, self.win_right, "connection_scroll", |ui| {
            self.connection_card(ui);
            if self.test != TestState::Ok {
                ui.add_space(12.0);
                self.connection_help_card(ui);
            }
            ui.add_space(12.0);
            self.extra_keys_card(ui);
            ui.add_space(16.0);
        });
    }

    /// Claves de otras cuentas: cuando la cuota de una se agota, la sesión sigue con la siguiente.
    /// Cada una es una fila plegada, para que cinco claves no llenen la pantalla.
    fn extra_keys_card(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal.clone();
        let lang = self.lang;
        let usable = crate::bench::usable(&self.evals, &self.models);
        let (mut typed, mut chosen) = (false, false);
        let (mut up, mut remove, mut test) = (None, None, None);
        let mut add = false;
        card(ui, &pal, |ui| {
            card_title(ui, &pal, lang.tr("More keys (one per account)"));
            ui.label(
                RichText::new(lang.tr(
                    "When a key runs out of free quota, the session continues with the next one.",
                ))
                .size(12.0)
                .color(pal.muted),
            );
            for (i, key) in self.creds.extra.iter_mut().enumerate() {
                ui.push_id(("extra_key", i), |ui| {
                    ui.add_space(6.0);
                    divider(ui, &pal);
                    ui.add_space(4.0);
                    let open = self.open_key == Some(i);
                    let state = self.key_tests.get(key.api_key.trim()).cloned();
                    let title = match key.name.trim() {
                        "" => format!("{} #{}", lang.tr("Account"), i + 2),
                        name => name.to_string(),
                    };
                    ui.horizontal(|ui| {
                        let chevron = if open { ICON_CHEVRON } else { ICON_RIGHT };
                        let arrow = icon_button(ui, &pal, chevron, 32.0, true)
                            .on_hover_text(lang.tr("Show or hide details"));
                        let label = ui.add(
                            egui::Label::new(RichText::new(title).size(14.0))
                                .selectable(false)
                                // Solo para el ratón: con el teclado se abre con la flecha, que muestra el foco.
                                .sense(Sense::CLICK),
                        );
                        if arrow.clicked() || label.clicked() {
                            self.open_key = (!open).then_some(i);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icon_button(ui, &pal, ICON_DELETE, 32.0, true)
                                .on_hover_text(lang.tr("Remove key"))
                                .clicked()
                            {
                                remove = Some(i);
                            }
                            // La primera no puede subir: no se enseña una flecha muerta.
                            if i > 0
                                && icon_button(ui, &pal, ICON_UP, 32.0, true)
                                    .on_hover_text(lang.tr("Move up"))
                                    .clicked()
                            {
                                up = Some(i);
                            }
                        });
                    });
                    if !open {
                        return;
                    }
                    let caption = |ui: &mut egui::Ui, text: &str| {
                        ui.add_space(8.0);
                        ui.label(RichText::new(text).size(12.5).color(pal.secondary));
                    };
                    caption(ui, lang.tr("Name"));
                    let name = ui.add(
                        egui::TextEdit::singleline(&mut key.name)
                            .hint_text(lang.tr("For example, the account email"))
                            .char_limit(30)
                            .margin(field_margin())
                            .desired_width(ui.available_width()),
                    );
                    if name.gained_focus() {
                        name.scroll_to_me(None);
                    }
                    typed |= name.changed();
                    caption(ui, lang.tr("Gemini API key"));
                    ui.horizontal(|ui| {
                        let w = ui.available_width() - 108.0;
                        let field = ui.add(
                            egui::TextEdit::singleline(&mut key.api_key)
                                .password(true)
                                .hint_text(lang.tr("Paste your key here"))
                                .margin(field_margin())
                                .desired_width(w),
                        );
                        if field.gained_focus() {
                            field.scroll_to_me(None);
                        }
                        typed |= field.changed();
                        let busy = state == Some(TestState::Testing);
                        let text = if busy {
                            lang.tr("Testing...")
                        } else {
                            lang.tr("Test")
                        };
                        if button(ui, &pal, None, text, false, Some(96.0)).clicked() && !busy {
                            test = Some(key.api_key.clone());
                        }
                    });
                    match &state {
                        Some(TestState::Ok) => {
                            ui.label(
                                RichText::new(lang.tr("Connected"))
                                    .size(12.0)
                                    .color(pal.green),
                            );
                        }
                        Some(TestState::Err(e)) => {
                            ui.label(RichText::new(e).size(12.0).color(pal.red));
                        }
                        _ => {}
                    }
                    if !usable.is_empty() {
                        caption(ui, lang.tr("Model"));
                        let same = lang.tr("Same model as the main key");
                        let mut opts = vec![(key.model.is_empty(), same.to_string())];
                        opts.extend(usable.iter().map(|m| (*m == key.model, m.clone())));
                        let shown = match key.model.as_str() {
                            "" => same.to_string(),
                            model => model.to_string(),
                        };
                        let width = ui.available_width();
                        if let Some(n) = combo(ui, &pal, "model", &shown, width, &opts) {
                            key.model = n
                                .checked_sub(1)
                                .map(|n| usable[n].clone())
                                .unwrap_or_default();
                            chosen = true;
                        }
                    }
                    ui.add_space(6.0);
                    if std::mem::take(&mut self.reveal_key) {
                        ui.scroll_to_rect(ui.min_rect(), None);
                    }
                });
            }
            ui.add_space(10.0);
            if self.creds.extra.len() < store::MAX_KEYS - 1 {
                let width = Some(ui.available_width());
                add = button(ui, &pal, None, lang.tr("Add key"), false, width).clicked();
            }
        });
        if add {
            self.creds.extra.push(store::ExtraKey::default());
            self.open_key = Some(self.creds.extra.len() - 1);
            self.reveal_key = true;
            ui.ctx().request_repaint();
        }
        if let Some(i) = up {
            self.creds.extra.swap(i, i - 1);
        }
        if let Some(i) = remove {
            self.creds.extra.remove(i);
        }
        // Las posiciones cambiaron: nada queda abierto sobre otra clave.
        if up.is_some() || remove.is_some() {
            self.open_key = None;
            crate::app::forget_typed_text(ui.ctx());
        }
        if typed {
            self.creds_dirty = Some(std::time::Instant::now());
            ui.ctx().request_repaint_after(crate::app::TYPING_PAUSE);
        }
        if chosen || add || up.is_some() || remove.is_some() {
            store::save_credentials(&self.creds);
        }
        if let Some(key) = test {
            self.test_extra_key(&key);
        }
    }

    /// Lista para elegir: solo los modelos que sirven para la app, con el recomendado marcado.
    fn model_picker(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal.clone();
        let lang = self.lang;
        let usable = crate::bench::usable(&self.evals, &self.models);
        if usable.is_empty() {
            return;
        }
        let current = self.config.gemini_live_model.clone();
        let opts: Vec<(bool, String)> = usable.iter().map(|m| (*m == current, m.clone())).collect();
        let shown = current.clone();
        ui.add_space(10.0);
        ui.label(
            RichText::new(lang.tr("Model"))
                .size(12.5)
                .color(pal.secondary),
        );
        // El primero de la lista es el recomendado.
        if let Some(i) = combo_tagged(
            ui,
            &pal,
            "model",
            &shown,
            ui.available_width(),
            &opts,
            Some((0, lang.tr("Recommended"))),
        ) {
            self.config.gemini_live_model = usable[i].clone();
            self.config.model_chosen_by_user = true;
            store::save_config(&self.config);
        }
    }

    /// Estado sencillo mientras la app prueba los modelos y elige uno (sin detalles técnicos).
    fn preparation_status(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal.clone();
        let lang = self.lang;
        ui.add_space(8.0);
        // El aviso solo aparece mientras no hay ningún modelo listo (la primera vez); después se prueba en silencio.
        let first_time = crate::bench::usable(&self.evals, &self.models).is_empty();
        if let Some((done, total)) = self.evaluating.filter(|_| first_time) {
            ui.label(
                RichText::new(
                    lang.tr("Getting the assistant ready... you can continue meanwhile."),
                )
                .size(12.5)
                .color(pal.secondary),
            );
            ui.add_space(4.0);
            // Barra con el fondo siempre visible (al empezar está vacía, no un punto suelto).
            let (bar, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
            ui.painter().rect_filled(bar, 3.0, pal.hover);
            let width = bar.width() * done as f32 / total.max(1) as f32;
            if width > 0.0 {
                ui.painter().rect_filled(
                    Rect::from_min_size(bar.min, Vec2::new(width.max(6.0), bar.height())),
                    3.0,
                    pal.green,
                );
            }
        } else if preparation_failed(&self.eval_note, !first_time) {
            ui.label(
                RichText::new(
                    lang.tr("The assistant could not finish getting ready. Try again later."),
                )
                .size(12.5)
                .color(pal.amber),
            );
        } else if !self.evals.is_empty() && crate::bench::best(&self.evals, &self.models).is_none()
        {
            ui.label(
                RichText::new(lang.tr("Your key has no option that works with this app."))
                    .size(12.5)
                    .color(pal.amber),
            );
        }
    }

    fn connection_help_card(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal.clone();
        let lang = self.lang;
        card(ui, &pal, |ui| {
            card_title(ui, &pal, lang.tr("How to connect"));
            let steps = [
                lang.tr("Get a free key from Google AI Studio."),
                lang.tr("Paste it and press Test connection."),
                lang.tr("The app picks the best option for you."),
            ];
            for (i, step) in steps.iter().enumerate() {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 12.0, pal.hover);
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        format!("{}", i + 1),
                        semibold(12.0),
                        pal.text,
                    );
                    ui.label(RichText::new(*step).size(13.5).color(pal.text));
                });
                ui.add_space(4.0);
            }
            ui.add_space(6.0);
            if button(
                ui,
                &pal,
                None,
                lang.tr("Open Google AI Studio"),
                false,
                Some(ui.available_width()),
            )
            .clicked()
            {
                let _ = webbrowser::open("https://aistudio.google.com/apikey");
            }
        });
    }

    fn connection_card(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal.clone();
        let lang = self.lang;
        card(ui, &pal, |ui| {
            ui.label(
                RichText::new(lang.tr("Gemini API key"))
                    .size(12.5)
                    .color(pal.secondary),
            );
            ui.add_space(4.0);
            let error = self.key_error_until.is_some();
            ui.horizontal(|ui| {
                let w = ui.available_width() - 44.0;
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.creds.api_key)
                        .password(!self.show_key)
                        .hint_text(lang.tr("Paste your key here"))
                        .margin(field_margin())
                        .desired_width(w),
                );
                if error {
                    ui.painter().rect_stroke(
                        resp.rect.expand(1.0),
                        9.0,
                        Stroke::new(1.5, pal.red),
                        StrokeKind::Outside,
                    );
                }
                if resp.changed() {
                    store::save_credentials(&self.creds);
                    self.forget_evaluation(); // las pruebas en curso usan la clave anterior
                    self.test = TestState::Idle;
                    self.models.clear();
                }
                let eye = if self.show_key { ICON_HIDE } else { ICON_VIEW };
                if icon_button(ui, &pal, eye, 38.0, true)
                    .on_hover_text(if self.show_key {
                        lang.tr("Hide key")
                    } else {
                        lang.tr("Show key")
                    })
                    .clicked()
                {
                    self.show_key = !self.show_key;
                }
            });
            if error {
                // El borde rojo solo no dice qué falta.
                ui.label(
                    RichText::new(lang.tr("Paste your key first."))
                        .size(12.0)
                        .color(pal.red),
                );
            }
            ui.add_space(8.0);
            let busy = self.test == TestState::Testing;
            let label = if busy {
                lang.tr("Testing...")
            } else {
                lang.tr("Test connection")
            };
            if button(
                ui,
                &pal,
                None,
                label,
                !matches!(self.test, TestState::Ok),
                Some(ui.available_width()),
            )
            .clicked()
                && !busy
            {
                self.test_key();
            }
            if let TestState::Err(e) = &self.test {
                let short: String = e.chars().take(110).collect();
                ui.add_space(4.0);
                ui.label(RichText::new(short).size(12.0).color(pal.red));
            }
            if self.test == TestState::Ok {
                self.model_picker(ui);
                self.preparation_status(ui);
            }
            if self.test == TestState::Ok {
                ui.add_space(14.0);
                if button(
                    ui,
                    &pal,
                    None,
                    lang.tr("Continue"),
                    true,
                    Some(ui.available_width()),
                )
                .clicked()
                {
                    self.view = View::Home;
                }
            }
        });
    }

    fn session_card(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal.clone();
        let lang = self.lang;
        card(ui, &pal, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0; // siete filas deben caber sin desplazar
            setting_row(ui, &pal, lang.tr("Profile"), None, |ui| {
                let current = profiles::label(&self.profiles, &self.prefs.selected_profile, lang);
                let all = profiles::all(&self.profiles, lang);
                let opts: Vec<(bool, String)> = all
                    .iter()
                    .map(|(k, n)| (self.prefs.selected_profile == *k, n.clone()))
                    .collect();
                if let Some(i) = combo(ui, &pal, "home_profile", &current, CONTROL_W, &opts) {
                    self.prefs.selected_profile = all[i].0.clone();
                    store::save_prefs(&self.prefs);
                }
            });
            divider(ui, &pal);
            setting_row(ui, &pal, lang.tr("Meeting language"), None, |ui| {
                let mut idx = MEETING_LANGS
                    .iter()
                    .position(|(k, _)| *k == self.prefs.selected_language)
                    .unwrap_or(1);
                let opts: Vec<(usize, &str)> = MEETING_LANGS
                    .iter()
                    .enumerate()
                    .map(|(i, (_, l))| (i, *l))
                    .collect();
                if select(ui, &pal, "meeting_lang", &mut idx, &opts) {
                    self.prefs.selected_language = MEETING_LANGS[idx].0.to_string();
                    store::save_prefs(&self.prefs);
                }
            });
            divider(ui, &pal);
            setting_row(ui, &pal, lang.tr("Answer language"), None, |ui| {
                let opts = [
                    ("auto", lang.tr("Auto")),
                    ("es", "Español"),
                    ("en", "English"),
                ];
                self.pref_select(ui, "answer_language", &opts, |p| &mut p.answer_language);
            });
            divider(ui, &pal);
            setting_row(ui, &pal, lang.tr("Response type"), None, |ui| {
                const KEYS: [&str; 3] = ["short", "medium", "long"];
                let mut idx = KEYS
                    .iter()
                    .position(|k| *k == self.prefs.reply_length)
                    .unwrap_or(0);
                let opts = [
                    (0usize, lang.tr("Short")),
                    (1, lang.tr("Medium")),
                    (2, lang.tr("Long")),
                ];
                if select(ui, &pal, "reply_length", &mut idx, &opts) {
                    self.prefs.reply_length = KEYS[idx].to_string();
                    store::save_prefs(&self.prefs);
                }
            });
            divider(ui, &pal);
            setting_row(ui, &pal, lang.tr("Tone"), None, |ui| {
                let opts = [
                    ("default", lang.tr("Standard")),
                    ("formal", lang.tr("Professional")),
                    ("friendly", lang.tr("Friendly")),
                    ("human", lang.tr("Human")),
                    ("direct", lang.tr("Straightforward")),
                ];
                self.pref_select(ui, "tone", &opts, |p| &mut p.tone);
            });
            divider(ui, &pal);
            setting_row(ui, &pal, lang.tr("Level"), None, |ui| {
                let opts = [
                    ("standard", lang.tr("Standard")),
                    ("simple", lang.tr("Plain")),
                    ("technical", lang.tr("Technical")),
                ];
                self.pref_select(ui, "level", &opts, |p| &mut p.level);
            });
            divider(ui, &pal);
            self.audio_test_row(ui);
        });
    }

    /// Desplegable ligado a una preferencia de texto.
    fn pref_select(
        &mut self,
        ui: &mut egui::Ui,
        salt: &str,
        options: &[(&'static str, &str)],
        field: fn(&mut store::Preferences) -> &mut String,
    ) {
        let pal = self.pal.clone();
        let current = field(&mut self.prefs).clone();
        let mut value = options
            .iter()
            .find(|(k, _)| *k == current)
            .map_or(options[0].0, |(k, _)| *k);
        if select(ui, &pal, salt, &mut value, options) {
            *field(&mut self.prefs) = value.to_string();
            store::save_prefs(&self.prefs);
        }
    }

    /// Comprobar antes de la reunión que la app oye el audio del sistema.
    fn audio_test_row(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal.clone();
        let lang = self.lang;
        let running = self.audio_test.as_ref().map(|t| t.capture.level());
        use crate::audio::AudioCheck;
        let hint = match (running, self.audio_result) {
            (Some(_), _) => Some(lang.tr("Play something and watch the bar.")),
            (None, Some(AudioCheck::Heard)) => Some(lang.tr("Audio is heard.")),
            (None, Some(AudioCheck::TooQuiet)) => {
                Some(lang.tr("Too quiet to be picked up. Turn the volume up."))
            }
            (None, Some(AudioCheck::Silent)) => {
                Some(lang.tr("Nothing was heard. Check your output device."))
            }
            (None, Some(AudioCheck::NoDevice)) => {
                Some(lang.tr("Could not open the audio output. Check that speakers or headphones are connected and free."))
            }
            (None, None) => None,
        };
        setting_row(ui, &pal, lang.tr("Test audio"), hint, |ui| {
            if let Some(level) = running {
                if button(ui, &pal, None, lang.tr("Stop"), false, Some(CONTROL_W)).clicked() {
                    self.stop_audio_test();
                }
                let (bar, _) = ui.allocate_exact_size(Vec2::new(90.0, 8.0), Sense::hover());
                ui.painter().rect_filled(bar, 4.0, pal.hover);
                let width = bar.width() * (level * 8.0).clamp(0.0, 1.0);
                if width > 1.0 {
                    ui.painter().rect_filled(
                        Rect::from_min_size(bar.min, Vec2::new(width, bar.height())),
                        4.0,
                        pal.green,
                    );
                }
            } else if button(ui, &pal, None, lang.tr("Test"), false, Some(CONTROL_W)).clicked() {
                self.start_audio_test();
            }
        });
    }

    fn instructions_card(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal.clone();
        let lang = self.lang;
        card(ui, &pal, |ui| {
            card_title(ui, &pal, lang.tr("Custom instructions"));
            // Alto fijo (calculado para igualar el paso 1); si el texto no cabe, se desplaza dentro.
            let height = self.instructions_height;
            let size = Vec2::new(ui.available_width(), height);
            let r = egui::ScrollArea::vertical()
                .id_salt("instructions_scroll")
                .max_height(height)
                .min_scrolled_height(height)
                .show(ui, |ui| {
                    ui.add_sized(
                        size,
                        egui::TextEdit::multiline(&mut self.prefs.custom_prompt)
                            .hint_text(lang.tr("Resume details, role requirements, constraints..."))
                            .margin(field_margin()),
                    )
                })
                .inner;
            if r.changed() {
                self.prefs_dirty = Some(std::time::Instant::now());
                ui.ctx().request_repaint_after(crate::app::TYPING_PAUSE);
            }
            ui.label(
                RichText::new(lang.tr("Sent as context at session start. Keep it short."))
                    .size(12.0)
                    .color(pal.muted),
            );
        });
    }

    fn attachments_card(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal.clone();
        let lang = self.lang;
        // Archivos soltados sobre la ventana
        let dropped: Vec<std::path::PathBuf> = ui.ctx().input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if !dropped.is_empty() {
            self.add_attachment_paths(dropped);
        }
        let hovering_files = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
        card(ui, &pal, |ui| {
            card_title(ui, &pal, lang.tr("Attachments and notes"));
            let (rect, resp) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 92.0), Sense::click());
            focus_ring(ui, &pal, &resp, rect, 12.0);
            let active = resp.hovered() || hovering_files;
            ui.painter().rect_filled(
                rect,
                12.0,
                if active {
                    pal.hover
                } else {
                    pal.bg.gamma_multiply(0.5)
                },
            );
            ui.painter().rect_stroke(
                rect,
                12.0,
                Stroke::new(1.5, if active { pal.accent } else { pal.border }),
                StrokeKind::Inside,
            );
            ui.painter().text(
                Pos2::new(rect.center().x, rect.center().y - 20.0),
                Align2::CENTER_CENTER,
                ICON_ATTACH,
                icon_font(22.0),
                if active { pal.text } else { pal.secondary },
            );
            ui.painter().text(
                Pos2::new(rect.center().x, rect.center().y + 6.0),
                Align2::CENTER_CENTER,
                lang.tr("Drop files here or click to add"),
                semibold(13.5),
                pal.text,
            );
            ui.painter().text(
                Pos2::new(rect.center().x, rect.center().y + 26.0),
                Align2::CENTER_CENTER,
                "PDF · MD · DOCX · TXT",
                FontId::proportional(12.0),
                pal.muted,
            );
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                self.pick_files = true;
            }
            if self.reading_files > 0 {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(lang.tr("Reading the files..."))
                        .size(12.0)
                        .color(pal.muted),
                );
            }
            if !self.attach_msg.is_empty() {
                ui.add_space(6.0);
                ui.label(RichText::new(&self.attach_msg).size(12.0).color(pal.red));
            }
            let mut remove: Option<usize> = None;
            if !self.attachments.is_empty() {
                ui.add_space(8.0);
            }
            for (i, a) in self.attachments.iter().enumerate() {
                if i > 0 {
                    divider(ui, &pal);
                }
                // El botón se coloca primero: un nombre largo se recorta y nunca lo empuja fuera.
                ui.horizontal(|ui| {
                    ui.set_min_height(40.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_button(ui, &pal, ICON_DELETE, 32.0, true)
                            .on_hover_text(lang.tr("Remove"))
                            .clicked()
                        {
                            remove = Some(i);
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(ICON_DOC)
                                    .font(icon_font(18.0))
                                    .color(pal.secondary),
                            );
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.add(
                                    egui::Label::new(RichText::new(&a.name).font(semibold(13.5)))
                                        .truncate(),
                                );
                                let chars = counted(
                                    a.total(),
                                    lang,
                                    ("carácter", "caracteres"),
                                    ("character", "characters"),
                                );
                                let info = format!("{chars} · {} KB", a.bytes / 1024);
                                ui.label(RichText::new(info).size(12.0).color(pal.muted));
                            });
                        });
                    });
                });
            }
            if let Some(i) = remove {
                self.attachments.remove(i);
                crate::attachments::save(&self.attachments);
            }
            if !self.attachments.is_empty() {
                let total = crate::attachments::total_chars(&self.attachments);
                let over = total > crate::attachments::BUDGET_CHARS;
                ui.add_space(6.0);
                let msg = if over {
                    if lang == Lang::Es {
                        format!(
                            "{total} caracteres: solo se enviarán los primeros {}",
                            crate::attachments::BUDGET_CHARS
                        )
                    } else {
                        format!(
                            "{total} characters: only the first {} are sent",
                            crate::attachments::BUDGET_CHARS
                        )
                    }
                } else if lang == Lang::Es {
                    format!(
                        "Se enviarán {total} de {} caracteres",
                        crate::attachments::BUDGET_CHARS
                    )
                } else {
                    format!(
                        "{total} of {} characters will be sent",
                        crate::attachments::BUDGET_CHARS
                    )
                };
                ui.label(RichText::new(msg).size(12.0).color(if over {
                    pal.amber
                } else {
                    pal.muted
                }));
            }
        });
    }

    // ---------- Historial ----------
    fn fmt_date(&self, ms: u64) -> String {
        use chrono::{Datelike, Local, TimeZone, Timelike};
        let Some(d) = Local.timestamp_millis_opt(ms as i64).single() else {
            return String::new();
        };
        const ES: [&str; 12] = [
            "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
        ];
        const EN: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let m = if self.lang == Lang::Es { ES } else { EN }[d.month0() as usize];
        format!(
            "{} {m} {} · {:02}:{:02}",
            d.day(),
            d.year(),
            d.hour(),
            d.minute()
        )
    }

    fn fmt_time(&self, ms: u64) -> String {
        use chrono::{Local, TimeZone, Timelike};
        Local
            .timestamp_millis_opt(ms as i64)
            .single()
            .map(|d| format!("{:02}:{:02}", d.hour(), d.minute()))
            .unwrap_or_default()
    }

    fn preview(&self, s: &store::Session) -> String {
        let mut parts = Vec::new();
        if !s.conversation_history.is_empty() {
            let n = s.conversation_history.len();
            parts.push(counted(
                n,
                self.lang,
                ("mensaje", "mensajes"),
                ("message", "messages"),
            ));
        }
        if !s.screen_analysis_history.is_empty() {
            let n = s.screen_analysis_history.len();
            parts.push(if self.lang == Lang::Es {
                format!("{n} de pantalla")
            } else {
                format!("{n} screen")
            });
        }
        if let Some(p) = &s.profile {
            parts.push(profiles::label(&self.profiles, p, self.lang));
        }
        if parts.is_empty() {
            self.t("Empty session").to_string()
        } else {
            parts.join(" · ")
        }
    }

    fn history_ui(&mut self, ui: &mut egui::Ui) {
        if let Some(i) = self.selected_session {
            if i < self.sessions.len() {
                return self.history_detail_ui(ui, i);
            }
        }
        let pal = self.pal.clone();
        let lang = self.lang;
        self.page_title(ui, lang.tr("History"), None);
        ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text(lang.tr("Search sessions..."))
                .margin(field_margin())
                .desired_width(f32::INFINITY),
        );
        ui.add_space(10.0);
        let q = self.search.to_lowercase();
        let rows = matching_sessions(&self.sessions, &q, |s| {
            format!("{}\n{}", self.fmt_date(s.created_at), self.preview(s))
        });
        if rows.is_empty() {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(ICON_HISTORY)
                        .font(icon_font(34.0))
                        .color(pal.muted),
                );
                ui.add_space(6.0);
                let msg = if self.history_loading {
                    lang.tr("Loading...")
                } else if self.sessions.is_empty() && q.is_empty() {
                    lang.tr("No sessions yet. Start one from Get Started.")
                } else {
                    lang.tr("No matching sessions.")
                };
                ui.label(RichText::new(msg).color(pal.muted));
            });
        }
        // Las acciones se aplican al terminar de pintar la lista.
        let mut copy_row: Option<usize> = None;
        let mut delete_row: Option<usize> = None;
        scroll_flush(ui, self.win_right, "history_scroll", |ui| {
            for i in rows {
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 60.0), Sense::click());
                focus_ring(ui, &pal, &resp, rect, 12.0);
                // Con miles de sesiones, las que no se ven no se formatean ni se pintan.
                if !ui.is_rect_visible(rect) {
                    ui.add_space(2.0);
                    continue;
                }
                let id = self.sessions[i].session_id.clone();
                let confirming = self.confirm_delete_row.as_deref() == Some(id.as_str());
                let date = self.fmt_date(self.sessions[i].created_at);
                let preview = self.preview(&self.sessions[i]);
                let t = ui
                    .ctx()
                    .animate_bool_with_time(resp.id, resp.hovered(), 0.12);
                ui.painter()
                    .rect_filled(rect, 12.0, pal.elevated.gamma_multiply(0.6 + 0.4 * t));
                ui.painter().rect_stroke(
                    rect,
                    12.0,
                    Stroke::new(1.0, pal.border),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    Pos2::new(rect.min.x + 18.0, rect.min.y + 21.0),
                    Align2::LEFT_CENTER,
                    date,
                    semibold(14.0),
                    pal.text,
                );
                // Con un perfil de nombre largo, se recorta antes de llegar a los botones de la fila.
                let buttons_w = if confirming { 204.0 } else { 110.0 };
                let preview = one_line(
                    ui,
                    preview,
                    FontId::proportional(12.5),
                    pal.secondary,
                    rect.width() - 18.0 - buttons_w,
                );
                ui.painter().galley(
                    Pos2::new(
                        rect.min.x + 18.0,
                        rect.min.y + 41.0 - preview.size().y / 2.0,
                    ),
                    preview,
                    pal.secondary,
                );
                let at = |x: f32| {
                    Rect::from_center_size(Pos2::new(x, rect.center().y), Vec2::splat(32.0))
                };
                if confirming {
                    let no = Rect::from_center_size(
                        Pos2::new(rect.max.x - 56.0, rect.center().y),
                        Vec2::new(88.0, 32.0),
                    );
                    let yes = Rect::from_center_size(
                        Pos2::new(rect.max.x - 152.0, rect.center().y),
                        Vec2::new(88.0, 32.0),
                    );
                    // En un Ui aparte: `put` sobre la lista subiría el cursor y pegaría la fila siguiente.
                    let mut buttons = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                    let resp = buttons.put(
                        yes,
                        egui::Button::new(RichText::new(lang.tr("Delete")).color(pal.red))
                            .fill(pal.bg)
                            .stroke(Stroke::new(1.0, pal.border))
                            .corner_radius(8.0),
                    );
                    focus_ring(&buttons, &pal, &resp, resp.rect, 8.0);
                    if resp.clicked() {
                        delete_row = Some(i);
                    }
                    let resp = buttons.put(
                        no,
                        egui::Button::new(RichText::new(lang.tr("Cancel")).color(pal.secondary))
                            .fill(pal.bg)
                            .stroke(Stroke::new(1.0, pal.border))
                            .corner_radius(8.0),
                    );
                    focus_ring(&buttons, &pal, &resp, resp.rect, 8.0);
                    if resp.clicked() {
                        self.confirm_delete_row = None;
                    }
                } else {
                    ui.painter().text(
                        Pos2::new(rect.max.x - 18.0, rect.center().y),
                        Align2::CENTER_CENTER,
                        ICON_RIGHT,
                        icon_font(12.0),
                        pal.muted,
                    );
                    if icon_btn_at(
                        ui,
                        &pal,
                        at(rect.max.x - 52.0),
                        &format!("del-{id}"),
                        ICON_DELETE,
                        lang.tr("Delete"),
                        pal.red,
                        true,
                    )
                    .clicked()
                    {
                        self.confirm_delete_row = Some(id.clone());
                    }
                    if icon_btn_at(
                        ui,
                        &pal,
                        at(rect.max.x - 88.0),
                        &format!("copy-{id}"),
                        ICON_COPY,
                        lang.tr("Copy conversation"),
                        pal.text,
                        true,
                    )
                    .clicked()
                    {
                        copy_row = Some(i);
                    }
                }
                if resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                    && !confirming
                {
                    self.selected_session = Some(i);
                    self.confirm_delete_item = None;
                    self.hist_tab = 0;
                }
                ui.add_space(2.0);
            }
        });
        if let Some(i) = copy_row {
            let text = self.session_markdown(&self.sessions[i]);
            ui.ctx().copy_text(text);
            self.show_toast(lang.tr("Copied"));
        }
        if let Some(i) = delete_row {
            if store::delete_session(&self.sessions[i].session_id) {
                self.sessions.remove(i);
            } else {
                self.show_toast(lang.tr("Could not delete. Close the program using the file."));
            }
            self.confirm_delete_row = None;
        }
    }

    /// La sesión como texto Markdown, lista para pegar en notas o documentos.
    fn session_markdown(&self, s: &store::Session) -> String {
        let lang = self.lang;
        let label = s
            .profile
            .as_deref()
            .map(|p| profiles::label(&self.profiles, p, lang))
            .unwrap_or_else(|| lang.tr("Session").to_string());
        let mut out = format!("# {label} · {}\n\n", self.fmt_date(s.created_at));
        for t in &s.conversation_history {
            out.push_str(&format!(
                "## {}\n\n> {}\n\n{}\n\n",
                self.fmt_time(t.timestamp),
                t.transcription.trim(),
                t.ai_response.trim()
            ));
        }
        for a in &s.screen_analysis_history {
            out.push_str(&format!(
                "## {} ({})\n\n{}\n\n",
                self.fmt_time(a.timestamp),
                lang.tr("Screen"),
                a.response.trim()
            ));
        }
        out
    }

    fn history_detail_ui(&mut self, ui: &mut egui::Ui, i: usize) {
        let pal = self.pal.clone();
        let lang = self.lang;
        let s = self.sessions[i].clone();
        let mut tab = self.hist_tab;
        ui.horizontal(|ui| {
            if icon_button(ui, &pal, ICON_BACK, 36.0, true)
                .on_hover_text(lang.tr("Back"))
                .clicked()
            {
                self.selected_session = None;
                self.confirm_delete_item = None;
            }
            // Las pestañas van en la misma fila, pegadas al borde derecho de las tarjetas.
            let c = if lang == Lang::Es {
                "Conversación"
            } else {
                "Conversation"
            };
            let sc = if lang == Lang::Es {
                "Pantalla"
            } else {
                "Screen"
            };
            let tab_labels = [
                format!("{c} ({})", s.conversation_history.len()),
                format!("{sc} ({})", s.screen_analysis_history.len()),
            ];
            let tab_w = tab_labels
                .iter()
                .map(|l| {
                    ui.painter()
                        .layout_no_wrap(l.clone(), FontId::proportional(13.0), pal.text)
                        .size()
                        .x
                        + 22.0
                })
                .fold(0.0_f32, f32::max);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                // El nombre del perfil no puede meterse debajo de las pestañas.
                ui.set_max_width((ui.available_width() - 2.0 * tab_w - 24.0).max(80.0));
                ui.label(RichText::new(lang.tr("Session details")).font(semibold(20.0)));
                let label = s
                    .profile
                    .as_deref()
                    .map(|p| profiles::label(&self.profiles, p, lang))
                    .unwrap_or_else(|| lang.tr("Session").to_string());
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("{label} · {}", self.fmt_date(s.created_at)))
                            .size(12.5)
                            .color(pal.muted),
                    )
                    .truncate(),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                egui::Frame::NONE
                    .fill(pal.bg)
                    .stroke(Stroke::new(1.0, pal.border))
                    .corner_radius(9.0)
                    .inner_margin(3.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            // En una fila de derecha a izquierda se invierte el orden para que se lean igual.
                            let order: [u8; 2] = if ui.layout().prefer_right_to_left() {
                                [1, 0]
                            } else {
                                [0, 1]
                            };
                            for idx in order {
                                let selected = tab == idx;
                                let text = RichText::new(&tab_labels[idx as usize])
                                    .size(13.0)
                                    .color(if selected { pal.text } else { pal.secondary });
                                let btn = egui::Button::new(text)
                                    .fill(if selected {
                                        pal.hover
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .stroke(Stroke::NONE)
                                    .corner_radius(7.0)
                                    .min_size(Vec2::new(tab_w, 28.0));
                                let resp = ui.add(btn);
                                focus_ring(ui, &pal, &resp, resp.rect, 7.0);
                                if resp.clicked() {
                                    tab = idx;
                                }
                            }
                        });
                    });
            });
        });
        if self.selected_session.is_none() {
            return;
        }
        if tab != self.hist_tab {
            self.confirm_delete_item = None;
        }
        self.hist_tab = tab;
        ui.add_space(10.0);
        // Las acciones se aplican al terminar de pintar las tarjetas.
        let mut copied: Option<String> = None;
        let mut remove: Option<(u8, usize)> = None;
        scroll_flush(
            ui,
            self.win_right,
            &format!("history_detail_scroll_{}", s.session_id),
            |ui| match self.hist_tab {
                0 => {
                    if s.conversation_history.is_empty() {
                        ui.label(RichText::new(lang.tr("No conversation data.")).color(pal.muted));
                    }
                    for (k, t) in s.conversation_history.iter().enumerate() {
                        card(ui, &pal, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(lang.tr("Meeting"))
                                        .font(semibold(12.0))
                                        .color(pal.secondary),
                                );
                                ui.label(
                                    RichText::new(self.fmt_time(t.timestamp))
                                        .size(12.0)
                                        .color(pal.muted),
                                );
                                match self.item_actions(ui, (0, k)) {
                                    ItemAction::Copy => {
                                        copied = Some(format!(
                                            "{}\n\n{}",
                                            t.transcription.trim(),
                                            t.ai_response.trim()
                                        ))
                                    }
                                    ItemAction::Delete => remove = Some((0, k)),
                                    ItemAction::None => {}
                                }
                            });
                            ui.label(RichText::new(&t.transcription).color(pal.secondary));
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(lang.tr("Answer"))
                                    .font(semibold(12.0))
                                    .color(pal.secondary),
                            );
                            md::show(ui, &t.ai_response, 14.0, &pal);
                        });
                        ui.add_space(8.0);
                    }
                }
                _ => {
                    if s.screen_analysis_history.is_empty() {
                        ui.label(
                            RichText::new(lang.tr("No screen analysis data.")).color(pal.muted),
                        );
                    }
                    for (k, a) in s.screen_analysis_history.iter().enumerate() {
                        card(ui, &pal, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(self.fmt_time(a.timestamp))
                                        .size(12.0)
                                        .color(pal.muted),
                                );
                                match self.item_actions(ui, (1, k)) {
                                    ItemAction::Copy => {
                                        copied = Some(a.response.trim().to_string())
                                    }
                                    ItemAction::Delete => remove = Some((1, k)),
                                    ItemAction::None => {}
                                }
                            });
                            md::show(ui, &a.response, 14.0, &pal);
                        });
                        ui.add_space(8.0);
                    }
                }
            },
        );
        if let Some(text) = copied {
            ui.ctx().copy_text(text);
            self.show_toast(lang.tr("Copied"));
        }
        if let Some((kind, k)) = remove {
            let session = &mut self.sessions[i];
            if kind == 0 {
                session.conversation_history.remove(k);
            } else {
                session.screen_analysis_history.remove(k);
            }
            session.last_updated = store::now_ms();
            // Las sesiones de ejemplo (variable de pruebas) no se escriben en disco.
            if crate::dev_var("COPIAR_DEMO").is_none() {
                store::save_session(session);
            }
            self.confirm_delete_item = None;
        }
    }

    /// Botones de copiar y borrar de una reunión, alineados a la derecha de su tarjeta.
    fn item_actions(&mut self, ui: &mut egui::Ui, item: (u8, usize)) -> ItemAction {
        let pal = self.pal.clone();
        let lang = self.lang;
        let mut action = ItemAction::None;
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if self.confirm_delete_item == Some(item) {
                let resp = ui.add(
                    egui::Button::new(
                        RichText::new(lang.tr("Cancel"))
                            .size(12.5)
                            .color(pal.secondary),
                    )
                    .frame(false),
                );
                focus_ring(ui, &pal, &resp, resp.rect, 6.0);
                if resp.clicked() {
                    self.confirm_delete_item = None;
                }
                let resp = ui.add(
                    egui::Button::new(RichText::new(lang.tr("Delete")).size(12.5).color(pal.red))
                        .frame(false),
                );
                focus_ring(ui, &pal, &resp, resp.rect, 6.0);
                if resp.clicked() {
                    action = ItemAction::Delete;
                }
            } else {
                if icon_button(ui, &pal, ICON_DELETE, 28.0, true)
                    .on_hover_text(lang.tr("Delete"))
                    .clicked()
                {
                    self.confirm_delete_item = Some(item);
                }
                if icon_button(ui, &pal, ICON_COPY, 28.0, true)
                    .on_hover_text(lang.tr("Copy"))
                    .clicked()
                {
                    action = ItemAction::Copy;
                }
            }
        });
        action
    }

    // ---------- Perfiles ----------
    fn profiles_ui(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal.clone();
        let lang = self.lang;
        self.page_title(
            ui,
            lang.tr("Profiles"),
            Some(lang.tr("Create your own and choose it in Get Started.")),
        );
        scroll_flush(ui, self.win_right, "profiles_scroll", |ui| {
            if self.profile_edit.is_some() {
                self.profile_form(ui);
                ui.add_space(12.0);
            }

            card(ui, &pal, |ui| {
                ui.horizontal(|ui| {
                    card_title(ui, &pal, lang.tr("My profiles"));
                    if self.profile_edit.is_none() {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if button(ui, &pal, None, lang.tr("New profile"), true, Some(150.0))
                                .clicked()
                            {
                                self.profile_edit = Some((None, String::new(), String::new()));
                                self.profile_error = None;
                                self.confirm_delete_profile = None;
                            }
                        });
                    }
                });
                ui.add_space(4.0);
                if self.profiles.is_empty() {
                    ui.label(
                        RichText::new(lang.tr("You have not created any profile yet."))
                            .color(pal.muted),
                    );
                }
                // Las acciones se aplican al terminar de pintar la lista.
                let mut edit: Option<usize> = None;
                let mut delete: Option<usize> = None;
                for (i, p) in self.profiles.iter().enumerate() {
                    if i > 0 {
                        divider(ui, &pal);
                    }
                    let confirming = self.confirm_delete_profile.as_deref() == Some(p.id.as_str());
                    ui.allocate_ui_with_layout(
                        Vec2::new(ui.available_width(), 44.0),
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            if confirming {
                                let resp = ui.add(
                                    egui::Button::new(
                                        RichText::new(lang.tr("Cancel")).color(pal.secondary),
                                    )
                                    .frame(false),
                                );
                                focus_ring(ui, &pal, &resp, resp.rect, 6.0);
                                if resp.clicked() {
                                    self.confirm_delete_profile = None;
                                }
                                let resp = ui.add(
                                    egui::Button::new(
                                        RichText::new(lang.tr("Delete")).color(pal.red),
                                    )
                                    .frame(false),
                                );
                                focus_ring(ui, &pal, &resp, resp.rect, 6.0);
                                if resp.clicked() {
                                    delete = Some(i);
                                }
                            } else {
                                if icon_button(ui, &pal, ICON_DELETE, 32.0, true)
                                    .on_hover_text(lang.tr("Delete"))
                                    .clicked()
                                {
                                    self.confirm_delete_profile = Some(p.id.clone());
                                }
                                if icon_button(ui, &pal, ICON_EDIT, 32.0, true)
                                    .on_hover_text(lang.tr("Edit"))
                                    .clicked()
                                {
                                    edit = Some(i);
                                }
                            }
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 1.0;
                                        ui.label(RichText::new(&p.name).font(semibold(14.0)));
                                        let first_line =
                                            p.instructions.lines().next().unwrap_or_default();
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(first_line)
                                                    .size(12.0)
                                                    .color(pal.muted),
                                            )
                                            .truncate(),
                                        );
                                    });
                                },
                            );
                        },
                    );
                }
                if let Some(i) = edit {
                    let p = self.profiles[i].clone();
                    self.profile_edit = Some((Some(p.id), p.name, p.instructions));
                    self.profile_error = None;
                }
                if let Some(i) = delete {
                    let removed = self.profiles.remove(i);
                    profiles::save(&self.profiles);
                    // Si era el elegido, se vuelve al primero de los incluidos.
                    if self.prefs.selected_profile == profiles::key_of(&removed) {
                        self.prefs.selected_profile = prompts::PROFILES[0].key.to_string();
                        store::save_prefs(&self.prefs);
                    }
                    if self.profile_edit.as_ref().and_then(|e| e.0.as_deref())
                        == Some(removed.id.as_str())
                    {
                        self.profile_edit = None;
                    }
                    self.confirm_delete_profile = None;
                }
            });
            ui.add_space(12.0);

            card(ui, &pal, |ui| {
                card_title(ui, &pal, lang.tr("Included"));
                ui.add_space(4.0);
                for (i, p) in prompts::PROFILES.iter().enumerate() {
                    if i > 0 {
                        divider(ui, &pal);
                    }
                    let about = match p.key {
                        "interview" => lang.tr("Answers ready to say in a job interview."),
                        "sales" => lang.tr("Phrases and objection handling for sales calls."),
                        "meeting" => lang.tr("Clear contributions for work meetings."),
                        "presentation" => lang.tr("Answers for the audience during a talk."),
                        "negotiation" => lang.tr("Strategic replies about price and terms."),
                        _ => lang.tr("Direct answer with a short reason."),
                    };
                    ui.allocate_ui_with_layout(
                        Vec2::new(ui.available_width(), 44.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.label(RichText::new(lang.tr(p.label)).font(semibold(14.0)));
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(about).size(12.0).color(pal.muted),
                                    )
                                    .truncate(),
                                );
                            });
                        },
                    );
                }
            });
            ui.add_space(16.0);
        });
    }

    /// Formulario para crear o editar un perfil.
    fn profile_form(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal.clone();
        let lang = self.lang;
        let Some((id, mut name, mut instructions)) = self.profile_edit.clone() else {
            return;
        };
        let mut save = false;
        let mut cancel = false;
        card(ui, &pal, |ui| {
            card_title(
                ui,
                &pal,
                lang.tr(if id.is_some() {
                    "Edit profile"
                } else {
                    "New profile"
                }),
            );
            ui.label(
                RichText::new(lang.tr("Name"))
                    .size(12.5)
                    .color(pal.secondary),
            );
            ui.add(
                egui::TextEdit::singleline(&mut name)
                    .char_limit(profiles::NAME_MAX)
                    .margin(field_margin())
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new(lang.tr("Instructions"))
                    .size(12.5)
                    .color(pal.secondary),
            );
            ui.add(
                egui::TextEdit::multiline(&mut instructions)
                    .hint_text(lang.tr("How it should answer: role, tone and goal."))
                    .desired_rows(5)
                    .margin(field_margin())
                    .desired_width(f32::INFINITY),
            );
            if let Some(e) = self.profile_error {
                ui.add_space(4.0);
                ui.label(RichText::new(lang.tr(e)).size(12.5).color(pal.red));
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                save = button(ui, &pal, None, lang.tr("Save"), true, Some(130.0)).clicked();
                cancel = button(ui, &pal, None, lang.tr("Cancel"), false, Some(130.0)).clicked();
            });
        });
        if cancel {
            self.profile_edit = None;
            self.profile_error = None;
            return;
        }
        self.profile_edit = Some((id.clone(), name.clone(), instructions.clone()));
        if !save {
            return;
        }
        if let Err(e) =
            profiles::validate(&self.profiles, id.as_deref(), &name, &instructions, lang)
        {
            self.profile_error = Some(e);
            return;
        }
        let item = profiles::CustomProfile {
            id: id.clone().unwrap_or_else(|| store::now_ms().to_string()),
            name: name.trim().to_string(),
            instructions: instructions.trim().to_string(),
        };
        match self.profiles.iter().position(|p| p.id == item.id) {
            Some(i) => self.profiles[i] = item,
            None => self.profiles.push(item),
        }
        profiles::save(&self.profiles);
        self.profile_edit = None;
        self.profile_error = None;
        self.show_toast(lang.tr("Profile saved"));
    }

    // ---------- Ajustes ----------
    fn settings_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let pal = self.pal.clone();
        let lang = self.lang;
        self.page_title(ui, lang.tr("Settings"), None);
        scroll_flush(ui, self.win_right, "settings_scroll", |ui| {
            card(ui, &pal, |ui| {
                card_title(ui, &pal, lang.tr("Capture"));
                setting_row(
                    ui,
                    &pal,
                    lang.tr("Hide the window in screenshots"),
                    Some(lang.tr("Turn off to be able to take screenshots of the app.")),
                    |ui| {
                        if toggle(ui, &pal, &mut self.prefs.content_protection).changed() {
                            store::save_prefs(&self.prefs);
                        }
                    },
                );
                divider(ui, &pal);
                setting_row(
                    ui,
                    &pal,
                    lang.tr("Image quality"),
                    Some(lang.tr("Quality of the screenshots sent for analysis.")),
                    |ui| {
                        let mut idx = QUALITIES
                            .iter()
                            .position(|(k, _)| *k == self.prefs.selected_image_quality)
                            .unwrap_or(1);
                        let labels = [lang.tr("Low"), lang.tr("Medium"), lang.tr("High")];
                        // orden visual: Baja, Media, Alta
                        let order = [2usize, 1, 0];
                        let mut pos = order.iter().position(|&q| q == idx).unwrap_or(1);
                        let opts: Vec<(usize, &str)> =
                            labels.iter().enumerate().map(|(i, l)| (i, *l)).collect();
                        if select(ui, &pal, "quality", &mut pos, &opts) {
                            idx = order[pos];
                            self.prefs.selected_image_quality = QUALITIES[idx].0.to_string();
                            store::save_prefs(&self.prefs);
                        }
                    },
                );
            });
            ui.add_space(12.0);

            card(ui, &pal, |ui| {
                card_title(ui, &pal, lang.tr("Answers"));
                setting_row(
                    ui,
                    &pal,
                    lang.tr("Automatic answers"),
                    Some(lang.tr("Answers on its own when the other person stops talking.")),
                    |ui| {
                        if toggle(ui, &pal, &mut self.prefs.realtime).changed() {
                            store::save_prefs(&self.prefs);
                        }
                    },
                );
                divider(ui, &pal);
                setting_row(
                    ui,
                    &pal,
                    lang.tr("Use Google Search in answers"),
                    None,
                    |ui| {
                        if toggle(ui, &pal, &mut self.prefs.google_search_enabled).changed() {
                            store::save_prefs(&self.prefs);
                        }
                    },
                );
                divider(ui, &pal);
                setting_row(ui, &pal, lang.tr("Save quota"), Some(lang.tr("Uses less per conversation so your free quota lasts longer. Applies to the next session.")), |ui| {
                    if toggle(ui, &pal, &mut self.prefs.saving_mode).changed() {
                        store::save_prefs(&self.prefs);
                    }
                });
                divider(ui, &pal);
                setting_row(ui, &pal, lang.tr("Screen context"), Some(lang.tr("When the assistant looks at your screen. Auto sends it only when it helps.")), |ui| {
                    use crate::vision::ScreenMode;
                    let mut mode = ScreenMode::from_pref(&self.prefs.screen_mode);
                    let opts = [(ScreenMode::Auto, lang.tr("Auto")), (ScreenMode::Always, lang.tr("Always")), (ScreenMode::Never, lang.tr("Never"))];
                    if select(ui, &pal, "screen_ctx", &mut mode, &opts) {
                        self.set_screen_mode(mode);
                    }
                });
                divider(ui, &pal);
                setting_row(
                    ui,
                    &pal,
                    lang.tr("Reply delay"),
                    Some(lang.tr("Silence to wait before answering. Applies to the next session.")),
                    |ui| {
                        const DELAYS: [u32; 3] = [800, 1200, 2000];
                        let mut idx = DELAYS
                            .iter()
                            .position(|d| *d == self.prefs.reply_delay_ms)
                            .unwrap_or(1);
                        let labels = [lang.tr("Fast"), lang.tr("Balanced"), lang.tr("Patient")];
                        let opts: Vec<(usize, &str)> =
                            labels.iter().enumerate().map(|(i, l)| (i, *l)).collect();
                        if select(ui, &pal, "reply_delay", &mut idx, &opts) {
                            self.prefs.reply_delay_ms = DELAYS[idx];
                            store::save_prefs(&self.prefs);
                        }
                    },
                );
            });
            ui.add_space(12.0);

            card(ui, &pal, |ui| {
                card_title(ui, &pal, lang.tr("Language"));
                setting_row(ui, &pal, lang.tr("App language"), None, |ui| {
                    let mut chosen = lang;
                    if select(
                        ui,
                        &pal,
                        "app_lang",
                        &mut chosen,
                        &[(Lang::En, "English"), (Lang::Es, "Español")],
                    ) {
                        self.set_lang(chosen);
                    }
                });
            });
            ui.add_space(12.0);

            card(ui, &pal, |ui| {
                card_title(ui, &pal, lang.tr("App icon"));
                ui.label(
                    RichText::new(lang.tr(
                        "Change the icon and name shown in the taskbar and the notification area.",
                    ))
                    .size(12.0)
                    .color(pal.muted),
                );
                ui.add_space(10.0);
                if self.icon_tiles.is_empty() {
                    for &s in crate::appicon::available() {
                        let img = egui::ColorImage::from_rgba_unmultiplied(
                            [64, 64],
                            &crate::appicon::rgba(s, 64),
                        );
                        self.icon_tiles.push((
                            s,
                            ctx.load_texture(
                                format!("appicon-{}", s.key()),
                                img,
                                egui::TextureOptions::LINEAR,
                            ),
                        ));
                    }
                }
                let current = crate::appicon::Style::from_key(&self.prefs.app_icon);
                let gap = 8.0;
                let avail = ui.available_width();
                let cols = if avail >= 640.0 { 7 } else { 4 };
                let tile_w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32)
                    .floor()
                    .clamp(64.0, 130.0);
                let mut picked = None;
                for row in self.icon_tiles.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for (style, tex) in row {
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::new(tile_w, 98.0), Sense::click());
                            focus_ring(ui, &pal, &resp, rect, 10.0);
                            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                            let selected = *style == current;
                            let fill = if selected {
                                pal.hover
                            } else if resp.hovered() {
                                pal.hover.gamma_multiply(0.6)
                            } else {
                                pal.bg
                            };
                            ui.painter().rect_filled(rect, 10.0, fill);
                            ui.painter().rect_stroke(
                                rect,
                                10.0,
                                Stroke::new(
                                    if selected { 1.5 } else { 1.0 },
                                    if selected { pal.accent } else { pal.border },
                                ),
                                StrokeKind::Inside,
                            );
                            let img_rect = Rect::from_center_size(
                                Pos2::new(rect.center().x, rect.min.y + 32.0),
                                Vec2::splat(44.0),
                            );
                            ui.painter().image(
                                tex.id(),
                                img_rect,
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                            // Sobre el fondo resaltado, el gris secundario no llega a 4,5:1.
                            let color = if selected || resp.hovered() {
                                pal.text
                            } else {
                                pal.secondary
                            };
                            let galley = ui.painter().layout(
                                style.label(lang).to_string(),
                                FontId::proportional(12.0),
                                color,
                                tile_w - 10.0,
                            );
                            let pos = Pos2::new(
                                rect.center().x - galley.size().x / 2.0,
                                rect.min.y + 62.0 + (30.0 - galley.size().y).max(0.0) / 2.0,
                            );
                            ui.painter().galley(pos, galley, color);
                            if resp.clicked() {
                                picked = Some(*style);
                            }
                        }
                    });
                    ui.add_space(gap - 2.0);
                }
                if let Some(s) = picked {
                    self.prefs.app_icon = s.key().to_string();
                    store::save_prefs(&self.prefs);
                    self.apply_icons(ctx);
                }
                ui.add_space(8.0);
                divider(ui, &pal);
                setting_row(
                    ui,
                    &pal,
                    lang.tr("Show in"),
                    Some(lang.tr("Taskbar: the app button. Tray: the notification area icon.")),
                    |ui| {
                        use crate::appicon::Target;
                        let mut target = Target::from_key(&self.prefs.icon_target);
                        let opts = [
                            (Target::Both, lang.tr("Both")),
                            (Target::Taskbar, lang.tr("Taskbar")),
                            (Target::Tray, lang.tr("Tray")),
                        ];
                        if select(ui, &pal, "icon_target", &mut target, &opts) {
                            self.prefs.icon_target = target.key().to_string();
                            store::save_prefs(&self.prefs);
                            self.apply_icons(ctx);
                        }
                    },
                );
            });
            ui.add_space(12.0);

            card(ui, &pal, |ui| {
                card_title(ui, &pal, lang.tr("Appearance"));
                setting_row(ui, &pal, lang.tr("Theme"), None, |ui| {
                    let mut idx = THEMES
                        .iter()
                        .position(|(k, _)| *k == self.prefs.theme)
                        .unwrap_or(0);
                    let labels: Vec<String> =
                        THEMES.iter().map(|(_, n)| lang.tr(n).to_string()).collect();
                    let opts: Vec<(usize, &str)> = labels
                        .iter()
                        .enumerate()
                        .map(|(i, l)| (i, l.as_str()))
                        .collect();
                    if select(ui, &pal, "theme", &mut idx, &opts) {
                        self.prefs.theme = THEMES[idx].0.to_string();
                        store::save_prefs(&self.prefs);
                        self.apply_theme(ctx);
                    }
                });
                divider(ui, &pal);
                let value = self.prefs.window_solidity.to_string();
                setting_row(ui, &pal, lang.tr("Opacity"), Some(&value), |ui| {
                    // Línea para arrastrar, del mismo ancho que los demás controles.
                    ui.spacing_mut().slider_width = CONTROL_W;
                    let slider = egui::Slider::new(&mut self.prefs.window_solidity, 0..=100)
                        .show_value(false);
                    let r = ui.add_sized([CONTROL_W, 34.0], slider);
                    focus_ring(ui, &pal, &r, r.rect, 8.0);
                    if r.drag_stopped() || (r.changed() && !r.dragged()) {
                        store::save_prefs(&self.prefs);
                    }
                });
            });
            ui.add_space(12.0);

            card(ui, &pal, |ui| {
                card_title(ui, &pal, lang.tr("Privacy and data"));
                // En la ventana mínima los cuatro elementos no caben en una fila.
                let just_asked = ui.make_persistent_id("delete_all_just_asked");
                ui.horizontal_wrapped(|ui| {
                    if button(ui, &pal, None, lang.tr("Restore all settings"), false, None)
                        .clicked()
                    {
                        self.prefs = store::restored_prefs(&self.prefs);
                        store::save_prefs(&self.prefs);
                        store::reset_keybinds();
                        self.keybinds = store::default_keybinds();
                        self.register_hotkeys();
                        self.apply_theme(ctx);
                        self.apply_icons(ctx);
                        self.settings_msg = lang.tr("Settings restored").to_string();
                    }
                    if !self.confirm_delete_all {
                        if button(
                            ui,
                            &pal,
                            Some(ICON_DELETE),
                            lang.tr("Delete all data"),
                            false,
                            None,
                        )
                        .clicked()
                        {
                            self.confirm_delete_all = true;
                            ui.data_mut(|d| d.insert_temp(just_asked, true));
                        }
                    } else {
                        ui.label(RichText::new(lang.tr("This cannot be undone.")).color(pal.red));
                        if button(ui, &pal, None, lang.tr("Confirm"), true, None).clicked() {
                            self.erase_all(ctx);
                            self.view = View::Home;
                        }
                        let cancel = button(ui, &pal, None, lang.tr("Cancel"), false, None);
                        // La pregunta puede añadir una fila por debajo de la vista: se baja hasta ella.
                        if ui.data_mut(|d| d.remove_temp::<bool>(just_asked)).is_some() {
                            cancel.scroll_to_me(None);
                        }
                        if cancel.clicked() {
                            self.confirm_delete_all = false;
                        }
                    }
                });
                if !self.settings_msg.is_empty() {
                    ui.label(
                        RichText::new(&self.settings_msg)
                            .size(12.0)
                            .color(pal.secondary),
                    );
                }
            });
            ui.add_space(16.0);
        });
    }

    fn keybind_label(&self, key: &str) -> &'static str {
        match key {
            "moveUp" => self.t("Move window up"),
            "moveDown" => self.t("Move window down"),
            "moveLeft" => self.t("Move window left"),
            "moveRight" => self.t("Move window right"),
            "toggleVisibility" => self.t("Show or hide"),
            "toggleClickThrough" => self.t("Toggle click-through"),
            "nextStep" => self.t("Ask for the next step"),
            "previousResponse" => self.t("Previous response"),
            "nextResponse" => self.t("Next response"),
            "scrollUp" => self.t("Scroll response up"),
            "scrollDown" => self.t("Scroll response down"),
            "emergencyErase" => self.t("Emergency erase"),
            _ => "",
        }
    }

    // ---------- Ayuda (atajos editables) ----------
    fn help_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let pal = self.pal.clone();
        let lang = self.lang;
        if let Some(action) = self.capturing_keybind.clone() {
            let ev = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => Some(Some((*key, *modifiers))),
                    // Ctrl+C, Ctrl+X y Ctrl+V no llegan como tecla, sino como estas órdenes.
                    egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_) => Some(None),
                    _ => None,
                })
            });
            match ev {
                Some(Some((egui::Key::Escape, _))) => self.capturing_keybind = None,
                Some(Some((key, mods))) => match keys::capture(key, mods) {
                    keys::Captured::Combo(combo) => {
                        let used = self.keybinds.iter().any(|(name, c)| {
                            *name != action && keys::parse(c) == keys::parse(&combo)
                        });
                        if used {
                            self.show_toast(lang.tr("That shortcut is already in use"));
                        } else {
                            self.keybinds.insert(action, combo);
                            store::save_keybinds(&self.keybinds);
                            self.register_hotkeys();
                            self.capturing_keybind = None;
                        }
                    }
                    keys::Captured::NeedsModifier => {
                        self.show_toast(lang.tr("Add Ctrl or Alt to the key"))
                    }
                    keys::Captured::AltGr => self.show_toast(lang.tr(
                        "AltGr sends Ctrl+Alt, so this shortcut would stop you from typing symbols like @. Use another one.",
                    )),
                    keys::Captured::Unsupported => {
                        self.show_toast(lang.tr("That key cannot be used"))
                    }
                },
                Some(None) => self.show_toast(lang.tr("That key cannot be used")),
                None => {}
            }
        }
        self.page_title(
            ui,
            lang.tr("Shortcuts"),
            Some(lang.tr("Click a shortcut to change it. Esc cancels.")),
        );
        scroll_flush(ui, self.win_right, "help_scroll", |ui| {
            card(ui, &pal, |ui| {
                for (n, name) in store::KEYBIND_ACTIONS.iter().enumerate() {
                    if n > 0 {
                        divider(ui, &pal);
                    }
                    let (rect, resp) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 42.0), Sense::click());
                    focus_ring(ui, &pal, &resp, rect.expand2(Vec2::new(8.0, 0.0)), 8.0);
                    let capturing = self.capturing_keybind.as_deref() == Some(*name);
                    if resp.hovered() || capturing {
                        ui.painter().rect_filled(
                            rect.expand2(Vec2::new(8.0, 0.0)),
                            8.0,
                            pal.hover.gamma_multiply(0.6),
                        );
                    }
                    ui.painter().text(
                        Pos2::new(rect.min.x, rect.center().y),
                        Align2::LEFT_CENTER,
                        self.keybind_label(name),
                        FontId::proportional(14.0),
                        pal.text,
                    );
                    if capturing {
                        ui.painter().text(
                            Pos2::new(rect.max.x, rect.center().y),
                            Align2::RIGHT_CENTER,
                            lang.tr("Press keys..."),
                            FontId::proportional(13.0),
                            pal.accent,
                        );
                    } else {
                        let combo = self.keybinds.get(*name).cloned().unwrap_or_default();
                        paint_keycaps(ui, &pal, rect.max.x, rect.center().y, &combo);
                    }
                    if resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.capturing_keybind = Some(name.to_string());
                    }
                }
            });
            ui.add_space(10.0);
            if button(ui, &pal, None, lang.tr("Reset to defaults"), false, None).clicked() {
                store::reset_keybinds();
                self.keybinds = store::default_keybinds();
                self.register_hotkeys();
            }
            ui.add_space(16.0);
        });
    }

    // ---------- Sesión en vivo ----------
    pub fn live_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, full: Rect) {
        let pal = self.pal.clone();
        let lang = self.lang;
        let w = full.width();
        let compact = w < 640.0;
        let pad = 18.0;

        // ===== Barra superior: [volver] [estado] ............ [Aa] [pausa] [ocultar] =====
        let bar_h = 58.0;
        let bar = Rect::from_min_size(full.min, Vec2::new(w, bar_h));
        ui.painter().line_segment(
            [
                Pos2::new(bar.min.x + pad, bar.max.y),
                Pos2::new(bar.max.x - pad, bar.max.y),
            ],
            Stroke::new(1.0, pal.border),
        );
        let cy = bar.min.y + bar_h / 2.0;
        let btn = 38.0;
        let at = |x: f32| Rect::from_center_size(Pos2::new(x, cy), Vec2::splat(btn));

        // Volver (terminar sesión)
        if icon_btn_at(
            ui,
            &pal,
            at(bar.min.x + pad + btn / 2.0),
            "end_session",
            ICON_BACK,
            lang.tr("End session"),
            pal.text,
            true,
        )
        .clicked()
        {
            self.end_session();
            return;
        }

        // Grupo derecho: texto, pausa, ocultar
        let mut rx = bar.max.x - pad - btn / 2.0;
        if icon_btn_at(
            ui,
            &pal,
            at(rx),
            "hide_btn",
            ICON_HIDE,
            lang.tr("Hide"),
            pal.text,
            true,
        )
        .clicked()
        {
            crate::platform::toggle_window();
        }
        rx -= btn + 8.0;
        let paused = self
            .live
            .as_ref()
            .and_then(|l| l.capture.as_ref())
            .map(|c| c.is_paused())
            .unwrap_or(false);
        let (pic, ptip, pcol) = if paused {
            (ICON_PLAY, lang.tr("Resume listening"), pal.amber)
        } else {
            (ICON_PAUSE, lang.tr("Pause listening"), pal.text)
        };
        if icon_btn_at(ui, &pal, at(rx), "pause_btn", pic, ptip, pcol, true).clicked() {
            if let Some(c) = self.live.as_ref().and_then(|l| l.capture.as_ref()) {
                c.toggle_pause();
            }
        }
        rx -= btn + 8.0;
        // Tamaño del texto (menú)
        let aa = at(rx);
        let aa_resp = ui
            .interact(aa, ui.make_persistent_id("aa_btn"), Sense::click())
            .on_hover_text(lang.tr("Text size"))
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        focus_ring(ui, &pal, &aa_resp, aa, 8.0);
        if aa_resp.hovered() {
            ui.painter().rect_filled(aa, 8.0, pal.hover);
        }
        ui.painter().text(
            aa.center(),
            Align2::CENTER_CENTER,
            "Aa",
            semibold(14.0),
            pal.text,
        );
        egui::Popup::menu(&aa_resp)
            .id(ui.make_persistent_id("aa_menu"))
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add(egui::Button::new("A−").min_size(Vec2::new(40.0, 30.0)))
                        .clicked()
                    {
                        self.prefs.font_size = (self.prefs.font_size - 2.0).clamp(12.0, 40.0);
                        store::save_prefs(&self.prefs);
                    }
                    ui.label(
                        RichText::new(format!("{:.0} px", self.prefs.font_size))
                            .color(pal.secondary),
                    );
                    if ui
                        .add(egui::Button::new("A+").min_size(Vec2::new(40.0, 30.0)))
                        .clicked()
                    {
                        self.prefs.font_size = (self.prefs.font_size + 2.0).clamp(12.0, 40.0);
                        store::save_prefs(&self.prefs);
                    }
                });
            });
        let icons_left = rx - btn / 2.0;

        // Estado: medidor de audio + texto (se acorta si no cabe)
        let elapsed = self
            .live
            .as_ref()
            .map(|l| l.started.elapsed().as_secs())
            .unwrap_or_else(|| {
                if self.simulating {
                    self.sim_start.elapsed().as_secs()
                } else {
                    0
                }
            });
        let time = format!("{}:{:02}", elapsed / 60, elapsed % 60);
        let status = if paused {
            lang.tr("Paused").to_string()
        } else {
            lang.tr_dyn(&self.status)
        };
        // Tras cambiar de clave se ve cuál está en uso.
        let status = match &self.key_in_use {
            Some(name) => format!("{status} · {name}"),
            None => status,
        };
        let level = self
            .live
            .as_ref()
            .and_then(|l| l.capture.as_ref())
            .map(|c| c.level())
            .unwrap_or_else(|| {
                if self.simulating && !paused {
                    0.06 + 0.05 * (self.sim_start.elapsed().as_secs_f32() * 6.0).sin().abs()
                } else {
                    0.0
                }
            });
        let lvl = (level * 9.0).clamp(0.0, 1.0);
        let is_err = self.status.starts_with("Error");
        let ok =
            !is_err && (self.status.contains("Listening") || self.status.contains("connected"));
        let tint = if paused {
            pal.muted
        } else if is_err {
            pal.red
        } else if lvl > 0.04 {
            pal.green
        } else if ok {
            pal.secondary
        } else {
            pal.amber
        };
        let mark = self.click_through.then(|| lang.tr("[click through]"));
        let chip_x = bar.min.x + pad + btn + 14.0;
        let avail = (icons_left - 14.0 - chip_x).max(40.0);
        let font = FontId::proportional(13.0);
        let width = |c: &str| {
            ui.painter()
                .layout_no_wrap(c.to_string(), font.clone(), pal.secondary)
                .size()
                .x
        };
        let label = status_label(&status, &time, mark, |c| width(c) + 88.0 <= avail);
        let galley = ui
            .painter()
            .layout_no_wrap(label.clone(), font.clone(), pal.secondary);
        let frame_recent = self
            .last_frame
            .is_some_and(|t| t.elapsed() < Duration::from_secs(4));
        let chip_w = if label.is_empty() {
            56.0
        } else {
            galley.size().x + 88.0
        } + if frame_recent { 26.0 } else { 0.0 };
        let chip = Rect::from_min_size(Pos2::new(chip_x, cy - 18.0), Vec2::new(chip_w, 36.0));
        ui.painter().rect_filled(chip, 18.0, pal.elevated);
        ui.painter()
            .rect_stroke(chip, 18.0, Stroke::new(1.0, pal.border), StrokeKind::Inside);
        let heights = [0.45_f32, 0.75, 1.0, 0.7, 0.4];
        for (i, k) in heights.iter().enumerate() {
            let h = 4.0 + lvl * 14.0 * k;
            let x = chip.min.x + 20.0 + i as f32 * 6.0;
            ui.painter().rect_filled(
                Rect::from_center_size(Pos2::new(x, chip.center().y), Vec2::new(3.0, h)),
                1.5,
                tint,
            );
        }
        if !label.is_empty() {
            ui.painter().galley(
                Pos2::new(chip.min.x + 60.0, chip.center().y - galley.size().y / 2.0),
                galley,
                pal.secondary,
            );
        }
        if frame_recent {
            ui.painter().text(
                Pos2::new(chip.max.x - 22.0, chip.center().y),
                Align2::CENTER_CENTER,
                ICON_CAMERA,
                icon_font(13.0),
                pal.green,
            );
        }

        // ===== Fila de herramientas: pregunta detectada (izquierda) y navegación (derecha) =====
        let tool_y = bar.max.y + 12.0;
        let tool_h = 30.0;
        // Hasta dónde puede llegar la pregunta detectada.
        let mut right = full.max.x - pad;
        if !self.responses.is_empty() {
            let mut nx = full.max.x - pad - 15.0;
            let copy_r =
                Rect::from_center_size(Pos2::new(nx, tool_y + tool_h / 2.0), Vec2::splat(30.0));
            if icon_btn_at(
                ui,
                &pal,
                copy_r,
                "copy_btn",
                ICON_COPY,
                lang.tr("Copy"),
                pal.text,
                true,
            )
            .clicked()
            {
                if let Some(t) = self.responses.get(self.cur).cloned() {
                    ctx.copy_text(t);
                    self.show_toast(lang.tr("Copied"));
                }
            }
            nx -= 34.0;
            let next_r =
                Rect::from_center_size(Pos2::new(nx, tool_y + tool_h / 2.0), Vec2::splat(30.0));
            if icon_btn_at(
                ui,
                &pal,
                next_r,
                "next_btn",
                ICON_RIGHT,
                lang.tr("Next response"),
                pal.text,
                self.cur + 1 < self.responses.len(),
            )
            .clicked()
            {
                self.cur += 1;
            }
            nx -= 8.0;
            let count = format!("{} / {}", self.cur + 1, self.responses.len());
            let cg = ui
                .painter()
                .layout_no_wrap(count, FontId::proportional(12.5), pal.secondary);
            let cw = cg.size().x;
            ui.painter().galley(
                Pos2::new(nx - cw, tool_y + tool_h / 2.0 - cg.size().y / 2.0),
                cg,
                pal.secondary,
            );
            nx -= cw + 8.0 + 15.0;
            let prev_r =
                Rect::from_center_size(Pos2::new(nx, tool_y + tool_h / 2.0), Vec2::splat(30.0));
            right = prev_r.min.x - 10.0;
            if icon_btn_at(
                ui,
                &pal,
                prev_r,
                "prev_btn",
                ICON_LEFT,
                lang.tr("Previous response"),
                pal.text,
                self.cur > 0,
            )
            .clicked()
            {
                self.cur -= 1;
            }
        }
        // Pregunta detectada, en una sola línea
        if let Some(q) = self.questions.get(self.cur).filter(|q| !q.is_empty()) {
            let max_w = (right - (full.min.x + pad + 6.0)).max(40.0);
            let mut job = egui::text::LayoutJob::simple_singleline(
                format!("{}: {q}", lang.tr("Heard")),
                FontId::proportional(12.5),
                pal.muted,
            );
            job.wrap = egui::text::TextWrapping {
                max_width: max_w,
                max_rows: 1,
                break_anywhere: true,
                overflow_character: Some('…'),
            };
            let g = ui.painter().layout_job(job);
            ui.painter().galley(
                Pos2::new(
                    full.min.x + pad + 6.0,
                    tool_y + tool_h / 2.0 - g.size().y / 2.0,
                ),
                g,
                pal.muted,
            );
        }

        // ===== Barra inferior: [mensaje ............ enviar] [analizar] =====
        let bottom_h = 48.0;
        let bottom_y = full.max.y - pad - bottom_h;
        let analyze_w = if compact { 48.0 } else { 150.0 };
        let analyze_r = Rect::from_min_size(
            Pos2::new(full.max.x - pad - analyze_w, bottom_y),
            Vec2::new(analyze_w, bottom_h),
        );
        let input_r = Rect::from_min_max(
            Pos2::new(full.min.x + pad, bottom_y),
            Pos2::new(analyze_r.min.x - 8.0, bottom_y + bottom_h),
        );
        ui.painter().rect_filled(input_r, 14.0, pal.elevated);
        ui.painter().rect_stroke(
            input_r,
            14.0,
            Stroke::new(1.0, pal.border),
            StrokeKind::Inside,
        );
        let send_r = Rect::from_center_size(
            Pos2::new(input_r.max.x - 24.0, input_r.center().y),
            Vec2::splat(34.0),
        );
        let can_send = !self.text_input.trim().is_empty();
        if icon_btn_at(
            ui,
            &pal,
            send_r,
            "send_btn",
            ICON_SEND,
            lang.tr("Send"),
            pal.text,
            can_send,
        )
        .clicked()
        {
            self.send_text();
        }
        let edit_r = Rect::from_min_max(
            Pos2::new(input_r.min.x + 6.0, input_r.min.y + 4.0),
            Pos2::new(send_r.min.x - 4.0, input_r.max.y - 4.0),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(edit_r), |ui| {
            let r = ui.add_sized(
                edit_r.size(),
                egui::TextEdit::singleline(&mut self.text_input)
                    .hint_text(lang.tr("Type a message..."))
                    .margin(Margin::symmetric(10, 12))
                    .frame(egui::Frame::NONE)
                    .align(egui::Align2::LEFT_CENTER),
            );
            if r.lost_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.send_text();
                r.request_focus();
            }
        });
        let label = if self.analyzing {
            lang.tr("Analyzing...")
        } else {
            lang.tr("Capture screen")
        };
        let tip = lang.tr("Analyze screen");
        let inner = Rect::from_center_size(analyze_r.center(), Vec2::new(analyze_w, 40.0));
        let clicked = ui
            .scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                if compact {
                    icon_primary_button(ui, &pal, ICON_CAMERA, analyze_w)
                        .on_hover_text(tip)
                        .clicked()
                } else {
                    ui::button(ui, &pal, Some(ICON_CAMERA), label, true, Some(analyze_w))
                        .on_hover_text(tip)
                        .clicked()
                }
            })
            .inner;
        if clicked && !self.analyzing {
            self.analyze_screen();
        }

        // ===== Botones rápidos (un clic, sin escribir) =====
        // [Auto] = respuestas automáticas · [Pantalla] = cuándo se mira la pantalla · y las acciones de una palabra.
        #[derive(Clone, Copy)]
        enum Pill {
            Auto,
            View,
            Quick(usize),
        }
        // Los botones hablan el idioma en el que se va a responder.
        let es =
            prompts::answer_language(&self.prefs.selected_language, &self.prefs.answer_language)
                == "es";
        let screen_mode = crate::vision::ScreenMode::from_pref(&self.prefs.screen_mode);
        let pill_font = FontId::proportional(12.5);
        let mut items: Vec<(Pill, String, f32)> = Vec::new();
        items.push((Pill::Auto, lang.tr("Auto").to_string(), 0.0));
        items.push((Pill::View, lang.tr("Screen").to_string(), 0.0));
        for (i, (l_es, l_en, _, _)) in QUICK_ACTIONS.iter().enumerate() {
            items.push((
                Pill::Quick(i),
                (if lang == Lang::Es { *l_es } else { *l_en }).to_string(),
                0.0,
            ));
        }
        for it in items.iter_mut() {
            let extra = match it.0 {
                Pill::Auto => 36.0,
                Pill::View => 40.0,
                Pill::Quick(_) => 18.0,
            };
            it.2 = ui
                .painter()
                .layout_no_wrap(it.1.clone(), pill_font.clone(), pal.text)
                .size()
                .x
                + extra;
        }
        // Reparto en filas: una sola si caben; si no, dos filas equilibradas (nunca un botón suelto).
        const PILL_GAP: f32 = 6.0;
        let max_w = full.max.x - pad - (full.min.x + pad);
        let span = |a: usize, b: usize| -> f32 {
            items[a..b].iter().map(|it| it.2).sum::<f32>()
                + PILL_GAP * (b - a).saturating_sub(1) as f32
        };
        let n = items.len();
        let mut rows: Vec<Vec<usize>> = Vec::new();
        if span(0, n) <= max_w {
            rows.push((0..n).collect());
        } else {
            // punto de corte que minimiza la fila más ancha
            let cut = (1..n)
                .min_by(|&x, &y| {
                    span(0, x)
                        .max(span(x, n))
                        .total_cmp(&span(0, y).max(span(y, n)))
                })
                .unwrap_or(n / 2);
            if span(0, cut).max(span(cut, n)) <= max_w {
                rows.push((0..cut).collect());
                rows.push((cut..n).collect());
            } else {
                // ventana muy estrecha: reparto voraz
                let mut x = 0.0;
                rows.push(Vec::new());
                for (idx, it) in items.iter().enumerate() {
                    if x + it.2 > max_w && !rows.last().unwrap().is_empty() {
                        rows.push(Vec::new());
                        x = 0.0;
                    }
                    rows.last_mut().unwrap().push(idx);
                    x += it.2 + PILL_GAP;
                }
            }
        }
        let row_h = 30.0;
        let row_gap = 6.0;
        let pills_top = bottom_y - 12.0 - (rows.len() as f32 * (row_h + row_gap) - row_gap);
        let mut toggle_auto = false;
        let mut cycle_view = false;
        let mut clicked_action: Option<(&str, &str)> = None;
        for (r_i, row) in rows.iter().enumerate() {
            let y = pills_top + r_i as f32 * (row_h + row_gap);
            let mut px = full.min.x + pad;
            for &idx in row {
                let (kind, label, pw) = (items[idx].0, items[idx].1.clone(), items[idx].2);
                let r = Rect::from_min_size(Pos2::new(px, y), Vec2::new(pw, row_h));
                let id = ui.make_persistent_id(("pill", idx));
                let resp = ui
                    .interact(r, id, Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                focus_ring(ui, &pal, &resp, r, 15.0);
                match kind {
                    Pill::Auto => {
                        let on = self.prefs.realtime;
                        let resp = resp.on_hover_text(
                            lang.tr("Answers automatically when the other person stops talking"),
                        );
                        let fill = if on {
                            Color32::from_rgba_unmultiplied(
                                pal.green.r(),
                                pal.green.g(),
                                pal.green.b(),
                                36,
                            )
                        } else if resp.hovered() {
                            pal.hover
                        } else {
                            pal.elevated
                        };
                        ui.painter().rect_filled(r, 15.0, fill);
                        ui.painter().rect_stroke(
                            r,
                            15.0,
                            Stroke::new(1.0, if on { pal.green } else { pal.border }),
                            StrokeKind::Inside,
                        );
                        ui.painter().circle_filled(
                            Pos2::new(r.min.x + 15.0, r.center().y),
                            4.0,
                            if on { pal.green } else { pal.muted },
                        );
                        ui.painter().text(
                            Pos2::new(r.min.x + 28.0, r.center().y),
                            Align2::LEFT_CENTER,
                            &label,
                            pill_font.clone(),
                            pal.text,
                        );
                        if resp.clicked() {
                            toggle_auto = true;
                        }
                    }
                    Pill::View => {
                        let tip = screen_tip(screen_mode, lang);
                        let resp = resp.on_hover_text(tip);
                        let tint = match screen_mode {
                            crate::vision::ScreenMode::Never => pal.muted,
                            crate::vision::ScreenMode::Always => pal.green,
                            crate::vision::ScreenMode::Auto => pal.text,
                        };
                        ui.painter().rect_filled(
                            r,
                            15.0,
                            if resp.hovered() {
                                pal.hover
                            } else {
                                pal.elevated
                            },
                        );
                        ui.painter().rect_stroke(
                            r,
                            15.0,
                            Stroke::new(
                                1.0,
                                if resp.hovered() {
                                    pal.muted
                                } else {
                                    pal.border
                                },
                            ),
                            StrokeKind::Inside,
                        );
                        ui.painter().text(
                            Pos2::new(r.min.x + 17.0, r.center().y),
                            Align2::CENTER_CENTER,
                            if screen_mode == crate::vision::ScreenMode::Never {
                                ICON_HIDE
                            } else {
                                ICON_VIEW
                            },
                            icon_font(13.0),
                            tint,
                        );
                        ui.painter().text(
                            Pos2::new(r.min.x + 32.0, r.center().y),
                            Align2::LEFT_CENTER,
                            &label,
                            pill_font.clone(),
                            pal.text,
                        );
                        if resp.clicked() {
                            cycle_view = true;
                        }
                    }
                    Pill::Quick(i) => {
                        let t = ui
                            .ctx()
                            .animate_bool_with_time(resp.id, resp.hovered(), 0.12);
                        ui.painter().rect_filled(r, 15.0, pal.elevated);
                        if t > 0.0 {
                            ui.painter()
                                .rect_filled(r, 15.0, pal.hover.gamma_multiply(t));
                        }
                        ui.painter().rect_stroke(
                            r,
                            15.0,
                            Stroke::new(
                                1.0,
                                if resp.hovered() {
                                    pal.muted
                                } else {
                                    pal.border
                                },
                            ),
                            StrokeKind::Inside,
                        );
                        ui.painter().text(
                            r.center(),
                            Align2::CENTER_CENTER,
                            &label,
                            pill_font.clone(),
                            pal.text,
                        );
                        if resp.clicked() {
                            let q = &QUICK_ACTIONS[i];
                            clicked_action = Some((
                                if lang == Lang::Es { q.0 } else { q.1 },
                                if es { q.2 } else { q.3 },
                            ));
                        }
                    }
                }
                px += pw + PILL_GAP;
            }
        }
        if toggle_auto {
            self.toggle_realtime();
        }
        if cycle_view {
            self.cycle_screen_mode();
        }
        if let Some((label, prompt)) = clicked_action {
            self.quick_ask(label, prompt);
        }
        let pills_y = pills_top;

        // ===== Respuesta =====
        let area = Rect::from_min_max(
            Pos2::new(full.min.x + pad + 6.0, tool_y + tool_h + 8.0),
            Pos2::new(full.max.x - pad - 6.0, pills_y - 8.0),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            let scroll = std::mem::take(&mut self.pending_scroll);
            // Cada respuesta empieza arriba: el desplazamiento de una no se arrastra a la siguiente.
            let salt = format!("live_scroll_{}", self.cur);
            scroll_flush(ui, self.win_right, &salt, |ui| {
                // El texto no se selecciona al arrastrar: arrastrar mueve la ventana.
                ui.style_mut().interaction.selectable_labels = false;
                if scroll != 0.0 {
                    ui.scroll_with_delta(Vec2::new(0.0, scroll));
                }
                match self.responses.get(self.cur) {
                    Some(text) => md::show(ui, text, self.prefs.font_size, &pal),
                    None => {
                        ui.add_space(area.height() * 0.22);
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new(ICON_AI).font(icon_font(30.0)).color(pal.muted));
                            ui.add_space(8.0);
                            let (msg, problem) = empty_message(&self.status, lang);
                            let color = if problem { pal.amber } else { pal.muted };
                            ui.label(RichText::new(msg).size(15.0).color(color));
                            let silent = self.live.as_ref().and_then(|l| l.capture.as_ref()).is_some_and(|c| no_audio_hint(problem, c.is_paused(), c.silent_for_ms()));
                            if silent {
                                ui.add_space(10.0);
                                ui.label(RichText::new(lang.tr("No system audio detected. Play something or check your output device.")).size(13.0).color(pal.amber));
                            }
                        });
                    }
                }
            });
        });
    }
}

/// "1 mensaje", "3 mensajes": una cantidad con su palabra en el idioma de la interfaz.
/// Texto en una sola línea; si no cabe en `max_width`, termina en "…".
fn one_line(
    ui: &egui::Ui,
    text: String,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text, font, color);
    job.wrap = egui::text::TextWrapping {
        max_width: max_width.max(0.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    ui.painter().layout_job(job)
}

fn counted(n: usize, lang: Lang, es: (&str, &str), en: (&str, &str)) -> String {
    let (one, many) = if lang == Lang::Es { es } else { en };
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Globo del botón Pantalla, en el idioma de la interfaz (no en el de las respuestas).
fn screen_tip(mode: crate::vision::ScreenMode, lang: Lang) -> &'static str {
    use crate::vision::ScreenMode;
    lang.tr(match mode {
        ScreenMode::Auto => "Screen: sent only when it helps",
        ScreenMode::Always => "Screen: always sent when it changes",
        ScreenMode::Never => "Screen: not sent (audio only)",
    })
}

/// Lo que se dibuja en una tecla: las flechas como flechas, que se leen igual en cualquier idioma.
fn key_cap(part: &str) -> &str {
    match part {
        "Up" => "↑",
        "Down" => "↓",
        "Left" => "←",
        "Right" => "→",
        other => other,
    }
}

/// Posiciones de las sesiones que coinciden con la búsqueda. Sin búsqueda no se describe ninguna.
fn matching_sessions(
    sessions: &[store::Session],
    query: &str,
    describe: impl Fn(&store::Session) -> String,
) -> Vec<usize> {
    (0..sessions.len())
        .filter(|&i| query.is_empty() || describe(&sessions[i]).to_lowercase().contains(query))
        .collect()
}

/// Texto de la píldora de estado. Si no cabe todo, quita primero el tiempo y después recorta con "…":
/// el estado (y el aviso de clic a través) nunca desaparecen.
fn status_label(
    status: &str,
    time: &str,
    mark: Option<&str>,
    fits: impl Fn(&str) -> bool,
) -> String {
    const SEP: &str = "    ·    ";
    let tail = mark.map(|m| format!("{SEP}{m}")).unwrap_or_default();
    for candidate in [
        format!("{status}{SEP}{time}{tail}"),
        format!("{status}{tail}"),
        status.to_string(),
    ] {
        if (mark.is_none() || candidate.ends_with(&tail)) && fits(&candidate) {
            return candidate;
        }
    }
    let mut kept: Vec<char> = status.chars().collect();
    while kept.len() > 1 {
        kept.pop();
        let candidate = format!("{}…{tail}", kept.iter().collect::<String>().trim_end());
        if fits(&candidate) {
            return candidate;
        }
    }
    mark.unwrap_or("…").to_string()
}

/// Qué se lee en la zona de respuestas cuando aún no hay ninguna: "Escuchando" solo si de verdad se escucha.
/// El segundo valor indica que hay un problema.
fn empty_message(status: &str, lang: Lang) -> (String, bool) {
    let problem = ["Error", "Session closed", "Reconnecting"]
        .iter()
        .any(|p| status.starts_with(p));
    let waiting = status.is_empty() || status.starts_with("Listening");
    if problem || !waiting && status.starts_with("Connecting") {
        (lang.tr_dyn(status), problem)
    } else {
        (lang.tr_dyn("Listening..."), false)
    }
}

/// Botón de icono posicionado a mano (barras con diseño propio). Devuelve la respuesta del clic.
#[allow(clippy::too_many_arguments)] // un botón de icono necesita todos sus datos
fn icon_btn_at(
    ui: &mut egui::Ui,
    pal: &crate::theme::Palette,
    rect: Rect,
    id: &str,
    icon: &str,
    tip: &str,
    color: Color32,
    enabled: bool,
) -> egui::Response {
    let resp = ui.interact(
        rect,
        ui.make_persistent_id(id),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if enabled && resp.hovered() {
        ui.painter().rect_filled(rect, 8.0, pal.hover);
    }
    focus_ring(ui, pal, &resp, rect, 8.0);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        icon,
        icon_font(15.0),
        if enabled { color } else { pal.border },
    );
    if enabled {
        resp.on_hover_text(tip)
            .on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Dibuja un atajo ("Ctrl+Shift+E") como teclas, alineado a la derecha.
fn paint_keycaps(ui: &mut egui::Ui, p: &crate::theme::Palette, right: f32, cy: f32, combo: &str) {
    let parts: Vec<&str> = combo.split('+').map(key_cap).collect();
    let font = FontId::proportional(12.0);
    let widths: Vec<f32> = parts
        .iter()
        .map(|t| {
            (ui.painter()
                .layout_no_wrap(t.to_string(), font.clone(), p.text)
                .size()
                .x
                + 16.0)
                .max(26.0)
        })
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + 6.0 * (parts.len().saturating_sub(1)) as f32;
    let mut x = right - total;
    for (t, w) in parts.iter().zip(widths) {
        let r = Rect::from_min_size(Pos2::new(x, cy - 12.0), Vec2::new(w, 24.0));
        ui.painter().rect_filled(r, 6.0, p.hover);
        ui.painter()
            .rect_stroke(r, 6.0, Stroke::new(1.0, p.border), StrokeKind::Inside);
        ui.painter()
            .text(r.center(), Align2::CENTER_CENTER, *t, font.clone(), p.text);
        x += w + 6.0;
    }
}

/// El aviso de preparación fallida solo tiene sentido si no quedó ningún modelo utilizable.
/// ¿Se avisa de que no llega audio? Con otro problema en pantalla, ese aviso solo despista.
fn no_audio_hint(problem: bool, paused: bool, silent_ms: u64) -> bool {
    !problem && !paused && silent_ms > 15_000
}

fn preparation_failed(note: &str, ready: bool) -> bool {
    !note.is_empty() && !ready
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_connection_is_not_reported_as_missing_audio() {
        assert!(no_audio_hint(false, false, 20_000));
        assert!(!no_audio_hint(true, false, 20_000));
        assert!(!no_audio_hint(false, true, 20_000));
        assert!(!no_audio_hint(false, false, 1_000));
    }

    #[test]
    fn one_slow_model_is_not_a_failed_preparation() {
        assert!(
            !preparation_failed("tiempo agotado", true),
            "ya hay con qué responder"
        );
        assert!(preparation_failed("tiempo agotado", false));
        assert!(!preparation_failed("", false));
    }

    /// Simula el ancho: cabe lo que no pase de `max` caracteres.
    fn upto(max: usize) -> impl Fn(&str) -> bool {
        move |c: &str| c.chars().count() <= max
    }

    #[test]
    fn a_single_item_is_not_called_in_plural() {
        let es = ("carácter", "caracteres");
        let en = ("character", "characters");
        assert_eq!(counted(1, Lang::Es, es, en), "1 carácter");
        assert_eq!(counted(1, Lang::En, es, en), "1 character");
        assert_eq!(counted(0, Lang::Es, es, en), "0 caracteres");
        assert_eq!(counted(2, Lang::En, es, en), "2 characters");
    }

    #[test]
    fn the_screen_tooltip_speaks_the_interface_language() {
        use crate::vision::ScreenMode;
        for mode in [ScreenMode::Auto, ScreenMode::Always, ScreenMode::Never] {
            assert!(screen_tip(mode, Lang::Es).starts_with("Pantalla:"));
            assert!(screen_tip(mode, Lang::En).starts_with("Screen:"));
        }
    }

    #[test]
    fn arrow_keys_are_drawn_as_arrows() {
        assert_eq!(["Ctrl", "Shift", "Up"].map(key_cap), ["Ctrl", "Shift", "↑"]);
        assert_eq!(
            ["Down", "Left", "Right", "E"].map(key_cap),
            ["↓", "←", "→", "E"]
        );
    }

    #[test]
    fn the_history_is_only_described_when_searching() {
        let sessions = vec![store::Session::default(); 10_000];
        let calls = std::cell::Cell::new(0);
        let describe = |_: &store::Session| {
            calls.set(calls.get() + 1);
            "12 Ene · Entrevista".to_string()
        };
        assert_eq!(matching_sessions(&sessions, "", describe).len(), 10_000);
        assert_eq!(calls.get(), 0);
        assert_eq!(
            matching_sessions(&sessions, "entrevista", describe).len(),
            10_000
        );
        assert!(matching_sessions(&sessions, "ventas", describe).is_empty());
    }

    #[test]
    fn a_long_status_is_cut_but_never_disappears() {
        let error = "Error: the key is not valid. Check it in Connection and try again.";
        let label = status_label(error, "0:05", None, upto(30));
        assert!(label.starts_with("Error: the key"), "{label}");
        assert!(label.ends_with('…'), "{label}");
        assert_eq!(
            status_label("Listening", "0:05", None, upto(40)),
            "Listening    ·    0:05"
        );
        assert_eq!(
            status_label("Listening", "0:05", None, upto(12)),
            "Listening"
        );
    }

    #[test]
    fn click_through_stays_visible_before_the_time() {
        let label = status_label("Listening", "0:05", Some("[clic]"), upto(24));
        assert_eq!(label, "Listening    ·    [clic]");
        let label = status_label(
            "Reconnecting to the server",
            "0:05",
            Some("[clic]"),
            upto(20),
        );
        assert!(label.ends_with("[clic]"), "{label}");
        assert_eq!(
            status_label("Listening", "0:05", Some("[clic]"), upto(2)),
            "[clic]"
        );
    }

    #[test]
    fn the_empty_area_shows_the_problem_instead_of_listening() {
        for status in ["Error: x", "Session closed", "Reconnecting... (1/3)"] {
            let (msg, problem) = empty_message(status, Lang::En);
            assert_eq!(msg, status);
            assert!(problem);
        }
        assert_eq!(
            empty_message("Listening...", Lang::Es),
            ("Escuchando...".into(), false)
        );
        assert_eq!(empty_message("", Lang::En), ("Listening...".into(), false));
        assert!(!empty_message("Connecting...", Lang::En).1);
        assert_eq!(empty_message("Connecting...", Lang::En).0, "Connecting...");
    }
}
