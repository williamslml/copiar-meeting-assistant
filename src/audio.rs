//! Captura del audio del sistema (WASAPI loopback) -> PCM 16 bits mono a 24 kHz en bloques de 100 ms.
//! No abre ningún micrófono: solo el dispositivo de salida predeterminado en modo loopback.
use crate::gemini::Cmd;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedSender;

const TARGET_RATE: f32 = 24_000.0;
const CHUNK_SAMPLES: usize = 2_400; // 100 ms
/// Bloques con los que se calcula el ruido de fondo (5 s).
const NOISE_WINDOW: usize = 50;
/// Nivel (RMS) a partir del cual un bloque se considera voz o sonido relevante.
pub const VOICE_RMS: f32 = 0.01;
/// Bloques de 100 ms que se siguen enviando tras la última voz antes de cortar el envío (900 ms).
const HANGOVER_CHUNKS: u32 = 9;

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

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

pub struct Capture {
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    level: Arc<AtomicU32>,
    peak: Arc<AtomicU32>,
    last_sound: Arc<AtomicU64>,
}

impl Capture {
    /// Una captura que no abre ningún dispositivo.
    #[cfg(test)]
    pub fn silent() -> Self {
        Self {
            stop: Default::default(),
            paused: Default::default(),
            level: Default::default(),
            peak: Default::default(),
            last_sound: Arc::new(AtomicU64::new(now_ms())),
        }
    }
    /// Detiene la captura y devuelve el nivel más alto que se oyó.
    pub fn stop(&self) -> f32 {
        self.stop.store(true, Ordering::SeqCst);
        f32::from_bits(self.peak.load(Ordering::Relaxed))
    }
    /// Indicador compartido de pausa (lo usa la tarea que vigila la pantalla).
    pub fn paused_handle(&self) -> Arc<AtomicBool> {
        self.paused.clone()
    }
    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }
    pub fn toggle_pause(&self) {
        if self.paused.fetch_xor(true, Ordering::Relaxed) {
            // Al reanudar, el silencio se cuenta desde ahora: la pausa no es falta de audio.
            self.last_sound.store(now_ms(), Ordering::Relaxed);
        }
    }
    /// Nivel del audio (0.0 a 1.0 aprox.) para el medidor.
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }
    /// Milisegundos sin detectar sonido en el audio del sistema.
    pub fn silent_for_ms(&self) -> u64 {
        now_ms().saturating_sub(self.last_sound.load(Ordering::Relaxed))
    }
}

