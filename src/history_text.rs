//! El historial contado con palabras: fechas, resumen de una sesión y su texto para copiar o guardar.
use crate::{
    clock,
    history::{Session, Summary},
    i18n::{count, Lang},
    md,
    profiles::{self, CustomProfile},
};
use std::time::{Duration, Instant};

/// "14 nov 2023 · 17:13", en la hora del equipo.
pub fn date(ms: u64, lang: Lang) -> String {
    const ES: [&str; 12] = [
        "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
    ];
    const EN: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let Some(d) = clock::local(ms) else {
        return String::new();
    };
    let months = match lang {
        Lang::Es => ES,
        Lang::En => EN,
    };
    let month = months[usize::from(d.month - 1)];
    format!("{} {month} {} · {}", d.day, d.year, time(ms))
}

pub fn time(ms: u64) -> String {
    clock::local(ms)
        .map(|d| format!("{:02}:{:02}", d.hour, d.minute))
        .unwrap_or_default()
}

/// Con qué perfil fue la sesión, y si fue una práctica: "Ventas", "Práctica: Ventas".
pub fn profile(s: &Session, profiles: &[CustomProfile], lang: Lang) -> String {
    let profile = match &s.profile {
        Some(key) => profiles::label(profiles, key, lang),
        None => lang.tr("Session").to_string(),
    };
    if s.practice.is_some() {
        return format!("{}: {profile}", lang.tr("Practice"));
    }
    profile
}

/// Quién dice lo que se oyó: en una práctica, la persona simulada.
pub fn other_side(s: &Session, lang: Lang) -> String {
    match &s.practice {
        Some(name) => format!("{name} · {}", lang.tr("AI")),
        None => lang.tr("Meeting").to_string(),
    }
}

