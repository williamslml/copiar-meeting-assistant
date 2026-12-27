//! Iconos de la fuente "Segoe Fluent Icons" / "Segoe MDL2 Assets" (incluidas en Windows 10/11).
use eframe::egui::{FontFamily, FontId};

pub const ICON_HOME: &str = "\u{E80F}";
pub const ICON_CONNECT: &str = "\u{E774}";
pub const ICON_WARN: &str = "\u{E7BA}";
pub const ICON_AI: &str = "\u{E82F}";
pub const ICON_HISTORY: &str = "\u{E81C}";
pub const ICON_SETTINGS: &str = "\u{E713}";
pub const ICON_KEYBOARD: &str = "\u{E765}";
pub const ICON_MINIMIZE: &str = "\u{E921}";
pub const ICON_CLOSE: &str = "\u{E8BB}";
pub const ICON_BACK: &str = "\u{E72B}";
pub const ICON_LEFT: &str = "\u{E76B}";
pub const ICON_RIGHT: &str = "\u{E76C}";
pub const ICON_SEND: &str = "\u{E724}";
pub const ICON_CAMERA: &str = "\u{E722}";
pub const ICON_MIC: &str = "\u{E720}";
pub const ICON_MIC_OFF: &str = "\u{EC54}";
pub const ICON_PLAY: &str = "\u{E768}";
pub const ICON_DELETE: &str = "\u{E74D}";
pub const ICON_UP: &str = "\u{E74A}";
pub const ICON_PROFILE: &str = "\u{E77B}";
pub const ICON_EDIT: &str = "\u{E70F}";
pub const ICON_VIEW: &str = "\u{E7B3}";
pub const ICON_HIDE: &str = "\u{ED1A}";
pub const ICON_CHEVRON: &str = "\u{E70D}";
pub const ICON_ATTACH: &str = "\u{E723}";
pub const ICON_DOC: &str = "\u{E8A5}";
pub const ICON_CHECK: &str = "\u{E73E}";
pub const ICON_COPY: &str = "\u{E8C8}";
pub const ICON_SAVE: &str = "\u{E74E}";
pub const ICON_VIDEO: &str = "\u{E714}";
pub const ICON_HANG_UP: &str = "\u{E778}";
pub const ICON_CAPTIONS: &str = "\u{E7F0}";
pub const ICON_HEADPHONES: &str = "\u{E7F6}";
pub const ICON_PAUSE: &str = "\u{E769}";

pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}
