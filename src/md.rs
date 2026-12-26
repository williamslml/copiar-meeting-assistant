//! Renderizado sencillo de Markdown (títulos, listas, negritas, código) para las respuestas.
use crate::theme::Palette;
use eframe::egui::{self, text::LayoutJob, Color32, FontId, TextFormat};
use std::borrow::Cow;

#[derive(Clone, Copy)]
enum Span {
    Normal,
    Bold,
    Code,
}

/// Trozos de una línea: texto normal, **negrita** y `código`.
fn spans(text: &str) -> Vec<(Span, &str)> {
    let mut out = Vec::new();
    let (mut plain, mut at) = (0, 0); // comienzo del texto normal pendiente y posición
    while let Some(found) = text[at..].find(['*', '`']) {
        let start = at + found;
        if let Some(body) = text[start..].strip_prefix('`') {
            out.push((Span::Normal, &text[plain..start]));
            match body.find('`') {
                Some(end) => {
                    out.push((Span::Code, &body[..end]));
                    at = start + end + 2;
                }
                None => {
                    out.push((Span::Normal, body));
                    at = text.len();
                }
            }
            plain = at;
            continue;
        }
        let Some(body) = text[start..].strip_prefix("**") else {
            at = start + 1;
            continue;
        };
        // "a ** 2" y "2**10" son operadores, no negrita.
        let before = text[..start].chars().next_back();
        let after = body.chars().next();
        let inside_a_word =
            before.is_some_and(char::is_alphanumeric) && after.is_some_and(char::is_alphanumeric);
        if inside_a_word || after.is_none_or(char::is_whitespace) {
            at = start + 2;
            continue;
        }
        out.push((Span::Normal, &text[plain..start]));
        let close = body
            .match_indices("**")
            .map(|(i, _)| i)
            .find(|&i| !body[..i].ends_with(char::is_whitespace) && i > 0);
        match close {
            Some(end) => {
                out.push((Span::Bold, &body[..end]));
                at = start + end + 4;
            }
            None => {
                out.push((Span::Normal, body)); // negrita a medio escribir
                at = text.len();
            }
        }
        plain = at;
    }
    out.push((Span::Normal, &text[plain..]));
    out
}

fn inline(job: &mut LayoutJob, text: &str, size: f32, p: &Palette, base: Color32) {
    let normal = TextFormat {
        font_id: FontId::proportional(size),
        color: base,
        ..Default::default()
    };
    let bold = TextFormat {
        font_id: FontId::proportional(size),
        color: p.accent,
        ..Default::default()
    };
    let code = TextFormat {
        font_id: FontId::monospace(size * 0.9),
        color: p.text,
        background: p.elevated,
        ..Default::default()
    };
    for (span, part) in spans(text) {
        if part.is_empty() {
            continue;
        }
        let format = match span {
            Span::Normal => &normal,
            Span::Bold => &bold,
            Span::Code => &code,
        };
        job.append(part, 0.0, format.clone());
    }
}

/// Una línea ```así``` es código que abre y cierra ahí mismo.
fn one_line_code(line: &str) -> Option<&str> {
    line.trim()
        .strip_prefix("```")?
        .strip_suffix("```")
        .filter(|code| !code.is_empty())
}

/// Texto de un título ("#" a "######" seguido de espacio).
fn heading(line: &str) -> Option<&str> {
    let text = line.trim_start_matches('#');
    let hashes = line.len() - text.len();
    text.strip_prefix(' ').filter(|_| (1..=6).contains(&hashes))
}

/// Parte el texto en trozos (¿es código?, trozo): bloques ``` y tramos `entre acentos graves`.
fn split_code(text: &str) -> Vec<(bool, &str)> {
    let mut parts = Vec::new();
    let mut fenced = false;
    for line in text.split_inclusive('\n') {
        if one_line_code(line).is_some() {
            parts.push((true, line));
            continue;
        }
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            parts.push((true, line));
            continue;
        }
        if fenced {
            parts.push((true, line));
            continue;
        }
        let mut rest = line;
        // Un acento sin pareja es texto normal.
        while let Some(open) = rest.find('`') {
            let Some(len) = rest[open + 1..].find('`') else {
                break;
            };
            let end = open + len + 2;
            parts.push((false, &rest[..open]));
            parts.push((true, &rest[open..end]));
            rest = &rest[end..];
        }
        parts.push((false, rest));
    }
    parts
}

