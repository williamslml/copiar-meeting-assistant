//! Iconos alternativos para la barra de tareas y la zona de notificaciones.
//!
//! Se leen en el momento desde los programas reales de Windows (Explorador, Configuración,
//! Bloc de notas…), así que son exactamente los del sistema y no se distribuye ningún archivo.
use crate::{brand, i18n::Lang, settings::Preferences};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Style {
    Brand,
    Explorer,
    Settings,
    Notepad,
    TaskManager,
    Security,
    ControlPanel,
}

const ALL: [Style; 7] = [
    Style::Brand,
    Style::Explorer,
    Style::Settings,
    Style::Notepad,
    Style::TaskManager,
    Style::Security,
    Style::ControlPanel,
];

/// Dónde se aplica el icono elegido.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Both,
    Taskbar,
    Tray,
}

impl Target {
    pub fn from_key(k: &str) -> Self {
        match k {
            "taskbar" => Target::Taskbar,
            "tray" => Target::Tray,
            _ => Target::Both,
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Target::Both => "both",
            Target::Taskbar => "taskbar",
            Target::Tray => "tray",
        }
    }
}

impl Style {
    pub fn from_key(k: &str) -> Self {
        ALL.into_iter()
            .find(|s| s.key() == k)
            .unwrap_or(Style::Brand)
    }

    pub fn key(self) -> &'static str {
        match self {
            Style::Brand => "brand",
            Style::Explorer => "explorer",
            Style::Settings => "settings",
            Style::Notepad => "notepad",
            Style::TaskManager => "taskmanager",
            Style::Security => "security",
            Style::ControlPanel => "controlpanel",
        }
    }

    /// Nombre del programa: se muestra en el selector, en la barra de tareas y en la bandeja.
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Style::Brand => brand::NAME,
            Style::Explorer => lang.tr("File Explorer"),
            Style::Settings => lang.tr("Windows Settings"),
            Style::Notepad => lang.tr("Notepad"),
            Style::TaskManager => lang.tr("Task Manager"),
            Style::Security => lang.tr("Windows Security"),
            Style::ControlPanel => lang.tr("Control Panel"),
        }
    }

    /// Archivo de Windows del que se toma el icono.
    fn source(self) -> Option<&'static str> {
        match self {
            Style::Brand => None,
            Style::Explorer => Some("explorer.exe"),
            Style::Settings => Some("ImmersiveControlPanel\\SystemSettings.exe"),
            Style::Notepad => Some("System32\\notepad.exe"),
            Style::TaskManager => Some("System32\\Taskmgr.exe"),
            Style::Security => Some("System32\\SecurityHealthSystray.exe"),
            Style::ControlPanel => Some("System32\\control.exe"),
        }
    }

    /// Todos los nombres posibles de la ventana (para encontrarla si ya hay otra copia abierta).
    pub fn all_titles() -> Vec<&'static str> {
        let mut v = vec![brand::NAME];
        for lang in [Lang::En, Lang::Es] {
            for s in ALL {
                let t = s.label(lang);
                if !v.contains(&t) {
                    v.push(t);
                }
            }
        }
        v
    }
}

/// Los iconos que se pueden ofrecer en este equipo (la marca y los programas de Windows que existen).
pub fn available() -> &'static [Style] {
    static LIST: OnceLock<Vec<Style>> = OnceLock::new();
    LIST.get_or_init(|| {
        ALL.into_iter()
            .filter(|s| *s == Style::Brand || system_icon(*s, 32).is_some())
            .collect()
    })
}

/// Icono y nombre que corresponden a cada lugar según lo elegido en Ajustes.
fn effective(style: Style, target: Target) -> (Style, Style) {
    let taskbar = if target == Target::Tray {
        Style::Brand
    } else {
        style
    };
    let tray = if target == Target::Taskbar {
        Style::Brand
    } else {
        style
    };
    (taskbar, tray)
}

