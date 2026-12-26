//! Convierte lo que suena en PCM de 16 bits mono a 24 kHz, en bloques de 100 ms, y decide cuáles se
//! envían: los silencios no se transmiten.
use super::Signals;
use crate::{clock::now_ms, events::Cmd};
use std::sync::atomic::Ordering;
use tokio::sync::mpsc::UnboundedSender;

const TARGET_RATE: f32 = 24_000.0;
const CHUNK_SAMPLES: usize = 2_400; // 100 ms
/// Bloques con los que se calcula el ruido de fondo (5 s).
const NOISE_WINDOW: usize = 50;
/// Nivel (RMS) a partir del cual un bloque se considera voz o sonido relevante.
pub const VOICE_RMS: f32 = 0.01;
/// Bloques de 100 ms que se siguen enviando tras la última voz antes de cortar el envío (900 ms).
const HANGOVER_CHUNKS: u32 = 9;

pub struct Resampler {
    channels: usize,
    ratio: f32, // muestras de entrada por muestra de salida
    pos: f32,
    prev: f32,
    chunk: Vec<i16>,
    tx: UnboundedSender<Cmd>,
    signals: Signals,
    /// Puerta de silencio: solo se envía audio cuando hay voz (más un colchón). Los silencios no se transmiten.
    gate_open: bool,
    silent_chunks: u32,
    pre_roll: Option<Vec<u8>>,
    /// Silencio que se manda antes de dar la frase por terminada (según la espera elegida).
    hangover: u32,
    /// Nivel de los últimos segundos: su mínimo es el ruido de fondo.
    recent: std::collections::VecDeque<f32>,
}

/// Silencio de cola para una espera de respuesta: algo más largo que ella, para que decida el ajuste
/// del usuario y no el corte del envío.
pub fn hangover_chunks(silence_ms: u32) -> u32 {
    (silence_ms / 100 + 3).clamp(HANGOVER_CHUNKS, 40)
}

impl Resampler {
    pub fn new(tx: UnboundedSender<Cmd>, signals: Signals, silence_ms: u32) -> Self {
        Self {
            channels: 2,
            ratio: 2.0,
            pos: 0.0,
            prev: 0.0,
            chunk: Vec::with_capacity(CHUNK_SAMPLES),
            tx,
            signals,
            gate_open: false,
            silent_chunks: 0,
            pre_roll: None,
            hangover: hangover_chunks(silence_ms),
            recent: Default::default(),
        }
    }

    /// Cómo llega el audio del dispositivo abierto.
    pub fn set_input(&mut self, channels: usize, rate: f32) {
        self.channels = channels;
        self.ratio = rate / TARGET_RATE;
    }

    /// Decide si un bloque de 100 ms se envía: respeta los silencios y avisa del fin del audio.
    fn emit_chunk(&mut self, samples: &[i16]) {
        let energy: f32 = samples
            .iter()
            .map(|&s| {
                let f = s as f32 / 32768.0;
                f * f
            })
            .sum::<f32>()
            / samples.len().max(1) as f32;
        let rms = energy.sqrt();
        let mut bytes = Vec::with_capacity(samples.len() * 2);
        for s in samples {
            bytes.extend_from_slice(&s.to_le_bytes());
        }
        self.recent.push_back(rms);
        if self.recent.len() > NOISE_WINDOW {
            self.recent.pop_front();
        }
        // Con un ruido constante de fondo el umbral sube (con tope), para que las frases sí terminen.
        let noise = if self.recent.len() == NOISE_WINDOW {
            self.recent.iter().copied().fold(f32::MAX, f32::min)
        } else {
            0.0
        };
        if rms > VOICE_RMS.max((noise * 1.8).min(0.04)) {
            self.silent_chunks = 0;
            if !self.gate_open {
                self.gate_open = true;
                // Un bloque anterior como colchón, para no cortar el inicio de la frase.
                if let Some(p) = self.pre_roll.take() {
                    let _ = self.tx.send(Cmd::Audio(p));
                }
            }
        } else if self.gate_open {
            self.silent_chunks += 1;
        }
        if self.gate_open {
            let _ = self.tx.send(Cmd::Audio(bytes));
            if self.silent_chunks >= self.hangover {
                self.gate_open = false;
                self.silent_chunks = 0;
                let _ = self.tx.send(Cmd::AudioEnd);
            }
        } else {
            self.pre_roll = Some(bytes);
        }
    }

