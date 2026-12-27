//! Lo que se necesita para mover cada foto: las imágenes y los puntos de los ojos y la boca.
//! Todo se mide en píxeles de la foto original.
use super::Persona;
use eframe::egui::{self, Pos2, Rect, TextureHandle, TextureId, TextureOptions, Vec2};
use image::{imageops, RgbImage, RgbaImage};
use serde::Deserialize;
use std::sync::OnceLock;

/// Un punto de la foto: x, y.
pub type Point = [f32; 2];

/// Formas de la boca, en el orden de la lámina y de `rig.json`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Closed,
    Slight,
    Mid,
    Open,
    I,
    O,
    U,
    F,
}

pub const SHAPES: usize = 8;

#[cfg(any(test, debug_assertions))]
impl Shape {
    pub const ALL: [Self; SHAPES] = [
        Self::Closed,
        Self::Slight,
        Self::Mid,
        Self::Open,
        Self::I,
        Self::O,
        Self::U,
        Self::F,
    ];
}

/// Columnas y filas de la lámina de bocas.
pub const SHEET: (usize, usize) = (4, 2);

#[derive(Deserialize)]
pub struct Rig {
    /// Lado de la foto.
    pub size: f32,
    /// De dónde a dónde llega el fondo, que es más ancho que la foto.
    pub room: [f32; 2],
    pub mouth: Mouth,
    pub eyes: Eyes,
    pub motion: Tracks,
}

#[derive(Deserialize)]
pub struct Mouth {
    /// Recorte de la foto que se cambia al hablar: izquierda, arriba, derecha y abajo.
    pub rect: [f32; 4],
    /// Puntos por fila de la malla.
    pub columns: usize,
    /// Columnas de las comisuras: entre ellas está el hueco de la boca; fuera, piel.
    pub corners: [usize; 2],
    /// Fila del borde de dentro del labio de arriba; la siguiente es la del labio de abajo.
    pub upper_lip: usize,
    /// Cuánto tapa cada punto: se desvanece hacia los bordes del recorte.
    pub opacity: Vec<f32>,
    /// Dónde está cada punto en la imagen de cada forma, y dónde se pone en pantalla.
    pub sheet: Vec<Vec<Point>>,
    pub screen: Vec<Vec<Point>>,
}

#[derive(Deserialize)]
pub struct Eyes {
    /// Recorte de la foto con los ojos cerrados.
    pub rect: [f32; 4],
    pub each: Vec<Eye>,
}

/// Los bordes de un ojo, de izquierda a derecha.
#[derive(Deserialize)]
pub struct Eye {
    pub upper: Vec<Point>,
    pub lower: Vec<Point>,
    pub closed: Vec<Point>,
}

/// Movimiento de la cabeza medido en vídeos de referencia: ocho veces por segundo, desplazamiento
/// en píxeles y giro en grados. Empieza y acaba en reposo.
#[derive(Deserialize)]
pub struct Tracks {
    pub listening: Vec<[f32; 3]>,
    pub speaking: Vec<[f32; 3]>,
}

struct Files {
    rig: &'static [u8],
    room: &'static [u8],
    figure: &'static [u8],
    mask: &'static [u8],
    mouths: &'static [u8],
    lids: &'static [u8],
}

macro_rules! files {
    ($who:literal) => {
        Files {
            rig: include_bytes!(concat!("../../assets/persona/", $who, "/rig.json")),
            room: include_bytes!(concat!("../../assets/persona/", $who, "/room.jpg")),
            figure: include_bytes!(concat!("../../assets/persona/", $who, "/figure.jpg")),
            mask: include_bytes!(concat!("../../assets/persona/", $who, "/figure-mask.png")),
            mouths: include_bytes!(concat!("../../assets/persona/", $who, "/mouths.jpg")),
            lids: include_bytes!(concat!("../../assets/persona/", $who, "/lids.jpg")),
        }
    };
}

