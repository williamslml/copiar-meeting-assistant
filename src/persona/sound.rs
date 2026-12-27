//! Qué se oye en un trozo de voz: fuerza, vocal y ruido de fricativa. Funciones puras, sin estado.
use std::f32::consts::PI;

/// Muestras por segundo de la voz: las que envía Gemini.
pub const RATE: f32 = 24_000.0;
/// Muestras que se miran a la vez: unos 43 ms, varias vibraciones de la voz más grave.
pub const WINDOW: usize = 1024;
/// Grado del filtro que resume la forma de la garganta y la boca.
const ORDER: usize = 10;

/// Lo que se oye en una ventana.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sound {
    /// Fuerza media, de 0 a 1.
    pub level: f32,
    /// Las dos resonancias que distinguen las vocales, en Hz.
    pub formants: [f32; 2],
    /// Parte de la energía en los agudos (más de 2600 Hz), de 0 a 1.
    pub hiss: f32,
    /// Parte de la energía en los graves (menos de 1100 Hz), de 0 a 1.
    pub low: f32,
    /// Parte de la energía entre 1700 y 3800 Hz, donde suenan la e y la i, y apenas la o y la u.
    pub front: f32,
    /// Parte de la energía por encima de la vibración de la voz (400 Hz). Casi nada con la boca cerrada: m, n.
    pub body: f32,
}

/// Transformada rápida de Fourier en el sitio; la longitud es potencia de dos.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        for k in 0..len / 2 {
            let (sin, cos) = (-2.0 * PI * k as f32 / len as f32).sin_cos();
            for a in (k..n).step_by(len) {
                let b = a + len / 2;
                let (x, y) = (re[b] * cos - im[b] * sin, re[b] * sin + im[b] * cos);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                (re[a], im[a]) = (re[a] + x, im[a] + y);
            }
        }
        len *= 2;
    }
}

/// Analiza las últimas [`WINDOW`] muestras. Si hay menos, lo que falta cuenta como silencio.
pub fn listen(pcm: &[i16]) -> Sound {
    let recent = &pcm[pcm.len().saturating_sub(WINDOW)..];
    let mut re = [0.0_f32; WINDOW];
    let mut im = [0.0_f32; WINDOW];
    let start = WINDOW - recent.len();
    for (i, s) in recent.iter().enumerate() {
        re[start + i] = f32::from(*s) / 32_768.0;
    }
    let level = (re.iter().map(|s| s * s).sum::<f32>() / WINDOW as f32).sqrt();
    for (i, s) in re.iter_mut().enumerate() {
        *s *= 0.5 - 0.5 * (2.0 * PI * i as f32 / WINDOW as f32).cos();
    }
    fft(&mut re, &mut im);
    let power: Vec<f32> = (0..WINDOW / 2)
        .map(|i| re[i] * re[i] + im[i] * im[i])
        .collect();
    let bin = RATE / WINDOW as f32;
    let energy = |from: f32, to: f32| -> f32 {
        power[(from / bin) as usize..((to / bin) as usize).min(power.len())]
            .iter()
            .sum()
    };
    let total = energy(80.0, 11_000.0) + 1e-9;
    Sound {
        level,
        formants: formants(&power[..=(4000.0 / bin) as usize]),
        hiss: energy(2600.0, 11_000.0) / total,
        low: energy(80.0, 1100.0) / total,
        front: energy(1700.0, 3800.0) / total,
        body: energy(400.0, 11_000.0) / total,
    }
}

/// Las dos primeras resonancias, por predicción lineal sobre la potencia hasta 4 kHz.
fn formants(power: &[f32]) -> [f32; 2] {
    let angle = |i: usize| PI * i as f32 / (power.len() - 1) as f32;
    let mut lags = [0.0_f32; ORDER + 1];
    for (i, p) in power.iter().enumerate() {
        // Realce de agudos: sin él la vibración de la voz tapa las resonancias.
        let p = p * (1.81 - 1.8 * angle(i).cos());
        for (n, lag) in lags.iter_mut().enumerate() {
            *lag += p * (angle(i) * n as f32).cos();
        }
    }
    let mut filter = [0.0_f32; ORDER + 1];
    filter[0] = 1.0;
    let mut error = lags[0] * 1.001 + 1e-12;
    for i in 1..=ORDER {
        let sum: f32 = (0..i).map(|n| filter[n] * lags[i - n]).sum();
        let k = -sum / error;
        let before = filter;
        for n in 0..=i {
            filter[n] = before[n] + k * before[i - n];
        }
        error = (error * (1.0 - k * k)).max(1e-12);
    }
    // Máximos de la respuesta del filtro, cada 25 Hz.
    let gain = |hz: f32| {
        let (mut re, mut im) = (0.0, 0.0);
        for (n, a) in filter.iter().enumerate() {
            let (sin, cos) = (PI * hz / 4000.0 * n as f32).sin_cos();
            re += a * cos;
            im += a * sin;
        }
        1.0 / (re * re + im * im).max(1e-9)
    };
    let mut found = [500.0, 1500.0];
    let mut next = 0;
    let (mut before, mut here) = (gain(150.0), gain(175.0));
    let mut hz = 175.0;
    while hz < 3600.0 && next < 2 {
        let after = gain(hz + 25.0);
        if here > before && here >= after {
            found[next] = hz;
            next += 1;
        }
        (before, here) = (here, after);
        hz += 25.0;
    }
    found
}
