//! La ventana: tamaño, posición, icono, nombre y tema.
use super::*;
use crate::platform;

/// Tamaño mínimo de la ventana, y durante la sesión.
pub const MIN_SIZE: Vec2 = Vec2::new(800.0, 460.0);
pub const LIVE_MIN_SIZE: Vec2 = Vec2::new(420.0, 340.0);
/// El que toma al empezar la sesión.
const LIVE_SIZE: Vec2 = Vec2::new(560.0, 420.0);

impl WindowState {
    pub(super) fn new() -> Self {
        Self {
            was_live: false,
            before_live: None,
            last_save: Instant::now(),
            applied_capture: None,
            applied_click_through: false,
            icons_dirty: true, // al abrir también se aplica el icono elegido (el grande de la barra de tareas)
        }
    }
}

impl App {
    pub fn apply_theme(&mut self, ctx: &egui::Context) {
        self.pal = theme::palette(&self.prefs.theme);
        theme::apply(ctx, &self.pal);
        crate::ui::style(ctx, &self.pal);
    }

    pub fn change_text_size(&mut self, by: f32) {
        let size = self.prefs.font_size + by;
        self.prefs.font_size =
            size.clamp(*settings::TEXT_SIZES.start(), *settings::TEXT_SIZES.end());
        self.save_prefs();
    }

    pub fn set_lang(&mut self, lang: Lang) {
        self.lang = lang;
        self.prefs.ui_language = lang.key().into();
        self.save_prefs();
        self.window.icons_dirty = true; // el nombre de la ventana cambia con el idioma
    }

