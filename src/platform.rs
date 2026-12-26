//! Funciones específicas de Windows.
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::atomic::{AtomicIsize, Ordering};

static HWND_VALUE: AtomicIsize = AtomicIsize::new(0);

/// Garantiza una sola copia de la app. Si ya hay una abierta, la trae al frente y devuelve `false`.
#[cfg(windows)]
fn claim_instance(name: &str) -> bool {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{GetLastError, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    unsafe {
        // El manejador no se cierra: el mutex debe vivir mientras la app esté abierta.
        match CreateMutexW(None, false, &HSTRING::from(name)) {
            Ok(_) => GetLastError() != ERROR_ALREADY_EXISTS,
            // Acceso denegado: la otra copia existe y es de un usuario con más permisos.
            Err(e) => e.code() != ERROR_ACCESS_DENIED.to_hresult(),
        }
    }
}

/// ¿La ventana es de otra copia de este programa (y no de otro con el mismo título)?
fn same_program(other: &str, mine: &std::path::Path) -> bool {
    let name = |p: &std::path::Path| p.file_name().map(|n| n.to_string_lossy().to_lowercase());
    name(std::path::Path::new(other)) == name(mine)
}

/// Ruta del programa dueño de una ventana.
#[cfg(windows)]
fn program_of(window: windows::Win32::Foundation::HWND) -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut path = [0u16; 1024];
        let mut len = path.len() as u32;
        let found = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        found.ok()?;
        Some(String::from_utf16_lossy(&path[..len as usize]))
    }
}

/// Trae al frente la ventana de la otra copia, se llame como la marca o como el icono alternativo.
#[cfg(windows)]
fn bring_other_copy_to_front() {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, SetForegroundWindow, ShowWindow, SW_RESTORE,
    };

    unsafe extern "system" fn visit(window: HWND, _: LPARAM) -> BOOL {
        let mut title = [0u16; 128];
        let len = unsafe { GetWindowTextW(window, &mut title) }.max(0) as usize;
        let title = String::from_utf16_lossy(&title[..len]);
        if !crate::appicon::Style::all_titles()
            .iter()
            .any(|t| *t == title)
        {
            return true.into();
        }
        let (Some(other), Ok(mine)) = (program_of(window), std::env::current_exe()) else {
            return true.into();
        };
        if !same_program(&other, &mine) {
            return true.into();
        }
        unsafe {
            let _ = ShowWindow(window, SW_RESTORE);
            let _ = SetForegroundWindow(window);
        }
        false.into()
    }

    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(0));
    }
}

#[cfg(windows)]
pub fn ensure_single_instance() -> bool {
    if claim_instance("copiar-single-instance") {
        return true;
    }
    bring_other_copy_to_front();
    false
}

#[cfg(not(windows))]
pub fn ensure_single_instance() -> bool {
    true
}

/// Rectángulo de un monitor: izquierda, arriba, derecha, abajo.
pub type Area = [f32; 4];

/// ¿La barra para arrastrar una ventana colocada en (x, y) cae dentro de algún monitor?
fn reachable(monitors: &[Area], x: f32, y: f32) -> bool {
    // Un punto de la cabecera, algo hacia dentro: admite que la ventana asome un poco fuera.
    let (x, y) = (x + 60.0, y + 22.0);
    monitors
        .iter()
        .any(|m| x >= m[0] && x < m[2] && y >= m[1] && y < m[3])
}

#[cfg(windows)]
fn monitor_areas() -> Vec<Area> {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};

    unsafe extern "system" fn add(_: HMONITOR, _: HDC, rect: *mut RECT, list: LPARAM) -> BOOL {
        // Windows llama a esta función solo mientras dura `EnumDisplayMonitors`.
        unsafe {
            let (r, list) = (*rect, &mut *(list.0 as *mut Vec<Area>));
            list.push([r.left as f32, r.top as f32, r.right as f32, r.bottom as f32]);
        }
        true.into()
    }

    let mut list: Vec<Area> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(add),
            LPARAM(std::ptr::addr_of_mut!(list) as isize),
        );
    }
    list
}

/// ¿La posición guardada sigue dentro de algún monitor? (p. ej. tras desconectar el segundo)
#[cfg(windows)]
pub fn on_screen(x: f32, y: f32) -> bool {
    reachable(&monitor_areas(), x, y)
}

#[cfg(not(windows))]
pub fn on_screen(_x: f32, _y: f32) -> bool {
    true
}

