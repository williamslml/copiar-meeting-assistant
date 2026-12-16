//! Captura de pantalla (monitor principal) en JPEG base64, con una huella para detectar cambios.
use base64::Engine;
use image::{codecs::jpeg::JpegEncoder, imageops::FilterType, DynamicImage};

pub struct Shot {
    pub jpeg_b64: String,
    /// Huella de 64 bits de la imagen (promedio sobre 8x8): sirve para saber si la pantalla cambió.
    pub hash: u64,
}

/// Huella perceptual sencilla: reduce a 8x8 en grises y marca cada celda por encima o por debajo del promedio.
pub fn avg_hash(img: &DynamicImage) -> u64 {
    let small = img.resize_exact(8, 8, FilterType::Triangle).to_luma8();
    let mean = small.pixels().map(|p| p.0[0] as u32).sum::<u32>() / 64;
    small.pixels().enumerate().fold(0u64, |acc, (i, p)| {
        if p.0[0] as u32 >= mean {
            acc | (1u64 << i)
        } else {
            acc
        }
    })
}

/// Bits de diferencia entre dos huellas (0 = igual).
pub fn hamming(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

fn grab() -> Result<DynamicImage, String> {
    crate::platform::hidden_from_capture(grab_monitor)
}

fn grab_monitor() -> Result<DynamicImage, String> {
    let monitors = xcap::Monitor::all().map_err(|e| e.to_string())?;
    let monitor = monitors
        .iter()
        .find(|m| m.is_primary().unwrap_or(false))
        .or_else(|| monitors.first())
        .ok_or("no hay monitores")?;
    let rgba = monitor.capture_image().map_err(|e| e.to_string())?;
    Ok(DynamicImage::ImageRgba8(rgba))
}

fn encode(img: &DynamicImage, max_width: u32, quality: u8) -> Result<String, String> {
    let img = if img.width() > max_width {
        let h = (img.height() as f32 * max_width as f32 / img.width() as f32)
            .round()
            .max(1.0) as u32;
        img.resize_exact(max_width, h, FilterType::Triangle)
    } else {
        img.clone()
    };
    let rgb = img.to_rgb8();
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, quality)
        .encode_image(&rgb)
        .map_err(|e| e.to_string())?;
    Ok(base64::engine::general_purpose::STANDARD.encode(out))
}

/// Captura reducida y su huella (para los fotogramas que se envían a la sesión en vivo).
pub fn capture(max_width: u32, quality: u8) -> Result<Shot, String> {
    let img = grab()?;
    let hash = avg_hash(&img);
    Ok(Shot {
        jpeg_b64: encode(&img, max_width, quality)?,
        hash,
    })
}

/// Captura para el análisis detallado (respaldo por HTTP), con la calidad elegida en Ajustes.
pub fn capture_jpeg_b64(quality: &str) -> Result<String, String> {
    let q = match quality {
        "high" => 85,
        "low" => 40,
        _ => 60,
    };
    encode(&grab()?, 1280, q)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    fn img(f: impl Fn(u32, u32) -> u8) -> DynamicImage {
        DynamicImage::ImageRgb8(RgbImage::from_fn(64, 64, |x, y| {
            let v = f(x, y);
            Rgb([v, v, v])
        }))
    }

    #[test]
    fn same_image_same_hash_and_different_layout_differs() {
        let a = img(|x, _| if x < 32 { 255 } else { 0 });
        let b = img(|x, _| if x < 32 { 255 } else { 0 });
        let c = img(|_, y| if y < 32 { 255 } else { 0 });
        assert_eq!(hamming(avg_hash(&a), avg_hash(&b)), 0);
        assert!(hamming(avg_hash(&a), avg_hash(&c)) >= 16);
    }

    #[test]
    fn small_noise_does_not_look_like_a_change() {
        let a = img(|x, y| ((x * 3 + y * 5) % 200) as u8);
        let b = img(|x, y| (((x * 3 + y * 5) % 200) as u8).saturating_add(2));
        assert!(hamming(avg_hash(&a), avg_hash(&b)) < 6);
    }

    #[test]
    fn encodes_and_downsizes() {
        let a = img(|x, y| ((x + y) % 255) as u8);
        let small = encode(&a, 32, 60).unwrap();
        let big = encode(&a, 64, 60).unwrap();
        assert!(!small.is_empty() && small.len() <= big.len());
    }
}