    /// Aplica el icono y el nombre elegidos a la barra de tareas y a la bandeja.
    pub fn apply_icons(&mut self, ctx: &egui::Context) {
        if !platform::has_window() {
            self.window.icons_dirty = true; // la ventana aún no está lista: se reintenta en el siguiente fotograma
            ctx.request_repaint();
            return;
        }
        let (taskbar, tray) = appicon::shown(&self.prefs);
        let big = appicon::rgba(taskbar, 64);
        let small = appicon::rgba(taskbar, 32);
        platform::set_window_icon((&big, 64), (&small, 32));
        ctx.send_viewport_cmd(egui::ViewportCommand::Icon(Some(Arc::new(
            egui::IconData {
                rgba: big,
                width: 64,
                height: 64,
            },
        ))));
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(
            taskbar.label(self.lang).to_string(),
        ));
        self.system.set_tray(self.lang, tray);
    }

    /// Pone la ventana al día antes de pintar: lo que cambió desde el fotograma anterior.
    pub fn prepare_frame(&mut self, ctx: &egui::Context) {
        // Toda la ventana (también el texto) con la transparencia elegida.
        platform::set_window_opacity(settings::window_opacity(self.prefs.window_solidity));
        if self.window.applied_capture != Some(self.prefs.content_protection) {
            platform::set_capture_protection(self.prefs.content_protection);
            self.window.applied_capture = Some(self.prefs.content_protection);
        }
        if std::mem::take(&mut self.window.icons_dirty) {
            self.apply_icons(ctx);
        }
        // Con la ventana oculta, cambiar el paso de clics la volvería a mostrar: se espera.
        if self.window.applied_click_through != self.click_through && platform::is_window_visible()
        {
            self.window.applied_click_through = self.click_through;
            ctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(self.click_through));
        }
        if self.is_live() == self.window.was_live {
            self.remember_geometry(ctx);
        } else {
            self.resize_for_session(ctx);
        }
        if self.live.is_some() || self.meeting.simulated.is_some() {
            ctx.request_repaint_after(Duration::from_millis(120)); // temporizador y medidor de audio
        }
        self.release_expired_analysis();
        if self.view != View::Help {
            self.capturing_keybind = None;
        }
        if self.view != View::Settings {
            self.settings_msg.clear();
        }
        self.keyboard_shortcuts(ctx);
        if let Some(until) = self.keys.missing_until {
            if Instant::now() >= until {
                self.keys.missing_until = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }
    }

    /// Modo compacto durante la sesión; al terminar, la ventana vuelve a como estaba.
    fn resize_for_session(&mut self, ctx: &egui::Context) {
        let send = |command| ctx.send_viewport_cmd(command);
        self.window.was_live = self.is_live();
        self.window.last_save = Instant::now() + Duration::from_millis(1500);
        if self.is_live() {
            self.window.before_live = geometry(ctx);
            send(egui::ViewportCommand::MinInnerSize(LIVE_MIN_SIZE));
            send(egui::ViewportCommand::InnerSize(LIVE_SIZE));
            if let Some(area) = platform::work_area(ctx.pixels_per_point()) {
                let (x, y) = platform::session_position(area, LIVE_SIZE.x);
                send(egui::ViewportCommand::OuterPosition(Pos2::new(x, y)));
            }
        } else {
            send(egui::ViewportCommand::MinInnerSize(MIN_SIZE));
            if let Some((size, pos)) = self.window.before_live.take() {
                send(egui::ViewportCommand::InnerSize(size));
                send(egui::ViewportCommand::OuterPosition(pos));
            }
        }
    }

    /// Recuerda el tamaño y la posición de la ventana para la próxima vez.
    fn remember_geometry(&mut self, ctx: &egui::Context) {
        let closing = ctx.input(|i| i.viewport().close_requested());
        if self.is_live()
            || Instant::now() < self.window.last_save
            || !geometry_due(self.window.last_save.elapsed(), closing)
        {
            return;
        }
        self.window.last_save = Instant::now();
        if crate::dev::dev_var("COPIAR_SIZE").is_some() {
            return; // tamaño de prueba: no se guarda
        }
        let Some((size, pos)) = geometry(ctx) else {
            return;
        };
        let size = Some([size.x.round(), size.y.round()]);
        let pos = Some([pos.x.round(), pos.y.round()]);
        if self.prefs.window_size != size || self.prefs.window_pos != pos {
            self.prefs.window_size = size;
            self.prefs.window_pos = pos;
            settings::save_prefs(&self.prefs);
        }
    }

    pub fn finish_onboarding(&mut self) {
        self.config.onboarded = true;
        settings::save_config(&self.config);
    }

    /// Teclado: Intro avanza (o inicia) y Esc retrocede, siempre que no se esté escribiendo.
    fn keyboard_shortcuts(&mut self, ctx: &egui::Context) {
        if self.live.is_some()
            || self.is_live()
            || ctx.egui_wants_keyboard_input()
            || self.capturing_keybind.is_some()
        {
            return;
        }
        let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if self.onboarding() {
            if enter {
                self.finish_onboarding();
            }
        } else if self.view == View::Home && self.test == TestState::Ok {
            if self.home.practice {
                // Intro sobre un control lo pulsa, y aquí empezar abre el micrófono.
                if esc {
                    self.home.practice = false;
                }
            } else if enter {
                if self.home.step < LAST_STEP {
                    self.home.step += 1;
                } else {
                    self.start_session();
                }
            } else if esc && self.home.step > 0 {
                self.home.step -= 1;
            }
        }
    }
}

/// Tamaño y posición actuales.
fn geometry(ctx: &egui::Context) -> Option<(Vec2, Pos2)> {
    ctx.input(|i| {
        let window = i.viewport();
        Some((window.inner_rect?.size(), window.outer_rect?.min))
    })
}

/// La posición de la ventana se guarda como mucho una vez por segundo, y siempre al cerrar.
fn geometry_due(since_last_save: Duration, closing: bool) -> bool {
    closing || since_last_save >= Duration::from_secs(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_saves_the_window_without_waiting() {
        assert!(!geometry_due(Duration::from_millis(100), false));
        assert!(geometry_due(Duration::from_millis(100), true));
        assert!(geometry_due(Duration::from_secs(2), false));
    }
}