    /// Windows no entrega datos cuando nada suena: ese silencio hay que ponerlo aquí, o el final de la
    /// frase nunca se transmite y el modelo se queda esperando sin responder.
    pub fn idle(&mut self) {
        let mut block = std::mem::take(&mut self.chunk);
        self.signals.set_level(0.0);
        if self.signals.is_paused() {
            self.close_gate();
        }
        if self.gate_open {
            // El final de la frase que no llenó un bloque sale relleno de silencio, no se tira.
            block.resize(CHUNK_SAMPLES, 0);
            self.emit_chunk(&block);
        } else {
            // Lo que sonaba se detuvo: su ruido de fondo ya no vale para juzgar lo que venga.
            self.recent.clear();
        }
    }

    /// Cierra el envío (p. ej. al pausar) avisando al servidor de que el audio terminó.
    fn close_gate(&mut self) {
        if self.gate_open {
            self.gate_open = false;
            self.silent_chunks = 0;
            let _ = self.tx.send(Cmd::AudioEnd);
        }
        self.pre_roll = None;
    }

    fn push_frame(&mut self, mono: f32) {
        // interpolación lineal entre la muestra anterior y la actual
        while self.pos < 1.0 {
            let v = self.prev + (mono - self.prev) * self.pos;
            self.chunk.push((v.clamp(-1.0, 1.0) * 32767.0) as i16);
            if self.chunk.len() >= CHUNK_SAMPLES {
                let block: Vec<i16> = std::mem::take(&mut self.chunk);
                self.emit_chunk(&block);
            }
            self.pos += self.ratio;
        }
        self.pos -= 1.0;
        self.prev = mono;
    }

