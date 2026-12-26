//! Una sesión del historial: lo que se habló y lo que se analizó de la pantalla.
use crate::{
    app::{App, HistoryTab},
    clock,
    history::{self, ScreenAnalysis, Session, Turn},
    history_text, md,
    ui::*,
};
use eframe::egui::{self, RichText, Vec2};

/// Lo que se pulsó en la tarjeta de una reunión.
enum ItemAction {
    Copy,
    AskDelete,
    Answer(Confirm),
}

impl App {
    pub(super) fn history_detail_ui(&mut self, ui: &mut egui::Ui, i: usize) {
        let session = &self.history.list[i];
        let mut tab = self.history.tab;
        if self.detail_header(ui, session, &mut tab) {
            self.history.selected = None;
            self.history.confirm_item = None;
            return;
        }
        ui.add_space(10.0);
        // La acción se aplica al terminar de pintar las tarjetas.
        let mut done = None;
        let salt = format!("history_detail_scroll_{}", session.session_id);
        scroll_flush(ui, self.win_right, &salt, |ui| {
            let mut show = |ui: &mut egui::Ui, k: usize, card: &dyn Fn(&mut egui::Ui) -> _| {
                if let Some(action) = card(ui) {
                    done = Some((k, action));
                }
                ui.add_space(8.0);
            };
            match tab {
                HistoryTab::Talk => {
                    self.nothing_here(ui, session.conversation_history.is_empty(), tab);
                    for (k, turn) in session.conversation_history.iter().enumerate() {
                        show(ui, k, &|ui| self.turn_card(ui, k, turn));
                    }
                }
                HistoryTab::Screen => {
                    self.nothing_here(ui, session.screen_analysis_history.is_empty(), tab);
                    for (k, analysis) in session.screen_analysis_history.iter().enumerate() {
                        show(ui, k, &|ui| self.screen_card(ui, k, analysis));
                    }
                }
            }
        });
        if tab != self.history.tab {
            self.history.confirm_item = None;
            self.history.tab = tab;
        }
        if let Some((k, action)) = done {
            self.apply_item_action(ui.ctx(), i, k, action);
        }
    }

    fn nothing_here(&self, ui: &mut egui::Ui, empty: bool, tab: HistoryTab) {
        let text = match tab {
            HistoryTab::Talk => self.lang.tr("No conversation data."),
            HistoryTab::Screen => self.lang.tr("No screen analysis data."),
        };
        if empty {
            ui.label(RichText::new(text).color(self.pal.muted));
        }
    }

