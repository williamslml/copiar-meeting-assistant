//! Las pantallas: pintan el estado de `App` y le piden lo que la persona pulsa.
mod attachments_card;
mod connection;
mod extra_keys;
mod frame;
mod history;
mod history_detail;
mod home;
mod icon_picker;
mod live;
mod onboarding;
#[cfg(debug_assertions)]
mod persona_preview;
mod practice;
mod profiles;
mod session_card;
mod settings;
mod shortcuts;
mod sidebar;

use crate::{app::App, appicon, settings::Preferences, ui::*};
use eframe::egui::{self, Color32, Pos2, Rect, RichText};

impl App {
    fn page_title(&self, ui: &mut egui::Ui, title: &str, subtitle: Option<&str>) {
        ui.label(RichText::new(title).font(semibold(24.0)));
        if let Some(subtitle) = subtitle {
            say(ui, subtitle, 13.0, self.pal.muted);
        }
        ui.add_space(14.0);
    }

    /// Desplegable ligado a una preferencia de texto. Un valor desconocido se ve como el de fábrica.
    /// Devuelve true si cambió.
    fn pref_select(
        &mut self,
        ui: &mut egui::Ui,
        salt: &str,
        options: &[(&'static str, &str)],
        field: fn(&mut Preferences) -> &mut String,
    ) -> bool {
        let known = |key: &str| options.iter().map(|(k, _)| *k).find(|k| *k == key);
        let mut value = known(field(&mut self.prefs))
            .or_else(|| known(field(&mut Preferences::default())))
            .unwrap_or_default();
        let changed = select(ui, &self.pal, salt, &mut value, options);
        if changed {
            *field(&mut self.prefs) = value.to_string();
            self.save_prefs();
        }
        changed
    }

    /// Fila con un interruptor ligado a una preferencia.
    fn toggle_row(
        &mut self,
        ui: &mut egui::Ui,
        title: &str,
        desc: Option<&str>,
        field: fn(&mut Preferences) -> &mut bool,
    ) {
        let pal = self.pal;
        setting_row(ui, &pal, title, desc, |ui| {
            let on = field(&mut self.prefs);
            let resp = toggle(ui, &pal, on);
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, true, *on, title));
            if resp.changed() {
                self.save_prefs();
            }
        });
    }
}

/// Imagen de un icono de la app, lista para pintarla.
fn icon_texture(ctx: &egui::Context, style: appicon::Style) -> egui::TextureHandle {
    const SIDE: u32 = 64;
    let image =
        egui::ColorImage::from_rgba_unmultiplied([SIDE as usize; 2], &appicon::rgba(style, SIDE));
    let name = format!("appicon-{}", style.key());
    ctx.load_texture(name, image, egui::TextureOptions::LINEAR)
}

fn paint_texture(ui: &egui::Ui, texture: &egui::TextureHandle, rect: Rect) {
    let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    ui.painter()
        .image(texture.id(), rect, whole, Color32::WHITE);
}
