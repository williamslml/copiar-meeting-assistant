//! La prueba de audio previa a la reunión.
use super::*;
use crate::{audio, events::Cmd};

/// Prueba de audio en curso.
pub struct AudioTest {
    pub capture: Capture,
    rx: tokio::sync::mpsc::UnboundedReceiver<Cmd>,
    /// Desde cuándo se escucha; nada mientras se abre la salida.
    started: Option<Instant>,
}

/// Cuánto dura la prueba.
const LISTENING: Duration = Duration::from_secs(10);

impl App {
    /// Escucha el audio del sistema unos segundos para comprobar que se oye. No se envía a ningún sitio.
    pub fn start_audio_test(&mut self) {
        self.stop_audio_test();
        self.audio_result = None;
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        self.audio_test = Some(AudioTest {
            capture: (self.system.listen)(tx, self.prefs.reply_delay_ms),
            rx,
            started: None,
        });
    }

    pub fn stop_audio_test(&mut self) {
        if let Some(t) = self.audio_test.take() {
            let peak = t.capture.stop();
            // Sin llegar a abrir la salida no se ha escuchado nada: no hay resultado que dar.
            self.audio_result =
                (t.capture.opened() == Some(true)).then(|| audio::check_level(peak));
        }
    }

    pub(super) fn tick_audio_test(&mut self, ctx: &egui::Context) {
        let on_screen = self.view == View::Home && self.home.step == 0;
        let Some(t) = &mut self.audio_test else {
            return;
        };
        while t.rx.try_recv().is_ok() {} // el audio se descarta: solo interesa el nivel
        match t.capture.opened() {
            Some(true) => {
                t.started.get_or_insert_with(Instant::now);
            }
            Some(false) => {
                self.stop_audio_test();
                self.audio_result = Some(audio::AudioCheck::NoDevice);
                return;
            }
            None => {}
        }
        if !on_screen || t.started.is_some_and(|s| s.elapsed() > LISTENING) {
            self.stop_audio_test();
        } else {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{gemini::Endpoint, testing::app_data};

    fn app(listen: fn(tokio::sync::mpsc::UnboundedSender<Cmd>, u32) -> Capture) -> App {
        App::new(&egui::Context::default(), |_, _, _, _| {
            let mut system = System::fake(Endpoint::google());
            system.listen = listen;
            system
        })
        .unwrap()
    }

    #[test]
    fn the_test_waits_for_the_audio_output_and_says_if_it_cannot_be_opened() {
        let _data = app_data();
        let ctx = egui::Context::default();
        let mut waiting = app(|_, _| Capture::opening(None));
        waiting.start_audio_test();
        waiting.tick_audio_test(&ctx);
        let started = waiting.audio_test.as_ref().map(|t| t.started);
        assert_eq!(started, Some(None), "abrir la salida no gasta el tiempo");
        waiting.stop_audio_test();
        assert!(waiting.audio_result.is_none(), "no se llegó a escuchar");

        let mut failed = app(|_, _| Capture::opening(Some(false)));
        failed.start_audio_test();
        failed.tick_audio_test(&ctx);
        assert!(failed.audio_test.is_none());
        assert_eq!(failed.audio_result, Some(AudioCheck::NoDevice));
    }
}
