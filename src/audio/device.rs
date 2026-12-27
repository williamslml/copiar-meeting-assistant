//! El dispositivo que se escucha, la salida en modo loopback (WASAPI) o el micrófono: abrirlo y volver a
//! abrirlo si cambia o se desconecta.
use super::{resampler::Resampler, Capture, Device, Signals};
use crate::events::Cmd;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{InputCallbackInfo, InputStreamTimestamp, SampleFormat, StreamInstant};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;

type Shared = Arc<Mutex<(Resampler, Instant)>>;

/// La captura sigue mientras no se pida parar y alguien espere el audio.
fn keep_capturing(stop: &AtomicBool, tx: &UnboundedSender<Cmd>) -> bool {
    !stop.load(Ordering::SeqCst) && !tx.is_closed()
}

#[derive(Clone, Copy)]
pub(super) enum Source {
    Output,
    Microphone,
}

impl Source {
    /// El predeterminado de Windows.
    pub fn device(self) -> Option<cpal::Device> {
        let host = cpal::default_host();
        match self {
            Self::Output => host.default_output_device(),
            Self::Microphone => host.default_input_device(),
        }
    }

    pub fn config(self, device: &cpal::Device) -> Result<cpal::SupportedStreamConfig, cpal::Error> {
        match self {
            Self::Output => device.default_output_config(),
            Self::Microphone => device.default_input_config(),
        }
    }
}

/// Qué le pasa al dispositivo, según el error al abrirlo. Windows contesta `E_ACCESSDENIED` si el permiso
/// del micrófono está apagado, y cpal no lo distingue de los demás: se reconoce por su número, que no
/// depende del idioma.
fn refusal(error: &cpal::Error) -> Device {
    // El mismo código, como error de Windows (5) o como HRESULT (0x80070005).
    const ACCESS_DENIED: [&str; 2] = ["(os error 5)", "(os error -2147024891)"];
    let text = error.to_string();
    let denied = error.kind() == cpal::ErrorKind::PermissionDenied
        || ACCESS_DENIED.iter().any(|code| text.contains(code));
    if denied {
        Device::Denied
    } else {
        Device::Missing
    }
}

pub(super) fn default_device_id(source: Source) -> String {
    source
        .device()
        .and_then(|d| d.id().ok())
        .map(|id| id.to_string())
        .unwrap_or_default()
}

/// Quien anota que el flujo murió y hay que abrirlo de nuevo. Los cortes de búfer no lo detienen.
pub(super) fn breaks(broken: &Arc<AtomicBool>) -> impl FnMut(cpal::Error) + Send + 'static {
    let broken = broken.clone();
    move |e: cpal::Error| {
        let text = e.to_string().to_lowercase();
        if !text.contains("underrun") && !text.contains("overrun") {
            broken.store(true, Ordering::SeqCst);
        }
    }
}

/// A qué hora empezó a captarse un búfer, en ms de un reloj que comparten la salida y el micrófono.
fn captured_ms(times: InputStreamTimestamp) -> f64 {
    let late = times.callback.duration_since(times.capture);
    // Un controlador puede no dar la hora de captura: vale la de llegada.
    let at = if late < Duration::from_secs(5) {
        times.capture
    } else {
        times.callback
    };
    at.duration_since(StreamInstant::ZERO).as_secs_f64() * 1_000.0
}

