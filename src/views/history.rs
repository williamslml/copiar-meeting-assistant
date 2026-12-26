//! Historial: la lista de sesiones, con su búsqueda.
use crate::{app::App, history, history_text, theme::CONTROL_RADIUS, ui::*};
use eframe::egui::{self, Align2, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};

/// Lo que se pulsó en la fila de una sesión.
enum RowAction {
    Open,
    Copy,
    AskDelete,
    Answer(Confirm),
}

impl App {
    pub(super) fn history_ui(&mut self, ui: &mut egui::Ui) {
        if let Some(i) = self.history.selected {
            if i < self.history.list.len() {
                return self.history_detail_ui(ui, i);
            }
        }
        let lang = self.lang;
        self.page_title(ui, lang.tr("History"), None);
        let search = egui::TextEdit::singleline(&mut self.history.search)
            .hint_text(lang.tr("Search sessions..."));
        ui.add(search.margin(field_margin()).desired_width(f32::INFINITY));
        ui.add_space(10.0);
        let query = self.history.search.to_lowercase();
        let rows = history_text::matching(&self.history.list, &query, |s| {
            let preview = history_text::preview(s, &self.profiles, lang);
            format!("{}\n{preview}", history_text::date(s.created_at, lang))
        });
        if rows.is_empty() {
            self.empty_history(ui);
        }
        // Las acciones se aplican al terminar de pintar la lista.
        let mut done = None;
        scroll_flush(ui, self.win_right, "history_scroll", |ui| {
            for i in rows {
                if let Some(action) = self.session_row(ui, i) {
                    done = Some((i, action));
                }
                ui.add_space(2.0);
            }
        });
        if let Some((i, action)) = done {
            self.apply_row_action(ui.ctx(), i, action);
        }
    }

    fn empty_history(&self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        ui.add_space(30.0);
        ui.vertical_centered(|ui| {
            let icon = RichText::new(ICON_HISTORY).font(icon_font(34.0));
            ui.label(icon.color(pal.muted));
            ui.add_space(6.0);
            let text = if self.history.loading {
                lang.tr("Loading...")
            } else if self.history.list.is_empty() && self.history.search.is_empty() {
                lang.tr("No sessions yet. Start one from Get Started.")
            } else {
                lang.tr("No matching sessions.")
            };
            ui.label(RichText::new(text).color(pal.muted));
        });
    }

    fn apply_row_action(&mut self, ctx: &egui::Context, i: usize, action: RowAction) {
        let session = &self.history.list[i];
        match action {
            RowAction::Open => {
                self.history.selected = Some(i);
                self.history.confirm_item = None;
                self.history.tab = Default::default();
            }
            RowAction::Copy => {
                ctx.copy_text(history_text::markdown(session, &self.profiles, self.lang));
                self.show_toast(self.lang.tr("Copied"));
            }
            RowAction::AskDelete => self.history.confirm_row = Some(session.session_id.clone()),
            RowAction::Answer(answer) => {
                if answer == Confirm::Delete {
                    if history::delete_session(&session.session_id) {
                        self.history.list.remove(i);
                    } else {
                        self.show_toast(
                            self.lang
                                .tr("Could not delete. Close the program using the file."),
                        );
                    }
                }
                self.history.confirm_row = None;
            }
        }
    }

    fn session_row(&self, ui: &mut egui::Ui, i: usize) -> Option<RowAction> {
        let pal = self.pal;
        let size = Vec2::new(ui.available_width(), 60.0);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        focus_ring(ui, &pal, &resp, rect, 12.0);
        // Con miles de sesiones, las que no se ven no se formatean ni se pintan.
        if !ui.is_rect_visible(rect) {
            return None;
        }
        let session = &self.history.list[i];
        let confirming = self.history.confirm_row.as_ref() == Some(&session.session_id);
        let t = ui
            .ctx()
            .animate_bool_with_time(resp.id, resp.hovered(), 0.12);
        let painter = ui.painter();
        painter.rect_filled(rect, 12.0, pal.elevated.gamma_multiply(0.6 + 0.4 * t));
        let edge = Stroke::new(1.0, pal.border);
        painter.rect_stroke(rect, 12.0, edge, StrokeKind::Inside);
        let left = rect.min.x + 18.0;
        painter.text(
            Pos2::new(left, rect.min.y + 21.0),
            Align2::LEFT_CENTER,
            history_text::date(session.created_at, self.lang),
            semibold(14.0),
            pal.text,
        );
        // Con un perfil de nombre largo, se recorta antes de llegar a los botones de la fila.
        let buttons_w = if confirming { 204.0 } else { 110.0 };
        let preview = one_line(
            ui,
            &history_text::preview(session, &self.profiles, self.lang),
            FontId::proportional(12.5),
            pal.secondary,
            rect.width() - 18.0 - buttons_w,
        );
        let at = Pos2::new(left, rect.min.y + 41.0 - preview.size().y / 2.0);
        ui.painter().galley(at, preview, pal.secondary);
        let action = if confirming {
            self.row_confirmation(ui, rect).map(RowAction::Answer)
        } else {
            self.row_buttons(ui, rect, &session.session_id)
        };
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        action.or((resp.clicked() && !confirming).then_some(RowAction::Open))
    }

    fn row_confirmation(&self, ui: &mut egui::Ui, row: Rect) -> Option<Confirm> {
        let pal = self.pal;
        let mut answer = None;
        // En un Ui aparte: `put` sobre la lista subiría el cursor y pegaría la fila siguiente.
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(row));
        for (choice, from_right) in [(Confirm::Delete, 152.0), (Confirm::Cancel, 56.0)] {
            let center = Pos2::new(row.max.x - from_right, row.center().y);
            let text = RichText::new(choice.label(self.lang)).color(choice.color(&pal));
            let resp = ui.put(
                Rect::from_center_size(center, Vec2::new(88.0, 32.0)),
                egui::Button::new(text)
                    .fill(pal.bg)
                    .stroke(Stroke::new(1.0, pal.border))
                    .corner_radius(CONTROL_RADIUS),
            );
            focus_ring(&ui, &pal, &resp, resp.rect, CONTROL_RADIUS.into());
            if resp.clicked() {
                answer = Some(choice);
            }
        }
        answer
    }

    fn row_buttons(&self, ui: &mut egui::Ui, row: Rect, id: &str) -> Option<RowAction> {
        let pal = self.pal;
        let at = |from_right: f32| Pos2::new(row.max.x - from_right, row.center().y);
        ui.painter().text(
            at(18.0),
            Align2::CENTER_CENTER,
            ICON_RIGHT,
            icon_font(12.0),
            pal.muted,
        );
        let mut clicked = |from_right: f32, id: &str, icon, tip, color| {
            let button = IconAt {
                id,
                icon,
                tip,
                color,
                enabled: true,
            };
            let rect = Rect::from_center_size(at(from_right), Vec2::splat(32.0));
            button.show(ui, &pal, rect).clicked()
        };
        let delete = self.lang.tr("Delete");
        if clicked(52.0, &format!("del-{id}"), ICON_DELETE, delete, pal.red) {
            return Some(RowAction::AskDelete);
        }
        let copy = self.lang.tr("Copy conversation");
        if clicked(88.0, &format!("copy-{id}"), ICON_COPY, copy, pal.text) {
            return Some(RowAction::Copy);
        }
        None
    }
}