    pub fn process<T: Copy>(&mut self, data: &[T], to_f32: impl Fn(T) -> f32) {
        if self.signals.is_paused() {
            self.signals.set_level(0.0);
            self.close_gate();
            return;
        }
        // En 5.1 y 7.1 la voz suele ir por dos canales (o solo el central): promediar también los
        // mudos la dejaría por debajo del umbral. Mono y estéreo se promedian como siempre.
        let mixed = if self.channels > 2 {
            let sounding = (0..self.channels)
                .filter(|&c| {
                    let mut channel = data.iter().skip(c).step_by(self.channels);
                    channel.any(|&s| to_f32(s).abs() > 0.001)
                })
                .count();
            sounding.max(2)
        } else {
            self.channels
        };
        let mut sum = 0.0f32;
        let mut n = 0usize;
        for frame in data.chunks(self.channels) {
            let mono = frame.iter().map(|&s| to_f32(s)).sum::<f32>() / mixed as f32;
            sum += mono * mono;
            n += 1;
            self.push_frame(mono);
        }
        let rms = (sum / n.max(1) as f32).sqrt();
        self.signals.set_level(rms);
        // Sin signo, los bits de un f32 se ordenan igual que su valor.
        self.signals
            .peak
            .fetch_max(rms.to_bits(), Ordering::Relaxed);
        if rms > 0.003 {
            self.signals.last_sound.store(now_ms(), Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn when_windows_stops_delivering_audio_the_sentence_is_still_closed() {
        let (mut rs, mut rx) = resampler(1, 24_000.0);
        rs.emit_chunk(&[8000i16; CHUNK_SAMPLES]); // voz
        for _ in 0..HANGOVER_CHUNKS * 2 {
            rs.idle(); // ya no llega ningún dato
        }
        let (audio, ends) = drain(&mut rx);
        assert_eq!(ends, 1, "se avisa del final una sola vez");
        assert_eq!(
            audio,
            1 + HANGOVER_CHUNKS as usize,
            "voz y el silencio de cola"
        );
    }

    #[test]
    fn constant_background_noise_does_not_keep_the_sentence_open() {
        let (mut rs, mut rx) = resampler(1, 24_000.0);
        rs.hangover = hangover_chunks(2000);
        let noise = [500i16; CHUNK_SAMPLES]; // RMS 0.015: por encima del umbral fijo
        for _ in 0..NOISE_WINDOW {
            rs.emit_chunk(&noise);
        }
        rs.emit_chunk(&[8000i16; CHUNK_SAMPLES]);
        for _ in 0..rs.hangover {
            rs.emit_chunk(&noise);
        }
        assert!(!rs.gate_open);
        let ends = std::iter::from_fn(|| rx.try_recv().ok())
            .filter(|c| matches!(c, Cmd::AudioEnd))
            .count();
        assert!(ends >= 1);
        assert_eq!(hangover_chunks(2000), 23);
        assert_eq!(hangover_chunks(500), HANGOVER_CHUNKS);
    }

    fn resampler(
        channels: usize,
        rate: f32,
    ) -> (Resampler, tokio::sync::mpsc::UnboundedReceiver<Cmd>) {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let mut r = Resampler::new(tx, Signals::new(), 0);
        r.set_input(channels, rate);
        (r, rx)
    }

    #[test]
    fn converts_48k_stereo_to_24k_mono_chunks_of_100ms() {
        let (mut r, mut rx) = resampler(2, 48_000.0);
        let frames = vec![0.5f32; 2 * 4_800]; // 100 ms estéreo a 48 kHz con voz
        r.process(&frames, |s| s);
        let Cmd::Audio(bytes) = rx.try_recv().expect("debe salir un bloque") else {
            panic!("se esperaba audio")
        };
        assert_eq!(bytes.len(), CHUNK_SAMPLES * 2); // 2400 muestras de 16 bits
        assert!(rx.try_recv().is_err());
    }

    fn drain(rx: &mut tokio::sync::mpsc::UnboundedReceiver<Cmd>) -> (usize, usize) {
        let (mut audio, mut ends) = (0, 0);
        while let Ok(c) = rx.try_recv() {
            match c {
                Cmd::Audio(_) => audio += 1,
                Cmd::AudioEnd => ends += 1,
                _ => {}
            }
        }
        (audio, ends)
    }

    #[test]
    fn silence_is_not_transmitted() {
        let (mut r, mut rx) = resampler(1, 24_000.0);
        r.process(&vec![0.0f32; 24_000 * 3], |s| s); // 3 s de silencio
        assert_eq!(drain(&mut rx), (0, 0));
    }

    #[test]
    fn speech_is_sent_with_padding_and_closed_after_the_hangover() {
        let (mut r, mut rx) = resampler(1, 24_000.0);
        r.process(&vec![0.0f32; 2_400], |s| s); // un bloque de silencio previo (colchón)
        r.process(&vec![0.4f32; 2_400 * 5], |s| s); // 500 ms de voz
        r.process(&vec![0.0f32; 2_400 * 20], |s| s); // 2 s de silencio
        let (audio, ends) = drain(&mut rx);
        // colchón (1) + voz (5) + silencio de gracia (9) = 15 bloques, y un solo aviso de fin
        assert_eq!(audio, 15);
        assert_eq!(ends, 1);
        // la voz siguiente vuelve a abrir la puerta
        r.process(&vec![0.4f32; 2_400], |s| s);
        assert!(drain(&mut rx).0 >= 1);
    }

    #[test]
    fn pausing_closes_the_stream() {
        let (mut r, mut rx) = resampler(1, 24_000.0);
        r.process(&vec![0.4f32; 2_400 * 3], |s| s);
        r.signals.paused.store(true, Ordering::Relaxed);
        r.process(&vec![0.4f32; 2_400], |s| s);
        let (_, ends) = drain(&mut rx);
        assert_eq!(ends, 1);
    }

    #[test]
    fn paused_capture_sends_nothing_and_reports_silence() {
        let (mut r, mut rx) = resampler(1, 24_000.0);
        r.signals.paused.store(true, Ordering::Relaxed);
        r.process(&vec![0.9f32; 24_000], |s| s);
        assert!(rx.try_recv().is_err());
        assert_eq!(f32::from_bits(r.signals.level.load(Ordering::Relaxed)), 0.0);
    }

    #[test]
    fn a_surround_output_does_not_dilute_a_voice_on_the_front_channels() {
        // 100 ms a 24 kHz en 7.1: la llamada suena solo por los dos frontales, o solo por el central.
        for speaking in [&[0usize, 1][..], &[2]] {
            let (mut r, mut rx) = resampler(8, 24_000.0);
            let mut frames = vec![0.0f32; 8 * 2_400];
            for frame in frames.chunks_mut(8) {
                for &c in speaking {
                    frame[c] = 0.03;
                }
            }
            r.process(&frames, |s| s);
            assert_eq!(drain(&mut rx).0, 1, "canales {speaking:?}");
        }
    }

    #[test]
    fn pausing_while_windows_delivers_nothing_sends_only_the_end() {
        let (mut r, mut rx) = resampler(1, 24_000.0);
        r.process(&vec![0.4f32; 2_400], |s| s);
        drain(&mut rx);
        r.signals.paused.store(true, Ordering::Relaxed);
        r.idle();
        r.idle();
        assert_eq!(drain(&mut rx), (0, 1));
    }

    #[test]
    fn the_end_of_a_sentence_shorter_than_a_chunk_is_not_lost() {
        let (mut r, mut rx) = resampler(1, 24_000.0);
        r.process(&vec![0.4f32; 2_400 + 1_200], |s| s); // un bloque y medio de voz
        drain(&mut rx);
        r.idle(); // Windows deja de entregar datos
        let Cmd::Audio(bytes) = rx.try_recv().expect("sale el final de la frase") else {
            panic!("se esperaba audio")
        };
        assert_eq!(bytes.len(), CHUNK_SAMPLES * 2);
        assert!(bytes[1_000..1_100].iter().any(|&b| b != 0), "lleva la voz");
        assert!(
            bytes[4_000..].iter().all(|&b| b == 0),
            "y relleno de silencio"
        );
    }

    #[test]
    fn noise_that_stopped_does_not_hide_a_quiet_voice() {
        let (mut r, mut rx) = resampler(1, 24_000.0);
        r.process(&vec![0.015f32; 2_400 * (NOISE_WINDOW + 20)], |s| s); // ventilador o música de fondo
        drain(&mut rx);
        assert!(!r.gate_open);
        r.idle(); // lo que sonaba se detiene: Windows deja de entregar datos
        r.process(&vec![0.02f32; 2_400], |s| s); // voz baja
        assert!(drain(&mut rx).0 >= 1, "la voz se envía desde el principio");
    }

    #[test]
    fn a_short_sound_is_remembered_after_the_meter_drops() {
        let (mut r, _rx) = resampler(1, 24_000.0);
        r.process(&vec![0.5f32; 240], |s| s); // 10 ms
        r.process(&vec![0.0f32; 240], |s| s);
        assert!(f32::from_bits(r.signals.peak.load(Ordering::Relaxed)) > 0.4);
    }

    #[test]
    fn tracks_level_and_last_sound() {
        let (mut r, _rx) = resampler(1, 24_000.0);
        r.signals.last_sound.store(0, Ordering::Relaxed);
        r.process(&vec![0.5f32; 480], |s| s);
        assert!(f32::from_bits(r.signals.level.load(Ordering::Relaxed)) > 0.4);
        assert!(r.signals.last_sound.load(Ordering::Relaxed) > 0);
    }
}