/// Abre la captura del dispositivo predeterminado. `broken` avisa si el flujo muere.
fn open_stream(
    source: Source,
    shared: &Shared,
    broken: &Arc<AtomicBool>,
) -> Result<cpal::Stream, cpal::Error> {
    let device = source.device().ok_or(cpal::ErrorKind::DeviceNotAvailable)?;
    let supported = source.config(&device)?;
    let format = supported.sample_format();
    let rate = supported.sample_rate() as f32;
    let config: cpal::StreamConfig = supported.into();
    if let Ok(mut s) = shared.lock() {
        s.0.set_input(config.channels as usize, rate);
    }
    let err_fn = breaks(broken);
    fn run<T: Copy>(
        shared: &Shared,
        data: &[T],
        info: &InputCallbackInfo,
        to_f32: impl Fn(T) -> f32,
    ) {
        if let Ok(mut s) = shared.lock() {
            s.1 = Instant::now();
            s.0.captured_at(captured_ms(info.timestamp()));
            s.0.process(data, to_f32);
        }
    }
    let feed = shared.clone();
    // En WASAPI, abrir un dispositivo de salida como entrada activa el modo loopback.
    let stream = match format {
        SampleFormat::F32 => device.build_input_stream(
            config,
            move |d: &[f32], info| run(&feed, d, info, |s| s),
            err_fn,
            None,
        ),
        SampleFormat::I16 => device.build_input_stream(
            config,
            move |d: &[i16], info| run(&feed, d, info, |s| s as f32 / 32768.0),
            err_fn,
            None,
        ),
        SampleFormat::I32 => device.build_input_stream(
            config,
            move |d: &[i32], info| run(&feed, d, info, |s| s as f32 / 2_147_483_648.0),
            err_fn,
            None,
        ),
        _ => return Err(cpal::ErrorKind::UnsupportedConfig.into()),
    }?;
    stream.play()?;
    Ok(stream)
}

/// Empieza a capturar lo que suena sin hacer esperar a quien llama: abrir la salida puede tardar. Si no
/// se puede, `Capture::opened` lo dice y se sigue intentando cada segundo.
pub fn start(tx: UnboundedSender<Cmd>, silence_ms: u32) -> Capture {
    let signals = Signals::new();
    let resampler = Resampler::new(tx.clone(), signals.clone(), silence_ms);
    listen(Source::Output, tx, signals, resampler)
}

/// Igual, con el micrófono: acompaña a la captura del sistema, que le sirve para reconocer el eco y para
/// pausarse a la vez.
pub fn start_microphone(tx: UnboundedSender<Cmd>, system: &Capture, silence_ms: u32) -> Capture {
    let signals = system.0.for_microphone();
    let resampler = Resampler::microphone(tx.clone(), signals.clone(), silence_ms);
    listen(Source::Microphone, tx, signals, resampler)
}

fn listen(
    source: Source,
    listener: UnboundedSender<Cmd>,
    signals: Signals,
    resampler: Resampler,
) -> Capture {
    let capture = Capture(signals.clone());
    std::thread::spawn(move || {
        let id = || default_device_id(source);
        let open = |shared: &Shared, broken: &_| open_stream(source, shared, broken);
        capture_until_stopped(id, open, &listener, &signals, resampler);
    });
    capture
}

