use crate::{appicon, i18n::Lang};
use std::cell::RefCell;
use tray_icon::{
    menu::{ContextMenu, Menu, MenuId, MenuItem},
    Icon, TrayIcon, TrayIconAttributes,
};

thread_local! {
    /// La entrada "Salir", para traducirla al cambiar de idioma (vive en el hilo de la interfaz).
    static QUIT: RefCell<Option<MenuItem>> = const { RefCell::new(None) };
}

fn remember_quit(quit: MenuItem) {
    QUIT.set(Some(quit));
}

/// Traduce el menú de la bandeja; se llama desde el hilo que la creó.
pub fn set_lang(lang: Lang) {
    QUIT.with_borrow(|quit| {
        if let Some(quit) = quit {
            quit.set_text(lang.tr("Quit"));
        }
    });
}

/// Icono de la bandeja ya con el dibujo elegido.
pub fn icon_for(style: appicon::Style) -> Icon {
    Icon::from_rgba(appicon::rgba(style, 32), 32, 32).expect("icono de bandeja")
}

/// Crea el icono de la bandeja del sistema con solo la opción "Salir".
pub fn create(lang: Lang, style: appicon::Style) -> (TrayIcon, MenuId) {
    let quit = MenuItem::new(lang.tr("Quit"), true, None);
    let quit_id = quit.id().clone();
    let menu = Menu::new();
    menu.append(&quit).expect("menú de bandeja");
    remember_quit(quit);
    let tray = TrayIcon::new(attributes(lang, style, Some(Box::new(menu)))).expect("bandeja");
    (tray, quit_id)
}

fn attributes(
    lang: Lang,
    style: appicon::Style,
    menu: Option<Box<dyn ContextMenu>>,
) -> TrayIconAttributes {
    TrayIconAttributes {
        menu,
        tooltip: Some(style.label(lang).to_string()),
        icon: Some(icon_for(style)),
        // El clic izquierdo recupera la ventana: si además abriera el menú, "Salir" quedaría bajo el cursor.
        menu_on_left_click: false,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_quit_entry_follows_the_interface_language() {
        let quit = MenuItem::new(Lang::En.tr("Quit"), true, None);
        remember_quit(quit.clone());
        set_lang(Lang::Es);
        assert_eq!(quit.text(), "Salir");
        set_lang(Lang::En);
        assert_eq!(quit.text(), "Quit");
    }

    #[test]
    fn a_left_click_shows_the_window_and_never_the_quit_menu() {
        let attrs = attributes(Lang::Es, appicon::Style::Brand, None);
        assert!(!attrs.menu_on_left_click);
    }
}
