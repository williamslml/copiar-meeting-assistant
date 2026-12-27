//! Compone la figura con mallas: el fondo quieto y, encima, la persona deformada según su postura,
//! con la boca y los párpados que tocan.
use super::motion::Pose;
use super::rig::{self, Body, Eye, Point, Rig, Shape, Sheet, SHAPES, SHEET};
use eframe::egui::{Color32, Mesh, Pos2, Rect, Vec2};

/// Por debajo de esto una forma no se ve y no se pinta.
const TRACE: f32 = 0.004;
/// Lo que se desvanece el borde de un párpado, en píxeles de la foto.
const SOFT: f32 = 3.0;
/// Celdas por lado de la malla del cuerpo.
const GRID: usize = 36;

pub struct Layer {
    pub sheet: Sheet,
    pub mesh: Mesh,
}

/// Qué parte de la escena se ve en el recuadro y a qué tamaño.
#[derive(Clone, Copy, Debug)]
pub struct View {
    /// Esquina de arriba a la izquierda de lo que se ve, en píxeles de la foto.
    pub corner: Pos2,
    /// Puntos de pantalla por píxel de la foto.
    pub scale: f32,
    pub origin: Pos2,
    pub size: Vec2,
}

impl View {
    /// Llena el recuadro con la persona centrada. En uno cuadrado se ve la foto entera; en uno
    /// apaisado, la habitación a los lados. Nada si el recuadro no sirve para pintar.
    pub fn of(rect: Rect, rig: &Rig) -> Option<Self> {
        if !rect.is_finite() || rect.width() < 1.0 || rect.height() < 1.0 {
            return None;
        }
        let aspect = rect.width() / rect.height();
        let room = rig.room[1] - rig.room[0];
        // Los últimos píxeles de arriba y de abajo del fondo solo existen en la foto, no a los lados.
        let margin = 58.0 * ((aspect - 1.0) / 0.12).clamp(0.0, 1.0);
        let height = (rig.size - 2.0 * margin).min(room / aspect);
        let width = height * aspect;
        let mouth = rig::rect(rig.mouth.rect).center();
        // Si sobra alto, se recorta más por abajo que por arriba: la cara queda en el tercio de arriba.
        // El `max` evita que el redondeo cruce los límites, que casi en cuadrado son iguales.
        let top = (mouth.y - 0.52 * height).clamp(margin, (rig.size - margin - height).max(margin));
        // Entre una foto cuadrada y el fondo entero, sin enseñar nunca más allá de sus bordes.
        let middle = rig.size / 2.0;
        let left =
            (middle - width / 2.0).clamp(rig.room[0], (rig.room[1] - width).max(rig.room[0]));
        Some(Self {
            corner: Pos2::new(left, top),
            scale: rect.height() / height,
            origin: rect.min,
            size: rect.size(),
        })
    }

    fn to_screen(self, p: Pos2) -> Pos2 {
        self.origin + (p - self.corner) * self.scale
    }
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn between(a: Point, b: Point, t: f32) -> Pos2 {
    Pos2::new(mix(a[0], b[0], t), mix(a[1], b[1], t))
}

/// Adónde va cada punto de la foto con esa postura. La cabeza gira y se desplaza entera; la cara,
/// que está más cerca, un poco más que el pelo y las orejas; el cuello acompaña y el pecho no.
pub fn place(p: Pos2, pose: &Pose, body: &Body, side: f32) -> Pos2 {
    let from_face = p - body.face;
    let head = 1.0 - smoothstep(body.chin, body.chest, p.y);
    let out = Vec2::new(from_face.x / body.head.x, from_face.y / body.head.y).length_sq();
    let near = (1.0 - out).max(0.0).powi(2);
    let (sin, cos) = pose.roll.sin_cos();
    let turned = Vec2::new(
        from_face.x * cos - from_face.y * sin,
        from_face.x * sin + from_face.y * cos,
    );
    let mut to = p + (turned - from_face + pose.head) * head + pose.turn * near;
    // Las cejas suben solas, sin llevarse los ojos ni el pelo.
    let brow = |x: f32| (-((from_face.x.abs() - 90.0) / x).powi(2)).exp();
    to.y -= pose.brows * 7.0 * brow(70.0) * (-((p.y - body.brows) / 26.0).powi(2)).exp();
    // El pecho y los hombros suben al respirar y siguen un poco a la cabeza.
    let chest = smoothstep(body.chin - 60.0, body.chin + 160.0, p.y);
    to += Vec2::new(pose.head.x * 0.16, -4.0 * pose.breath) * chest;
    // Los bordes de la foto no se mueven: ahí sigue el brazo que está pintado en el fondo.
    let edge = smoothstep(0.0, 190.0, p.x.min(side - p.x)) * smoothstep(0.0, 170.0, side - p.y);
    p + (to - p) * if p.y > body.chin - 60.0 { edge } else { 1.0 }
}

struct Painter<'a> {
    rig: &'a Rig,
    view: &'a View,
    pose: &'a Pose,
    body: &'a Body,
}

