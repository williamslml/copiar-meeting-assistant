use crate::{appicon, i18n::Lang};
use tray_icon::{
    menu::{Menu, MenuId, MenuItem},
    Icon, TrayIcon, TrayIconBuilder,
};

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
    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip(style.label(lang))
        .with_icon(icon_for(style))
        .build()
        .expect("bandeja");
    (tray, quit_id)
}