/// Una ventana transparente que cubre el monitor entero se abre en blanco en Windows: entonces se le
/// deja un margen. El monitor es el de `pos` (donde se va a abrir) o el principal.
fn smaller_than(monitors: &[Area], size: [f32; 2], pos: Option<[f32; 2]>) -> [f32; 2] {
    let at = |x: f32, y: f32| {
        monitors
            .iter()
            .find(|m| reachable(std::slice::from_ref(*m), x, y))
    };
    let monitor = pos.and_then(|p| at(p[0], p[1])).or_else(|| at(0.0, 0.0));
    match monitor {
        Some(m) if size[0] >= m[2] - m[0] && size[1] >= m[3] - m[1] => {
            [m[2] - m[0] - 40.0, m[3] - m[1] - 80.0]
        }
        _ => size,
    }
}

/// Tamaño con el que se puede abrir la ventana guardada como `size`.
#[cfg(windows)]
pub fn fit_window(size: [f32; 2], pos: Option<[f32; 2]>) -> [f32; 2] {
    smaller_than(&monitor_areas(), size, pos)
}

#[cfg(not(windows))]
pub fn fit_window(size: [f32; 2], _pos: Option<[f32; 2]>) -> [f32; 2] {
    size
}

/// Posición de una ventana que se mueve: siempre queda a mano la barra para arrastrarla.
pub fn keep_inside(pos: (f32, f32), width: f32, area: Area) -> (f32, f32) {
    let [left, top, right, bottom] = area;
    // Como mínimo 120 puntos a lo ancho y la cabecera a la vista.
    let x = pos.0.min(right - 120.0).max(left - width + 120.0);
    let y = pos.1.min(bottom - 60.0).max(top);
    (x, y)
}

/// Dónde se coloca la ventana al empezar la sesión: arriba a la derecha de su monitor.
pub fn session_position(area: Area, width: f32) -> (f32, f32) {
    ((area[2] - width - 30.0).max(area[0]), area[1] + 40.0)
}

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

/// Arranca la aplicación y, si no puede (error o pánico), lo cuenta en vez de cerrarse sin decir nada.
pub fn report_failure<E>(
    run: impl FnOnce() -> Result<(), E>,
    report: impl FnOnce(),
) -> Result<(), E> {
    // Solo lo que sale del arranque: un gancho de pánico avisaría también de los ya atrapados.
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) {
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) => {
            report();
            Err(e)
        }
        Err(panic) => {
            report();
            std::panic::resume_unwind(panic)
        }
    }
}

/// Cuadro de aviso de Windows: sirve aunque la ventana de la app no haya llegado a abrirse.
#[cfg(windows)]
pub fn show_error(title: &str, text: &str) {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            &HSTRING::from(title),
            MB_OK | MB_ICONERROR,
        );
    }
}

#[cfg(not(windows))]
pub fn show_error(_title: &str, _text: &str) {}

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
}

#[cfg(not(windows))]
pub fn set_window_icon(_big: (&[u8], u32), _small: (&[u8], u32)) {}

