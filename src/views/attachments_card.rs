//! Paso 2: las instrucciones propias y los archivos que las acompañan.
use crate::{app::App, attachments, ui::*};
use eframe::egui::{self, Align2, FontId, Pos2, RichText, Sense, Stroke, StrokeKind, Vec2};

impl App {
    pub(super) fn instructions_card(&mut self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        card(ui, &pal, |ui| {
            card_title(ui, &pal, lang.tr("Custom instructions"));
            // Alto fijo (calculado para igualar el paso 1); si el texto no cabe, se desplaza dentro.
            let height = self.home.instructions_height;
            let size = Vec2::new(ui.available_width(), height);
            let edit = egui::ScrollArea::vertical()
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
            if edit.changed() {
                self.prefs_typed(ui.ctx());
            }
            let about = lang.tr("Sent as context at session start. Keep it short.");
            hint(ui, &pal, about);
        });
    }

    pub(super) fn attachments_card(&mut self, ui: &mut egui::Ui) {
        let (pal, lang) = (self.pal, self.lang);
        // Archivos soltados sobre la ventana
        let dropped = ui.input(|i| {
            let files = i.raw.dropped_files.iter();
            files.map(|f| f.path().to_path_buf()).collect::<Vec<_>>()
        });
        self.add_attachment_paths(dropped);
        card(ui, &pal, |ui| {
            card_title(ui, &pal, lang.tr("Attachments and notes"));
            if self.drop_zone(ui) {
                self.files.pick = true;
            }
            if self.files.reading > 0 {
                ui.add_space(6.0);
                hint(ui, &pal, lang.tr("Reading the files..."));
            }
            if !self.files.message.is_empty() {
                ui.add_space(6.0);
                say(ui, &self.files.message, 12.0, pal.red);
            }
            if self.attachments.is_empty() {
                return;
            }
            ui.add_space(8.0);
            let mut remove = None;
            for (i, file) in self.attachments.iter().enumerate() {
                if i > 0 {
                    divider(ui, &pal);
                }
                if self.attachment_row(ui, file) {
                    remove = Some(i);
                }
            }
            if let Some(i) = remove {
                self.attachments.remove(i);
                attachments::save(&self.attachments);
            }
            if !self.attachments.is_empty() {
                self.attachments_total(ui);
            }
        });
    }

    /// Sitio donde soltar archivos o pulsar para elegirlos. Devuelve si se pulsó.
    fn drop_zone(&self, ui: &mut egui::Ui) -> bool {
        let pal = self.pal;
        let size = Vec2::new(ui.available_width(), 92.0);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        focus_ring(ui, &pal, &resp, rect, 12.0);
        let active = resp.hovered() || ui.input(|i| !i.raw.hovered_files.is_empty());
        let (fill, edge, ink) = if active {
            (pal.hover, pal.accent, pal.text)
        } else {
            (pal.bg.gamma_multiply(0.5), pal.border, pal.secondary)
        };
        let painter = ui.painter();
        painter.rect_filled(rect, 12.0, fill);
        painter.rect_stroke(rect, 12.0, Stroke::new(1.5, edge), StrokeKind::Inside);
        let write = |dy: f32, text: &str, font: FontId, ink| {
            let at = Pos2::new(rect.center().x, rect.center().y + dy);
            painter.text(at, Align2::CENTER_CENTER, text, font, ink);
        };
        write(-20.0, ICON_ATTACH, icon_font(22.0), ink);
        let title = self.lang.tr("Drop files here or click to add");
        write(6.0, title, semibold(13.5), pal.text);
        let kinds = "PDF · MD · DOCX · TXT";
        write(26.0, kinds, FontId::proportional(12.0), pal.muted);
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    }

    /// Un archivo y su botón de quitar. Devuelve si se pulsó.
    fn attachment_row(&self, ui: &mut egui::Ui, file: &attachments::Attachment) -> bool {
        let (pal, lang) = (self.pal, self.lang);
        let mut remove = false;
        // El botón se coloca primero: un nombre largo se recorta y nunca lo empuja fuera.
        ui.horizontal(|ui| {
            ui.set_min_height(40.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                remove = icon_button(ui, &pal, ICON_DELETE, 32.0)
                    .on_hover_text(lang.tr("Remove"))
                    .clicked();
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(ICON_DOC)
                            .font(icon_font(18.0))
                            .color(pal.secondary),
                    );
                    let chars = lang.count(
                        file.total(),
                        ("carácter", "caracteres"),
                        ("character", "characters"),
                    );
                    let about = format!("{chars} · {} KB", file.bytes / 1024);
                    name_and_about(ui, &pal, &file.name, 13.5, &about);
                });
            });
        });
        remove
    }

    /// Cuánto de los archivos se va a enviar.
    fn attachments_total(&self, ui: &mut egui::Ui) {
        let total = attachments::total_chars(&self.attachments);
        let (text, ink) = if total > attachments::BUDGET_CHARS {
            let text = self
                .lang
                .tr("{total} characters: only the first {max} are sent");
            (text, self.pal.amber)
        } else {
            let text = self.lang.tr("{total} of {max} characters will be sent");
            (text, self.pal.muted)
        };
        let text = text
            .replace("{total}", &total.to_string())
            .replace("{max}", &attachments::BUDGET_CHARS.to_string());
        ui.add_space(6.0);
        say(ui, text, 12.0, ink);
    }
}
