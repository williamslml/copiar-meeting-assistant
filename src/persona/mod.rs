//! La persona animada del modo práctica: una foto que habla, escucha y parpadea.
//! Son dos personas inventadas, generadas con IA; las imágenes están en `assets/persona/`.
mod compose;
mod lips;
mod motion;
mod rig;
mod sound;
#[cfg(test)]
mod tests;

pub use lips::{around, Lips};
pub use rig::release;
#[cfg(debug_assertions)]
pub use rig::Shape;

use crate::i18n::Lang;
use eframe::egui::{self, Color32, Rect, Vec2};
use std::time::Duration;

/// Cada cuánto se repinta mientras se mueve: unos 30 fotogramas por segundo.
pub const FRAME: Duration = Duration::from_millis(33);

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Persona {
    Woman,
    Man,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Activity {
    Listening,
    Speaking,
}

impl Activity {
    pub fn text(self, lang: Lang) -> String {
        let doing = match self {
            Self::Speaking => lang.tr("Speaking"),
            Self::Listening => lang.tr("Listening"),
        };
        format!("{doing}.")
    }
}

/// Todo lo que decide cómo se ve la persona en un instante.
#[derive(Clone, Copy, Debug)]
pub struct Scene {
    pub persona: Persona,
    pub activity: Activity,
    /// La boca, que sigue a la voz con [`Lips::follow`].
    pub lips: Lips,
    /// Segundos del reloj de la interfaz.
    pub time: f64,
    /// Windows pide reducir las animaciones: se queda quieta.
    pub reduced: bool,
}

/// Texto para lectores de pantalla y para el ratón: quién es y qué hace, o qué pasa con la llamada.
pub fn description(persona: Persona, doing: &str, lang: Lang) -> String {
    let who = match persona {
        Persona::Woman => lang.tr("A woman simulated by AI: not a real person."),
        Persona::Man => lang.tr("A man simulated by AI: not a real person."),
    };
    format!("{who} {doing}")
}

/// La persona en ese recuadro, con su texto descriptivo, que acaba en `doing`. Mientras se mueve, pide el
/// fotograma siguiente.
pub fn show(
    ui: &mut egui::Ui,
    rect: Rect,
    scene: &Scene,
    doing: &str,
    lang: Lang,
) -> egui::Response {
    let label = description(scene.persona, doing, lang);
    // Un recuadro sin medidas no ocupa sitio ni se dibuja.
    let rect = if rect.is_finite() && rect.is_positive() {
        rect
    } else {
        Rect::from_min_size(ui.max_rect().min, Vec2::ZERO)
    };
    let response = ui.allocate_rect(rect, egui::Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, label.as_str()));
    if ui.is_rect_visible(rect) {
        paint(ui.painter(), rect, scene);
        if !scene.reduced {
            ui.ctx().request_repaint_after(FRAME);
        }
    }
    response.on_hover_text(label)
}

/// Pinta la persona dentro del recuadro, sin salirse de él.
pub fn paint(painter: &egui::Painter, rect: Rect, scene: &Scene) {
    let Some(rig) = rig::rig(scene.persona) else {
        return;
    };
    let Some(view) = compose::View::of(rect, rig) else {
        return;
    };
    let needed = view.scale * painter.ctx().pixels_per_point();
    let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    let Some(sheets) = rig::sheets(painter.ctx(), scene.persona, needed) else {
        // Hasta que están las imágenes, el gris claro de la habitación.
        painter.rect_filled(rect, 0.0, Color32::from_gray(215));
        return;
    };
    for layer in compose::layers(rig, &view, &motion::pose(scene, rig)) {
        painter.add(egui::Shape::mesh(egui::Mesh {
            texture_id: sheets.texture(layer.sheet),
            ..layer.mesh
        }));
    }
}

/// Redondea las esquinas del recuadro tapándolas con el color de alrededor: una malla no se puede
/// recortar en curva.
pub fn round_corners(painter: &egui::Painter, rect: Rect, radius: f32, around: Color32) {
    // El trazo por fuera del borde redondeado cubre justo las esquinas; lo demás lo quita el recorte.
    painter.with_clip_rect(rect).rect_stroke(
        rect,
        radius,
        egui::Stroke::new(radius * 0.5, around),
        egui::StrokeKind::Outside,
    );
}
