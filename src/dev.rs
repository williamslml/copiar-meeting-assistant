//! Ayudas para revisar la app mientras se desarrolla.

/// Variables para revisar la interfaz (capturas, datos de ejemplo). En la versión final no existen.
pub fn dev_var(name: &str) -> Option<String> {
    if cfg!(debug_assertions) {
        std::env::var(name).ok()
    } else {
        None
    }
}
