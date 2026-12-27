//! La salida de audio por la que habla la IA en una práctica: la predeterminada de Windows. Si cambia o se
//! desconecta, se abre la nueva.
use super::device::{breaks, default_device_id, Source};
use super::speech::{Speech, SPEECH_RATE};
use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Cada cuánto se comprueba el dispositivo.
const CHECK: Duration = Duration::from_secs(1);
/// Sin dispositivo, cada cuánto avanza la voz en silencio.
const STEP: Duration = Duration::from_millis(20);

/// Mientras exista, la voz suena.
pub struct Speaker(Arc<AtomicBool>);

impl Drop for Speaker {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

impl Speaker {
    /// Una que no abre ningún dispositivo ni hace avanzar la voz.
    #[cfg(test)]
    pub fn silent() -> Self {
        Self(Arc::default())
    }

    /// Una sin dispositivo, en la que la voz avanza a su ritmo (el banco de `e2e`).
    #[cfg(test)]
    pub fn mute(speech: Speech) -> Self {
        Self::on(speech, |_, _| None::<()>)
    }

    fn on<S>(
        speech: Speech,
        open: impl Fn(&Speech, &Arc<AtomicBool>) -> Option<S> + Send + 'static,
    ) -> Self {
        let stop = Arc::<AtomicBool>::default();
        let stopped = stop.clone();
        std::thread::spawn(move || {
            let id = || default_device_id(Source::Output);
            speak_until(&stopped, &speech, id, open);
        });
        Self(stop)
    }
}

/// Empieza a sonar lo que haya en `speech` sin hacer esperar a quien llama.
pub fn speak(speech: Speech) -> Speaker {
    Speaker::on(speech, |speech, broken| open(speech, broken).ok())
}

/// `id` dice cuál es ahora la salida y `open` la abre (las pruebas las simulan).
fn speak_until<S>(
    stop: &AtomicBool,
    speech: &Speech,
    id: impl Fn() -> String,
    open: impl Fn(&Speech, &Arc<AtomicBool>) -> Option<S>,
) {
    let broken = Arc::new(AtomicBool::new(false));
    let mut device = id();
    let mut stream = open(speech, &broken);
    let mut checked = Instant::now();
    let mut told = Instant::now();
    while !stop.load(Ordering::SeqCst) {
        std::thread::sleep(STEP);
        if stream.is_none() {
            // Aunque no se oiga, la conversación sigue: los subtítulos y los turnos avanzan igual.
            let mut unheard = vec![0.0; silence(told.elapsed())];
            speech.fill(&mut unheard, SPEECH_RATE as f32, told);
        }
        told = Instant::now();
        if checked.elapsed() >= CHECK {
            checked = told;
            let current = id();
            if broken.swap(false, Ordering::SeqCst) || current != device || stream.is_none() {
                drop(stream.take());
                stream = open(speech, &broken);
                device = current;
            }
        }
    }
}

/// Cuántas muestras avanza la voz en ese tiempo sin salida. Con tope: si el equipo estuvo suspendido, pueden
/// ser horas.
fn silence(passed: Duration) -> usize {
    (passed.min(CHECK).as_secs_f64() * SPEECH_RATE as f64) as usize
}

fn open(speech: &Speech, broken: &Arc<AtomicBool>) -> Result<cpal::Stream, cpal::Error> {
    let device = Source::Output
        .device()
        .ok_or(cpal::ErrorKind::DeviceNotAvailable)?;
    let config = Source::Output.config(&device)?;
    let stream = match config.sample_format() {
        SampleFormat::F32 => build::<f32>(&device, config.into(), speech, broken),
        SampleFormat::I16 => build::<i16>(&device, config.into(), speech, broken),
        SampleFormat::I32 => build::<i32>(&device, config.into(), speech, broken),
        _ => return Err(cpal::ErrorKind::UnsupportedConfig.into()),
    }?;
    stream.play()?;
    Ok(stream)
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    speech: &Speech,
    broken: &Arc<AtomicBool>,
) -> Result<cpal::Stream, cpal::Error> {
    let speech = speech.clone();
    let (channels, rate) = (config.channels as usize, config.sample_rate as f32);
    let mut mono = Vec::new();
    let play = move |out: &mut [T], info: &cpal::OutputCallbackInfo| {
        let time = info.timestamp();
        let when = Instant::now() + time.playback.duration_since(time.callback);
        mono.resize(out.len() / channels, 0.0);
        speech.fill(&mut mono, rate, when);
        for (frame, sample) in out.chunks_mut(channels).zip(&mono) {
            frame.fill(T::from_sample(*sample));
        }
    };
    device.build_output_stream(config, play, breaks(broken), None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn after_a_suspension_the_silence_does_not_fill_the_memory() {
        assert_eq!(silence(STEP), SPEECH_RATE / 50);
        assert_eq!(silence(Duration::from_secs(8 * 3_600)), SPEECH_RATE);
    }

    #[test]
    fn a_new_output_is_opened_and_without_one_the_voice_still_goes_on() {
        let speech = Speech::default();
        speech.words("Hola.");
        speech.voice(&vec![1u8; 4 * SPEECH_RATE]);
        let plugged = Arc::new(Mutex::new((String::new(), Vec::new())));
        let (which, how) = (plugged.clone(), plugged.clone());
        let stop = Arc::<AtomicBool>::default();
        let (stopped, voice) = (stop.clone(), speech.clone());
        let playing = std::thread::spawn(move || {
            let id = || which.lock().unwrap().0.clone();
            let open = |_: &Speech, _: &Arc<AtomicBool>| {
                let mut plugged = how.lock().unwrap();
                let name = plugged.0.clone();
                plugged.1.push(name.clone());
                (!name.is_empty()).then_some(())
            };
            speak_until(&stopped, &voice, id, open);
        });
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(speech.heard(), "Hola.", "avanza sin salida");
        plugged.lock().unwrap().0 = "audífonos".into();
        std::thread::sleep(Duration::from_millis(1_300));
        assert_eq!(plugged.lock().unwrap().1.last().unwrap(), "audífonos");
        stop.store(true, Ordering::SeqCst);
        playing.join().unwrap();
    }
}