/// Quita los delimitadores de fórmulas que a veces manda el modelo (esta vista no dibuja LaTeX).
/// El código se deja tal cual: ahí `$` y `\(` significan otra cosa.
pub fn without_latex_marks(text: &str) -> Cow<'_, str> {
    if !text.contains(['$', '\\']) {
        return Cow::Borrowed(text);
    }
    let parts: Vec<(bool, String)> = split_code(text)
        .into_iter()
        .map(|(code, part)| {
            if code {
                return (true, part.to_string());
            }
            let clean = part
                .replace("\\(", "")
                .replace("\\)", "")
                .replace("\\[", "")
                .replace("\\]", "")
                .replace("$$", "");
            (false, clean)
        })
        .collect();
    let prose = || parts.iter().filter(|p| !p.0).map(|p| p.1.as_str());
    // "$x = 2$" es una fórmula; "$200" es dinero y se deja.
    let formulas = prose().map(|p| p.matches('$').count()).sum::<usize>() >= 2
        && !prose().any(|p| {
            p.split('$')
                .skip(1)
                .any(|x| x.starts_with(|c: char| c.is_ascii_digit()))
        });
    parts
        .into_iter()
        .map(|(code, part)| {
            if formulas && !code {
                part.replace('$', "")
            } else {
                part
            }
        })
        .collect::<String>()
        .into()
}

fn code_block(ui: &mut egui::Ui, code: &str, size: f32, p: &Palette) {
    egui::Frame::NONE
        .fill(p.elevated)
        .corner_radius(6.0)
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new(code).monospace().size(size * 0.9));
        });
}

pub fn show(ui: &mut egui::Ui, text: &str, size: f32, p: &Palette) {
    let text = &without_latex_marks(text);
    let mut in_code = false;
    let mut code_buf = String::new();
    for line in text.lines() {
        if let Some(code) = one_line_code(line).filter(|_| !in_code) {
            code_block(ui, code, size, p);
            continue;
        }
        if line.trim_start().starts_with("```") {
            if in_code {
                code_block(ui, code_buf.trim_end(), size, p);
                code_buf.clear();
            }
            in_code = !in_code;
            continue;
        }
        if in_code {
            code_buf.push_str(line);
            code_buf.push('\n');
            continue;
        }
        let trimmed = line.trim_start();
        let mut job = LayoutJob::default();
        job.wrap.max_width = ui.available_width();
        if let Some(h) = heading(trimmed) {
            inline(&mut job, h, size * 1.15, p, p.accent);
        } else if let Some(b) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            inline(&mut job, &format!("•  {b}"), size, p, p.text);
        } else if trimmed.is_empty() {
            ui.add_space(size * 0.4);
            continue;
        } else {
            inline(&mut job, line, size, p, p.text);
        }
        ui.label(job);
    }
    if in_code && !code_buf.is_empty() {
        ui.label(
            egui::RichText::new(code_buf.trim_end())
                .monospace()
                .size(size * 0.9),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Los textos que acaban en pantalla, uno por párrafo.
    fn rendered(text: &str) -> Vec<String> {
        fn collect(shape: &egui::Shape, out: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
                egui::Shape::Vec(list) => list.iter().for_each(|s| collect(s, out)),
                _ => {}
            }
        }
        let ctx = egui::Context::default();
        let p = crate::theme::palette("dark");
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| show(ui, text, 14.0, &p));
        output.textures_delta.clear(); // sin ventana no hay dónde cargar las fuentes
        let mut out = Vec::new();
        output
            .shapes
            .iter()
            .for_each(|s| collect(&s.shape, &mut out));
        out
    }

    #[test]
    fn power_operators_are_not_read_as_bold() {
        assert_eq!(rendered("a ** 2 + b ** 2"), ["a ** 2 + b ** 2"]);
        assert_eq!(rendered("2**10 y 3**2"), ["2**10 y 3**2"]);
        assert_eq!(rendered("Es **muy** claro"), ["Es muy claro"]);
        // Una negrita a medio escribir no enseña los asteriscos.
        assert_eq!(rendered("**Resum"), ["Resum"]);
    }

    #[test]
    fn a_code_fence_on_one_line_keeps_its_content_and_closes_itself() {
        assert_eq!(rendered("```SELECT 1```\n**fin**"), ["SELECT 1", "fin"]);
    }

    #[test]
    fn deeper_headings_lose_their_hashes() {
        assert_eq!(rendered("#### Título"), ["Título"]);
        assert_eq!(rendered("#hashtag"), ["#hashtag"]);
    }

    #[test]
    fn formula_marks_are_removed_but_prices_are_kept() {
        assert_eq!(
            without_latex_marks("Resolver $x^2 - 5x + 6 = 0$ y \\(3x^2\\)"),
            "Resolver x^2 - 5x + 6 = 0 y 3x^2"
        );
        assert_eq!(
            without_latex_marks("Cuesta $200 y ahorra $50"),
            "Cuesta $200 y ahorra $50"
        );
    }

    #[test]
    fn code_is_never_touched_by_the_formula_cleanup() {
        for code in [
            "```bash\necho $HOME $USER\n```",
            "Usa `\\(a\\)` y `echo $$` en la terminal",
            "```\nre = r\"\\[0-9\\]\"\n```\nListo.",
        ] {
            assert_eq!(without_latex_marks(code), code);
        }
        // Fuera del código se sigue limpiando aunque haya código al lado.
        assert_eq!(
            without_latex_marks("Si $x$ es par, usa `$PATH` y $y$."),
            "Si x es par, usa `$PATH` y y."
        );
    }
}
