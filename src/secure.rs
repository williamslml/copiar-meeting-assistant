//! Archivos a salvo: se escriben de una pieza (un corte de luz no los deja a medias), los que llevan
//! datos personales se cifran con la cuenta de Windows (DPAPI) y los dañados se apartan sin perderlos.
use serde::{de::DeserializeOwned, Serialize};
use std::fs::File;
use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Marca de los archivos cifrados. Los que no la llevan son de versiones anteriores y se leen igual.
const MAGIC: &[u8] = b"DPAPI1\n";

#[cfg(windows)]
fn dpapi(data: &[u8], protect: bool) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };
    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(data.len()).ok()?,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // Sin cuadros de Windows: un byte dañado puede hacer que pida una contraseña y la app no arranque.
    let flags = CRYPTPROTECT_UI_FORBIDDEN;
    // SAFETY: `input` apunta a `data`, que vive durante la llamada y no se modifica. Si sale bien,
    // `output` describe memoria que reservó Windows: se copia y se libera una sola vez.
    unsafe {
        let done = if protect {
            CryptProtectData(
                &input,
                windows::core::PCWSTR::null(),
                None,
                None,
                None,
                flags,
                &mut output,
            )
        } else {
            CryptUnprotectData(&input, None, None, None, None, flags, &mut output)
        };
        done.ok()?;
        let out = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(output.pbData.cast())));
        Some(out)
    }
}

#[cfg(not(windows))]
fn dpapi(data: &[u8], _protect: bool) -> Option<Vec<u8>> {
    Some(data.to_vec())
}

/// Donde se escribe un archivo antes de ocupar su sitio.
pub fn temporary(path: &Path) -> PathBuf {
    path.with_extension("tmp")
}

/// Escribe en un archivo temporal y lo pone en su sitio de golpe. Si no puede, no deja el temporal.
fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temp = temporary(path);
    put_in_place(File::create(&temp)?, &temp, path, data, 1)
}

/// Escribe en `temp`, espera a que esté en el disco de verdad y lo pone en `path`, con esos intentos.
fn put_in_place(
    mut file: File,
    temp: &Path,
    path: &Path,
    data: &[u8],
    times: u32,
) -> std::io::Result<()> {
    let mut placed = std::io::Write::write_all(&mut file, data).and_then(|()| file.sync_all());
    drop(file);
    let written = placed.is_ok();
    if written {
        insist(times, || {
            placed = std::fs::rename(temp, path);
            placed.is_ok().then_some(())
        });
    }
    placed.map_err(|e| {
        if std::fs::remove_file(temp).is_err() {
            // En una carpeta que no deja borrar, al menos queda vacío.
            let _ = File::create(temp);
            e
        } else if written && path.exists() {
            Error::new(ErrorKind::ResourceBusy, e)
        } else {
            e
        }
    })
}

/// Tomado mientras se escribe un archivo de la persona.
static WRITING_OUTSIDE: Mutex<()> = Mutex::new(());

/// Espera a que termine de escribirse un archivo de la persona. No empieza otro mientras se conserve lo devuelto.
pub fn finish_writing() -> MutexGuard<'static, ()> {
    WRITING_OUTSIDE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// Cierra la app ya, pero sin dejar a medias un archivo de la persona.
pub fn exit() -> ! {
    let _writing = finish_writing();
    std::process::exit(0)
}

/// Escribe de una pieza en una carpeta de la persona: no la crea si falta ni toca ningún otro archivo.
/// Insiste si otro programa retiene el archivo un momento. `ResourceBusy` es que no se dejó reemplazar;
/// con cualquier otro error, el problema es de la carpeta o del disco.
pub fn write_outside(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let _writing = finish_writing();
    let name = format!("{}-{}.tmp", crate::brand::SLUG, crate::clock::now_ms());
    let temp = path.with_file_name(name);
    put_in_place(File::create_new(&temp)?, &temp, path, data, 10)
}

