//! Captura del audio del sistema: el dispositivo de salida predeterminado, en modo loopback. El
//! micrófono solo se abre con `start_microphone`, cuando la persona lo activó o empezó una práctica, y en ella
//! la voz de la IA sale por `speak`.
mod device;
mod echo;
mod resampler;
mod speaker;
mod speech;

pub use device::{start, start_microphone};
#[cfg(test)]
pub use resampler::hangover_chunks;
pub use resampler::VOICE_RMS;
pub use speaker::{speak, Speaker};
pub use speech::Speech;

use self::echo::Reference;
use crate::clock::now_ms;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// Resultado de la prueba de audio previa a la reunión.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AudioCheck {
    Heard,
    /// Hay sonido, pero tan bajo que no llegaría a enviarse.
    TooQuiet,
    Silent,
    /// No se pudo abrir el dispositivo de salida.
    NoDevice,
}

/// Clasifica el nivel más alto escuchado durante la prueba.
pub fn check_level(peak: f32) -> AudioCheck {
    if peak >= VOICE_RMS {
        AudioCheck::Heard
    } else if peak >= VOICE_RMS / 10.0 {
        AudioCheck::TooQuiet
    } else {
        AudioCheck::Silent
    }
}

/// En qué está el dispositivo que se escucha.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Device {
    #[default]
    Opening,
    Open,
    /// No hay ninguno, o no se deja abrir.
    Missing,
    /// Windows no deja que las aplicaciones lo usen.
    Denied,
}

/// Lo que se cuentan la captura y su hilo.
#[derive(Clone)]
struct Signals {
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    level: Arc<AtomicU32>,
    /// Nivel más alto de toda la captura: el medidor solo ve el último búfer.
    peak: Arc<AtomicU32>,
    last_sound: Arc<AtomicU64>,
    /// Si la salida se pudo abrir, cuando se sabe.
    opened: Arc<OnceLock<bool>>,
    device: Arc<Mutex<Device>>,
    /// Lo que suena por la salida, para reconocer su eco en el micrófono.
    output: Reference,
}

impl Signals {
    fn new() -> Self {
        Self {
            stop: Default::default(),
            paused: Default::default(),
            level: Default::default(),
            peak: Default::default(),
            last_sound: Arc::new(AtomicU64::new(now_ms())),
            opened: Default::default(),
            device: Default::default(),
            output: Default::default(),
        }
    }
    /// Las de un micrófono que acompaña a esta captura: se pausan a la vez.
    fn for_microphone(&self) -> Self {
        Self {
            paused: self.paused.clone(),
            output: self.output.clone(),
            ..Self::new()
        }
    }
    fn set_device(&self, device: Device) {
        *self.device.lock().unwrap_or_else(PoisonError::into_inner) = device;
        let _ = self.opened.set(device == Device::Open); // solo cuenta la primera vez
    }
    fn set_level(&self, level: f32) {
        self.level.store(level.to_bits(), Ordering::Relaxed);
    }
    fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }
}

#[cfg_attr(test, derive(Clone))]
pub struct Capture(Signals);

