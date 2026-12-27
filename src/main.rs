#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod appicon;
mod attachments;
mod audio;
mod bench;
mod brand;
mod clock;
mod dev;
#[cfg(test)]
mod e2e;
mod evals;
mod events;
mod gemini;
mod heard;
mod history;
mod history_text;
mod i18n;
mod keys;
mod logo;
mod md;
mod models;
mod persona;
mod platform;
mod practice;
mod profiles;
mod prompts;
mod screen;
mod secure;
mod service_errors;
mod settings;
mod shortcuts;
mod status;
mod store;
mod summary;
mod system;
#[cfg(test)]
mod testing;
#[cfg(test)]
mod tests;
mod theme;
mod tray;
mod turns;
mod ui;
mod updates;
mod views;
mod vision;

use eframe::egui;
use std::sync::Arc;

fn main() -> eframe::Result {
    // Proceso hijo que solo convierte un documento (ver `attachments`): va antes de la instancia única.
    let mut args = std::env::args_os().skip(1);
    if args
        .next()
        .is_some_and(|a| a == attachments::convert::CHILD_ARG)
    {
        if let Some(path) = args.next() {
            attachments::convert::child(path.as_ref());
        }
        return Ok(());
    }
    if !platform::ensure_single_instance() {
        return Ok(()); // ya hay una copia abierta: se trae al frente y esta se cierra
    }
    // Recupera el tamaño y la posición de la última vez (si son razonables).
    let prefs = settings::load_prefs();
    // Icono y nombre de la ventana según lo elegido en Ajustes.
    let lang = i18n::Lang::from_key(&prefs.ui_language);
    let (taskbar, _) = appicon::shown(&prefs);
    let icon = egui::IconData {
        rgba: appicon::rgba(taskbar, 64),
        width: 64,
        height: 64,
    };
    let size = prefs
        .window_size
        .filter(|s| {
            s[0] >= app::MIN_SIZE.x && s[1] >= app::MIN_SIZE.y && s[0] < 4000.0 && s[1] < 3000.0
        })
        .unwrap_or([1000.0, 640.0]);
    let size = platform::fit_window(size, prefs.window_pos);
    // Solo para revisar la interfaz: COPIAR_SIZE="ancho,alto" (no se guarda).
    let size = crate::dev::dev_var("COPIAR_SIZE")
        .and_then(|v| {
            let (w, h) = v.split_once(',')?;
            Some([w.trim().parse().ok()?, h.trim().parse().ok()?])
        })
        .unwrap_or(size);
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(taskbar.label(lang))
        .with_inner_size(size);
    if let Some(p) = prefs.window_pos.filter(|p| platform::on_screen(p[0], p[1])) {
        viewport = viewport.with_position(p);
    }
    let options = eframe::NativeOptions {
        viewport: viewport
            .with_min_inner_size(app::MIN_SIZE)
            .with_decorations(false)
            .with_transparent(true)
            .with_maximize_button(false)
            .with_always_on_top()
            .with_icon(Arc::new(icon)),
        ..Default::default()
    };
    platform::report_failure(
        || {
            eframe::run_native(
                brand::NAME,
                options,
                Box::new(|cc| {
                    let app = app::App::new(&cc.egui_ctx, system::System::start)?;
                    Ok(Box::new(app))
                }),
            )
        },
        || {
            platform::show_error(
                brand::NAME,
                lang.tr("The app could not start. Update your graphics driver and try again."),
            )
        },
    )
}
