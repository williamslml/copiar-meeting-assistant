//! El historial contado con palabras: fechas, resumen de una sesión y su texto para copiar.
use crate::{
    history::Session,
    i18n::Lang,
    profiles::{self, CustomProfile},
};
use chrono::{DateTime, Datelike, Local, TimeZone, Timelike};

fn local(ms: u64) -> Option<DateTime<Local>> {
    Local.timestamp_millis_opt(ms as i64).single()
}

/// "14 nov 2023 · 17:13", en la hora del equipo.
pub fn date(ms: u64, lang: Lang) -> String {
    const ES: [&str; 12] = [
        "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
    ];
    const EN: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let Some(d) = local(ms) else {
        return String::new();
    };
    let months = match lang {
        Lang::Es => ES,
        Lang::En => EN,
    };
    let month = months[d.month0() as usize];
    format!("{} {month} {} · {}", d.day(), d.year(), time(ms))
}

pub fn time(ms: u64) -> String {
    local(ms)
        .map(|d| format!("{:02}:{:02}", d.hour(), d.minute()))
        .unwrap_or_default()
}

/// Con qué perfil fue la sesión.
pub fn profile(s: &Session, profiles: &[CustomProfile], lang: Lang) -> String {
    match &s.profile {
        Some(key) => profiles::label(profiles, key, lang),
        None => lang.tr("Session").to_string(),
    }
}

/// "3 mensajes · 1 de pantalla · Entrevista".
pub fn preview(s: &Session, profiles: &[CustomProfile], lang: Lang) -> String {
    let mut parts = Vec::new();
    let turns = s.conversation_history.len();
    if turns > 0 {
        parts.push(lang.count(turns, ("mensaje", "mensajes"), ("message", "messages")));
    }
    let screens = s.screen_analysis_history.len();
    if screens > 0 {
        parts.push(lang.tr("{n} screen").replace("{n}", &screens.to_string()));
    }
    if s.profile.is_some() {
        parts.push(profile(s, profiles, lang));
    }
    if parts.is_empty() {
        return lang.tr("Empty session").to_string();
    }
    parts.join(" · ")
}

/// La sesión como texto Markdown, lista para pegar en notas o documentos.
pub fn markdown(s: &Session, profiles: &[CustomProfile], lang: Lang) -> String {
    let mut out = format!(
        "# {} · {}\n\n",
        profile(s, profiles, lang),
        date(s.created_at, lang)
    );
    for t in &s.conversation_history {
        out.push_str(&format!(
            "## {}\n\n> {}\n\n{}\n\n",
            time(t.timestamp),
            t.transcription.trim(),
            t.ai_response.trim()
        ));
    }
    for a in &s.screen_analysis_history {
        out.push_str(&format!(
            "## {} ({})\n\n{}\n\n",
            time(a.timestamp),
            lang.tr("Screen"),
            a.response.trim()
        ));
    }
    out
}

/// Posiciones de las sesiones que coinciden con la búsqueda. Sin búsqueda no se describe ninguna.
pub fn matching(
    sessions: &[Session],
    query: &str,
    describe: impl Fn(&Session) -> String,
) -> Vec<usize> {
    (0..sessions.len())
        .filter(|&i| query.is_empty() || describe(&sessions[i]).to_lowercase().contains(query))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_is_copied_as_markdown() {
        let mut s = Session::new("sales", "");
        s.add_turn(" ¿Cuánto cuesta? ", "**Diez**\n");
        s.add_screen("Pantalla".into(), "Una tabla", "m".into());
        let at = time(s.last_updated);
        let expected = format!(
            "## {at}\n\n> ¿Cuánto cuesta?\n\n**Diez**\n\n## {at} (Pantalla)\n\nUna tabla\n\n"
        );
        let text = markdown(&s, &[], Lang::Es);
        assert!(text.starts_with("# Ventas · "), "{text}");
        assert!(text.ends_with(&expected), "{text}");
    }

    #[test]
    fn a_date_uses_the_words_of_each_language() {
        let noon = 1_700_000_000_000; // 14 de noviembre de 2023, a mediodía en cualquier huso
        assert!(date(noon, Lang::Es).contains(" nov 2023 · "));
        assert!(date(noon, Lang::En).contains(" Nov 2023 · "));
    }

    #[test]
    fn the_history_is_only_described_when_searching() {
        let sessions = vec![Session::default(); 10_000];
        let calls = std::cell::Cell::new(0);
        let describe = |_: &Session| {
            calls.set(calls.get() + 1);
            "12 Ene · Entrevista".to_string()
        };
        assert_eq!(matching(&sessions, "", describe).len(), 10_000);
        assert_eq!(calls.get(), 0);
        assert_eq!(matching(&sessions, "entrevista", describe).len(), 10_000);
        assert!(matching(&sessions, "ventas", describe).is_empty());
    }
}