/// Repite algo que falla mientras otro programa retiene un archivo, con una pausa entre intentos.
pub fn insist<T>(times: u32, mut attempt: impl FnMut() -> Option<T>) -> Option<T> {
    for left in (0..times).rev() {
        if let Some(done) = attempt() {
            return Some(done);
        }
        if left > 0 {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
    None
}

static SAVE_FAILED: AtomicBool = AtomicBool::new(false);

/// ¿Falló algún guardado desde la última vez que se preguntó? La interfaz lo convierte en aviso.
pub fn take_save_failure() -> bool {
    SAVE_FAILED.swap(false, Ordering::Relaxed)
}

/// Escribe de una pieza, insistiendo si otro programa retiene el archivo un momento.
fn write_retrying(path: &Path, data: &[u8]) -> bool {
    insist(10, || write_atomic(path, data).ok()).is_some()
}

/// Guarda como JSON; con `private`, cifrado para que solo lo lea esta cuenta de Windows.
pub fn save_json<T: Serialize + ?Sized>(path: &Path, value: &T, private: bool) -> bool {
    let saved = try_save(path, value, private);
    if !saved {
        SAVE_FAILED.store(true, Ordering::Relaxed);
    }
    saved
}

fn try_save<T: Serialize + ?Sized>(path: &Path, value: &T, private: bool) -> bool {
    // Lo que hay en memoria son valores de fábrica: escribirlos borraría lo que no se llegó a leer.
    if unread().iter().any(|p| p == path) {
        if path.try_exists().unwrap_or(true) {
            return false;
        }
        unread().retain(|p| p != path); // ya no está (borrado de datos): nada que conservar
    }
    let Ok(json) = serde_json::to_vec_pretty(value) else {
        return false;
    };
    let data = if private {
        // Sin cifrado no se escribe: mejor no guardar que dejar datos personales al descubierto.
        let Some(sealed) = dpapi(&json, true) else {
            return false;
        };
        [MAGIC, &sealed].concat()
    } else {
        json
    };
    write_retrying(path, &data)
}

/// Aparta un archivo dañado sin dejarlo legible ni pisar uno apartado antes.
fn set_aside(path: &Path, data: &[u8]) {
    let kept = path.with_extension(format!("{}.dañado", crate::clock::now_ms()));
    let sealed = if data.starts_with(MAGIC) {
        Some(data.to_vec())
    } else {
        dpapi(data, true).map(|s| [MAGIC, &s].concat())
    };
    match sealed {
        Some(sealed) if write_atomic(&kept, &sealed).is_ok() => {
            let _ = std::fs::remove_file(path);
        }
        _ => {
            let _ = std::fs::rename(path, kept);
        }
    }
}

/// Cifra un archivo que una versión anterior dejó en claro, sin tocar su contenido.
pub fn seal_existing(path: &Path) {
    let Ok(data) = std::fs::read(path) else {
        return;
    };
    let plain = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&data);
    if data.starts_with(MAGIC) || serde_json::from_slice::<serde_json::Value>(plain).is_err() {
        return;
    }
    if let Some(sealed) = dpapi(plain, true) {
        let _ = write_atomic(path, &[MAGIC, &sealed].concat());
    }
}

/// Lee un archivo. Si otro programa lo retiene un momento (antivirus, copia de seguridad), insiste:
/// tomarlo por inexistente haría arrancar de fábrica y pisar lo guardado.
fn read_retrying(path: &Path) -> Option<Vec<u8>> {
    unread().retain(|p| p != path);
    let read = insist(20, || match std::fs::read(path) {
        Ok(data) => Some(Some(data)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(None),
        Err(_) => None,
    });
    if read.is_none() {
        unread().push(path.to_path_buf());
    }
    read.flatten()
}

/// Archivos que están ahí pero no se pudieron leer: no se escribe encima hasta que se lean.
fn unread() -> std::sync::MutexGuard<'static, Vec<PathBuf>> {
    static UNREAD: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    UNREAD.lock().unwrap_or_else(|e| e.into_inner())
}

/// Lee un JSON, cifrado o no. Si el archivo está dañado se conserva como `.dañado` en vez de pisarlo.
pub fn load_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let data = read_retrying(path)?;
    let value = parsed(&data);
    if value.is_none() {
        set_aside(path, &data);
    }
    value
}

/// Lee un JSON, cifrado o no, sin tocar el archivo aunque esté dañado.
pub fn peek_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    parsed(&read_retrying(path)?)
}