impl Painter<'_> {
    /// Añade un punto de la persona, movido según la postura.
    fn vertex(&self, mesh: &mut Mesh, at: Pos2, uv: Pos2, opacity: f32) {
        self.shaded(mesh, at, uv, opacity, 1.0);
    }

    /// Como `vertex`, con menos luz: 1 es la de la foto.
    fn shaded(&self, mesh: &mut Mesh, at: Pos2, uv: Pos2, opacity: f32, light: f32) {
        let pos = self
            .view
            .to_screen(place(at, self.pose, self.body, self.rig.size));
        let part = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let (gray, alpha) = (part(opacity * light), part(opacity));
        let color = Color32::from_rgba_premultiplied(gray, gray, gray, alpha);
        mesh.vertices
            .push(eframe::egui::epaint::Vertex { pos, uv, color });
    }

    fn figure_uv(&self, p: Pos2) -> Pos2 {
        Pos2::new(p.x / self.rig.size, p.y / self.rig.size)
    }

    fn room(&self) -> Layer {
        let v = self.view;
        let width = self.rig.room[1] - self.rig.room[0];
        let uv = |p: Vec2| {
            let at = v.corner + p / v.scale;
            Pos2::new((at.x - self.rig.room[0]) / width, at.y / self.rig.size)
        };
        let mut mesh = Mesh::default();
        mesh.add_rect_with_uv(
            Rect::from_min_size(v.origin, v.size),
            Rect::from_min_max(uv(Vec2::ZERO), uv(v.size)),
            Color32::WHITE,
        );
        Layer {
            sheet: Sheet::Room,
            mesh,
        }
    }

    fn figure(&self) -> Layer {
        let mut mesh = Mesh::default();
        for row in 0..=GRID {
            for column in 0..=GRID {
                let uv = Pos2::new(column as f32, row as f32) / GRID as f32;
                self.vertex(&mut mesh, uv * self.rig.size, uv, 1.0);
            }
        }
        quads(&mut mesh, 0, GRID + 1);
        Layer {
            sheet: Sheet::Figure,
            mesh,
        }
    }

    /// La boca. Los labios de todas las formas se llevan al mismo sitio antes de mezclarlas: así al
    /// pasar de una a otra se mueven, en vez de verse dos bocas a la vez.
    fn mouth(&self) -> Option<Layer> {
        let mouth = &self.rig.mouth;
        let weights = &self.pose.mouth;
        if weights[1..].iter().all(|w| *w < TRACE) {
            return None; // cerrada: es la foto tal cual
        }
        let used: Vec<usize> = (0..SHAPES).filter(|k| weights[*k] >= TRACE).collect();
        let total: f32 = used.iter().map(|k| weights[*k]).sum();
        let at: Vec<Pos2> = (0..mouth.opacity.len())
            .map(|i| {
                let sum = used.iter().fold(Vec2::ZERO, |sum, k| {
                    sum + Pos2::from(mouth.screen[*k][i]).to_vec2() * weights[*k]
                });
                (sum / total).to_pos2()
            })
            .collect();
        let mut mesh = Mesh::default();
        // Cada forma encima de las anteriores con lo que le toca del total: el resultado es la media
        // de todas. La cerrada va siempre debajo.
        let mut painted = 0.0;
        for &k in &used {
            painted += weights[k];
            self.skin(&mut mesh, k, &at, weights[k] / painted);
        }
        self.inside(&mut mesh, &used, &at);
        Some(Layer {
            sheet: Sheet::Mouths,
            mesh,
        })
    }

    /// Dónde cae un punto de la forma `k` en la lámina de bocas.
    fn mouth_uv(&self, k: usize, p: Pos2) -> Pos2 {
        let crop = rig::rect(self.rig.mouth.rect);
        let inside =
            (p - crop.min) / crop.size() + Vec2::new((k % SHEET.0) as f32, (k / SHEET.0) as f32);
        Pos2::new(inside.x / SHEET.0 as f32, inside.y / SHEET.1 as f32)
    }

    /// La piel y los labios de una forma: de la nariz al labio de arriba y del de abajo al cuello.
    fn skin(&self, mesh: &mut Mesh, k: usize, at: &[Pos2], share: f32) {
        let mouth = &self.rig.mouth;
        let (columns, lip) = (mouth.columns, mouth.upper_lip);
        let [left, right] = mouth.corners;
        // Entre los labios solo hay piel a los lados de las comisuras.
        for (rows, across) in [
            (0..lip + 1, 0..columns),
            (lip..lip + 2, 0..left + 1),
            (lip..lip + 2, right..columns),
            (lip + 1..at.len() / columns, 0..columns),
        ] {
            let first = mesh.vertices.len();
            for row in rows {
                for i in across.clone().map(|c| row * columns + c) {
                    let uv = self.mouth_uv(k, mouth.sheet[k][i].into());
                    self.vertex(mesh, at[i], uv, mouth.opacity[i] * share);
                }
            }
            quads(mesh, first, across.len());
        }
    }

    /// El interior de la boca: el de una sola forma, la que más pesa, porque dos dentaduras a medias
    /// se verían dobles y grises. Los dientes no se aplastan: los de arriba se quedan junto al labio
    /// de arriba, los de abajo junto al de abajo, y al abrir se ve más de lo de en medio.
    fn inside(&self, mesh: &mut Mesh, used: &[usize], at: &[Pos2]) {
        let mouth = &self.rig.mouth;
        let weights = &self.pose.mouth;
        let [left, right] = mouth.corners;
        let width = right - left + 1;
        let (upper, lower) = (
            mouth.upper_lip * mouth.columns + left,
            (mouth.upper_lip + 1) * mouth.columns + left,
        );
        let is_round = |k: usize| k == Shape::O as usize || k == Shape::U as usize;
        // Con los labios redondos entra menos luz a los dientes.
        let round: f32 = used
            .iter()
            .filter(|k| is_round(**k))
            .map(|k| weights[*k])
            .sum();
        let shadow = 1.0 - 0.3 * round / used.iter().map(|k| weights[*k]).sum::<f32>();
        // Entre una con dientes y el hueco oscuro de la o y la u, casi siempre se ven los dientes.
        let force = |k: usize| weights[k] * if is_round(k) { 0.125 } else { 1.0 };
        let open = used.iter().filter(|k| **k != Shape::Closed as usize);
        let Some(&k) = open.max_by(|a, b| force(**a).total_cmp(&force(**b))) else {
            return;
        };
        let sheet = |i: usize| Pos2::from(mouth.sheet[k][i]);
        let gap = |c: usize| (sheet(lower + c).y - sheet(upper + c).y).max(0.0);
        let light = if is_round(k) { 1.0 } else { shadow };
        for (lip, towards) in [(upper, 1.0), (lower, -1.0)] {
            let first = mesh.vertices.len();
            // La primera fila, sobre el labio, y la última, sobre la otra mitad, se desvanecen:
            // los bordes no son un corte.
            for (row, solid) in [(-1, 0.0), (0, 1.0), (1, 1.0), (2, 0.0)] {
                for c in 0..width {
                    let seen = (at[lower + c].y - at[upper + c].y).max(0.0);
                    // Al abrir asoman primero los dientes de arriba; los de abajo, después.
                    let above = seen.min(gap(c) / 2.0);
                    let below = (seen - above).min(gap(c) / 2.0);
                    let soft = -towards * SOFT * 0.6 * smoothstep(0.0, 6.0, seen);
                    let (pos, down) = match row {
                        -1 => (at[lip + c] + Vec2::new(0.0, soft), soft),
                        0 => (at[lip + c], 0.0),
                        _ => {
                            let part = above / (above + below).max(1e-3);
                            let middle = at[upper + c].lerp(at[lower + c], part);
                            let depth = if towards > 0.0 { above } else { -below };
                            // Solo la mitad de abajo se monta sobre la de arriba.
                            let over = if row == 2 && towards < 0.0 { soft } else { 0.0 };
                            (middle - Vec2::new(0.0, over), depth - over)
                        }
                    };
                    let uv = self.mouth_uv(k, sheet(lip + c) + Vec2::new(0.0, down));
                    // Menos abierta que en su foto, entra algo menos de luz.
                    let open = (seen / gap(c).max(1.0)).max(smoothstep(6.0, 0.0, gap(c)));
                    let light = light * mix(0.75, 1.0, open.min(1.0));
                    let opacity = mouth.opacity[lip + c] * solid;
                    self.shaded(mesh, pos, uv, opacity, light);
                }
            }
            quads(mesh, first, width);
        }
    }

    /// La mirada: el iris se desplaza un poco dentro del ojo, que no se mueve.
    fn gaze(&self, mesh: &mut Mesh, eye: &Eye) {
        const ROWS: usize = 4;
        let columns = eye.upper.len();
        let first = mesh.vertices.len();
        for row in 0..=ROWS {
            let down = row as f32 / ROWS as f32;
            for c in 0..columns {
                let at = between(eye.upper[c], eye.lower[c], down);
                let across = c as f32 / (columns - 1) as f32;
                let inside = (4.0 * across * (1.0 - across)) * (4.0 * down * (1.0 - down));
                let from = at - self.pose.gaze * inside.sqrt();
                self.vertex(mesh, at, self.figure_uv(from), 1.0);
            }
        }
        quads(mesh, first, columns);
    }

    /// Los párpados: el borde baja hasta cerrar el ojo y arrastra su piel. Lo que aún no tapa sigue
    /// viéndose debajo, sin deformarse.
    fn lids(&self, open: &mut Mesh, shut: &mut Mesh, eye: &Eye) {
        let blink = self.pose.blink;
        let crop = rig::rect(self.rig.eyes.rect);
        let columns = eye.upper.len();
        let lid_uv = |p: Pos2| ((p - crop.min) / crop.size()).to_pos2();
        // Una columna de más a cada lado, transparente, para que no se vea dónde acaba el parche.
        let column = |c: usize, points: &[Point], aside: f32| -> Pos2 {
            match c {
                0 => Pos2::from(points[0]) - Vec2::new(aside, 0.0),
                c if c <= columns => points[c - 1].into(),
                _ => Pos2::from(points[columns - 1]) + Vec2::new(aside, 0.0),
            }
        };
        let side = |c: usize| if c == 0 || c == columns + 1 { 0.0 } else { 1.0 };
        let wide = columns + 2;
        // Piel de encima: de la ceja al borde del párpado, con la foto de ojos abiertos estirada y la
        // de ojos cerrados, que entra enseguida.
        let shade = smoothstep(0.0, 0.45, blink);
        for (mesh, line, opacity) in [
            (&mut *open, &eye.upper, 1.0),
            (&mut *shut, &eye.closed, shade),
        ] {
            let first = mesh.vertices.len();
            // La última fila asoma un poco y se desvanece: el borde del párpado no es un corte.
            for (down, solid, over) in [
                (0.0, 0.0, 0.0),
                (0.45, 1.0, 0.0),
                (1.0, 1.0, 0.0),
                (1.0, 0.0, SOFT),
            ] {
                for c in 0..wide {
                    let edge =
                        column(c, &eye.upper, 24.0).lerp(column(c, &eye.closed, 24.0), blink);
                    let from = column(c, line, 24.0);
                    let at = Pos2::new(edge.x, mix(crop.top(), edge.y, down) + over);
                    let uv = Pos2::new(from.x, mix(crop.top(), from.y, down) + over);
                    let uv = if std::ptr::eq(line, &eye.upper) {
                        self.figure_uv(uv)
                    } else {
                        lid_uv(uv)
                    };
                    self.vertex(mesh, at, uv, solid * side(c) * opacity);
                }
            }
            quads(mesh, first, wide);
        }
        // Las pestañas y la piel de debajo, al juntarse los párpados.
        let shade = smoothstep(0.6, 1.0, blink);
        let first = shut.vertices.len();
        for (down, solid, over) in [
            (0.0, 0.0, -SOFT),
            (0.0, 1.0, 0.0),
            (0.6, 1.0, 0.0),
            (1.0, 0.0, 0.0),
        ] {
            for c in 0..wide {
                let from = column(c, &eye.closed, 24.0);
                let edge = column(c, &eye.lower, 24.0).lerp(from, blink);
                let at = Pos2::new(edge.x, mix(edge.y, crop.bottom(), down) + over);
                let uv = lid_uv(Pos2::new(from.x, mix(from.y, crop.bottom(), down) + over));
                self.vertex(shut, at, uv, solid * side(c) * shade);
            }
        }
        quads(shut, first, wide);
    }
}