    /// Volver, título y pestañas. Devuelve si se pulsó volver.
    fn detail_header(&self, ui: &mut egui::Ui, s: &Session, tab: &mut HistoryTab) -> bool {
        let (pal, lang) = (self.pal, self.lang);
        let mut back = false;
        ui.horizontal(|ui| {
            back = icon_button(ui, &pal, ICON_BACK, 36.0)
                .on_hover_text(lang.tr("Back"))
                .clicked();
            // Las pestañas van en la misma fila, pegadas al borde derecho de las tarjetas.
            let talk = (lang.tr("Conversation"), s.conversation_history.len());
            let screen = (lang.tr("Screen"), s.screen_analysis_history.len());
            let tabs = [(HistoryTab::Talk, talk), (HistoryTab::Screen, screen)]
                .map(|(tab, (name, count))| (tab, format!("{name} ({count})")));
            let tab_w = tabs
                .iter()
                .map(|(_, label)| segment_width(ui, label))
                .fold(0.0_f32, f32::max);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                // El nombre del perfil no puede meterse debajo de las pestañas.
                ui.set_max_width((ui.available_width() - 2.0 * tab_w - 24.0).max(80.0));
                ui.label(RichText::new(lang.tr("Session details")).font(semibold(20.0)));
                let about = format!(
                    "{} · {}",
                    history_text::profile(s, &self.profiles, lang),
                    history_text::date(s.created_at, lang)
                );
                let about = RichText::new(about).size(12.5).color(pal.muted);
                ui.add(egui::Label::new(about).truncate());
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                segment_group(&pal).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        // La fila va de derecha a izquierda: se invierte para que se lean en orden.
                        for (value, label) in tabs.iter().rev() {
                            let size = Vec2::new(tab_w, 28.0);
                            if segment(ui, &pal, label, tab == value, size).clicked() {
                                *tab = *value;
                            }
                        }
                    });
                });
            });
        });
        back
    }

    fn turn_card(&self, ui: &mut egui::Ui, k: usize, turn: &Turn) -> Option<ItemAction> {
        let (pal, lang) = (self.pal, self.lang);
        let title = |ui: &mut egui::Ui, text: &str| {
            let text = RichText::new(text).font(semibold(12.0));
            ui.label(text.color(pal.secondary));
        };
        card(ui, &pal, |ui| {
            let action = ui.horizontal(|ui| {
                title(ui, lang.tr("Meeting"));
                hint(ui, &pal, &history_text::time(turn.timestamp));
                self.item_actions(ui, (HistoryTab::Talk, k))
            });
            ui.label(RichText::new(&turn.transcription).color(pal.secondary));
            ui.add_space(6.0);
            title(ui, lang.tr("Answer"));
            md::show(ui, &turn.ai_response, 14.0, &pal);
            action.inner
        })
    }

    fn screen_card(&self, ui: &mut egui::Ui, k: usize, a: &ScreenAnalysis) -> Option<ItemAction> {
        let pal = self.pal;
        card(ui, &pal, |ui| {
            let action = ui.horizontal(|ui| {
                hint(ui, &pal, &history_text::time(a.timestamp));
                self.item_actions(ui, (HistoryTab::Screen, k))
            });
            md::show(ui, &a.response, 14.0, &pal);
            action.inner
        })
    }

    /// Botones de copiar y borrar de una reunión, alineados a la derecha de su tarjeta.
    fn item_actions(&self, ui: &mut egui::Ui, item: (HistoryTab, usize)) -> Option<ItemAction> {
        let (pal, lang) = (self.pal, self.lang);
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        ui.with_layout(layout, |ui| {
            if self.history.confirm_item == Some(item) {
                return confirm_delete(ui, &pal, lang, 12.5).map(ItemAction::Answer);
            }
            let delete = icon_button(ui, &pal, ICON_DELETE, 28.0).on_hover_text(lang.tr("Delete"));
            let copy = icon_button(ui, &pal, ICON_COPY, 28.0).on_hover_text(lang.tr("Copy"));
            if delete.clicked() {
                Some(ItemAction::AskDelete)
            } else {
                copy.clicked().then_some(ItemAction::Copy)
            }
        })
        .inner
    }

    fn apply_item_action(&mut self, ctx: &egui::Context, i: usize, k: usize, action: ItemAction) {
        let tab = self.history.tab;
        let session = &mut self.history.list[i];
        match action {
            ItemAction::AskDelete => self.history.confirm_item = Some((tab, k)),
            ItemAction::Copy => {
                ctx.copy_text(match tab {
                    HistoryTab::Talk => {
                        let turn = &session.conversation_history[k];
                        let (heard, answer) = (turn.transcription.trim(), turn.ai_response.trim());
                        format!("{heard}\n\n{answer}")
                    }
                    HistoryTab::Screen => {
                        let analysis = &session.screen_analysis_history[k];
                        analysis.response.trim().to_string()
                    }
                });
                self.show_toast(self.lang.tr("Copied"));
            }
            ItemAction::Answer(answer) => {
                if answer == Confirm::Delete {
                    delete_item(session, tab, k);
                }
                self.history.confirm_item = None;
            }
        }
    }
}

fn delete_item(session: &mut Session, tab: HistoryTab, k: usize) {
    match tab {
        HistoryTab::Talk => {
            session.conversation_history.remove(k);
        }
        HistoryTab::Screen => {
            session.screen_analysis_history.remove(k);
        }
    }
    session.last_updated = clock::now_ms();
    // Las sesiones de ejemplo (variable de pruebas) no se escriben en disco.
    if crate::dev::dev_var("COPIAR_DEMO").is_none() {
        history::save_session(session);
    }
}
