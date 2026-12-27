//! Antes de la llamada: con quién se practica, qué papel hace y qué se envía.
use crate::{
    app::App,
    persona::{self, Activity, Lips, Persona, Scene},
    practice::{self, Partner, PARTNERS},
    profiles,
    ui::*,
};
use eframe::egui::{self, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};

const GAP: f32 = 12.0;
/// Alto de la franja con el nombre, debajo del retrato.
const NAME_H: f32 = 46.0;

impl App {
    pub(in crate::views) fn lobby_ui(&mut self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        ui.label(RichText::new(lang.tr("Choose who to practice with")).font(semibold(20.0)));
        let profile = profiles::label(&self.profiles, &self.prefs.selected_profile, lang);
        let about = lang.tr(practice::about(&self.prefs.selected_profile));
        say(ui, format!("{profile} · {about}"), 13.0, pal.secondary);
        ui.add_space(8.0);
        // Sin leer va delante: en la ventana mínima no se puede quedar por debajo de la vista.
        let unread = !self.prefs.practice_notice_read;
        if unread {
            self.practice_notice(ui);
            ui.add_space(GAP);
        }
        self.partner_cards(ui);
        ui.add_space(GAP);
        card(ui, &pal, |ui| {
            caption(ui, &pal, lang.tr("Your name (optional)"));
            let name = egui::TextEdit::singleline(&mut self.prefs.practice_name).char_limit(40);
            let resp = field(ui, name, f32::INFINITY);
            let label = lang.tr("Your name (optional)");
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, label));
            if resp.changed() {
                self.prefs_typed(ui.ctx());
            }
            let only = "Only for the initials in your picture. It is not sent to anyone.";
            hint(ui, &pal, lang.tr(only));
        });
        if !unread {
            ui.add_space(GAP);
            self.practice_notice(ui);
        }
        ui.add_space(4.0);
    }

    fn partner_cards(&mut self, ui: &mut egui::Ui) {
        let width = (ui.available_width() - GAP) / 2.0;
        let mut chosen = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for partner in &PARTNERS {
                if self.partner_card(ui, partner, width) {
                    chosen = Some(partner);
                }
            }
        });
        if let Some(partner) = chosen {
            self.choose_partner(partner);
        }
    }

    /// El retrato, quieto, con su nombre. Devuelve si se pulsó.
    fn partner_card(&self, ui: &mut egui::Ui, partner: &Partner, width: f32) -> bool {
        let (pal, lang) = (self.pal, self.lang);
        let picture = width * 9.0 / 16.0;
        let size = Vec2::new(width, picture + NAME_H);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        let selected = self.partner().key == partner.key;
        let who = match partner.persona {
            Persona::Woman => lang.tr("A woman simulated by AI: not a real person."),
            Persona::Man => lang.tr("A man simulated by AI: not a real person."),
        };
        let fill = if selected || resp.hovered() {
            pal.hover
        } else {
            pal.elevated
        };
        ui.painter().rect_filled(rect, CARD_RADIUS, fill);
        let scene = Scene {
            persona: partner.persona,
            activity: Activity::Listening,
            lips: Lips::default(),
            time: 0.0,
            reduced: true,
        };
        let frame = Rect::from_min_size(rect.min, Vec2::new(width, picture)).shrink(6.0);
        persona::paint(ui.painter(), frame, &scene);
        persona::round_corners(ui.painter(), frame, 8.0, fill);
        let ink = if selected { pal.accent } else { pal.border };
        let edge = Stroke::new(if selected { 2.0 } else { 1.0 }, ink);
        ui.painter()
            .rect_stroke(rect, CARD_RADIUS, edge, StrokeKind::Inside);
        let line = |text: &str, font, ink, y: f32| {
            let at = Pos2::new(rect.min.x + 14.0, rect.max.y - y);
            ui.painter()
                .text(at, egui::Align2::LEFT_CENTER, text, font, ink);
        };
        let kind = match partner.persona {
            Persona::Woman => lang.tr("Woman · simulated by AI"),
            Persona::Man => lang.tr("Man · simulated by AI"),
        };
        line(partner.name, semibold(14.0), pal.text, 31.0);
        line(kind, egui::FontId::proportional(12.0), pal.secondary, 14.0);
        if selected {
            ui.painter().text(
                Pos2::new(rect.max.x - 22.0, rect.max.y - NAME_H / 2.0 + 1.0),
                egui::Align2::CENTER_CENTER,
                ICON_CHECK,
                icon_font(15.0),
                pal.accent,
            );
        }
        focus_ring(ui, &pal, &resp, rect, CARD_RADIUS);
        let name = format!("{}. {who}", partner.name);
        resp.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, &name)
        });
        let resp = resp
            .on_hover_text(who)
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        resp.clicked()
    }

    /// Qué se abre y qué se envía: entero hasta que se lee por primera vez, y después en una línea.
    fn practice_notice(&self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        if self.prefs.practice_notice_read {
            hint(ui, &pal, lang.tr("Your microphone opens, and your voice, your instructions and your attachments are sent to Google. Better with headphones."));
            return;
        }
        card(ui, &pal, |ui| {
            card_title(ui, &pal, lang.tr("Before you start"));
            let mut texts = vec![
                "Your microphone opens during the call. What you say is sent to Google, which answers with the voice of the simulated person. The app does not keep the audio.",
                "Your profile, your instructions and your attachments are sent too, so that the questions fit. With the free plan, Google can use what you send to improve its products.",
                "What you both say is kept as encrypted text in History, marked as a practice.",
                "Use headphones: with speakers, the app removes the voice of the AI, but it can miss what you say at the same time.",
            ];
            if self.prefs.session_summary {
                texts.insert(3, "When you hang up, the text is sent to Google once more to write your review. It uses one request of your quota.");
            }
            for text in texts {
                ui.label(RichText::new(lang.tr(text)).size(13.0));
                ui.add_space(4.0);
            }
        });
    }

    pub(in crate::views) fn lobby_buttons(&mut self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        let start = if self.prefs.practice_notice_read {
            lang.tr("Start practice")
        } else {
            lang.tr("Accept and start")
        };
        if button(ui, &pal, Some(ICON_VIDEO), start, true, Some(200.0)).clicked() {
            self.start_practice();
        }
        if button(ui, &pal, None, lang.tr("Back"), false, Some(110.0)).clicked() {
            self.home.practice = false;
        }
    }
}