/// Une en cuadrículas los puntos añadidos desde `first`, en filas de `columns`.
fn quads(mesh: &mut Mesh, first: usize, columns: usize) {
    let rows = (mesh.vertices.len() - first) / columns;
    let index = |row: usize, column: usize| (first + row * columns + column) as u32;
    for row in 1..rows {
        for c in 1..columns {
            let (a, b) = (index(row - 1, c - 1), index(row - 1, c));
            let (d, e) = (index(row, c - 1), index(row, c));
            mesh.indices.extend([a, b, d, b, e, d]);
        }
    }
}

/// Las capas de la figura, de atrás adelante.
pub fn layers(rig: &Rig, view: &View, pose: &Pose) -> Vec<Layer> {
    let painter = Painter {
        rig,
        view,
        pose,
        body: rig::body(pose.persona),
    };
    let mut layers = vec![painter.room(), painter.figure()];
    layers.extend(painter.mouth());
    let (mut open, mut shut) = (Mesh::default(), Mesh::default());
    for eye in &rig.eyes.each {
        if pose.gaze != Vec2::ZERO {
            painter.gaze(&mut open, eye);
        }
    }
    if pose.blink > TRACE {
        for eye in &rig.eyes.each {
            painter.lids(&mut open, &mut shut, eye);
        }
    }
    for (sheet, mesh) in [(Sheet::Figure, open), (Sheet::Lids, shut)] {
        if !mesh.is_empty() {
            layers.push(Layer { sheet, mesh });
        }
    }
    layers
}
