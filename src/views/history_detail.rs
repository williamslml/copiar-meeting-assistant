//! Una sesión del historial: su resumen, lo que se habló y lo que se analizó de la pantalla.
use crate::{
    app::{App, HistoryTab, Summarizing},
    history::{ScreenAnalysis, Session, Summary, Turn},
    history_text, md, summary,
    theme::Palette,
    ui::*,
};
use eframe::egui::{self, RichText};

/// Lo que se pulsó en una tarjeta.
enum ItemAction {
    Summarize,
    CopyDraft,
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
                HistoryTab::Summary => {
                    show(ui, 0, &|ui| self.summary_ui(ui, session));
                }
                HistoryTab::Talk => {
                    if session.conversation_history.is_empty() {
                        say(
                            ui,
                            self.lang.tr("No conversation data."),
                            14.0,
                            self.pal.muted,
                        );
                    }
                    for (k, turn) in session.conversation_history.iter().enumerate() {
                        show(ui, k, &|ui| self.turn_card(ui, session, k, turn));
                    }
                }
                HistoryTab::Screen => {
                    if session.screen_analysis_history.is_empty() {
                        say(
                            ui,
                            self.lang.tr("No screen analysis data."),
                            14.0,
                            self.pal.muted,
                        );
                    }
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

    /// Volver, título y, debajo, las pestañas. Devuelve si se pulsó volver.
    fn detail_header(&self, ui: &mut egui::Ui, s: &Session, tab: &mut HistoryTab) -> bool {
        let (pal, lang) = (self.pal, self.lang);
        let mut back = false;
        ui.horizontal(|ui| {
            back = icon_button(ui, &pal, ICON_BACK, 36.0)
                .on_hover_text(lang.tr("Back"))
                .clicked();
            let title = s.title().unwrap_or(lang.tr("Session details"));
            let about = history_text::about(s, &self.profiles, lang);
            name_and_about(ui, &pal, title, 20.0, &about);
        });
        ui.add_space(4.0);
        let talk = (lang.tr("Conversation"), s.conversation_history.len());
        let screen = (lang.tr("Screen"), s.screen_analysis_history.len());
        let [talk, screen] = [talk, screen].map(|(name, count)| format!("{name} ({count})"));
        let mut tabs = vec![
            (HistoryTab::Summary, lang.tr("Summary")),
            (HistoryTab::Talk, talk.as_str()),
        ];
        if s.practice.is_none() {
            tabs.push((HistoryTab::Screen, screen.as_str())); // en una práctica no se mira la pantalla
        }
        segmented(ui, &pal, tab, &tabs);
        back
    }

    /// El resumen o, si no lo hay, por qué y cómo pedirlo.
    fn summary_ui(&self, ui: &mut egui::Ui, s: &Session) -> Option<ItemAction> {
        let (pal, lang) = (self.pal, self.lang);
        if let Some(summary) = &s.summary {
            return self.summary_cards(ui, summary, s.practice.is_some());
        }
        let (title, hints, button_text) = match self.summaries.get(&s.session_id) {
            Some(Summarizing::Asking(_)) => {
                card(ui, &pal, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(16.0).color(pal.secondary));
                        ui.label(lang.tr("Summarizing..."));
                    });
                    let leave = "You can leave this screen: it is saved when it is ready.";
                    hint(ui, &pal, lang.tr(leave));
                });
                return None;
            }
            Some(Summarizing::Failed(why)) => (
                lang.tr("Could not summarize the session"),
                vec![lang.tr(why)],
                lang.tr("Try again"),
            ),
            None if !summary::has_content(s) => {
                let nothing = if s.practice.is_some() {
                    lang.tr(
                        "You did not say anything in this practice: there is nothing to review.",
                    )
                } else {
                    lang.tr("Nothing was heard in this session: there is nothing to summarize.")
                };
                say(ui, nothing, 14.0, pal.muted);
                return None;
            }
            None => {
                let cost = "What was said and what you asked is sent to Google. It uses one request of your quota.";
                let off = "Automatic summaries are off. You can turn them on in Settings.";
                let mut hints = vec![lang.tr(cost)];
                if !self.prefs.session_summary {
                    hints.push(lang.tr(off));
                }
                (
                    lang.tr("This session has no summary."),
                    hints,
                    lang.tr("Create summary"),
                )
            }
        };
        card(ui, &pal, |ui| {
            ui.label(title);
            for text in hints {
                hint(ui, &pal, text);
            }
            ui.add_space(6.0);
            let pressed = button(ui, &pal, None, button_text, true, None).clicked();
            pressed.then_some(ItemAction::Summarize)
        })
    }

    fn summary_cards(&self, ui: &mut egui::Ui, s: &Summary, practice: bool) -> Option<ItemAction> {
        let (pal, lang) = (self.pal, self.lang);
        let action = card(ui, &pal, |ui| {
            let action = ui.horizontal(|ui| {
                part_title(ui, &pal, lang.tr("Summary"));
                self.item_actions(ui, (HistoryTab::Summary, 0))
            });
            md::show(ui, &s.text, 14.0, &pal);
            if s.partial {
                hint(ui, &pal, lang.tr(history_text::PARTIAL));
            }
            action.inner
        });
        for (title, none, items) in history_text::lists(s, practice) {
            ui.add_space(8.0);
            card(ui, &pal, |ui| {
                part_title(ui, &pal, lang.tr(title));
                if items.is_empty() {
                    say(ui, lang.tr(none), 14.0, pal.muted);
                }
                for item in items {
                    md::show(ui, &format!("- {item}"), 14.0, &pal);
                }
            });
        }
        if s.follow_up.is_empty() {
            return action;
        }
        ui.add_space(8.0);
        let copy = card(ui, &pal, |ui| {
            part_title(ui, &pal, lang.tr(history_text::FOLLOW_UP));
            md::show(ui, &s.follow_up, 14.0, &pal);
            ui.add_space(6.0);
            let text = lang.tr("Copy draft");
            button(ui, &pal, Some(ICON_COPY), text, false, None).clicked()
        });
        action.or(copy.then_some(ItemAction::CopyDraft))
    }

    fn turn_card(
        &self,
        ui: &mut egui::Ui,
        session: &Session,
        k: usize,
        turn: &Turn,
    ) -> Option<ItemAction> {
        let (pal, lang) = (self.pal, self.lang);
        card(ui, &pal, |ui| {
            let own = turn.is_own();
            let action = ui.horizontal(|ui| {
                let who = if own {
                    lang.tr("You").to_string()
                } else {
                    history_text::other_side(session, lang)
                };
                part_title(ui, &pal, &who);
                hint(ui, &pal, &history_text::time(turn.timestamp));
                self.item_actions(ui, (HistoryTab::Talk, k))
            });
            if own {
                ui.label(&turn.user_said);
                return action.inner;
            }
            ui.label(RichText::new(&turn.transcription).color(pal.secondary));
            if !turn.ai_response.is_empty() {
                ui.add_space(6.0);
                part_title(ui, &pal, lang.tr("Answer"));
                md::show(ui, &turn.ai_response, 14.0, &pal);
            }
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
            let mut named = |icon, name| {
                let name = lang.tr(name);
                let resp = icon_button(ui, &pal, icon, 28.0);
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
                resp.on_hover_text(name)
            };
            let [delete, copy] = [(ICON_DELETE, "Delete"), (ICON_COPY, "Copy")]
                .map(|(icon, name)| named(icon, name));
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
        let session = &self.history.list[i];
        match action {
            ItemAction::Summarize => self.summarize(i),
            ItemAction::CopyDraft => {
                let summary = session.summary.as_ref();
                ctx.copy_text(summary.map_or_else(String::new, |s| s.follow_up.clone()));
                self.show_toast(self.lang.tr("Copied"));
            }
            ItemAction::AskDelete => self.history.confirm_item = Some((tab, k)),
            ItemAction::Copy => {
                ctx.copy_text(match tab {
                    HistoryTab::Summary => {
                        let summary = session.summary.as_ref();
                        let text = summary.map(|s| {
                            let practice = session.practice.is_some();
                            history_text::summary_markdown(s, practice, self.lang)
                        });
                        text.unwrap_or_default().trim().to_string()
                    }
                    HistoryTab::Talk => {
                        let turn = &session.conversation_history[k];
                        let (heard, answer) = (turn.transcription.trim(), turn.ai_response.trim());
                        if turn.is_own() {
                            turn.user_said.clone()
                        } else {
                            format!("{heard}\n\n{answer}").trim().to_string()
                        }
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
                    self.delete_from_session(i, tab, k);
                }
                self.history.confirm_item = None;
            }
        }
    }
}

/// Nombre de una parte de una tarjeta.
fn part_title(ui: &mut egui::Ui, pal: &Palette, text: &str) {
    ui.label(
        RichText::new(text)
            .font(semibold(12.0))
            .color(pal.secondary),
    );
}
