//! Captura de pantalla (monitor principal) en JPEG base64, con una huella para detectar cambios.
use base64::Engine;
use image::{codecs::jpeg::JpegEncoder, imageops::FilterType, DynamicImage};

/// Bits de diferencia (de 64) a partir de los cuales se considera que el dibujo cambió.
const CHANGE_BITS: u32 = 6;
/// Diferencia de brillo medio (de 255) que también cuenta como cambio.
const CHANGE_LIGHT: u8 = 24;
/// Miniatura para ver cambios de texto: la huella de 8x8 no distingue dos diapositivas iguales con otro texto.
const FINE: (u32, u32) = (64, 36);
/// Cambio de gris que cuenta en una celda de la miniatura, y cuántas celdas hacen falta (4 %): un reloj y
/// un cursor no llegan.
const FINE_STEP: u8 = 8;
const FINE_CELLS: usize = 96;

/// De dónde sale la imagen: `grab`, salvo en las pruebas.
pub type Grab = fn() -> Result<DynamicImage, String>;

pub struct Shot {
    pub jpeg_b64: String,
}

/// Huella de una imagen: el dibujo (cada celda de 8x8 por encima o por debajo del promedio) y el
/// brillo medio. Sin el brillo, un negro liso y un blanco liso parecerían la misma pantalla.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Print {
    pub shape: u64,
    pub light: u8,
    pub cells: [u8; (FINE.0 * FINE.1) as usize],
}

impl Print {
    /// ¿Se ve distinta de `other`?
    pub fn differs(self, other: Print) -> bool {
        hamming(self.shape, other.shape) >= CHANGE_BITS
            || self.light.abs_diff(other.light) >= CHANGE_LIGHT
            || self
                .cells
                .iter()
                .zip(&other.cells)
                .filter(|(a, b)| a.abs_diff(**b) >= FINE_STEP)
                .count()
                >= FINE_CELLS
    }
}

/// Huella perceptual sencilla: reduce a grises una miniatura y, de ella, 8x8.
pub fn fingerprint(img: &DynamicImage) -> Print {
    let fine = img.resize_exact(FINE.0, FINE.1, FilterType::Triangle);
    let small = fine.resize_exact(8, 8, FilterType::Triangle).to_luma8();
    let mut cells = [0; (FINE.0 * FINE.1) as usize];
    cells.copy_from_slice(&fine.to_luma8());
    let mean = small.pixels().map(|p| p.0[0] as u32).sum::<u32>() / 64;
    let shape = small.pixels().enumerate().fold(0u64, |acc, (i, p)| {
        if p.0[0] as u32 >= mean {
            acc | (1u64 << i)
        } else {
            acc
        }
    });
    Print {
        shape,
        light: mean as u8,
        cells,
    }
}

/// Bits de diferencia entre dos huellas (0 = igual).
pub fn hamming(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

/// Imagen del monitor principal, sin reducir ni comprimir.
pub fn grab() -> Result<DynamicImage, String> {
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

/// Reduce y comprime a JPEG base64.
pub fn encode(img: &DynamicImage, max_width: u32, quality: u8) -> Result<String, String> {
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

/// Captura reducida (la que pide la persona en la sesión en vivo).
pub fn capture(grab: Grab, max_width: u32, quality: u8) -> Result<Shot, String> {
    Ok(Shot {
        jpeg_b64: encode(&grab()?, max_width, quality)?,
    })
}

/// Calidad JPEG de lo que la persona pide analizar, según Ajustes.
pub fn quality_of(pref: &str) -> u8 {
    match pref {
        "high" => 85,
        "low" => 40,
        _ => 60,
    }
}

/// Captura para el análisis detallado (respaldo por HTTP), con la calidad elegida en Ajustes.
pub fn capture_jpeg_b64(grab: Grab, quality: &str) -> Result<String, String> {
    encode(&grab()?, 1280, quality_of(quality))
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
        assert_eq!(fingerprint(&a), fingerprint(&b));
        assert!(hamming(fingerprint(&a).shape, fingerprint(&c).shape) >= 16);
    }

    #[test]
    fn small_noise_does_not_look_like_a_change() {
        let a = img(|x, y| ((x * 3 + y * 5) % 200) as u8);
        let b = img(|x, y| (((x * 3 + y * 5) % 200) as u8).saturating_add(2));
        assert!(!fingerprint(&a).differs(fingerprint(&b)));
    }

    #[test]
    fn a_white_screen_is_a_change_from_a_black_one() {
        let flat = |v: u8| fingerprint(&img(move |_, _| v));
        assert!(flat(0).differs(flat(255)));
        assert!(flat(30).differs(flat(230)), "de un tema oscuro a uno claro");
        assert!(!flat(200).differs(flat(204)), "un matiz no es un cambio");
    }

    #[test]
    fn other_text_on_the_same_template_is_a_change_but_a_clock_is_not() {
        // Diapositiva 1920x1080: título y renglones de letra fina; `clock` añade cursor y reloj.
        let slide = |mut seed: u64, clock: bool| {
            let mut i = RgbImage::from_pixel(1920, 1080, Rgb([245, 245, 245]));
            let block = |i: &mut RgbImage, x0: u32, y0: u32, w: u32, h: u32| {
                for y in y0..y0 + h {
                    for x in x0..x0 + w {
                        i.put_pixel(x, y, Rgb([30, 30, 30]));
                    }
                }
            };
            block(&mut i, 0, 0, 1920, 100);
            for line in 0..20 {
                let mut x = 120;
                while x < 1500 {
                    seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                    let end = x + 9 * (3 + (seed >> 40) as u32 % 9);
                    for letter in (x..end).step_by(9) {
                        block(&mut i, letter, 200 + line * 32, 3, 16);
                    }
                    x = end + 18;
                }
            }
            if clock {
                block(&mut i, 900, 600, 16, 24);
                block(&mut i, 1800, 1050, 100, 24);
            }
            fingerprint(&DynamicImage::ImageRgb8(i))
        };
        assert!(slide(1, false).differs(slide(2, false)));
        assert!(!slide(1, false).differs(slide(1, true)));
    }

    #[test]
    fn the_quality_setting_changes_the_jpeg_quality() {
        assert!(quality_of("low") < quality_of("medium"));
        assert!(quality_of("medium") < quality_of("high"));
        assert_eq!(quality_of("lo que sea"), quality_of("medium"));
    }

    #[test]
    fn encodes_and_downsizes() {
        let a = img(|x, y| ((x + y) % 255) as u8);
        let small = encode(&a, 32, 60).unwrap();
        let big = encode(&a, 64, 60).unwrap();
        assert!(!small.is_empty() && small.len() <= big.len());
    }
}
