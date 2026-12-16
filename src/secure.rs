//! Archivos a salvo: se escriben de una pieza (un corte de luz no los deja a medias), los que llevan
//! datos personales se cifran con la cuenta de Windows (DPAPI) y los dañados se apartan sin perderlos.
use serde::{de::DeserializeOwned, Serialize};
use std::path::Path;

/// Marca de los archivos cifrados. Los que no la llevan son de versiones anteriores y se leen igual.
const MAGIC: &[u8] = b"DPAPI1\n";

#[cfg(windows)]
fn dpapi(data: &[u8], protect: bool) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB,
    };
    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(data.len()).ok()?,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let done = if protect {
            CryptProtectData(
                &input,
                windows::core::PCWSTR::null(),
                None,
                None,
                None,
                0,
                &mut output,
            )
        } else {
            CryptUnprotectData(&input, None, None, None, None, 0, &mut output)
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

/// Escribe en un archivo temporal y lo pone en su sitio de golpe.
fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension("tmp");
    let mut file = std::fs::File::create(&temp)?;
    std::io::Write::write_all(&mut file, data)?;
    file.sync_all()?; // en el disco de verdad antes de ocupar el sitio del anterior
    drop(file);
    std::fs::rename(&temp, path)
}

/// Guarda como JSON; con `private`, cifrado para que solo lo lea esta cuenta de Windows.
pub fn save_json<T: Serialize + ?Sized>(path: &Path, value: &T, private: bool) {
    let Ok(json) = serde_json::to_vec_pretty(value) else {
        return;
    };
    let data = if private {
        // Sin cifrado no se escribe: mejor no guardar que dejar datos personales al descubierto.
        let Some(sealed) = dpapi(&json, true) else {
            return;
        };
        [MAGIC, &sealed].concat()
    } else {
        json
    };
    let _ = write_atomic(path, &data);
}

/// Aparta un archivo dañado sin dejarlo legible ni pisar uno apartado antes.
fn set_aside(path: &Path, data: &[u8]) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let kept = path.with_extension(format!("{now}.dañado"));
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

/// Lee un JSON, cifrado o no. Si el archivo está dañado se conserva como `.dañado` en vez de pisarlo.
pub fn load_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let data = std::fs::read(path).ok()?;
    let plain = match data.strip_prefix(MAGIC) {
        Some(sealed) => dpapi(sealed, false),
        None => Some(data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&data).to_vec()),
    };
    let value = plain.and_then(|p| serde_json::from_slice(&p).ok());
    if value.is_none() {
        set_aside(path, &data);
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("copiar-secure-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d.join(name)
    }

    #[test]
    fn private_files_are_unreadable_on_disk_and_come_back_intact() {
        let p = temp("clave.json");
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
        let p = temp("historial.json");
        std::fs::write(&p, "[\"hola\"]").unwrap();
        seal_existing(&p);
        assert!(std::fs::read(&p).unwrap().starts_with(MAGIC));
        seal_existing(&p); // repetirlo no lo cifra dos veces
        assert_eq!(
            load_json::<Vec<String>>(&p).unwrap(),
            vec!["hola".to_string()]
        );
    }

    #[test]
    fn old_plain_files_still_load_and_damaged_ones_are_kept_aside() {
        let old = temp("vieja.json");
        std::fs::write(&old, "\u{feff}[\"a\"]").unwrap();
        assert_eq!(
            load_json::<Vec<String>>(&old).unwrap(),
            vec!["a".to_string()]
        );
        let bad = temp("rota.json");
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