/// `id` dice cuál es ahora el dispositivo y `open` lo abre (las pruebas los simulan).
fn capture_until_stopped<S>(
    id: impl Fn() -> String,
    open: impl Fn(&Shared, &Arc<AtomicBool>) -> Result<S, cpal::Error>,
    listener: &UnboundedSender<Cmd>,
    signals: &Signals,
    resampler: Resampler,
) {
    // Compartido con el vigilante de silencios, con la hora del último dato recibido.
    let shared: Shared = Arc::new(Mutex::new((resampler, Instant::now())));
    let broken = Arc::new(AtomicBool::new(false));
    let open = || {
        let stream = open(&shared, &broken);
        signals.set_device(stream.as_ref().map_or_else(refusal, |_| Device::Open));
        stream.ok()
    };
    let mut device = id();
    let mut stream = open();
    let mut last_check = Instant::now();
    while keep_capturing(&signals.stop, listener) {
        std::thread::sleep(Duration::from_millis(100));
        if let Ok(mut s) = shared.lock() {
            if s.1.elapsed() > Duration::from_millis(150) {
                s.0.idle();
            }
        }
        // Si el flujo murió o cambió el dispositivo (p. ej. se conectaron audífonos), se abre de nuevo.
        if last_check.elapsed() >= Duration::from_secs(1) {
            last_check = Instant::now();
            let current = id();
            if broken.swap(false, Ordering::SeqCst) || current != device || stream.is_none() {
                drop(stream.take());
                if let Ok(mut s) = shared.lock() {
                    s.0.flush(); // el siguiente puede tardar en llegar
                }
                stream = open();
                device = current;
            }
        }
    }
    drop(stream);
    if let Ok(mut s) = shared.lock() {
        s.0.close();
    }
    signals.set_level(0.0); // sin captura, el medidor no debe quedarse con el último nivel
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_buffer_is_placed_when_it_was_captured_and_not_when_it_arrives() {
        let at = |capture, callback| {
            captured_ms(InputStreamTimestamp {
                capture: StreamInstant::from_millis(capture),
                callback: StreamInstant::from_millis(callback),
            })
        };
        assert_eq!(at(60_000, 60_450), 60_000.0);
        assert_eq!(at(0, 60_450), 60_450.0, "sin hora de captura");
    }

    /// Escucha el audio real del equipo y el micrófono 8 segundos. Solo cuenta niveles y bloques: no
    /// guarda ningún audio (a mano: `cargo test loopback -- --ignored --nocapture`).
    #[test]
    #[ignore]
    fn loopback_delivers_speech_and_closes_it() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let capture = start(tx, 1200);
        let (tx, mut said) = tokio::sync::mpsc::unbounded_channel();
        let microphone = start_microphone(tx, &capture, 1200);
        // El mismo micrófono sin saber qué suena: así se ve cuánto quita el filtro de eco.
        let (tx, mut unfiltered) = tokio::sync::mpsc::unbounded_channel();
        let bare = start_microphone(tx, &Capture::silent(), 1200);
        let (mut peak, mut loudest) = (0.0f32, 0.0f32);
        let (mut audio, mut ends) = (0, 0);
        for _ in 0..80 {
            std::thread::sleep(Duration::from_millis(100));
            peak = peak.max(capture.level());
            loudest = loudest.max(microphone.level());
            while let Ok(cmd) = rx.try_recv() {
                match cmd {
                    Cmd::Audio(_) => audio += 1,
                    Cmd::AudioEnd => ends += 1,
                    _ => {}
                }
            }
        }
        assert_eq!(capture.opened(), Some(true));
        println!("LOOPBACK pico={peak:.3} bloques={audio} finales={ends}");
        bare.stop();
        let blocks = |rx: &mut tokio::sync::mpsc::UnboundedReceiver<Cmd>| {
            let all = std::iter::from_fn(|| rx.try_recv().ok());
            all.filter(|cmd| matches!(cmd, Cmd::Audio(_))).count()
        };
        println!(
            "MICRÓFONO pico={loudest:.4} bloques={} sin filtro={}",
            blocks(&mut said),
            blocks(&mut unfiltered)
        );
        assert_eq!(microphone.device(), Device::Open);
        capture.toggle_pause();
        std::thread::sleep(Duration::from_millis(300));
        blocks(&mut said);
        std::thread::sleep(Duration::from_secs(1));
        assert_eq!(
            (blocks(&mut said), microphone.level()),
            (0, 0.0),
            "en pausa"
        );
        microphone.stop();
        std::thread::sleep(Duration::from_millis(500));
        assert!(said.is_closed(), "se soltó el micrófono");
        capture.stop();
        assert!(
            audio > 0 && ends > 0,
            "debe sonar una frase y después callar"
        );
    }

    #[test]
    fn a_device_that_changes_or_breaks_is_opened_again_and_a_missing_one_is_waited_for() {
        // Lo que hay enchufado y las veces que se abrió cada cosa.
        type Plugged = Arc<Mutex<(&'static str, Vec<&'static str>, Option<Arc<AtomicBool>>)>>;
        let plugged = Plugged::default();
        plugged.lock().unwrap().0 = "portátil";
        let signals = Signals::new();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let resampler = Resampler::microphone(tx.clone(), signals.clone(), 0);
        let capture = Capture(signals.clone());
        let (which, how) = (plugged.clone(), plugged.clone());
        let listening = std::thread::spawn(move || {
            let id = || which.lock().unwrap().0.to_string();
            let open = |shared: &Shared, broken: &Arc<AtomicBool>| {
                let mut plugged = how.lock().unwrap();
                if plugged.0.is_empty() {
                    return Err(cpal::ErrorKind::DeviceNotAvailable.into());
                }
                let name = plugged.0;
                plugged.1.push(name);
                plugged.2 = Some(broken.clone());
                let mut shared = shared.lock().unwrap();
                shared.0.set_input(1, 16_000.0);
                shared.0.process(&[0.3f32; 16_000], |s| s); // se oye desde que se abre
                Ok(())
            };
            capture_until_stopped(id, open, &tx, &signals, resampler);
        });
        let until = |device: Device, opened: &[&str]| {
            for _ in 0..60 {
                std::thread::sleep(Duration::from_millis(50));
                if capture.device() == device && plugged.lock().unwrap().1 == opened {
                    return;
                }
            }
            panic!("no llegó a {device:?} {opened:?}: {:?}", capture.device());
        };
        until(Device::Open, &["portátil"]);
        plugged.lock().unwrap().0 = "audífonos"; // cambia el predeterminado
        until(Device::Open, &["portátil", "audífonos"]);
        plugged.lock().unwrap().0 = ""; // se desconecta y no hay otro
        until(Device::Missing, &["portátil", "audífonos"]);
        while rx.try_recv().is_ok() {}
        plugged.lock().unwrap().0 = "audífonos";
        until(Device::Open, &["portátil", "audífonos", "audífonos"]);
        assert!(rx.try_recv().is_ok(), "se vuelve a oír");
        let broken = plugged.lock().unwrap().2.clone().unwrap();
        broken.store(true, Ordering::SeqCst); // el flujo muere sin que cambie el dispositivo
        until(
            Device::Open,
            &["portátil", "audífonos", "audífonos", "audífonos"],
        );
        capture.stop();
        listening.join().unwrap();
    }

    #[test]
    fn turning_the_microphone_off_right_after_speaking_delivers_the_whole_phrase() {
        let signals = Signals::new();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let resampler = Resampler::microphone(tx.clone(), signals.clone(), 0);
        let open = |shared: &Shared, _: &Arc<AtomicBool>| {
            let mut shared = shared.lock().unwrap();
            shared.0.set_input(1, 16_000.0);
            shared.0.process(&[0.3f32; 16_000], |s| s); // un segundo hablando
            signals.stop.store(true, Ordering::SeqCst); // y se apaga
            Ok(())
        };
        capture_until_stopped(String::new, open, &tx, &signals, resampler);
        let sent: Vec<Cmd> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
        let audio = sent.iter().filter(|c| matches!(c, Cmd::Audio(_))).count();
        assert_eq!((audio, sent.len()), (10, 11));
        assert!(matches!(sent.last(), Some(Cmd::AudioEnd)));
    }

    #[test]
    fn a_word_said_just_before_unplugging_the_microphone_does_not_wait_for_the_next_one() {
        let signals = Signals::new();
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let rx = Mutex::new(rx);
        let resampler = Resampler::microphone(tx.clone(), signals.clone(), 0);
        let plugged = AtomicBool::new(true);
        let open = |shared: &Shared, broken: &Arc<AtomicBool>| {
            if !plugged.swap(false, Ordering::SeqCst) {
                signals.stop.store(true, Ordering::SeqCst); // aquí acaba la prueba
                assert!(matches!(rx.lock().unwrap().try_recv(), Ok(Cmd::Audio(_))));
                return Err(cpal::ErrorKind::DeviceNotAvailable.into());
            }
            let mut shared = shared.lock().unwrap();
            shared.0.set_input(1, 16_000.0);
            shared.0.process(&[0.0f32; 16_000], |s| s);
            shared.0.process(&[0.3f32; 4_800], |s| s); // menos de lo que retiene el filtro
            broken.store(true, Ordering::SeqCst);
            Ok(())
        };
        capture_until_stopped(String::new, open, &tx, &signals, resampler);
    }

    #[test]
    fn a_blocked_permission_is_told_from_a_missing_microphone() {
        // Windows contesta E_ACCESSDENIED y cpal lo cuenta con el texto del sistema y uno de estos números.
        for code in [5, 0x8007_0005_u32 as i32] {
            let text = std::io::Error::from_raw_os_error(code).to_string();
            let error = cpal::Error::with_message(cpal::ErrorKind::BackendError, text);
            assert_eq!(refusal(&error), Device::Denied, "{error}");
        }
        let missing = cpal::ErrorKind::DeviceNotAvailable.into();
        assert_eq!(refusal(&missing), Device::Missing);
        assert_eq!(
            refusal(&cpal::ErrorKind::DeviceBusy.into()),
            Device::Missing
        );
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
