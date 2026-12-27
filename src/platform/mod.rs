//! Funciones específicas de Windows. Aquí, las que actúan sobre la ventana de la app.
mod instance;
mod monitors;
mod startup;

pub use self::{instance::ensure_single_instance, monitors::*, startup::*};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::atomic::{AtomicIsize, Ordering};

static HWND_VALUE: AtomicIsize = AtomicIsize::new(0);

/// Área de trabajo (sin la barra de tareas) del monitor donde está la ventana, en los puntos de la
/// interfaz (`ctx.pixels_per_point()`).
#[cfg(windows)]
pub fn work_area(pixels_per_point: f32) -> Option<Area> {
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` es local y lleva su tamaño en `cbSize`, como pide Windows.
    let found = unsafe {
        GetMonitorInfoW(
            MonitorFromWindow(hwnd()?, MONITOR_DEFAULTTONEAREST),
            &mut info,
        )
    };
    let r = info.rcWork;
    found
        .as_bool()
        .then(|| [r.left, r.top, r.right, r.bottom].map(|v| v as f32 / pixels_per_point.max(0.1)))
}

#[cfg(not(windows))]
pub fn work_area(_pixels_per_point: f32) -> Option<Area> {
    None
}

/// Guarda el identificador de la ventana (hace falta para ocultarla aunque la interfaz esté detenida).
pub fn remember_window(frame: &eframe::Frame) {
    if HWND_VALUE.load(Ordering::Relaxed) != 0 {
        return;
    }
    if let Ok(handle) = frame.window_handle() {
        if let RawWindowHandle::Win32(h) = handle.as_raw() {
            HWND_VALUE.store(h.hwnd.get(), Ordering::Relaxed);
        }
    }
}

/// ¿Se conoce ya la ventana de la app?
pub fn has_window() -> bool {
    HWND_VALUE.load(Ordering::Relaxed) != 0
}

#[cfg(windows)]
fn hwnd() -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::Foundation::HWND;
    let v = HWND_VALUE.load(Ordering::Relaxed);
    (v != 0).then_some(HWND(v as *mut _))
}

/// Si la persona pidió a Windows reducir las animaciones (Accesibilidad > Efectos visuales).
#[cfg(windows)]
pub fn reduced_motion() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    let mut animated = windows::core::BOOL(1);
    // SAFETY: Windows escribe un BOOL en `animated`, que es local y vive durante la llamada.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(std::ptr::from_mut(&mut animated).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_ok() && !animated.as_bool()
}

#[cfg(not(windows))]
pub fn reduced_motion() -> bool {
    false
}

/// Oculta (o muestra) la ventana en capturas de pantalla.
#[cfg(windows)]
pub fn set_capture_protection(on: bool) {
    if on && crate::dev::dev_var("COPIAR_NO_PROTECT").is_some() {
        return; // solo para revisar la interfaz con capturas de pantalla
    }
    PROTECTED.store(on, Ordering::Relaxed);
    apply_affinity(on);
}

/// Si la ventana está oculta en las capturas por el ajuste del usuario.
static PROTECTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Hace la captura sin la ventana de la app, para que el asistente vea lo que hay debajo aunque el usuario
/// permita que la ventana salga en sus propias capturas.
pub fn hidden_from_capture<T>(capture: impl FnOnce() -> T) -> T {
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    if PROTECTED.load(Ordering::Relaxed) {
        return capture();
    }
    apply_affinity(true);
    std::thread::sleep(std::time::Duration::from_millis(80)); // Windows aplica el cambio en el siguiente fotograma
    let shot = capture();
    apply_affinity(PROTECTED.load(Ordering::Relaxed));
    shot
}

/// Opacidad de toda la ventana (1.0 = opaca). Se llama en cada fotograma: la biblioteca de ventanas
/// puede quitar el estilo necesario al cambiar otras propiedades, y entonces se vuelve a poner.
#[cfg(windows)]
pub fn set_window_opacity(opacity: f32) {
    use std::sync::atomic::AtomicU32;
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetLayeredWindowAttributes, SetWindowLongPtrW, GWL_EXSTYLE, LWA_ALPHA,
        WS_EX_LAYERED,
    };
    static APPLIED: AtomicU32 = AtomicU32::new(255);
    let Some(h) = hwnd() else { return };
    let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    // SAFETY: es la ventana de la app; solo se lee y escribe su estilo, sin punteros.
    unsafe {
        let style = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let layered = style & WS_EX_LAYERED.0 as isize != 0;
        if (!layered && alpha == 255)
            || (layered && APPLIED.load(Ordering::Relaxed) == u32::from(alpha))
        {
            return;
        }
        if !layered {
            SetWindowLongPtrW(h, GWL_EXSTYLE, style | WS_EX_LAYERED.0 as isize);
        }
        if SetLayeredWindowAttributes(h, COLORREF(0), alpha, LWA_ALPHA).is_ok() {
            APPLIED.store(u32::from(alpha), Ordering::Relaxed);
        }
    }
}

#[cfg(not(windows))]
pub fn set_window_opacity(_opacity: f32) {}

#[cfg(windows)]
fn apply_affinity(on: bool) {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
    };
    if let Some(h) = hwnd() {
        let affinity = if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
        // SAFETY: es la ventana de la app; si ya se cerró, la llamada solo falla.
        unsafe {
            let _ = SetWindowDisplayAffinity(h, affinity);
        }
    }
}

#[cfg(windows)]
pub fn hide_window() {
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
    if let Some(h) = hwnd() {
        // SAFETY: es la ventana de la app; si ya se cerró, la llamada solo falla.
        unsafe {
            let _ = ShowWindow(h, SW_HIDE);
        }
    }
}

/// Muestra la ventana (aunque esté oculta o minimizada) y la trae al frente.
#[cfg(windows)]
pub fn show_window() {
    use windows::Win32::UI::WindowsAndMessaging::{SetForegroundWindow, ShowWindow, SW_RESTORE};
    if let Some(h) = hwnd() {
        // SAFETY: es la ventana de la app; si ya se cerró, las llamadas solo fallan.
        unsafe {
            let _ = ShowWindow(h, SW_RESTORE);
            let _ = SetForegroundWindow(h);
        }
    }
}

#[derive(Debug, PartialEq)]
enum Toggle {
    Hide,
    Show,
    Restore,
}

fn toggle_action(visible: bool, minimized: bool) -> Toggle {
    match (visible, minimized) {
        (_, true) => Toggle::Restore,
        (true, false) => Toggle::Hide,
        (false, false) => Toggle::Show,
    }
}

/// ¿Se está mostrando la ventana? (minimizada también cuenta). Antes de abrirla, sí.
/// Con ella oculta no conviene cambiar sus estilos: la biblioteca de ventanas la volvería a mostrar.
#[cfg(windows)]
pub fn is_window_visible() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;
    // SAFETY: consulta sobre la ventana de la app, sin punteros.
    hwnd().is_none_or(|h| unsafe { IsWindowVisible(h).as_bool() })
}

#[cfg(not(windows))]
pub fn is_window_visible() -> bool {
    true
}

/// Muestra u oculta la ventana sin quitarle el foco a la aplicación activa.
#[cfg(windows)]
pub fn toggle_window() {
    use windows::Win32::UI::WindowsAndMessaging::{
        IsIconic, IsWindowVisible, ShowWindow, SW_HIDE, SW_SHOWNA, SW_SHOWNOACTIVATE,
    };
    if let Some(h) = hwnd() {
        // SAFETY: es la ventana de la app; si ya se cerró, las llamadas solo fallan.
        unsafe {
            let show = match toggle_action(IsWindowVisible(h).as_bool(), IsIconic(h).as_bool()) {
                Toggle::Hide => SW_HIDE,
                Toggle::Show => SW_SHOWNA,
                Toggle::Restore => SW_SHOWNOACTIVATE,
            };
            let _ = ShowWindow(h, show);
        }
    }
}

#[cfg(not(windows))]
pub fn set_capture_protection(_on: bool) {}
#[cfg(not(windows))]
fn apply_affinity(_on: bool) {}
#[cfg(not(windows))]
pub fn hide_window() {}
#[cfg(not(windows))]
pub fn toggle_window() {}
#[cfg(not(windows))]
pub fn show_window() {}

/// Pone el icono de la ventana: el grande (barra de tareas, Alt+Tab) y el pequeño (esquina de la ventana).
/// La biblioteca de ventanas solo cambia el pequeño, por eso se hace aquí directamente.
#[cfg(windows)]
pub fn set_window_icon(big: (&[u8], u32), small: (&[u8], u32)) {
    use std::sync::atomic::AtomicIsize;
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateIcon, DestroyIcon, SendMessageW, HICON, ICON_BIG, ICON_SMALL, WM_SETICON,
    };
    static LAST: [AtomicIsize; 2] = [AtomicIsize::new(0), AtomicIsize::new(0)];
    let Some(h) = hwnd() else { return };
    for (slot, kind, (rgba, size)) in [(0usize, ICON_BIG, big), (1usize, ICON_SMALL, small)] {
        let mut bgra = rgba.to_vec();
        crate::appicon::swap_red_and_blue(&mut bgra);
        let mask = vec![0u8; (size * size / 8) as usize];
        // SAFETY: `mask` y `bgra` tienen los bytes de un icono de `size` por `size` a 1 y 32 bits, y Windows
        // los copia. Solo se libera un icono creado aquí, y una sola vez: `swap` lo saca de `LAST`.
        unsafe {
            let Ok(icon) = CreateIcon(
                None,
                size as i32,
                size as i32,
                1,
                32,
                mask.as_ptr(),
                bgra.as_ptr(),
            ) else {
                continue;
            };
            SendMessageW(
                h,
                WM_SETICON,
                Some(WPARAM(kind as usize)),
                Some(LPARAM(icon.0 as isize)),
            );
            // Se libera solo el icono propio anterior (nunca el que puso la biblioteca).
            let old = LAST[slot].swap(icon.0 as isize, Ordering::Relaxed);
            if old != 0 {
                let _ = DestroyIcon(HICON(old as *mut _));
            }
        }
    }
}

#[cfg(not(windows))]
pub fn set_window_icon(_big: (&[u8], u32), _small: (&[u8], u32)) {}

#[cfg(test)]
mod tests {
    #[test]
    fn the_show_hide_shortcut_restores_a_minimized_window() {
        use super::{toggle_action, Toggle};
        assert_eq!(toggle_action(true, false), Toggle::Hide);
        assert_eq!(toggle_action(false, false), Toggle::Show);
        // Para Windows una ventana minimizada sigue "visible": hay que devolverla, no esconderla.
        assert_eq!(toggle_action(true, true), Toggle::Restore);
        assert_eq!(toggle_action(false, true), Toggle::Restore);
    }
}
