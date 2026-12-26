//! La prueba de audio previa a la reunión.
use super::*;
use crate::{audio, events::Cmd};

/// Prueba de audio en curso.
pub struct AudioTest {
    pub capture: Capture,
    rx: tokio::sync::mpsc::UnboundedReceiver<Cmd>,
    started: Instant,
    peak: f32,
}

impl App {
    /// Escucha el audio del sistema unos segundos para comprobar que se oye. No se envía a ningún sitio.
    pub fn start_audio_test(&mut self) {
        self.stop_audio_test();
        self.audio_result = None;
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let (capture, problem) = (self.system.listen)(tx, self.prefs.reply_delay_ms);
        if problem.is_some() {
            capture.stop();
            self.audio_result = Some(audio::AudioCheck::NoDevice);
        } else {
            self.audio_test = Some(AudioTest {
                capture,
                rx,
                started: Instant::now(),
                peak: 0.0,
            });
        }
    }

    pub fn stop_audio_test(&mut self) {
        if let Some(t) = self.audio_test.take() {
            // La captura vio todos los búferes; el medidor, solo el último de cada vuelta.
            let peak = t.capture.stop();
            self.audio_result = Some(audio::check_level(peak.max(t.peak)));
        }
    }

    pub(super) fn tick_audio_test(&mut self, ctx: &egui::Context) {
        let on_screen = self.view == View::Home && self.home.step == 0;
        let Some(t) = &mut self.audio_test else {
            return;
        };
        while t.rx.try_recv().is_ok() {} // el audio se descarta: solo interesa el nivel
        t.peak = t.peak.max(t.capture.level());
        if !on_screen || t.started.elapsed() > Duration::from_secs(10) {
            self.stop_audio_test();
        } else {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
    }
}
