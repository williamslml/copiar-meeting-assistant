//! Lo que la app toma de fuera: bandeja, atajos globales, audio, pantalla y el servicio de Google.
use crate::{
    appicon,
    audio::{self, Capture},
    events::{Cmd, Emitter, Ev},
    gemini::Endpoint,
    i18n::Lang,
    keys, platform, screen,
    shortcuts::{self, Action},
    tray,
};
use eframe::egui;
use global_hotkey::{hotkey::HotKey, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;
use tray_icon::{
    menu::{MenuEvent, MenuId},
    MouseButton, MouseButtonState, TrayIcon, TrayIconEvent,
};

type Shortcuts = Arc<Mutex<HashMap<u32, Action>>>;

fn lock(shortcuts: &Shortcuts) -> MutexGuard<'_, HashMap<u32, Action>> {
    shortcuts.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct System {
    /// Sin bandeja ni atajos, la app funciona igual (así se prueba).
    tray: Option<TrayIcon>,
    hotkeys: Option<GlobalHotKeyManager>,
    registered: Vec<HotKey>,
    shortcuts: Shortcuts,
    pub google: Endpoint,
    pub listen: fn(UnboundedSender<Cmd>, u32) -> Capture,
    pub grab: screen::Grab,
}

impl System {
    /// El de verdad: crea el icono de la bandeja y escucha los atajos en sus propios hilos. Si Windows no
    /// deja crear uno de los dos, la app se abre sin él.
    pub fn start(ctx: &egui::Context, em: &Emitter, lang: Lang, style: appicon::Style) -> Self {
        let tray = tray::create(lang, style).map(|(tray, quit_id)| {
            spawn_tray_listener(quit_id, ctx.clone(), em.clone());
            tray
        });
        let shortcuts = Shortcuts::default();
        spawn_hotkey_listener(shortcuts.clone(), em.clone());
        Self {
            tray,
            hotkeys: GlobalHotKeyManager::new().ok(),
            registered: Vec::new(),
            shortcuts,
            google: Endpoint::google(),
            listen: audio::start,
            grab: screen::grab,
        }
    }

    /// Sin bandeja, atajos, audio ni pantalla, y con un servidor propio en lugar de Google.
    #[cfg(test)]
    pub fn fake(google: Endpoint) -> Self {
        Self {
            tray: None,
            hotkeys: None,
            registered: Vec::new(),
            shortcuts: Shortcuts::default(),
            google,
            listen: |_, _| Capture::silent(),
            grab: || Ok(image::DynamicImage::new_rgb8(64, 36)),
        }
    }

    /// Cambia el icono y el nombre de la bandeja.
    pub fn set_tray(&self, lang: Lang, style: appicon::Style) {
        tray::set_lang(lang);
        if let Some(tray) = &self.tray {
            let _ = tray.set_icon(tray::icon_for(style));
            let _ = tray.set_tooltip(Some(style.label(lang)));
        }
    }

    /// Sustituye los atajos globales por estos. Devuelve los que no se pudieron
    /// registrar, casi siempre porque ya los usa otro programa.
    pub fn set_shortcuts(&mut self, keybinds: &shortcuts::Keybinds) -> Vec<String> {
        let Some(hotkeys) = &self.hotkeys else {
            return keybinds.values().cloned().collect();
        };
        for hk in self.registered.drain(..) {
            let _ = hotkeys.unregister(hk);
        }
        let mut map = lock(&self.shortcuts);
        map.clear();
        let mut busy = Vec::new();
        for (name, combo) in keybinds {
            let (Some(action), Some(hk)) = (Action::from_key(name), keys::parse(combo)) else {
                continue;
            };
            if hotkeys.register(hk).is_ok() {
                map.insert(hk.id(), action);
                self.registered.push(hk);
            } else {
                busy.push(combo.clone());
            }
        }
        busy
    }
}

/// Atiende la bandeja en su propio hilo: así funciona aunque la ventana esté oculta.
/// Clic izquierdo = mostrar la ventana; menú "Salir" = cerrar la app.
fn spawn_tray_listener(quit_id: MenuId, ctx: egui::Context, em: Emitter) {
    let quitter = em.clone();
    std::thread::spawn(move || {
        let rx = TrayIconEvent::receiver();
        while let Ok(ev) = rx.recv() {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                platform::show_window();
                em.emit(Ev::ClickThroughOff);
                ctx.request_repaint();
            }
        }
    });
    std::thread::spawn(move || {
        let rx = MenuEvent::receiver();
        while let Ok(ev) = rx.recv() {
            if ev.id == quit_id {
                // La app guarda lo que quedó a medias y sale; si no responde, se sale igual.
                quitter.emit(Ev::Quit);
                std::thread::sleep(Duration::from_secs(1));
                std::process::exit(0);
            }
        }
    });
}

fn spawn_hotkey_listener(map: Shortcuts, em: Emitter) {
    std::thread::spawn(move || {
        let rx = GlobalHotKeyEvent::receiver();
        while let Ok(ev) = rx.recv() {
            if ev.state != HotKeyState::Pressed {
                continue;
            }
            let action = lock(&map).get(&ev.id).copied();
            match action {
                Some(Action::ToggleVisibility) => platform::toggle_window(),
                Some(a) => em.emit(Ev::Shortcut(a)),
                None => {}
            }
        }
    });
}