/// "3 mensajes · 1 de pantalla · Entrevista".
pub fn preview(s: &Session, profiles: &[CustomProfile], lang: Lang) -> String {
    let mut parts = Vec::new();
    let turns = s.conversation_history.len();
    if turns > 0 {
        parts.push(count(turns, lang.tr("message"), lang.tr("messages")));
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

/// "Ventas · 14 nov 2023 · 17:13".
pub fn about(s: &Session, profiles: &[CustomProfile], lang: Lang) -> String {
    let (profile, date) = (profile(s, profiles, lang), date(s.created_at, lang));
    format!("{profile} · {date}")
}

/// La sesión como texto Markdown, lista para pegar en notas o documentos.
pub fn markdown(s: &Session, profiles: &[CustomProfile], lang: Lang) -> String {
    let about = about(s, profiles, lang);
    let mut out = match s.title() {
        Some(title) => format!("# {title}\n\n{about}\n\n"),
        None => format!("# {about}\n\n"),
    };
    if let Some(summary) = &s.summary {
        out.push_str(&summary_markdown(summary, s.practice.is_some(), lang));
    }
    for t in &s.conversation_history {
        let at = time(t.timestamp);
        if t.is_own() {
            let you = lang.tr("You");
            out.push_str(&format!("## {at} ({you})\n\n{}\n\n", t.user_said));
            continue;
        }
        let who = match &s.practice {
            Some(_) => format!(" ({})", other_side(s, lang)),
            None => String::new(),
        };
        let heard = t.transcription.trim();
        out.push_str(&format!("## {at}{who}\n\n> {heard}\n\n"));
        // Lo que nadie contestó no tiene respuesta.
        if !t.ai_response.trim().is_empty() {
            out.push_str(&format!("{}\n\n", t.ai_response.trim()));
        }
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

/// El resumen como texto Markdown, con un apartado para cada cosa.
pub fn summary_markdown(s: &Summary, practice: bool, lang: Lang) -> String {
    let mut out = format!("## {}\n\n{}\n\n", lang.tr("Summary"), s.text);
    if s.partial {
        out.push_str(&format!("{}\n\n", lang.tr(PARTIAL)));
    }
    for (title, none, items) in lists(s, practice) {
        let items: Vec<String> = items.iter().map(|item| format!("- {item}")).collect();
        let shown = if items.is_empty() {
            lang.tr(none).to_string()
        } else {
            items.join("\n")
        };
        out.push_str(&format!("## {}\n\n{shown}\n\n", lang.tr(title)));
    }
    if !s.follow_up.is_empty() {
        let title = lang.tr(FOLLOW_UP);
        out.push_str(&format!("## {title}\n\n{}\n\n", s.follow_up));
    }
    out
}

/// Claves de texto que la app muestra (se traducen en `i18n`).
pub const PARTIAL: &str =
    "The session was so long that part of the middle was left out of the summary.";
pub const FOLLOW_UP: &str = "Follow-up draft";

/// Las listas del resumen: su título, qué se lee si no hay nada y lo que hay. En una práctica son otras.
pub fn lists(s: &Summary, practice: bool) -> [(&'static str, &'static str, &[String]); 2] {
    if practice {
        return [
            (
                "What went well",
                "Nothing stood out this time.",
                &s.decisions,
            ),
            (
                "What to improve",
                "Nothing to point out this time.",
                &s.tasks,
            ),
        ];
    }
    [
        ("Decisions", "No decisions were made.", &s.decisions),
        ("Tasks", "No tasks came up.", &s.tasks),
    ]
}

/// Nombre propuesto para el archivo de la sesión: "2023-11-14 17-13 Ventas.md".
/// Empieza por la fecha: así ningún perfil puede dar un nombre reservado de Windows (CON, NUL...).
pub fn file_name(s: &Session, profiles: &[CustomProfile], lang: Lang) -> String {
    /// Sitio de sobra para reconocerlo sin acercarse al máximo de Windows (255).
    const MAX_PROFILE: usize = 60;
    let when = clock::local(s.created_at).map_or_else(
        || lang.tr("Session").to_string(),
        |d| {
            let (year, month, day) = (d.year, d.month, d.day);
            format!("{year}-{month:02}-{day:02} {:02}-{:02}", d.hour, d.minute)
        },
    );
    let allowed = profile(s, profiles, lang).replace(not_for_file_names, " ");
    let words: Vec<&str> = allowed.split_whitespace().collect();
    let short: String = words.join(" ").chars().take(MAX_PROFILE).collect();
    format!("{}.md", format!("{when} {short}").trim_end())
}

/// Lo que Windows no admite en un nombre de archivo, los caracteres invisibles, que lo falsean, y `%`: el
/// diálogo cambia `%TEMP%` por la carpeta de ese nombre y entonces rechaza el nombre.
fn not_for_file_names(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '%'
        )
        || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

/// El texto para comparar: en minúsculas y sin acentos ("Migración" y "migracion" son iguales).
/// La ñ cuenta como n, así se encuentra también desde un teclado que no la tiene.
pub fn folded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii() {
            out.push(c.to_ascii_lowercase());
            continue;
        }
        for c in c.to_lowercase() {
            out.push(match c {
                '\u{300}'..='\u{36f}' => continue, // el acento escrito como carácter aparte
                'à'..='å' => 'a',
                'ç' => 'c',
                'è'..='ë' => 'e',
                'ì'..='ï' => 'i',
                'ñ' => 'n',
                'ò'..='ö' => 'o',
                'ù'..='ü' => 'u',
                'ý' | 'ÿ' => 'y',
                other => other,
            });
        }
    }
    out
}

/// ¿Está `query`, ya pasada por `folded`, en el texto?
fn contains(text: &str, query: &str) -> bool {
    let text = folded(text);
    if text.contains(query) {
        return true;
    }
    // Las marcas de negrita, código y fórmulas no se ven: tampoco estorban al buscar una frase.
    text.contains(['*', '`', '$', '\\'])
        && md::without_latex_marks(&text)
            .replace("**", "")
            .replace('`', "")
            .contains(query)
}

/// El resumen, lo que se habló y lo que se analizó de la pantalla, tal como se ve en el detalle de la sesión.
fn said_or_seen(s: &Session, query: &str) -> bool {
    let turns = s.conversation_history.iter();
    let screens = s.screen_analysis_history.iter();
    let summary = s.summary.iter();
    turns
        .flat_map(|t| [&t.transcription, &t.ai_response, &t.user_said])
        .chain(screens.map(|a| &a.response))
        .chain(
            summary
                .clone()
                .flat_map(|s| [&s.title, &s.text, &s.follow_up]),
        )
        .chain(summary.flat_map(|s| s.decisions.iter().chain(&s.tasks)))
        .any(|text| contains(text, query))
}

/// Una búsqueda en el historial que avanza por partes: con miles de sesiones largas, leerlas todas
/// de una vez trabaría la ventana. Si la lista cambia, se empieza otra (o se avisa con `removed`).
#[derive(Default)]
pub struct Search {
    query: String,
    /// La primera sesión sin mirar.
    next: usize,
    rows: Vec<usize>,
}

impl Search {
    /// Posiciones de las sesiones que coinciden, entre las ya miradas.
    pub fn rows(&self) -> &[usize] {
        &self.rows
    }

    /// Sigue buscando `typed` durante `budget`, al menos en una sesión. Devuelve si ya terminó.
    pub fn advance(
        &mut self,
        sessions: &[Session],
        typed: &str,
        budget: Duration,
        describe: impl Fn(&Session) -> String,
    ) -> bool {
        let query = folded(typed.trim());
        if query != self.query {
            *self = Self {
                query,
                ..Default::default()
            };
        }
        let started = Instant::now();
        while let Some(session) = sessions.get(self.next) {
            if self.query.is_empty()
                || contains(&describe(session), &self.query)
                || said_or_seen(session, &self.query)
            {
                self.rows.push(self.next);
            }
            self.next += 1;
            if started.elapsed() >= budget {
                break;
            }
        }
        self.next >= sessions.len()
    }

    /// La sesión `i` ya no está en la lista: las siguientes suben un puesto.
    pub fn removed(&mut self, i: usize) {
        self.rows.retain(|&row| row != i);
        for row in self.rows.iter_mut().filter(|row| **row > i) {
            *row -= 1;
        }
        if i < self.next {
            self.next -= 1;
        }
    }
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

    fn summary() -> Summary {
        Summary {
            title: "Precio del plan".into(),
            text: "Hablaron del **precio**.".into(),
            decisions: vec!["Contratar el plan Básico".into(), "Pagar al mes".into()],
            tasks: Vec::new(),
            follow_up: "Hola, [nombre]:\nGracias.".into(),
            partial: false,
        }
    }

    #[test]
    fn a_summary_is_copied_before_the_conversation() {
        let mut s = Session::new("sales", "");
        s.add_turn("Buenos días", "");
        s.add_turn("¿Cuánto cuesta?", "Diez");
        s.summary = Some(summary());
        let at = time(s.last_updated);
        let when = date(s.created_at, Lang::Es);
        let expected = format!("# Precio del plan\n\nVentas · {when}\n\n## Resumen\n\nHablaron del **precio**.\n\n## Decisiones\n\n- Contratar el plan Básico\n- Pagar al mes\n\n## Tareas\n\nNo surgieron tareas.\n\n## Borrador de seguimiento\n\nHola, [nombre]:\nGracias.\n\n## {at}\n\n> Buenos días\n\n## {at}\n\n> ¿Cuánto cuesta?\n\nDiez\n\n");
        assert_eq!(markdown(&s, &[], Lang::Es), expected);
        s.summary.as_mut().unwrap().partial = true;
        assert!(markdown(&s, &[], Lang::En).contains(PARTIAL));
    }

    #[test]
    fn everything_in_a_summary_is_found() {
        let with_summary = Session {
            summary: Some(Summary {
                tasks: vec!["Enviar la propuesta".into()],
                ..summary()
            }),
            ..Default::default()
        };
        let sessions = [Session::default(), with_summary];
        for typed in [
            "precio del plan",
            "hablaron del precio",
            "BASICO",
            "enviar la",
            "gracias",
        ] {
            assert_eq!(found(&sessions, typed), [1], "{typed}");
        }
    }

    #[test]
    fn any_profile_gives_a_file_name_that_windows_admits() {
        let mut s = Session {
            created_at: 1_700_049_600_000,
            profile: Some("custom-1".into()),
            ..Default::default()
        };
        let named = |s: &Session, name: &str| {
            let profile = CustomProfile {
                id: "1".into(),
                name: name.into(),
                instructions: String::new(),
            };
            file_name(s, &[profile], Lang::Es)
        };
        let at = time(s.created_at).replace(':', "-");
        let day = clock::local(s.created_at).unwrap().day;
        let when = format!("2023-11-{day} {at}");
        for (name, expected) in [
            ("Año €: ¿qué?", " Año € ¿qué"),
            (r#"a<b>c:d"e/f\g|h?i*j"#, " a b c d e f g h i j"),
            (r"..\..\C:\Windows", " .. .. C Windows"),
            ("uno\n\tdos\0", " uno dos"),
            ("factura\u{202e}fdp", " factura fdp"),
            ("%TEMP% al 100 %", " TEMP al 100"),
            ("CON", " CON"),
            ("Dr. Pérez. ", " Dr. Pérez."),
            ("日本 🙂", " 日本 🙂"),
            ("***", ""),
        ] {
            assert_eq!(named(&s, name), format!("{when}{expected}.md"), "{name}");
        }
        assert!(named(&s, &"🙂".repeat(5_000)).encode_utf16().count() < 160);
        // Una fecha imposible, de un archivo editado a mano: tampoco queda un nombre reservado.
        s.created_at = u64::MAX;
        assert_eq!(named(&s, "NUL"), "Sesión NUL.md");
        s.profile = None;
        s.created_at = 1_700_049_600_000;
        assert_eq!(file_name(&s, &[], Lang::En), format!("{when} Session.md"));
    }

    #[test]
    fn what_the_person_said_is_copied_and_found_as_theirs() {
        let mut s = Session::new("sales", "");
        s.add_turn("¿Cuánto cuesta?", "Diez");
        s.add_user_words(s.last_updated, "La instalación va incluida.");
        let at = time(s.last_updated);
        let text = markdown(&s, &[], Lang::Es);
        assert!(
            text.ends_with(&format!("## {at} (Tú)\n\nLa instalación va incluida.\n\n")),
            "{text}"
        );
        assert_eq!(found(&[s, Session::default()], "INSTALACION"), [0]);
    }

    #[test]
    fn a_practice_is_never_taken_for_a_real_session() {
        let mut s = Session::new("sales", "");
        s.practice = Some("Laura".into());
        s.add_exchange("", "¿Cuánto cuesta?");
        s.add_exchange("Diez.", "¿Al mes?");
        s.summary = Some(summary());
        for lang in [Lang::Es, Lang::En] {
            let name = lang.tr("Practice");
            assert!(about(&s, &[], lang).starts_with(name));
            assert!(preview(&s, &[], lang).contains(name));
            assert!(file_name(&s, &[], lang).contains(name));
        }
        assert!(file_name(&s, &[], Lang::Es).ends_with(" Práctica Ventas.md"));
        let text = markdown(&s, &[], Lang::Es);
        assert!(text.contains("\n\nPráctica: Ventas · "), "{text}");
        assert!(
            text.contains(" (Laura · IA)\n\n> ¿Cuánto cuesta?"),
            "{text}"
        );
        assert!(text.contains(" (Tú)\n\nDiez."), "{text}");
        assert!(text.contains("## Qué fue bien\n\n- Contratar el plan Básico"));
        assert!(text.contains("## Qué mejorar") && !text.contains("## Decisiones"));
        // Se busca por lo que es.
        let sessions = [Session::new("sales", ""), s];
        let mut search = Search::default();
        let describe = |s: &Session| preview(s, &[], Lang::Es);
        search.advance(&sessions, "practica", Duration::MAX, describe);
        assert_eq!(search.rows(), [1]);
        assert_eq!(other_side(&sessions[0], Lang::Es), "Reunión");
    }

    #[test]
    fn a_date_uses_the_words_of_each_language() {
        let noon = 1_700_000_000_000; // 14 de noviembre de 2023, lejos de un cambio de mes en cualquier huso
        assert!(date(noon, Lang::Es).contains(" nov 2023 · "));
        assert!(date(noon, Lang::En).contains(" Nov 2023 · "));
    }

    /// Una sesión en la que solo se oyó `heard`.
    fn heard(heard: &str) -> Session {
        let mut s = Session::default();
        s.add_turn(heard, "");
        s
    }

    /// La búsqueda completa, de una vez.
    fn found(sessions: &[Session], typed: &str) -> Vec<usize> {
        let mut search = Search::default();
        assert!(search.advance(sessions, typed, Duration::MAX, |_| String::new()));
        search.rows().to_vec()
    }

    #[test]
    fn text_is_compared_without_case_or_accents() {
        assert_eq!(folded("¿CUÁNTO cuesta?"), "¿cuanto cuesta?");
        assert_eq!(folded("Pingüino ÀÉÎÕÚ Çà ÿ"), "pinguino aeiou ca y");
        // La ñ, compuesta o con la tilde aparte, es una n.
        assert_eq!(folded("Mañana MAN\u{303}ANA"), "manana manana");
        assert_eq!(folded("日本 Привет 🙂"), "日本 привет 🙂");
        assert_eq!(folded(""), "");
    }

    #[test]
    fn what_was_heard_answered_or_seen_is_found_but_not_what_is_not_shown() {
        let mut s = Session::new("sales", "mi contexto");
        s.add_turn("la migración", "un presupuesto");
        s.add_screen("petición".into(), "un diagrama", "modelo-x".into());
        let sessions = [Session::default(), s];
        for shown in ["migracion", "PRESUPUESTO", "Diagrama"] {
            assert_eq!(found(&sessions, shown), [1], "{shown}");
        }
        for hidden in ["contexto", "petición", "modelo-x", "migración un"] {
            assert!(found(&sessions, hidden).is_empty(), "{hidden}");
        }
    }

    #[test]
    fn special_characters_are_searched_as_they_are() {
        let sessions = [heard(r"C++ a.b (x|y)* 100 % \d [z] $5 ^ ?"), heard("aXb 5")];
        for typed in [
            "c++", "a.b", "(x|y)*", "100 %", r"\d", "[z]", "$5", "^", "?",
        ] {
            assert_eq!(found(&sessions, typed), [0], "{typed}");
        }
        assert!(found(&sessions, ".*").is_empty());
    }

    #[test]
    fn a_phrase_is_found_across_bold_and_code() {
        let sessions = [heard("Baja un **30 %** con `caché` y 2**10")];
        for typed in ["un 30 % con cache y", "**30 %**", "`caché`", "2**10"] {
            assert_eq!(found(&sessions, typed), [0], "{typed}");
        }
    }

    /// El detalle quita los delimitadores de fórmulas: la frase se busca como se lee, o como se guardó.
    #[test]
    fn a_phrase_is_found_across_formula_marks() {
        let sessions = [
            heard(r"La derivada de $x^2$ es **\(2x\)**"),
            heard(r"Queda \[y = 3\] y $$z$$ al final"),
        ];
        for (typed, row) in [
            ("la derivada de x^2 es 2x", 0),
            ("$x^2$", 0),
            (r"**\(2x\)**", 0),
            ("queda y = 3 y z al final", 1),
            (r"\[y = 3\] y $$z$$", 1),
        ] {
            assert_eq!(found(&sessions, typed), [row], "{typed}");
        }
        // Los precios y el código se ven con sus signos: sin ellos no es lo que se lee.
        let sessions = [heard("De $200 a $50 con `echo $$ fin`")];
        assert_eq!(found(&sessions, "de $200 a $50 con echo $$ fin"), [0]);
        for typed in ["de 200 a 50", "echo  fin"] {
            assert!(found(&sessions, typed).is_empty(), "{typed}");
        }
    }

    #[test]
    fn an_empty_search_finds_everything_and_spaces_around_do_not_count() {
        let sessions = [heard("hola"), Session::default()];
        assert_eq!(found(&sessions, ""), [0, 1]);
        assert_eq!(found(&sessions, "  "), [0, 1]);
        assert_eq!(found(&sessions, " hola "), [0]);
        assert!(found(&[], "hola").is_empty());
    }

    #[test]
    fn the_history_is_read_only_when_searching_and_only_once() {
        let sessions = vec![Session::default(); 10_000];
        let calls = std::cell::Cell::new(0);
        let describe = |_: &Session| {
            calls.set(calls.get() + 1);
            "12 Ene · Entrevista".to_string()
        };
        let mut search = Search::default();
        assert!(search.advance(&sessions, "", Duration::MAX, describe));
        assert_eq!((search.rows().len(), calls.get()), (10_000, 0));
        for typed in ["entrevista", "ENTREVISTA", "entrevista "] {
            assert!(search.advance(&sessions, typed, Duration::MAX, describe));
            assert_eq!((search.rows().len(), calls.get()), (10_000, 10_000));
        }
        assert!(search.advance(&sessions, "ventas", Duration::MAX, describe));
        assert!(search.rows().is_empty());
    }

    #[test]
    fn a_long_search_goes_on_in_the_next_frames() {
        let sessions = [heard("uno"), heard("dos"), heard("uno dos")];
        let mut search = Search::default();
        // Sin tiempo, cada fotograma mira una sola sesión.
        let mut step = |typed| {
            let ended = search.advance(&sessions, typed, Duration::ZERO, |_| String::new());
            (ended, search.rows().to_vec())
        };
        assert_eq!(step("uno"), (false, vec![0]));
        assert_eq!(step("uno"), (false, vec![0]));
        assert_eq!(step("uno"), (true, vec![0, 2]));
        // Al cambiar lo escrito a medias, se empieza de nuevo.
        assert_eq!(step("dos"), (false, vec![]));
        assert_eq!(step("dos"), (false, vec![1]));
    }

    #[test]
    fn a_session_deleted_halfway_does_not_skip_or_repeat_any() {
        // Se borra la sesión `gone` cuando ya se han mirado dos de cuatro.
        for gone in 0..4 {
            let mut sessions = vec![heard("a uno"), heard("dos"), heard("a tres"), heard("a")];
            let mut search = Search::default();
            for _ in 0..2 {
                search.advance(&sessions, "a", Duration::ZERO, |_| String::new());
            }
            sessions.remove(gone);
            search.removed(gone);
            assert!(search.advance(&sessions, "a", Duration::MAX, |_| String::new()));
            assert_eq!(search.rows(), found(&sessions, "a"), "borrada: {gone}");
        }
    }
}
