//! Dónde cabe la ventana según los monitores.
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
        // SAFETY: Windows llama a esta función solo mientras dura `EnumDisplayMonitors`: `rect` es válido
        // y `list` apunta al vector de quien la llamó, que nadie más usa entretanto.
        unsafe {
            let (r, list) = (*rect, &mut *(list.0 as *mut Vec<Area>));
            list.push([r.left as f32, r.top as f32, r.right as f32, r.bottom as f32]);
        }
        true.into()
    }

    let mut list: Vec<Area> = Vec::new();
    // SAFETY: `add` recibe la dirección de `list`, que sigue viva hasta que la llamada vuelve.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_saved_as_big_as_the_screen_opens_a_bit_smaller() {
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
        let area = [-1920.0, 0.0, 0.0, 1040.0];
        assert_eq!(keep_inside((-1000.0, 100.0), 560.0, area), (-1000.0, 100.0));
        assert_eq!(keep_inside((500.0, 2000.0), 560.0, area), (-120.0, 980.0));
        assert_eq!(keep_inside((-9000.0, -500.0), 560.0, area), (-2360.0, 0.0));
    }

    #[test]
    fn the_session_window_goes_to_the_corner_of_its_own_monitor() {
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
        // Disposición en L: principal y uno más bajo a su derecha.
        let monitors = [[0.0, 0.0, 1920.0, 1080.0], [1920.0, 600.0, 3200.0, 1320.0]];
        assert!(reachable(&monitors, 100.0, 100.0));
        assert!(reachable(&monitors, 2000.0, 700.0));
        assert!(reachable(&monitors, -40.0, 100.0));
        assert!(!reachable(&monitors, 2200.0, 100.0));
        assert!(!reachable(&[], 100.0, 100.0));
    }

    #[test]
    fn a_position_left_on_a_disconnected_monitor_is_not_reused() {
        assert!(on_screen(100.0, 100.0));
        assert!(!on_screen(40_000.0, 100.0) && !on_screen(100.0, -9_000.0));
    }
}