static WOMAN: Files = files!("woman");
static MAN: Files = files!("man");

fn files(persona: Persona) -> &'static Files {
    match persona {
        Persona::Woman => &WOMAN,
        Persona::Man => &MAN,
    }
}

pub fn rig(persona: Persona) -> Option<&'static Rig> {
    static RIGS: [OnceLock<Option<Rig>>; 2] = [OnceLock::new(), OnceLock::new()];
    RIGS[persona as usize]
        .get_or_init(|| serde_json::from_slice(files(persona).rig).ok())
        .as_ref()
}

/// La imagen de la que sale cada capa.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sheet {
    Room,
    Figure,
    Mouths,
    Lids,
}

/// Las imágenes de una persona, reducidas a la escala pedida (1 es el tamaño de la foto).
pub struct Images {
    pub room: RgbaImage,
    pub figure: RgbaImage,
    pub mouths: RgbaImage,
    pub lids: RgbaImage,
}

impl Images {
    pub fn load(persona: Persona, scale: f32) -> image::ImageResult<Self> {
        let files = files(persona);
        let photo = |bytes| image::load_from_memory(bytes).map(|i| i.into_rgb8());
        let mask = image::load_from_memory(files.mask)?.into_luma8();
        let figure = photo(files.figure)?;
        // Color ya multiplicado por la opacidad: así lo espera egui, y al reducir no deja halo.
        let figure = RgbaImage::from_fn(figure.width(), figure.height(), |x, y| {
            let a = mask.get_pixel_checked(x, y).map_or(0, |p| p.0[0]);
            let c = figure.get_pixel(x, y).0;
            let by_alpha = |v: u8| ((u16::from(v) * u16::from(a) + 127) / 255) as u8;
            image::Rgba([by_alpha(c[0]), by_alpha(c[1]), by_alpha(c[2]), a])
        });
        let opaque = |photo: RgbImage| image::DynamicImage::ImageRgb8(photo).into_rgba8();
        Ok(Self {
            room: reduce(opaque(photo(files.room)?), scale),
            figure: reduce(figure, scale),
            mouths: reduce(opaque(photo(files.mouths)?), scale),
            lids: reduce(opaque(photo(files.lids)?), scale),
        })
    }
}

fn reduce(image: RgbaImage, scale: f32) -> RgbaImage {
    if scale >= 1.0 {
        return image;
    }
    let side = |v: u32| ((v as f32 * scale).round() as u32).max(1);
    let (w, h) = (side(image.width()), side(image.height()));
    imageops::resize(&image, w, h, imageops::FilterType::Triangle)
}

#[derive(Clone)]
pub struct Sheets {
    scale: f32,
    room: TextureHandle,
    figure: TextureHandle,
    mouths: TextureHandle,
    lids: TextureHandle,
}

impl Sheets {
    fn new(ctx: &egui::Context, scale: f32, images: &Images) -> Self {
        let texture = |name: &str, image: &RgbaImage| {
            let size = [image.width() as usize, image.height() as usize];
            let pixels = egui::ColorImage::from_rgba_premultiplied(size, image.as_raw());
            ctx.load_texture(format!("persona-{name}"), pixels, TextureOptions::LINEAR)
        };
        Self {
            scale,
            room: texture("room", &images.room),
            figure: texture("figure", &images.figure),
            mouths: texture("mouths", &images.mouths),
            lids: texture("lids", &images.lids),
        }
    }

    pub fn texture(&self, sheet: Sheet) -> TextureId {
        match sheet {
            Sheet::Room => self.room.id(),
            Sheet::Figure => self.figure.id(),
            Sheet::Mouths => self.mouths.id(),
            Sheet::Lids => self.lids.id(),
        }
    }
}

/// La escala de las imágenes para verlas a `needed` píxeles de pantalla por píxel de la foto. Hay
/// pocas, para no rehacerlas a cada paso cuando cambia el tamaño.
pub fn level(needed: f32) -> f32 {
    let mut scale = 1.0_f32;
    while scale / std::f32::consts::SQRT_2 >= needed.max(0.05) {
        scale /= std::f32::consts::SQRT_2;
    }
    scale
}

