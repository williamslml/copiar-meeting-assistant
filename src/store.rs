//! Almacenamiento local en %APPDATA%\<slug>-config.
use crate::secure;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

#[cfg(test)]
pub use crate::testing::data_dir as config_dir;

#[cfg(not(test))]
pub fn config_dir() -> PathBuf {
    config_dir_in(std::env::var_os("APPDATA"), std::env::var_os("USERPROFILE"))
}

/// En `APPDATA` o, si falta, en su sitio habitual: nunca en la carpeta desde la que se abrió la app.
fn config_dir_in(appdata: Option<OsString>, profile: Option<OsString>) -> PathBuf {
    let set = |v: Option<OsString>| v.filter(|v| !v.is_empty()).map(PathBuf::from);
    set(appdata)
        .or_else(|| set(profile).map(|p| p.join("AppData").join("Roaming")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join(format!("{}-config", crate::brand::SLUG))
}

/// Lee un archivo de la carpeta de la app; si falta o está dañado, los valores de fábrica.
pub fn read_json<T: for<'de> Deserialize<'de> + Default>(name: &str) -> T {
    secure::load_json(&config_dir().join(name)).unwrap_or_default()
}

pub fn write_json<T: Serialize + ?Sized>(name: &str, value: &T) {
    secure::save_json(&config_dir().join(name), value, false);
}

/// Para lo personal (clave, contexto, perfiles, adjuntos): cifrado con la cuenta de Windows.
pub fn write_private<T: Serialize + ?Sized>(name: &str, value: &T) {
    secure::save_json(&config_dir().join(name), value, true);
}

/// Cifra lo personal que una versión anterior guardó en claro.
pub fn seal_old_files() {
    for name in [
        "credentials.json",
        "preferences.json",
        "profiles.json",
        "attachments.json",
    ] {
        secure::seal_existing(&config_dir().join(name));
    }
}

/// Serializa lo que escribe o borra el historial: sin esto, cifrar un archivo antiguo podría
/// volver a crear uno recién borrado.
pub fn history_lock() -> std::sync::MutexGuard<'static, ()> {
    static HISTORY: std::sync::Mutex<()> = std::sync::Mutex::new(());
    HISTORY.lock().unwrap_or_else(|e| e.into_inner())
}

/// Borra un archivo, insistiendo si otro programa lo retiene un momento. Si ya no estaba, también vale.
pub fn remove_retrying(path: &Path) -> bool {
    for _ in 0..10 {
        match fs::remove_file(path) {
            Ok(()) => return true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return true,
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(50)),
        }
    }
    false
}

/// Borra la carpeta archivo por archivo, para que uno en uso no salve a los demás; `false` si algo quedó.
/// No entra en enlaces ni uniones: los quita sin tocar a dónde apuntan.
fn clear_dir(dir: &Path) -> bool {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            clear_dir(&path);
        } else if fs::remove_file(&path).is_err() {
            let _ = fs::remove_dir(&path); // una unión o un enlace a una carpeta
        }
    }
    fs::remove_dir(dir).is_ok()
}

/// Borra todos los datos locales (ajustes, clave e historial); `false` si algo quedó.
pub fn clear_all() -> bool {
    let _history = history_lock();
    let dir = config_dir();
    let mut gone = false;
    for _ in 0..5 {
        gone = clear_dir(&dir) || !dir.exists();
        if gone {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    gone
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{temp_file, TempDir};

    #[cfg(windows)]
    #[test]
    fn a_file_in_use_does_not_keep_the_others_from_being_erased() {
        use std::os::windows::fs::OpenOptionsExt;
        let base = TempDir::new();
        let dir = base.join("datos");
        let history = dir.join("history");
        fs::create_dir_all(&history).unwrap();
        let files = ["a.json", "b.json", "c.json", "d.dañado", "e.tmp"].map(|n| history.join(n));
        for f in &files {
            fs::write(f, "x").unwrap();
        }
        fs::write(dir.join("credentials.json"), "x").unwrap();
        let mut frozen = fs::metadata(&files[4]).unwrap().permissions();
        frozen.set_readonly(true);
        fs::set_permissions(&files[4], frozen).unwrap();
        // Una unión hacia fuera: se quita, pero lo que hay al otro lado no es de la app.
        let outside = base.join("fuera");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("ajeno.txt"), "no tocar").unwrap();
        let linked = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(dir.join("union"))
            .arg(&outside)
            .output()
            .unwrap();
        assert!(linked.status.success(), "no se pudo crear la unión");

        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&files[1])
            .unwrap();
        assert!(!clear_dir(&dir), "queda un archivo en uso");
        for (i, f) in files.iter().enumerate() {
            assert_eq!(f.exists(), i == 1, "{}", f.display());
        }
        assert!(!dir.join("credentials.json").exists() && !dir.join("union").exists());
        assert!(outside.join("ajeno.txt").exists());
        drop(lock);
        assert!(clear_dir(&dir) && !dir.exists());
    }

    #[cfg(windows)]
    #[test]
    fn a_session_that_cannot_be_deleted_is_reported() {
        use std::os::windows::fs::OpenOptionsExt;
        let file = temp_file("1.json");
        fs::write(&file, "{}").unwrap();
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&file)
            .unwrap();
        assert!(!remove_retrying(&file) && file.exists());
        drop(lock);
        assert!(remove_retrying(&file) && remove_retrying(&file) && !file.exists());
    }

    #[test]
    fn without_appdata_the_data_stays_in_the_user_folder() {
        let some = |s: &str| Some(OsString::from(s));
        let home = Path::new("C:/Users/x/AppData/Roaming/copiar-config");
        assert_eq!(
            config_dir_in(some("D:/datos"), some("C:/Users/x")),
            Path::new("D:/datos/copiar-config")
        );
        assert_eq!(config_dir_in(None, some("C:/Users/x")), home);
        assert_eq!(config_dir_in(some(""), some("C:/Users/x")), home);
        assert_eq!(config_dir_in(None, None), Path::new("./copiar-config"));
    }

    #[test]
    fn a_test_never_touches_the_real_data_and_leaves_nothing_behind() {
        let data = crate::testing::app_data();
        let dir = data.dir.to_path_buf();
        assert!(dir.starts_with(std::env::temp_dir()));
        assert_eq!(config_dir(), dir);
        write_json("config.json", "x");
        assert!(dir.join("config.json").exists());
        drop(data);
        assert!(!dir.exists());
    }
}
