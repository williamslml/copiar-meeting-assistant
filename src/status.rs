//! En qué está la sesión, tal como se le cuenta a la persona.
use crate::i18n::Lang;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Listening,
    Connecting,
    Connected,
    Reconnecting {
        attempt: u32,
        max: u32,
    },
    Reconnected,
    Closed,
    /// La clave no tiene búsqueda de Google: la sesión sigue sin ella.
    NoSearch,
    Sent,
    /// Qué pasó y qué hacer (clave de texto en inglés para `i18n`).
    Error(&'static str),
}

impl Status {
    pub fn text(self, lang: Lang) -> String {
        let text = match self {
            Self::Listening => lang.tr("Listening..."),
            Self::Connecting => lang.tr("Connecting..."),
            Self::Connected => lang.tr("Live session connected"),
            Self::Reconnected => lang.tr("Reconnected! Listening..."),
            Self::Closed => lang.tr("Session closed"),
            Self::NoSearch => {
                lang.tr("Google Search is not available for your key; continuing without it")
            }
            Self::Sent => lang.tr("Message sent..."),
            Self::Reconnecting { attempt, max } => {
                return format!("{} ({attempt}/{max})", lang.tr("Reconnecting..."))
            }
            Self::Error(advice) => return format!("Error: {}", lang.tr(advice)),
        };
        text.to_string()
    }

    /// ¿La sesión está conectada y atenta?
    pub fn is_ready(self) -> bool {
        matches!(self, Self::Listening | Self::Connected | Self::Reconnected)
    }

    /// ¿Algo va mal? Mientras tanto no se escucha.
    pub fn is_problem(self) -> bool {
        matches!(
            self,
            Self::Error(_) | Self::Closed | Self::Reconnecting { .. }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_is_told_in_the_interface_language() {
        let trying = Status::Reconnecting { attempt: 1, max: 3 };
        assert_eq!(trying.text(Lang::Es), "Reconectando... (1/3)");
        assert_eq!(trying.text(Lang::En), "Reconnecting... (1/3)");
        assert_eq!(Status::Listening.text(Lang::Es), "Escuchando...");
        let error = Status::Error("Something went wrong. Try again.");
        assert!(error.text(Lang::Es).starts_with("Error: Algo salió mal"));
    }
}
