//! Apoyo para las pruebas: carpetas temporales que se borran solas y datos separados de los de la persona.
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Carpeta temporal propia, que se borra al terminar la prueba.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("copiar-test-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Deref for TempDir {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Ruta de un archivo dentro de su propia carpeta temporal.
pub struct TempFile {
    path: PathBuf,
    _dir: TempDir,
}

pub fn temp_file(name: &str) -> TempFile {
    let dir = TempDir::new();
    TempFile {
        path: dir.join(name),
        _dir: dir,
    }
}

impl Deref for TempFile {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<Path> for TempFile {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

static DATA_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Datos de la app para una prueba. Mientras vive, las demás pruebas que los usan esperan.
pub struct AppData {
    pub dir: TempDir,
    _turn: MutexGuard<'static, ()>,
}

pub fn app_data() -> AppData {
    static TURN: Mutex<()> = Mutex::new(());
    let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let dir = TempDir::new();
    *DATA_DIR.lock().unwrap_or_else(PoisonError::into_inner) = Some(dir.to_path_buf());
    AppData { dir, _turn: turn }
}

impl Drop for AppData {
    fn drop(&mut self) {
        *DATA_DIR.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

/// La carpeta de datos de la prueba en curso. Sin `app_data()` falla: nunca se usan los datos reales.
pub fn data_dir() -> PathBuf {
    DATA_DIR
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .expect("esta prueba toca los datos de la app: debe empezar con testing::app_data()")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_never_touches_the_real_data_and_leaves_nothing_behind() {
        let data = app_data();
        let dir = data.dir.to_path_buf();
        assert!(dir.starts_with(std::env::temp_dir()));
        assert_eq!(crate::store::config_dir(), dir);
        crate::store::save_config(&crate::store::Config::default());
        assert!(dir.join("config.json").exists());
        drop(data);
        assert!(!dir.exists());
    }
}