/// Las texturas de una persona que ya están y la escala de las que se preparan.
#[derive(Clone, Default)]
struct Shelf {
    ready: Vec<Sheets>,
    loading: Option<f32>,
}

fn shelf_id(persona: Persona) -> egui::Id {
    egui::Id::unique(("persona", persona))
}

/// Suelta la memoria de las imágenes de las dos personas, para cuando dejan de verse. Si se vuelven
/// a mostrar, se preparan otra vez.
pub fn release(ctx: &egui::Context) {
    for persona in [Persona::Woman, Persona::Man] {
        ctx.data_mut(|d| d.remove::<Shelf>(shelf_id(persona)));
    }
}

/// Las texturas de la persona, a un tamaño parecido al que se ve: una foto muy reducida al pintar
/// parpadea en los bordes finos, como el pelo. Se preparan en otro hilo, porque tardan casi un
/// segundo; mientras, sirven las de otro tamaño si las hay.
pub fn sheets(ctx: &egui::Context, persona: Persona, needed: f32) -> Option<Sheets> {
    let scale = level(needed);
    let id = shelf_id(persona);
    let (found, load) = ctx.data_mut(|d| {
        let shelf: &mut Shelf = d.get_temp_mut_or_default(id);
        if let Some(exact) = shelf.ready.iter().find(|s| s.scale == scale) {
            return (Some(exact.clone()), false);
        }
        let load = shelf.loading.is_none();
        shelf.loading = shelf.loading.or(Some(scale));
        (shelf.ready.first().cloned(), load)
    });
    if load {
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // Si las imágenes no se pueden leer, `loading` se queda puesto y no se vuelve a intentar.
            let Ok(images) = Images::load(persona, scale) else {
                return;
            };
            keep(&ctx, persona, scale, &images);
        });
    }
    found
}

/// Deja listas las imágenes recién preparadas, salvo que ya no se esperen porque se soltaron.
pub fn keep(ctx: &egui::Context, persona: Persona, scale: f32, images: &Images) {
    let sheets = Sheets::new(ctx, scale, images);
    ctx.data_mut(|d| {
        let shelf: &mut Shelf = d.get_temp_mut_or_default(shelf_id(persona));
        if shelf.loading == Some(scale) {
            // Como mucho dos tamaños a la vez: al cambiar el de la ventana, los que sobran se liberan.
            shelf.ready.insert(0, sheets);
            shelf.ready.truncate(2);
            shelf.loading = None;
        }
    });
    ctx.request_repaint();
}

pub fn rect(r: [f32; 4]) -> Rect {
    Rect::from_min_max(Pos2::new(r[0], r[1]), Pos2::new(r[2], r[3]))
}

/// Por dónde anda cada parte del cuerpo, para deformar la foto sin que se note.
pub struct Body {
    /// Centro de la cara y medio ancho y alto de la cabeza.
    pub face: Pos2,
    pub head: Vec2,
    /// Altura a la que la cabeza deja de llevar al cuello, y la de donde ya no se mueve nada con ella.
    pub chin: f32,
    pub chest: f32,
    /// Altura de las cejas.
    pub brows: f32,
}

pub fn body(persona: Persona) -> &'static Body {
    const WOMAN: Body = Body {
        face: Pos2::new(652.0, 460.0),
        head: Vec2::new(200.0, 290.0),
        chin: 700.0,
        chest: 1010.0,
        brows: 362.0,
    };
    const MAN: Body = Body {
        face: Pos2::new(640.0, 500.0),
        head: Vec2::new(215.0, 300.0),
        chin: 740.0,
        chest: 960.0,
        brows: 412.0,
    };
    match persona {
        Persona::Woman => &WOMAN,
        Persona::Man => &MAN,
    }
}