impl Capture {
    /// Una captura que no abre ningún dispositivo.
    #[cfg(test)]
    pub fn silent() -> Self {
        Self::opening(Some(true))
    }
    #[cfg(test)]
    pub fn opening(result: Option<bool>) -> Self {
        let capture = Self(Signals::new());
        if let Some(opened) = result {
            capture.report(if opened {
                Device::Open
            } else {
                Device::Missing
            });
        }
        capture
    }
    /// Lo que contaría su hilo sobre el dispositivo.
    #[cfg(test)]
    pub fn report(&self, device: Device) {
        self.0.set_device(device);
    }
    /// Un micrófono que no abre ningún dispositivo y acompaña a `system`.
    #[cfg(test)]
    pub fn beside(system: &Self) -> Self {
        let capture = Self(system.0.for_microphone());
        capture.report(Device::Open);
        capture
    }
    #[cfg(test)]
    pub fn is_stopped(&self) -> bool {
        self.0.stop.load(Ordering::SeqCst)
    }
    /// ¿Se pudo abrir la salida de audio? Nada mientras se está abriendo.
    pub fn opened(&self) -> Option<bool> {
        self.0.opened.get().copied()
    }
    /// En qué está ahora el dispositivo.
    pub fn device(&self) -> Device {
        *self.0.device.lock().unwrap_or_else(PoisonError::into_inner)
    }
    /// Detiene la captura y devuelve el nivel más alto que se oyó.
    pub fn stop(&self) -> f32 {
        self.0.stop.store(true, Ordering::SeqCst);
        f32::from_bits(self.0.peak.load(Ordering::Relaxed))
    }
    /// Indicador compartido de pausa (lo usa la tarea que vigila la pantalla).
    pub fn paused_handle(&self) -> Arc<AtomicBool> {
        self.0.paused.clone()
    }
    pub fn is_paused(&self) -> bool {
        self.0.is_paused()
    }
    pub fn toggle_pause(&self) {
        if self.0.paused.fetch_xor(true, Ordering::Relaxed) {
            // Al reanudar, el silencio se cuenta desde ahora: la pausa no es falta de audio.
            self.0.last_sound.store(now_ms(), Ordering::Relaxed);
        }
    }
    /// Nivel del audio (0.0 a 1.0 aprox.) para el medidor.
    pub fn level(&self) -> f32 {
        f32::from_bits(self.0.level.load(Ordering::Relaxed))
    }
    /// Milisegundos sin detectar sonido en el audio del sistema.
    pub fn silent_for_ms(&self) -> u64 {
        now_ms().saturating_sub(self.0.last_sound.load(Ordering::Relaxed))
    }
}

/// Los dos oídos de una sesión sin dispositivos: lo que suena y lo que se dice pasan por el mismo camino
/// que en la app, a su ritmo real (el banco de `e2e`).
#[cfg(test)]
pub struct Ears {
    system: resampler::Resampler,
    microphone: resampler::Resampler,
}

#[cfg(test)]
impl Ears {
    pub fn new(
        system: tokio::sync::mpsc::UnboundedSender<crate::events::Cmd>,
        microphone: tokio::sync::mpsc::UnboundedSender<crate::events::Cmd>,
        silence_ms: u32,
    ) -> Self {
        let signals = Signals::new();
        let beside = signals.for_microphone();
        let mut ears = Self {
            system: resampler::Resampler::new(system, signals, silence_ms),
            microphone: resampler::Resampler::microphone(microphone, beside, silence_ms),
        };
        ears.system.set_input(1, 24_000.0);
        ears.microphone.set_input(1, 24_000.0);
        ears
    }

    /// 100 ms de cada lado, a 24 kHz, que se empezaron a captar en `ms`. Si no suena nada, como en Windows, no llega ningún dato.
    pub fn hear(&mut self, ms: u64, sounding: &[f32], said: &[f32]) {
        let ms = (3_600_000 + ms) as f64; // el equipo lleva una hora encendido
        if sounding.iter().all(|s| *s == 0.0) {
            self.system.idle();
        } else {
            self.system.captured_at(ms);
            self.system.process(sounding, |s| s);
        }
        self.microphone.captured_at(ms);
        self.microphone.process(said, |s| s);
    }

    /// Los dos dispositivos se retrasan esos bloques.
    pub fn nothing_arrives(&mut self, blocks: usize) {
        for _ in 0..blocks {
            self.system.idle();
            self.microphone.idle();
        }
    }

    /// De un bloque del micrófono que ya salió, contando desde el último: su parecido con lo que sonaba y el
    /// retraso conocido del eco, en ms.
    pub fn known_of(&self, back: usize) -> (f32, Option<i64>) {
        self.microphone.known_of(back)
    }
}

/// Las muestras de un WAV de 16 bits: lo que sigue a la cabecera del bloque "data".
pub fn wav_samples(wav: &[u8]) -> Option<&[u8]> {
    let header = wav.windows(4).position(|w| w == b"data")?;
    wav.get(header + 8..)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_check_tells_silence_from_too_quiet() {
        assert_eq!(check_level(0.2), AudioCheck::Heard);
        assert_eq!(check_level(VOICE_RMS / 2.0), AudioCheck::TooQuiet);
        assert_eq!(check_level(0.0), AudioCheck::Silent);
    }

    #[test]
    fn resuming_after_a_long_pause_does_not_warn_of_missing_audio() {
        let capture = Capture::silent();
        capture.0.last_sound.store(0, Ordering::Relaxed);
        capture.toggle_pause();
        capture.toggle_pause();
        assert!(!capture.is_paused());
        assert!(capture.silent_for_ms() < 1_000);
    }
}