/// Lo mismo, según las preferencias guardadas: (barra de tareas, bandeja).
pub fn shown(prefs: &Preferences) -> (Style, Style) {
    effective(
        Style::from_key(&prefs.app_icon),
        Target::from_key(&prefs.icon_target),
    )
}

/// Imagen RGBA cuadrada del icono (si no se puede leer el del sistema, la de la marca).
pub fn rgba(style: Style, size: u32) -> Vec<u8> {
    system_icon(style, size).unwrap_or_else(|| brand_icon(size))
}

fn brand_icon(size: u32) -> Vec<u8> {
    // Va dentro del programa: un archivo dañado lo detectan las pruebas, no quien usa la app.
    let img = image::load_from_memory(include_bytes!("../assets/icon-256.png"))
        .expect("icono válido")
        .into_rgba8();
    resized(&img, size)
}

fn resized(img: &image::RgbaImage, size: u32) -> Vec<u8> {
    image::imageops::resize(img, size, size, image::imageops::FilterType::Lanczos3).into_raw()
}

/// Entre RGBA (la app) y BGRA (Windows) solo cambian de sitio el rojo y el azul.
pub fn swap_red_and_blue(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
}

/// Lee (y guarda en memoria) el icono real de un programa de Windows.
fn system_icon(style: Style, size: u32) -> Option<Vec<u8>> {
    type Cache = Mutex<HashMap<(Style, u32), Option<Vec<u8>>>>;
    static CACHE: OnceLock<Cache> = OnceLock::new();
    if style == Style::Brand {
        return Some(brand_icon(size));
    }
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(hit) = cache.lock().ok()?.get(&(style, size)) {
        return hit.clone();
    }
    let loaded = style.source().and_then(|rel| {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        extract(&format!("{root}\\{rel}"), size)
    });
    cache.lock().ok()?.insert((style, size), loaded.clone());
    loaded
}

/// Un icono de Windows, que hay que liberar.
#[cfg(windows)]
struct Icon(windows::Win32::UI::WindowsAndMessaging::HICON);

#[cfg(windows)]
impl Drop for Icon {
    fn drop(&mut self) {
        // SAFETY: lo creó `load_icon` y solo se libera aquí.
        let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::DestroyIcon(self.0) };
    }
}

/// Un dibujo de Windows, que hay que liberar.
#[cfg(windows)]
struct Bitmap(windows::Win32::Graphics::Gdi::HBITMAP);

#[cfg(windows)]
impl Drop for Bitmap {
    fn drop(&mut self) {
        use windows::Win32::Graphics::Gdi::{DeleteObject, HGDIOBJ};
        // SAFETY: es una copia que `GetIconInfo` entregó a `pixels_of`, y solo se libera aquí.
        let _ = unsafe { DeleteObject(HGDIOBJ(self.0 .0)) };
    }
}

/// El icono de un programa, como lo dibuja Windows a ese tamaño.
#[cfg(windows)]
fn extract(path: &str, size: u32) -> Option<Vec<u8>> {
    let icon = load_icon(path, size)?;
    let (width, height, mut pixels) = pixels_of(&icon)?;
    // Si el icono no trae transparencia, se deja opaco.
    let has_alpha = pixels.chunks(4).any(|p| p[3] != 0);
    swap_red_and_blue(&mut pixels);
    if !has_alpha {
        pixels.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
    }
    let img = image::RgbaImage::from_raw(width, height, pixels)?;
    if (width, height) == (size, size) {
        return Some(img.into_raw());
    }
    Some(resized(&img, size))
}

