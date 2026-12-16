//! Funciones específicas de Windows.
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::atomic::{AtomicIsize, Ordering};

static HWND_VALUE: AtomicIsize = AtomicIsize::new(0);

/// Garantiza una sola copia de la app. Si ya hay una abierta, la trae al frente y devuelve `false`.
#[cfg(windows)]
pub fn ensure_single_instance() -> bool {
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE,
    };
    unsafe {
        let Ok(handle) = CreateMutexW(None, false, w!("copiar-single-instance")) else {
            return true;
        };
        // El mutex debe vivir mientras la app esté abierta.
        let _ = handle;
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return true;
        }
        // La ventana puede llamarse como la marca o como el icono alternativo elegido.
        for name in crate::appicon::Style::all_titles() {
            let title: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
            if let Ok(existing) = FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr())) {
                let _ = ShowWindow(existing, SW_RESTORE);
                let _ = SetForegroundWindow(existing);
                break;
            }
        }
        false
    }
}

#[cfg(not(windows))]
pub fn ensure_single_instance() -> bool {
    true
}

/// ¿La posición guardada sigue dentro de algún monitor? (p. ej. tras desconectar el segundo)
#[cfg(windows)]
pub fn on_screen(x: f32, y: f32) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN,
    };
    let (left, top, width, height) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    let (left, top, right, bottom) = (
        left as f32,
        top as f32,
        (left + width) as f32,
        (top + height) as f32,
    );
    // Deben quedar a la vista la barra superior y un trozo suficiente para arrastrarla.
    x >= left - 50.0 && x <= right - 120.0 && y >= top - 20.0 && y <= bottom - 60.0
}

#[cfg(not(windows))]
pub fn on_screen(_x: f32, _y: f32) -> bool {
    true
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

#[cfg(windows)]
fn hwnd() -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::Foundation::HWND;
    let v = HWND_VALUE.load(Ordering::Relaxed);
    (v != 0).then_some(HWND(v as *mut _))
}

/// Oculta (o muestra) la ventana en capturas de pantalla.
#[cfg(windows)]
pub fn set_capture_protection(on: bool) {
    if on && crate::dev_var("COPIAR_NO_PROTECT").is_some() {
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
        unsafe {
            let _ = SetWindowDisplayAffinity(h, affinity);
        }
    }
}

#[cfg(windows)]
pub fn hide_window() {
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
    if let Some(h) = hwnd() {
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
        unsafe {
            let _ = ShowWindow(h, SW_RESTORE);
            let _ = SetForegroundWindow(h);
        }
    }
}

/// Muestra u oculta la ventana sin quitarle el foco a la aplicación activa.
#[cfg(windows)]
pub fn toggle_window() {
    use windows::Win32::UI::WindowsAndMessaging::{
        IsWindowVisible, ShowWindow, SW_HIDE, SW_SHOWNA,
    };
    if let Some(h) = hwnd() {
        unsafe {
            if IsWindowVisible(h).as_bool() {
                let _ = ShowWindow(h, SW_HIDE);
            } else {
                let _ = ShowWindow(h, SW_SHOWNA);
            }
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
pub fn set_window_icon(big: (&[u8], u32), small: (&[u8], u32)) -> bool {
    use std::sync::atomic::AtomicIsize;
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateIcon, DestroyIcon, SendMessageW, HICON, ICON_BIG, ICON_SMALL, WM_SETICON,
    };
    static LAST: [AtomicIsize; 2] = [AtomicIsize::new(0), AtomicIsize::new(0)];
    let Some(h) = hwnd() else { return false };
    for (slot, kind, (rgba, size)) in [(0usize, ICON_BIG, big), (1usize, ICON_SMALL, small)] {
        let mut bgra = rgba.to_vec();
        for p in bgra.chunks_mut(4) {
            p.swap(0, 2);
        }
        let mask = vec![0u8; (size * size / 8) as usize];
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
    true
}

#[cfg(not(windows))]
pub fn set_window_icon(_big: (&[u8], u32), _small: (&[u8], u32)) -> bool {
    true
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_position_left_on_a_disconnected_monitor_is_not_reused() {
        assert!(super::on_screen(100.0, 100.0));
        assert!(!super::on_screen(40_000.0, 100.0) && !super::on_screen(100.0, -9_000.0));
    }
}
