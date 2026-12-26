//! Las claves de una sesión: cuál está en uso y cuál le sigue cuando falla.
use super::SessionParams;
use std::time::Duration;

/// Cuánto se salta una clave sin cuota: si el límite era por minuto, vuelve a servir.
pub const QUOTA_PAUSE: Duration = Duration::from_secs(60);
/// Una clave que Google no acepta no se vuelve a probar en toda la sesión.
pub const REFUSED_PAUSE: Duration = Duration::from_secs(24 * 60 * 60);

/// Otra clave, con el modelo que le toca.
#[derive(Clone, Default)]
pub struct Spare {
    pub name: String,
    pub api_key: String,
    pub model: String,
}

/// Las claves de la sesión: la principal y las de repuesto, con la que está en uso.
pub struct Keys {
    all: Vec<Spare>,
    pub active: usize,
    /// Hasta cuándo se salta cada una.
    blocked: Vec<Option<tokio::time::Instant>>,
    /// Cuáles llegaron a conectar alguna vez.
    pub connected: Vec<bool>,
    /// Instrucciones y búsqueda de partida: una clave sin búsqueda no se la quita a las demás.
    system_prompt: String,
    google_search: bool,
}

impl Keys {
    pub fn new(p: &SessionParams) -> Self {
        let main = Spare {
            name: String::new(),
            api_key: p.api_key.clone(),
            model: p.model.clone(),
        };
        let all: Vec<Spare> = std::iter::once(main).chain(p.spares.clone()).collect();
        let blocked = vec![None; all.len()];
        let connected = vec![false; all.len()];
        Self {
            all,
            active: 0,
            blocked,
            connected,
            system_prompt: p.system_prompt.clone(),
            google_search: p.google_search,
        }
    }

    /// Aparta la clave en uso y pone en `p` la siguiente libre. Devuelve su nombre, o `None` si no queda ninguna.
    pub fn switch(&mut self, p: &mut SessionParams, pause: Duration) -> Option<String> {
        let now = tokio::time::Instant::now();
        self.blocked[self.active] = Some(now + pause);
        self.active = next_key(&self.blocked, self.active, now)?;
        let key = self.all[self.active].clone();
        p.api_key = key.api_key;
        p.model = key.model;
        p.system_prompt.clone_from(&self.system_prompt);
        p.google_search = self.google_search;
        Some(key.name)
    }
}

/// La siguiente clave por orden, dando la vuelta, que no esté apartada.
fn next_key(
    blocked: &[Option<tokio::time::Instant>],
    active: usize,
    now: tokio::time::Instant,
) -> Option<usize> {
    (1..blocked.len())
        .map(|step| (active + step) % blocked.len())
        .find(|&i| blocked[i].is_none_or(|until| until <= now))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_free_key_is_taken_in_order_and_around() {
        let now = tokio::time::Instant::now();
        let later = Some(now + QUOTA_PAUSE);
        assert_eq!(next_key(&[later], 0, now), None);
        assert_eq!(next_key(&[later, None, None], 0, now), Some(1));
        assert_eq!(next_key(&[None, later, later], 1, now), Some(0));
        assert_eq!(
            next_key(&[later, later, None, later, None], 3, now),
            Some(4)
        );
        assert_eq!(next_key(&[later; 5], 2, now), None);
        // Pasado el minuto, la que se agotó vuelve a entrar.
        assert_eq!(next_key(&[later, later], 1, now + QUOTA_PAUSE), Some(0));
    }
}
