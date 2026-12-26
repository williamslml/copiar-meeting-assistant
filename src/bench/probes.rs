//! Lo que se le pregunta a cada modelo y las respuestas que valen.
use base64::Engine;

/// Pregunta hablada en español: "¿Cuánto es doce más treinta?" (voz de Windows).
const QUESTION_WAV: &[u8] = include_bytes!("../../assets/bench-question.wav");

/// Las muestras de la pregunta hablada.
pub fn spoken_question() -> &'static [u8] {
    crate::audio::wav_samples(QUESTION_WAV).unwrap_or_default()
}

fn normalize(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            other => other,
        })
        .collect()
}

pub fn answered(reply: &str, accepted: &[&str]) -> bool {
    let reply = normalize(reply);
    accepted.iter().any(|a| reply.contains(a))
}

/// Imagen de prueba: un cuadrado rojo.
pub fn red_jpeg() -> String {
    let img = image::RgbImage::from_pixel(320, 240, image::Rgb([220, 20, 20]));
    let mut out = std::io::Cursor::new(Vec::new());
    let _ = img.write_to(&mut out, image::ImageFormat::Jpeg);
    base64::engine::general_purpose::STANDARD.encode(out.into_inner())
}

pub enum Probe {
    Text {
        prompt: &'static str,
        image: bool,
        accepted: &'static [&'static str],
    },
    Audio {
        accepted: &'static [&'static str],
    },
}

pub const PROBES: [Probe; 4] = [
    Probe::Text { prompt: "Responde solo con el número: ¿cuánto es 17 + 26?", image: false, accepted: &["43", "cuarenta y tres"] },
    Probe::Text { prompt: "Texto: 'La reunión pasó del martes al viernes a las 3'. ¿Qué día es ahora la reunión? Responde con una palabra.", image: false, accepted: &["viernes"] },
    Probe::Text { prompt: "¿De qué color es la imagen que ves? Responde con una palabra.", image: true, accepted: &["rojo", "roja", "red"] },
    Probe::Audio { accepted: &["42", "cuarenta y dos"] },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spoken_question_has_audio() {
        assert!(
            spoken_question().len() > 24_000,
            "al menos medio segundo de audio"
        );
    }
}
