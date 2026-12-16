//! Renderizado sencillo de Markdown (títulos, listas, negritas, código) para las respuestas.
use crate::theme::Palette;
use eframe::egui::{self, text::LayoutJob, Color32, FontId, TextFormat};

fn inline(job: &mut LayoutJob, text: &str, size: f32, p: &Palette, base: Color32) {
    let normal = TextFormat {
        font_id: FontId::proportional(size),
        color: base,
        ..Default::default()
    };
    let bold = TextFormat {
        font_id: FontId::proportional(size),
        color: p.accent,
        underline: egui::Stroke::NONE,
        ..Default::default()
    };
    let code = TextFormat {
        font_id: FontId::monospace(size * 0.9),
        color: p.text,
        background: p.elevated,
        ..Default::default()
    };
    let mut rest = text;
    while !rest.is_empty() {
        let b = rest.find("**");
        let c = rest.find('`');
        match (b, c) {
            (Some(bi), ci) if ci.is_none_or(|ci| bi < ci) => {
                job.append(&rest[..bi], 0.0, normal.clone());
                let after = &rest[bi + 2..];
                if let Some(end) = after.find("**") {
                    job.append(&after[..end], 0.0, bold.clone());
                    rest = &after[end + 2..];
                } else {
                    job.append(after, 0.0, normal.clone());
                    rest = "";
                }
            }
            (_, Some(ci)) => {
                job.append(&rest[..ci], 0.0, normal.clone());
                let after = &rest[ci + 1..];
                if let Some(end) = after.find('`') {
                    job.append(&after[..end], 0.0, code.clone());
                    rest = &after[end + 1..];
                } else {
                    job.append(after, 0.0, normal.clone());
                    rest = "";
                }
            }
            _ => {
                job.append(rest, 0.0, normal.clone());
                rest = "";
            }
        }
    }
}

/// Quita los delimitadores de fórmulas que a veces manda el modelo (esta vista no dibuja LaTeX).
fn without_latex_marks(text: &str) -> String {
    let mut out = text
        .replace("\\(", "")
        .replace("\\)", "")
        .replace("\\[", "")
        .replace("\\]", "")
        .replace("$$", "");
    // "$x = 2$" es una fórmula; "$200" es dinero y se deja.
    if out.matches('$').count() >= 2
        && !out
            .split('$')
            .skip(1)
            .any(|part| part.starts_with(|c: char| c.is_ascii_digit()))
    {
        out = out.replace('$', "");
    }
    out
}

pub fn show(ui: &mut egui::Ui, text: &str, size: f32, p: &Palette) {
    let text = &without_latex_marks(text);
    let mut in_code = false;
    let mut code_buf = String::new();
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            if in_code {
                egui::Frame::NONE
                    .fill(p.elevated)
                    .corner_radius(6.0)
                    .inner_margin(8.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            egui::RichText::new(code_buf.trim_end())
                                .monospace()
                                .size(size * 0.9),
                        );
                    });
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
        if let Some(h) = trimmed
            .strip_prefix("### ")
            .or_else(|| trimmed.strip_prefix("## "))
            .or_else(|| trimmed.strip_prefix("# "))
        {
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
}