#[cfg(test)]
mod tests {
    #[test]
    fn a_failed_start_is_reported_instead_of_closing_silently() {
        use super::report_failure;
        let told = std::cell::Cell::new(0);
        let tell = || told.set(told.get() + 1);
        assert_eq!(report_failure(|| Ok::<(), u8>(()), tell), Ok(()));
        assert_eq!(told.get(), 0);
        assert_eq!(report_failure(|| Err(7), tell), Err(7));
        assert_eq!(told.get(), 1);
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            report_failure(|| -> Result<(), u8> { panic!("sin tarjeta gráfica") }, tell)
        }));
        assert!(panicked.is_err());
        assert_eq!(told.get(), 2);
    }

    #[test]
    fn a_window_saved_as_big_as_the_screen_opens_a_bit_smaller() {
        use super::smaller_than;
        let monitors = [[0.0, 0.0, 1920.0, 1080.0], [1920.0, 0.0, 4480.0, 1440.0]];
        for size in [[1920.0, 1080.0], [2560.0, 1440.0], [3500.0, 2000.0]] {
            assert_eq!(smaller_than(&monitors, size, None), [1880.0, 1000.0]);
        }
        // Con que falte un punto en un lado, se respeta.
        for size in [[1919.0, 1080.0], [1920.0, 1079.0], [2500.0, 900.0]] {
            assert_eq!(smaller_than(&monitors, size, Some([10.0, 10.0])), size);
        }
        // Manda el monitor donde se va a abrir.
        let second = Some([2000.0, 10.0]);
        assert_eq!(
            smaller_than(&monitors, [1920.0, 1080.0], second),
            [1920.0, 1080.0]
        );
        assert_eq!(
            smaller_than(&monitors, [2560.0, 1440.0], second),
            [2520.0, 1360.0]
        );
    }

    #[test]
    fn moving_the_window_never_loses_it_off_the_monitor() {
        use super::keep_inside;
        let area = [-1920.0, 0.0, 0.0, 1040.0];
        assert_eq!(keep_inside((-1000.0, 100.0), 560.0, area), (-1000.0, 100.0));
        assert_eq!(keep_inside((500.0, 2000.0), 560.0, area), (-120.0, 980.0));
        assert_eq!(keep_inside((-9000.0, -500.0), 560.0, area), (-2360.0, 0.0));
    }

    #[test]
    fn the_session_window_goes_to_the_corner_of_its_own_monitor() {
        use super::session_position;
        // Monitor a la izquierda del principal y portátil como principal.
        assert_eq!(
            session_position([-2560.0, 0.0, 0.0, 1400.0], 560.0),
            (-590.0, 40.0)
        );
        assert_eq!(
            session_position([1536.0, -200.0, 3456.0, 840.0], 560.0),
            (2866.0, -160.0)
        );
        // Monitor más estrecho que la ventana: se pega a su borde izquierdo.
        assert_eq!(
            session_position([0.0, 0.0, 500.0, 800.0], 560.0),
            (0.0, 40.0)
        );
    }

    #[test]
    fn a_position_in_the_gap_between_two_monitors_is_not_reused() {
        use super::reachable;
        // Disposición en L: principal y uno más bajo a su derecha.
        let monitors = [[0.0, 0.0, 1920.0, 1080.0], [1920.0, 600.0, 3200.0, 1320.0]];
        assert!(reachable(&monitors, 100.0, 100.0));
        assert!(reachable(&monitors, 2000.0, 700.0));
        assert!(reachable(&monitors, -40.0, 100.0));
        assert!(!reachable(&monitors, 2200.0, 100.0));
        assert!(!reachable(&[], 100.0, 100.0));
    }

    #[test]
    fn only_another_copy_of_this_program_is_brought_to_the_front() {
        use super::same_program;
        let mine = std::path::Path::new(r"C:\Apps\copiar-rs.exe");
        assert!(same_program(r"D:\Otra carpeta\COPIAR-RS.EXE", mine));
        // El "Administrador de tareas" de verdad comparte título con el icono alternativo.
        assert!(!same_program(r"C:\Windows\System32\Taskmgr.exe", mine));
    }

    /// Una primera copia abierta como administrador deja un mutex que no se puede abrir.
    #[test]
    #[cfg(windows)]
    fn an_instance_we_are_not_allowed_to_open_still_counts() {
        use std::mem::size_of;
        use windows::core::HSTRING;
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::Security::{
            InitializeAcl, InitializeSecurityDescriptor, SetSecurityDescriptorDacl, ACL,
            ACL_REVISION, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR,
        };
        use windows::Win32::System::Threading::CreateMutexW;
        let name = format!("copiar-test-denied-{}", std::process::id());
        unsafe {
            // Lista de accesos vacía: nadie puede abrirlo.
            let mut acl = ACL::default();
            InitializeAcl(&mut acl, size_of::<ACL>() as u32, ACL_REVISION).unwrap();
            let mut descriptor = SECURITY_DESCRIPTOR::default();
            let pointer = PSECURITY_DESCRIPTOR(std::ptr::addr_of_mut!(descriptor).cast());
            InitializeSecurityDescriptor(pointer, 1).unwrap();
            SetSecurityDescriptorDacl(pointer, true, Some(&acl), false).unwrap();
            let attributes = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: pointer.0,
                bInheritHandle: false.into(),
            };
            let first = CreateMutexW(Some(&attributes), false, &HSTRING::from(&name)).unwrap();
            assert!(!super::claim_instance(&name));
            let _ = CloseHandle(first);
        }
    }

    #[test]
    #[cfg(windows)]
    fn the_first_copy_claims_the_instance_and_the_second_does_not() {
        let name = format!("copiar-test-claim-{}", std::process::id());
        assert!(super::claim_instance(&name));
        assert!(!super::claim_instance(&name));
    }

    #[test]
    fn the_show_hide_shortcut_restores_a_minimized_window() {
        use super::{toggle_action, Toggle};
        assert_eq!(toggle_action(true, false), Toggle::Hide);
        assert_eq!(toggle_action(false, false), Toggle::Show);
        // Para Windows una ventana minimizada sigue "visible": hay que devolverla, no esconderla.
        assert_eq!(toggle_action(true, true), Toggle::Restore);
        assert_eq!(toggle_action(false, true), Toggle::Restore);
    }

    #[test]
    fn a_position_left_on_a_disconnected_monitor_is_not_reused() {
        assert!(super::on_screen(100.0, 100.0));
        assert!(!super::on_screen(40_000.0, 100.0) && !super::on_screen(100.0, -9_000.0));
    }
}
