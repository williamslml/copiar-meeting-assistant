//! Contar que la app no pudo arrancar o seguir.

/// Ejecuta la aplicación y, si acaba en un error o un pánico, lo cuenta en vez de cerrarse sin decir nada.
pub fn report_failure<E>(
    run: impl FnOnce() -> Result<(), E>,
    report: impl FnOnce(),
) -> Result<(), E> {
    // Solo lo que cierra la app: un gancho de pánico avisaría también de los ya atrapados.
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
    // SAFETY: los dos textos viven hasta que se cierra el cuadro.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_start_is_reported_instead_of_closing_silently() {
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
}
