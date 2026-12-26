//! Una sola copia abierta de la app.

/// Reserva el nombre para esta copia; `false` si ya lo tiene otra.
#[cfg(windows)]
fn claim_instance(name: &str) -> bool {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{GetLastError, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    // SAFETY: el nombre vive durante la llamada, y `GetLastError` se lee justo después en este mismo hilo.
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
    // SAFETY: `pid`, `path` y `len` son variables locales que viven durante las llamadas; `len` es el
    // tamaño real de `path`. El proceso abierto se cierra aquí mismo.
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

    /// Windows la llama con cada ventana abierta.
    unsafe extern "system" fn visit(window: HWND, _: LPARAM) -> BOOL {
        let mut title = [0u16; 128];
        // SAFETY: Windows entrega una ventana válida y `title` dice su propio tamaño.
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
        // SAFETY: la ventana la acaba de entregar Windows; si se cerró, las llamadas solo fallan.
        unsafe {
            let _ = ShowWindow(window, SW_RESTORE);
            let _ = SetForegroundWindow(window);
        }
        false.into()
    }

    // SAFETY: `visit` tiene la firma que pide Windows y no usa el parámetro.
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(0));
    }
}

/// Garantiza una sola copia de la app. Si ya hay una abierta, la trae al frente y devuelve `false`.
#[cfg(windows)]
pub fn ensure_single_instance() -> bool {
    if claim_instance(&format!("{}-single-instance", crate::brand::SLUG)) {
        return true;
    }
    bring_other_copy_to_front();
    false
}

#[cfg(not(windows))]
pub fn ensure_single_instance() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_another_copy_of_this_program_is_brought_to_the_front() {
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
        // SAFETY: `acl`, `descriptor` y `attributes` viven hasta el final del bloque, con sus tamaños reales.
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
            assert!(!claim_instance(&name));
            let _ = CloseHandle(first);
        }
    }

    #[test]
    #[cfg(windows)]
    fn the_first_copy_claims_the_instance_and_the_second_does_not() {
        let name = format!("copiar-test-claim-{}", std::process::id());
        assert!(claim_instance(&name));
        assert!(!claim_instance(&name));
    }
}
