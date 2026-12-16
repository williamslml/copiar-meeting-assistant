//! El logo se dibuja como rectángulos a partir de los SVG (assets/logo-dark.svg y logo-light.svg),
//! sin fondo y sin suavizar.
use eframe::egui::{Color32, Painter, Pos2, Rect, Vec2};

const DARK: &str = include_str!("../assets/logo-dark.svg");
const LIGHT: &str = include_str!("../assets/logo-light.svg");

/// Límite vertical entre el dibujo (cara) y la tipografía.
const WORDMARK_FROM_Y: f32 = 320.0;

pub struct Logo {
    rects: Vec<Rect>, // trazo claro, para fondo oscuro; en coordenadas del SVG
    light: Vec<Rect>, // trazo oscuro, para fondo claro
}

#[derive(Clone, Copy)]
pub enum Part {
    Full,
    Wordmark,
}

fn parse(svg: &str) -> Vec<Rect> {
    let d = svg
        .split(" d=\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .unwrap_or("");
    let mut rects = Vec::new();
    for seg in d.split('M').skip(1) {
        // "x yhwv2h-wz"
        let Some((xy, rest)) = seg.split_once('h') else {
            continue;
        };
        let mut it = xy.split_whitespace();
        let (Some(x), Some(y)) = (it.next(), it.next()) else {
            continue;
        };
        let Some((w, _)) = rest.split_once('v') else {
            continue;
        };
        if let (Ok(x), Ok(y), Ok(w)) = (x.parse::<f32>(), y.parse::<f32>(), w.parse::<f32>()) {
            rects.push(Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, 2.0)));
        }
    }
    rects
}

impl Logo {
    pub fn load() -> Self {
        Self {
            rects: parse(DARK),
            light: parse(LIGHT),
        }
    }

    fn selected(&self, part: Part) -> impl Iterator<Item = &Rect> {
        self.rects.iter().filter(move |r| match part {
            Part::Full => true,
            Part::Wordmark => r.min.y >= WORDMARK_FROM_Y,
        })
    }

    pub fn bounds(&self, part: Part) -> Rect {
        let mut it = self.selected(part);
        let first = it.next().copied().unwrap_or(Rect::ZERO);
        it.fold(first, |acc, r| acc.union(*r))
    }

    /// Dibuja el logo ajustado al ancho dado, centrado en `center_x`. Devuelve el alto usado.
    pub fn paint(
        &self,
        painter: &Painter,
        top_center: Pos2,
        width: f32,
        part: Part,
        color: Color32,
    ) -> f32 {
        let b = self.bounds(part);
        let scale = width / b.width();
        let origin = Pos2::new(top_center.x - width / 2.0, top_center.y);
        let ppp = painter.ctx().pixels_per_point();
        // Con tinta oscura (tema claro) se usa el dibujo hecho para fondo claro.
        let dark_ink = u32::from(color.r()) + u32::from(color.g()) + u32::from(color.b()) < 384;
        let rects = if dark_ink { &self.light } else { &self.rects };
        let shown = rects.iter().filter(|r| match part {
            Part::Full => true,
            Part::Wordmark => r.min.y >= WORDMARK_FROM_Y,
        });
        for r in shown {
            let min = origin + (r.min - b.min) * scale;
            let max = origin + (r.max - b.min) * scale;
            // alinear a píxeles físicos para que los bordes queden nítidos
            let snap = |v: f32| (v * ppp).round() / ppp;
            let rr = Rect::from_min_max(
                Pos2::new(snap(min.x), snap(min.y)),
                Pos2::new(
                    snap(max.x).max(snap(min.x) + 1.0 / ppp),
                    snap(max.y).max(snap(min.y) + 1.0 / ppp),
                ),
            );
            painter.rect_filled(rr, 0.0, color);
        }
        b.height() * scale
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_original_svg() {
        let logo = Logo::load();
        assert!(
            logo.rects.len() > 600,
            "se esperaban cientos de rectángulos, hay {}",
            logo.rects.len()
        );
        assert!(logo.light.len() > 600, "falta el dibujo para fondo claro");
        let full = logo.bounds(Part::Full);
        let word = logo.bounds(Part::Wordmark);
        assert!(full.width() > 300.0 && full.height() > 300.0);
        assert!(word.height() < 100.0 && word.min.y >= WORDMARK_FROM_Y);
    }
}
