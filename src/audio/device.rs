//! El dispositivo de salida: abrirlo en modo loopback (WASAPI) y volver a abrirlo si cambia.
use super::{resampler::Resampler, Capture, Signals};
use crate::events::Cmd;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;

type Shared = Arc<Mutex<(Resampler, Instant)>>;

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
        s.0.set_input(config.channels as usize, rate);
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
            s.1 = Instant::now();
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
    let signals = Signals::new();
    let capture = Capture(signals.clone());
    let (ready, opened) = std::sync::mpsc::channel::<Option<String>>();
    std::thread::spawn(move || {
        capture_until_stopped(tx, signals, silence_ms, |e| drop(ready.send(e)))
    });
    let problem = opened.recv().unwrap_or_else(|e| Some(e.to_string()));
    (capture, problem)
}

/// El hilo de la captura. `opened` recibe, una vez, el motivo por el que no se pudo abrir (o nada).
fn capture_until_stopped(
    tx: UnboundedSender<Cmd>,
    signals: Signals,
    silence_ms: u32,
    opened: impl FnOnce(Option<String>),
) {
    let listener = tx.clone();
    let resampler = Resampler::new(tx, signals.clone(), silence_ms);
    // Compartido con el vigilante de silencios, con la hora del último dato recibido.
    let shared: Shared = Arc::new(Mutex::new((resampler, Instant::now())));
    let broken = Arc::new(AtomicBool::new(false));
    let mut device = default_device_id();
    let first = open_stream(&shared, &broken);
    opened(first.as_ref().err().cloned());
    let mut stream = first.ok();
    let mut last_check = Instant::now();
    while keep_capturing(&signals.stop, &listener) {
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
    signals.set_level(0.0); // sin captura, el medidor no debe quedarse con el último nivel
}

#[cfg(test)]
mod tests {
    use super::*;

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
            std::thread::sleep(Duration::from_millis(100));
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
    fn capture_ends_when_the_session_stops_listening() {
        let stop = AtomicBool::new(false);
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        assert!(keep_capturing(&stop, &tx));
        drop(rx); // la sesión terminó sola (cuota, red o clave)
        assert!(!keep_capturing(&stop, &tx));
    }
}
