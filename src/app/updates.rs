//! El aviso de versión nueva.
use super::*;
use crate::updates;

impl App {
    /// Pregunta por detrás si hay una versión más nueva. En la bienvenida aún no: así se puede desactivar antes.
    pub(super) fn check_updates(&self) {
        if !self.prefs.check_updates || self.onboarding() {
            return;
        }
        let (em, api, erased) = (self.em.clone(), self.system.releases.clone(), self.erase_no);
        self.rt.spawn(async move {
            if let Some(version) = updates::newer_than(env!("CARGO_PKG_VERSION"), &api).await {
                em.emit(Ev::NewVersion { erased, version });
            }
        });
    }

    /// La versión de la que hay que avisar: ni con la comprobación desactivada ni si ya se descartó.
    pub fn new_version(&self) -> Option<&str> {
        self.newer
            .as_deref()
            .filter(|v| self.prefs.check_updates && *v != self.prefs.dismissed_version)
    }

    pub fn open_new_version(&mut self, version: &str) {
        self.open_page(&updates::page(version));
    }

    pub fn dismiss_version(&mut self, version: String) {
        self.prefs.dismissed_version = version;
        self.save_prefs();
    }
}