#[cfg(windows)]
fn load_icon(path: &str, size: u32) -> Option<Icon> {
    use windows::Win32::UI::WindowsAndMessaging::{PrivateExtractIconsW, HICON};
    let mut name = [0u16; 260];
    for (slot, unit) in name.iter_mut().take(259).zip(path.encode_utf16()) {
        *slot = unit;
    }
    let mut icons = [HICON::default()];
    let side = size as i32;
    // SAFETY: `name` acaba en cero y `icons` tiene sitio para el único icono que se pide.
    let found = unsafe { PrivateExtractIconsW(&name, 0, side, side, Some(&mut icons), None, 0) };
    (found != 0 && found != u32::MAX && !icons[0].is_invalid()).then_some(Icon(icons[0]))
}

/// Ancho, alto y puntos (BGRA, de arriba abajo) de un icono.
#[cfg(windows)]
fn pixels_of(icon: &Icon) -> Option<(u32, u32, Vec<u8>)> {
    use windows::Win32::Graphics::Gdi::{
        GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        DIB_RGB_COLORS, HGDIOBJ,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetIconInfo, ICONINFO};

    let mut info = ICONINFO::default();
    // SAFETY: el icono sigue vivo e `info` es local.
    unsafe { GetIconInfo(icon.0, &mut info) }.ok()?;
    let (color, _mask) = (Bitmap(info.hbmColor), Bitmap(info.hbmMask));
    let mut bitmap = BITMAP::default();
    // SAFETY: se escribe en `bitmap`, y se dice su tamaño.
    unsafe {
        GetObjectW(
            HGDIOBJ(color.0 .0),
            std::mem::size_of::<BITMAP>() as i32,
            Some(std::ptr::from_mut(&mut bitmap).cast()),
        );
    }
    let width = u32::try_from(bitmap.bmWidth).ok().filter(|w| *w > 0)?;
    let height = u32::try_from(bitmap.bmHeight).ok().filter(|h| *h > 0)?;
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: bitmap.bmWidth,
            biHeight: -bitmap.bmHeight, // de arriba abajo
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: `pixels` tiene los bytes de `height` filas de `width` puntos de 32 bits, que es lo que
    // pide `header`. El contexto de pantalla se devuelve aquí mismo.
    let lines = unsafe {
        let screen = GetDC(None);
        let lines = GetDIBits(
            screen,
            color.0,
            0,
            height,
            Some(pixels.as_mut_ptr().cast()),
            &mut header,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, screen);
        lines
    };
    (lines != 0).then_some((width, height, pixels))
}

#[cfg(not(windows))]
fn extract(_path: &str, _size: u32) -> Option<Vec<u8>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brand_icon_has_the_right_size() {
        assert_eq!(rgba(Style::Brand, 48).len(), 48 * 48 * 4);
    }

    #[cfg(windows)]
    #[test]
    fn real_windows_icons_are_read() {
        // El Explorador existe en cualquier Windows: debe salir con imagen real y transparencia.
        let px = rgba(Style::Explorer, 48);
        assert_eq!(px.len(), 48 * 48 * 4);
        assert!(
            px.chunks(4).filter(|p| p[3] > 200).count() > 300,
            "icono casi vacío"
        );
        assert!(available().contains(&Style::Explorer));
        // y es distinto del de la marca
        assert_ne!(px, rgba(Style::Brand, 48));
    }

    #[test]
    fn keys_round_trip_and_unknown_falls_back() {
        for s in ALL {
            assert_eq!(Style::from_key(s.key()), s);
        }
        assert_eq!(Style::from_key("otra-cosa"), Style::Brand);
        assert_eq!(Target::from_key("tray"), Target::Tray);
        assert_eq!(Target::from_key("raro"), Target::Both);
    }

    #[test]
    fn target_decides_where_the_icon_applies() {
        assert_eq!(
            effective(Style::Notepad, Target::Both),
            (Style::Notepad, Style::Notepad)
        );
        assert_eq!(
            effective(Style::Notepad, Target::Taskbar),
            (Style::Notepad, Style::Brand)
        );
        assert_eq!(
            effective(Style::Notepad, Target::Tray),
            (Style::Brand, Style::Notepad)
        );
    }
}
