//! Captura del audio del sistema. No abre ningún micrófono: solo el dispositivo de salida
//! predeterminado, en modo loopback.
mod device;
mod resampler;

pub use device::start;
#[cfg(test)]
pub use resampler::hangover_chunks;
pub use resampler::VOICE_RMS;

use crate::clock::now_ms;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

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
        }
    }
    fn set_level(&self, level: f32) {
        self.level.store(level.to_bits(), Ordering::Relaxed);
    }
    fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }
}

pub struct Capture(Signals);

impl Capture {
    /// Una captura que no abre ningún dispositivo.
    #[cfg(test)]
    pub fn silent() -> Self {
        Self::opening(Some(true))
    }
    #[cfg(test)]
    pub fn opening(result: Option<bool>) -> Self {
        let signals = Signals::new();
        if let Some(opened) = result {
            let _ = signals.opened.set(opened);
        }
        Self(signals)
    }
    /// ¿Se pudo abrir la salida de audio? Nada mientras se está abriendo.
    pub fn opened(&self) -> Option<bool> {
        self.0.opened.get().copied()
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