fn parsed<T: DeserializeOwned>(data: &[u8]) -> Option<T> {
    let plain = match data.strip_prefix(MAGIC) {
        Some(sealed) => dpapi(sealed, false),
        None => Some(data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data).to_vec()),
    };
    plain.and_then(|p| serde_json::from_slice(&p).ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::temp_file;

    #[test]
    fn private_files_are_unreadable_on_disk_and_come_back_intact() {
        let p = temp_file("clave.json");
        save_json(&p, &vec!["clave-secreta".to_string()], true);
        let raw = std::fs::read(&p).unwrap();
        assert!(raw.starts_with(MAGIC));
        assert!(!raw.windows(5).any(|w| w == b"clave"));
        assert_eq!(
            load_json::<Vec<String>>(&p).unwrap(),
            vec!["clave-secreta".to_string()]
        );
    }

    #[test]
    fn files_from_earlier_versions_are_encrypted_without_changing_them() {
        let p = temp_file("historial.json");
        std::fs::write(&p, "[\"hola\"]").unwrap();
        seal_existing(&p);
        assert!(std::fs::read(&p).unwrap().starts_with(MAGIC));
        seal_existing(&p); // repetirlo no lo cifra dos veces
        assert_eq!(
            load_json::<Vec<String>>(&p).unwrap(),
            vec!["hola".to_string()]
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_file_held_for_a_moment_is_not_taken_as_missing() {
        use std::os::windows::fs::OpenOptionsExt;
        let p = temp_file("ocupado.json");
        std::fs::write(&p, "[\"a\"]").unwrap();
        let lock = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&p)
            .unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(200));
            drop(lock);
        });
        assert_eq!(load_json::<Vec<String>>(&p), Some(vec!["a".to_string()]));
        release.join().unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn no_damaged_byte_makes_windows_ask_or_wait() {
        let good = dpapi(b"{\"apiKey\":\"clave-de-prueba\"}", true).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for at in 0..good.len() {
                for mask in [0x01, 0xff] {
                    let mut bad = good.clone();
                    bad[at] ^= mask;
                    dpapi(&bad, false);
                }
            }
            tx.send(()).unwrap();
        });
        let done = rx.recv_timeout(std::time::Duration::from_secs(60));
        assert!(done.is_ok(), "la lectura se quedó esperando");
    }

    #[cfg(windows)]
    #[test]
    fn a_file_that_could_not_be_read_is_not_overwritten() {
        let _data = crate::testing::app_data(); // el aviso de guardado fallido es de toda la app
        use std::os::windows::fs::OpenOptionsExt;
        let p = temp_file("sin-leer.json");
        assert!(save_json(&p, &"lo guardado", true));
        let lock = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&p)
            .unwrap();
        assert_eq!(load_json::<String>(&p), None);
        drop(lock);
        assert!(!save_json(&p, &"de fábrica", true));
        assert!(take_save_failure());
        assert_eq!(load_json::<String>(&p).as_deref(), Some("lo guardado"));
        assert!(save_json(&p, &"nuevo", true));
        // borrado mientras seguía sin leer ("Borrar todos los datos"): se puede volver a guardar
        let lock = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&p)
            .unwrap();
        assert_eq!(load_json::<String>(&p), None);
        drop(lock);
        std::fs::remove_file(&p).unwrap();
        assert!(save_json(&p, &"otra vez", true));
        assert!(save_json(&p, &"y otra", true));
    }

    #[test]
    fn a_save_that_fails_says_so_and_leaves_no_temporary_file() {
        let _data = crate::testing::app_data(); // el aviso de guardado fallido es de toda la app
        let p = temp_file("ocupado-por-carpeta.json");
        std::fs::create_dir_all(&p).unwrap();
        assert!(!save_json(&p, &1, false));
        assert!(!p.with_extension("tmp").exists(), "quedó el temporal");
        assert!(take_save_failure());
        assert!(save_json(&temp_file("sano.json"), &1, false));
    }

    #[test]
    fn a_write_that_fails_halfway_keeps_the_previous_file() {
        let path = temp_file("notas.md");
        let temp = path.with_file_name("a-medias.tmp");
        std::fs::write(&path, "lo anterior").unwrap();
        std::fs::write(&temp, "a med").unwrap();
        // Abierto solo para leer, la escritura falla como con el disco lleno.
        let broken = File::open(&temp).unwrap();
        assert!(put_in_place(broken, &temp, &path, b"lo nuevo", 1).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "lo anterior");
        assert!(!temp.exists(), "quedó el temporal");
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_that_does_not_allow_deleting_keeps_no_text_of_a_failed_write() {
        let dir = crate::testing::TempDir::new();
        let icacls = |args: &[&str]| {
            let done = std::process::Command::new("icacls")
                .arg(&*dir)
                .args(args)
                .output();
            assert!(done.unwrap().status.success());
        };
        std::fs::write(dir.join("notas.md"), "").unwrap();
        icacls(&["/deny", "*S-1-1-0:(OI)(IO)(DE)", "*S-1-1-0:(DC)"]);
        let written = write_outside(&dir.join("notas.md"), b"privado");
        let left: Vec<u64> = std::fs::read_dir(&*dir)
            .unwrap()
            .map(|e| e.unwrap().metadata().unwrap().len())
            .collect();
        icacls(&["/reset", "/T"]);
        // Ya había un archivo con ese nombre, pero la culpa es de la carpeta.
        assert_eq!(written.unwrap_err().kind(), ErrorKind::PermissionDenied);
        assert!(left.iter().all(|size| *size == 0), "{left:?}");
    }

    #[cfg(windows)]
    #[test]
    fn a_save_waits_for_a_file_held_for_a_moment() {
        use std::os::windows::fs::OpenOptionsExt;
        let p = temp_file("retenido.json");
        std::fs::write(&p, "1").unwrap();
        let lock = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&p)
            .unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(150));
            drop(lock);
        });
        assert!(save_json(&p, &2, false));
        assert_eq!(load_json::<u32>(&p), Some(2));
        release.join().unwrap();
    }

    #[test]
    fn old_plain_files_still_load_and_damaged_ones_are_kept_aside() {
        let old = temp_file("vieja.json");
        std::fs::write(&old, "\u{feff}[\"a\"]").unwrap();
        assert_eq!(
            load_json::<Vec<String>>(&old).unwrap(),
            vec!["a".to_string()]
        );
        let bad = temp_file("rota.json");
        std::fs::write(&bad, "[\"a").unwrap();
        assert!(load_json::<Vec<String>>(&bad).is_none());
        assert!(!bad.exists());
        let kept = std::fs::read_dir(bad.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.to_string_lossy().ends_with(".dañado"))
            .unwrap();
        assert!(
            std::fs::read(kept).unwrap().starts_with(MAGIC),
            "tampoco queda en claro"
        );
    }
}
