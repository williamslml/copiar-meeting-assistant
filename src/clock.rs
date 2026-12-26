//! La hora: la que se guarda en los archivos y la del reloj del equipo.

/// Milisegundos desde 1970.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Un momento en la hora del equipo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalTime {
    pub year: u16,
    /// De 1 a 12.
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
}

/// Pasa milisegundos desde 1970 a la hora del equipo, con el horario de verano que hubiera entonces.
#[cfg(windows)]
pub fn local(ms: u64) -> Option<LocalTime> {
    use windows::Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTimeEx},
    };
    /// Milisegundos entre 1601, desde donde cuenta Windows, y 1970.
    const SINCE_1601: u64 = 11_644_473_600_000;
    let ticks = ms.checked_add(SINCE_1601)?.checked_mul(10_000)?;
    let file_time = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    // SAFETY: las tres estructuras son locales y viven hasta que las llamadas vuelven; sin zona
    // horaria, Windows usa la del equipo.
    unsafe {
        FileTimeToSystemTime(&file_time, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTimeEx(None, &utc, &mut local).ok()?;
    }
    Some(LocalTime {
        year: local.wYear,
        month: local.wMonth,
        day: local.wDay,
        hour: local.wHour,
        minute: local.wMinute,
    })
}

#[cfg(not(windows))]
pub fn local(_ms: u64) -> Option<LocalTime> {
    None
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_moment_is_told_in_the_time_of_the_computer() {
        const HOUR: u64 = 3_600_000;
        let noon = 1_700_049_600_000; // 15 de noviembre de 2023, 12:00 en Greenwich
        let at = local(noon).unwrap();
        assert_eq!((at.year, at.month), (2023, 11));
        let next = local(noon + 24 * HOUR).unwrap();
        assert_eq!(
            (next.day, next.hour, next.minute),
            (at.day + 1, at.hour, at.minute)
        );
        assert_eq!(local(u64::MAX), None, "un archivo editado a mano");
    }
}