struct Resampler {
    channels: usize,
    ratio: f32, // muestras de entrada por muestra de salida
    pos: f32,
    prev: f32,
    chunk: Vec<i16>,
    tx: UnboundedSender<Cmd>,
    paused: Arc<AtomicBool>,
    level: Arc<AtomicU32>,
    /// Nivel más alto de toda la captura: el medidor solo ve el último búfer.
    peak: Arc<AtomicU32>,
    last_sound: Arc<AtomicU64>,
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
    fn idle(&mut self) {
        let mut block = std::mem::take(&mut self.chunk);
        self.level.store(0.0f32.to_bits(), Ordering::Relaxed);
        if self.paused.load(Ordering::Relaxed) {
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

    fn process<T: Copy>(&mut self, data: &[T], to_f32: impl Fn(T) -> f32) {
        if self.paused.load(Ordering::Relaxed) {
            self.level.store(0.0f32.to_bits(), Ordering::Relaxed);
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
        self.level.store(rms.to_bits(), Ordering::Relaxed);
        // Sin signo, los bits de un f32 se ordenan igual que su valor.
        self.peak.fetch_max(rms.to_bits(), Ordering::Relaxed);
        if rms > 0.003 {
            self.last_sound.store(now_ms(), Ordering::Relaxed);
        }
    }
}

type Shared = Arc<std::sync::Mutex<(Resampler, std::time::Instant)>>;

/// La captura sigue mientras no se pida parar y alguien espere el audio.
fn keep_capturing(stop: &AtomicBool, tx: &UnboundedSender<Cmd>) -> bool {
    !stop.load(Ordering::SeqCst) && !tx.is_closed()
}

fn default_device_id() -> String {
    cpal::default_host()
        .default_output_device()
        .and_then(|d| d.id().ok())
        .map(|id| id.to_string())
        .unwrap_or_default()
}

/// Abre la captura del audio que suena por la salida predeterminada. `broken` avisa si el flujo muere.
fn open_stream(shared: &Shared, broken: &Arc<AtomicBool>) -> Result<cpal::Stream, String> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or("no hay dispositivo de salida de audio")?;
    let supported = device.default_output_config().map_err(|e| e.to_string())?;
    let format = supported.sample_format();
    let rate = supported.sample_rate() as f32;
    let config: cpal::StreamConfig = supported.into();
    if let Ok(mut s) = shared.lock() {
        s.0.channels = config.channels as usize;
        s.0.ratio = rate / TARGET_RATE;
    }
    let flag = broken.clone();
    let err_fn = move |e: cpal::Error| {
        // Los cortes de búfer no detienen la captura; cualquier otro error obliga a abrirla de nuevo.
        let text = e.to_string().to_lowercase();
        if !text.contains("underrun") && !text.contains("overrun") {
            flag.store(true, Ordering::SeqCst);
        }
    };
    fn run<T: Copy>(shared: &Shared, data: &[T], to_f32: impl Fn(T) -> f32) {
        if let Ok(mut s) = shared.lock() {
            s.1 = std::time::Instant::now();
            s.0.process(data, to_f32);
        }
    }
    let feed = shared.clone();
    // En WASAPI, abrir un dispositivo de salida como entrada activa el modo loopback.
    let stream = match format {
        SampleFormat::F32 => device.build_input_stream(
            config,
            move |d: &[f32], _| run(&feed, d, |s| s),
            err_fn,
            None,
        ),
        SampleFormat::I16 => device.build_input_stream(
            config,
            move |d: &[i16], _| run(&feed, d, |s| s as f32 / 32768.0),
            err_fn,
            None,
        ),
        SampleFormat::I32 => device.build_input_stream(
            config,
            move |d: &[i32], _| run(&feed, d, |s| s as f32 / 2_147_483_648.0),
            err_fn,
            None,
        ),
        other => return Err(format!("formato de audio no soportado: {other:?}")),
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}

/// Empieza a capturar. Si la salida no se puede abrir, lo dice y sigue intentándolo cada segundo.
pub fn start(tx: UnboundedSender<Cmd>, silence_ms: u32) -> (Capture, Option<String>) {
    let hangover = hangover_chunks(silence_ms);
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = stop.clone();
    let paused = Arc::new(AtomicBool::new(false));
    let paused_thread = paused.clone();
    let level = Arc::new(AtomicU32::new(0));
    let level_thread = level.clone();
    let peak = Arc::new(AtomicU32::new(0));
    let peak_thread = peak.clone();
    let last_sound = Arc::new(AtomicU64::new(now_ms()));
    let last_sound_thread = last_sound.clone();
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();

    std::thread::spawn(move || {
        use std::time::{Duration, Instant};
        let listener = tx.clone();
        let rs = Resampler {
            channels: 2,
            ratio: 2.0,
            pos: 0.0,
            prev: 0.0,
            chunk: Vec::with_capacity(CHUNK_SAMPLES),
            tx,
            paused: paused_thread,
            level: level_thread,
            peak: peak_thread,
            last_sound: last_sound_thread,
            gate_open: false,
            silent_chunks: 0,
            pre_roll: None,
            hangover,
            recent: Default::default(),
        };
        // Compartido con el vigilante de silencios, con la hora del último dato recibido.
        let shared: Shared = Arc::new(std::sync::Mutex::new((rs, Instant::now())));
        let broken = Arc::new(AtomicBool::new(false));
        let mut device = default_device_id();
        let mut stream = match open_stream(&shared, &broken) {
            Ok(s) => {
                let _ = ready_tx.send(Ok(()));
                Some(s)
            }
            Err(e) => {
                let _ = ready_tx.send(Err(e));
                None
            }
        };
        let mut last_check = Instant::now();
        while keep_capturing(&stop_thread, &listener) {
            std::thread::sleep(Duration::from_millis(100));
            if let Ok(mut s) = shared.lock() {
                if s.1.elapsed() > Duration::from_millis(150) {
                    s.0.idle();
                }
            }
            // Si el flujo murió o cambió la salida (p. ej. se conectaron audífonos), se abre de nuevo.
            if last_check.elapsed() >= Duration::from_secs(1) {
                last_check = Instant::now();
                let current = default_device_id();
                if broken.swap(false, Ordering::SeqCst) || current != device || stream.is_none() {
                    drop(stream.take());
                    stream = open_stream(&shared, &broken).ok();
                    device = current;
                }
            }
        }
        drop(stream);
        // Sin captura, el medidor no debe quedarse con el último nivel.
        if let Ok(s) = shared.lock() {
            s.0.level.store(0.0f32.to_bits(), Ordering::Relaxed);
        };
    });

    let problem = ready_rx.recv().unwrap_or_else(|e| Err(e.to_string())).err();
    (
        Capture {
            stop,
            paused,
            level,
            peak,
            last_sound,
        },
        problem,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn when_windows_stops_delivering_audio_the_sentence_is_still_closed() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mut rs = Resampler {
            channels: 1,
            ratio: 1.0,
            pos: 0.0,
            prev: 0.0,
            chunk: Vec::new(),
            tx,
            paused: Default::default(),
            level: Default::default(),
            peak: Default::default(),
            last_sound: Default::default(),
            gate_open: false,
            silent_chunks: 0,
            pre_roll: None,
            hangover: HANGOVER_CHUNKS,
            recent: Default::default(),
        };
        rs.emit_chunk(&[8000i16; CHUNK_SAMPLES]); // voz
        for _ in 0..HANGOVER_CHUNKS * 2 {
            rs.idle(); // ya no llega ningún dato
        }
        let (mut audio, mut ends) = (0, 0);
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                Cmd::Audio(_) => audio += 1,
                Cmd::AudioEnd => ends += 1,
                _ => {}
            }
        }
        assert_eq!(ends, 1, "se avisa del final una sola vez");
        assert_eq!(
            audio,
            1 + HANGOVER_CHUNKS as usize,
            "voz y el silencio de cola"
        );
    }

    #[test]
    fn constant_background_noise_does_not_keep_the_sentence_open() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mut rs = Resampler {
            channels: 1,
            ratio: 1.0,
            pos: 0.0,
            prev: 0.0,
            chunk: Vec::new(),
            tx,
            paused: Default::default(),
            level: Default::default(),
            peak: Default::default(),
            last_sound: Default::default(),
            gate_open: false,
            silent_chunks: 0,
            pre_roll: None,
            hangover: hangover_chunks(2000),
            recent: Default::default(),
        };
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

    /// Escucha el audio real del equipo 8 segundos (a mano: `cargo test loopback -- --ignored --nocapture`).
    #[test]
    #[ignore]
    fn loopback_delivers_speech_and_closes_it() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let (capture, problem) = start(tx, 1200);
        assert!(problem.is_none(), "{problem:?}");
        let mut peak = 0.0f32;
        let (mut audio, mut ends) = (0, 0);
        for _ in 0..80 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            peak = peak.max(capture.level());
            while let Ok(cmd) = rx.try_recv() {
                match cmd {
                    Cmd::Audio(_) => audio += 1,
                    Cmd::AudioEnd => ends += 1,
                    _ => {}
                }
            }
        }
        capture.stop();
        println!("LOOPBACK pico={peak:.3} bloques={audio} finales={ends}");
    }

    #[test]
    fn audio_check_tells_silence_from_too_quiet() {
        assert_eq!(check_level(0.2), AudioCheck::Heard);
        assert_eq!(check_level(VOICE_RMS / 2.0), AudioCheck::TooQuiet);
        assert_eq!(check_level(0.0), AudioCheck::Silent);
    }

    fn resampler(
        channels: usize,
        rate: f32,
    ) -> (Resampler, tokio::sync::mpsc::UnboundedReceiver<Cmd>) {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let r = Resampler {
            channels,
            ratio: rate / TARGET_RATE,
            pos: 0.0,
            prev: 0.0,
            chunk: Vec::new(),
            tx,
            paused: Arc::new(AtomicBool::new(false)),
            level: Arc::new(AtomicU32::new(0)),
            peak: Default::default(),
            last_sound: Arc::new(AtomicU64::new(0)),
            gate_open: false,
            silent_chunks: 0,
            pre_roll: None,
            hangover: HANGOVER_CHUNKS,
            recent: Default::default(),
        };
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
        r.paused.store(true, Ordering::Relaxed);
        r.process(&vec![0.4f32; 2_400], |s| s);
        let (_, ends) = drain(&mut rx);
        assert_eq!(ends, 1);
    }

    #[test]
    fn paused_capture_sends_nothing_and_reports_silence() {
        let (mut r, mut rx) = resampler(1, 24_000.0);
        r.paused.store(true, Ordering::Relaxed);
        r.process(&vec![0.9f32; 24_000], |s| s);
        assert!(rx.try_recv().is_err());
        assert_eq!(f32::from_bits(r.level.load(Ordering::Relaxed)), 0.0);
    }

    #[test]
    fn resuming_after_a_long_pause_does_not_warn_of_missing_audio() {
        let capture = Capture {
            stop: Default::default(),
            paused: Arc::new(AtomicBool::new(true)),
            level: Default::default(),
            peak: Default::default(),
            last_sound: Default::default(),
        };
        capture.toggle_pause();
        assert!(!capture.is_paused());
        assert!(capture.silent_for_ms() < 1_000);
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
        r.paused.store(true, Ordering::Relaxed);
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
    fn capture_ends_when_the_session_stops_listening() {
        let stop = AtomicBool::new(false);
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        assert!(keep_capturing(&stop, &tx));
        drop(rx); // la sesión terminó sola (cuota, red o clave)
        assert!(!keep_capturing(&stop, &tx));
    }

    #[test]
    fn a_short_sound_is_remembered_after_the_meter_drops() {
        let (mut r, _rx) = resampler(1, 24_000.0);
        r.process(&vec![0.5f32; 240], |s| s); // 10 ms
        r.process(&vec![0.0f32; 240], |s| s);
        assert!(f32::from_bits(r.peak.load(Ordering::Relaxed)) > 0.4);
    }

    #[test]
    fn tracks_level_and_last_sound() {
        let (mut r, _rx) = resampler(1, 24_000.0);
        r.process(&vec![0.5f32; 480], |s| s);
        assert!(f32::from_bits(r.level.load(Ordering::Relaxed)) > 0.4);
        assert!(r.last_sound.load(Ordering::Relaxed) > 0);
    }
}
