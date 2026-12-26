//! Lo que se pide: texto escrito, botones rápidos y el botón de pantalla.
use super::{connection::start_with_key, *};
use crate::{
    events::{next_id, Cmd},
    gemini, prompts, screen,
    service_errors::error_advice,
    vision,
};

/// Lo que se va a pedir, ya decidido si lleva la pantalla.
struct Request {
    id: u64,
    label: String,
    prompt: String,
    with_screen: bool,
    /// La persona pidió la pantalla: sin ella no se responde.
    required: bool,
}

impl App {
    /// Acción rápida (botón): envía una instrucción predefinida sin escribir.
    pub fn quick_ask(&mut self, label: &str, prompt: &str) {
        self.ask(label, prompt.to_string(), Origin::Button);
    }

    pub fn send_text(&mut self) {
        let mut input = std::mem::take(&mut self.text_input);
        submit_typed(&mut input, |label, text| {
            self.ask(&label, text, Origin::Typed)
        });
        self.text_input = input;
    }

    /// Botón de pantalla: mira la pantalla y lo que se ha oído, y responde.
    pub fn analyze_screen(&mut self) {
        if self.meeting.analyzing() && self.meeting.simulated.is_none() {
            return;
        }
        let label = self.lang.tr("Screen").to_string();
        let prompt =
            prompts::screenshot_request(&self.prefs.selected_language, &self.prefs.answer_language);
        self.ask(&label, prompt, Origin::Screen);
    }

    /// Punto único para texto escrito, botones rápidos y el botón de pantalla.
    /// Siempre se responde con lo que se oye; la pantalla se añade solo si hace falta (o si el usuario la pide).
    /// Devuelve `false` si no se pudo pedir (sin sesión, sin modelo o con otra petición en curso).
    fn ask(&mut self, label: &str, prompt: String, origin: Origin) -> bool {
        if self.meeting.simulated.is_some() {
            self.simulated_reply(label);
            return true;
        }
        let Some(live) = &self.live else {
            return false;
        };
        let ready = live.session.is_ready();
        if blocks_repeat(ready, self.meeting.analyzing()) {
            return false;
        }
        let required = origin == Origin::Screen;
        let recent = self
            .meeting
            .heard_log
            .lock()
            .map(|h| h.recent(30))
            .unwrap_or_default();
        let request = Request {
            id: next_id(),
            label: label.to_string(),
            with_screen: vision::wants_screen(
                ScreenMode::from_pref(&self.prefs.screen_mode),
                required,
                typed_part(origin, &prompt),
                &recent,
            ),
            prompt,
            required,
        };
        self.meeting.heard = label.to_string();
        if ready {
            self.ask_live(request);
            true
        } else {
            self.ask_http(request)
        }
    }

    /// Sesión en vivo: el fotograma (si hace falta) y la petición viajan juntos y en orden.
    fn ask_live(&mut self, request: Request) {
        self.meeting.status = Status::Sent;
        if request.required {
            self.meeting.pending = Some(super::session::Pending {
                id: request.id,
                since: Instant::now(),
                live: true,
            });
        }
        let Some(live) = &self.live else { return };
        let tx = live.session.sender();
        let em = self.session_emitter();
        let quality = self.prefs.selected_image_quality.clone();
        let (lang, grab) = (self.lang, self.system.grab);
        spawn_in_order(
            self.rt.handle(),
            &mut self.meeting.last_request,
            async move {
                // La captura se envía ya y va también con la petición, por si hay que repetirla tras un corte.
                let mut frame = None;
                if request.with_screen && em.is_current() {
                    let shot = take_shot(grab, screen::LIVE_WIDTH, quality).await;
                    match screen_reply(request.required, shot) {
                        Ok(Some(jpeg)) => {
                            frame = Some(jpeg.clone());
                            let _ = tx.send(Cmd::Frame(jpeg));
                            em.emit(Ev::FrameSent);
                            tokio::time::sleep(gemini::FRAME_SETTLE).await;
                        }
                        // Si no se pidió la pantalla, se responde solo con el audio.
                        Ok(None) => {}
                        Err(failed) => return refuse(&em, request.id, lang.tr(failed)),
                    }
                }
                let _ = tx.send(Cmd::Text {
                    id: request.id,
                    label: request.label,
                    text: request.prompt,
                    frame,
                });
            },
        );
    }

    /// Respaldo: la sesión se está reconectando. Se responde por HTTP con lo oído (y la pantalla si hace falta).
    fn ask_http(&mut self, request: Request) -> bool {
        // El modelo sale de la lista de Google; sin ella no se inventa ninguno.
        if self.vision_models.is_empty() {
            let msg = self
                .lang
                .tr("No model available. Test the connection again.");
            self.meeting
                .answers
                .put(next_id(), &request.label, msg.to_string());
            return false;
        }
        self.meeting.pending = Some(super::session::Pending {
            id: request.id,
            since: Instant::now(),
            live: false,
        });
        let em = self.session_emitter();
        let mut keys = self.all_keys();
        // Se empieza por la clave con la que va la sesión: las anteriores ya se quedaron sin cuota.
        if let Some(live) = &self.live {
            start_with_key(&mut keys, &live.session.active_key());
        }
        let quality = self.prefs.selected_image_quality.clone();
        let models = self.vision_models.clone();
        let transcript = self
            .meeting
            .heard_log
            .lock()
            .map(|h| h.transcript(4000))
            .unwrap_or_default();
        let mut analysis = gemini::Analysis {
            id: request.id,
            prompt: with_transcript(&request.prompt, &transcript),
            system: Some(self.system_prompt(false)),
            jpeg_b64: None,
            cut_note: self.lang.tr(gemini::CUT_NOTE).into(),
            schema: None,
        };
        let (lang, grab, google) = (self.lang, self.system.grab, self.system.google.clone());
        self.rt.spawn(async move {
            // Si se detuvo la sesión (o se borró todo), no se captura ni se envía nada más.
            if !em.is_current() {
                return;
            }
            let shot = if request.with_screen {
                take_shot(grab, screen::DETAIL_WIDTH, quality).await
            } else {
                None
            };
            match screen_reply(request.required, shot) {
                Ok(jpeg) => analysis.jpeg_b64 = jpeg,
                Err(failed) => return refuse(&em, analysis.id, lang.tr(failed)),
            }
            // Si un modelo está saturado o sin cuota se prueba el siguiente, y después otra clave.
            match gemini::analyze(&google, &keys, &models, &analysis, &em).await {
                Ok((response, model)) => {
                    em.emit(Ev::Analysis {
                        id: request.id,
                        with_screen: analysis.jpeg_b64.is_some(),
                        prompt: request.label,
                        response,
                        model,
                    });
                    em.emit(Ev::AnalysisDone(request.id));
                }
                Err(e) => refuse(&em, analysis.id, lang.tr(error_advice(&e))),
            }
        });
        true
    }

    /// Si la respuesta ya no va a llegar, el botón vuelve a estar disponible.
    pub(super) fn release_expired_analysis(&mut self) {
        let keys = 1 + self.creds.extra.len() as u32;
        let expired = |started: Instant| analysis_expired(started.elapsed(), keys);
        self.meeting.pending.take_if(|p| expired(p.since));
    }
}

/// Dice en la tarjeta de la respuesta por qué no la hay.
fn refuse(em: &Emitter, id: u64, reason: &str) {
    em.emit(Ev::Response {
        id,
        request: Some(id),
        text: reason.to_string(),
    });
    em.emit(Ev::AnalysisDone(id));
}

/// Captura la pantalla sin detener a los demás. Nada si no se pudo.
async fn take_shot(grab: screen::Grab, width: u32, quality: String) -> Option<String> {
    tokio::task::spawn_blocking(move || screen::capture(grab, width, &quality))
        .await
        .ok()?
        .ok()
}

/// La petición con lo que se ha oído: por HTTP el modelo no conoce la conversación.
fn with_transcript(prompt: &str, transcript: &str) -> String {
    if transcript.is_empty() {
        return prompt.to_string();
    }
    format!("{prompt}\n\nWhat has been said in the conversation recently:\n{transcript}")
}

/// Quién hace la petición.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    Typed,
    Button,
    Screen,
}

/// La parte que escribió la persona: es lo único donde se buscan referencias a la pantalla.
fn typed_part(origin: Origin, prompt: &str) -> &str {
    // La instrucción fija de un botón nombra la pantalla: buscarla ahí la enviaría en cada clic.
    match origin {
        Origin::Typed => prompt,
        Origin::Button | Origin::Screen => "",
    }
}

/// Si la persona pidió la pantalla y no se pudo capturar, se le dice en vez de responder sin ella.
fn screen_reply<T>(required: bool, shot: Option<T>) -> Result<Option<T>, &'static str> {
    if required && shot.is_none() {
        return Err("Could not capture the screen. Unlock it and try again.");
    }
    Ok(shot)
}

/// Las peticiones en vivo salen en el orden en que se pulsaron: la que espera una captura no puede
/// llegar después de la siguiente, o se respondería al clic anterior.
fn spawn_in_order(
    rt: &tokio::runtime::Handle,
    last: &mut Option<tokio::task::JoinHandle<()>>,
    job: impl std::future::Future<Output = ()> + Send + 'static,
) {
    let previous = last.take();
    *last = Some(rt.spawn(async move {
        if let Some(previous) = previous {
            // Con plazo: una captura colgada no puede retener para siempre lo que se pulsa después.
            let _ = tokio::time::timeout(Duration::from_secs(10), previous).await;
        }
        job.await;
    }));
}

/// El aviso de "analizando" solo se apaga solo si la respuesta ya no puede llegar.
/// Cada clave puede gastar el plazo entero.
fn analysis_expired(elapsed: Duration, keys: u32) -> bool {
    elapsed > gemini::ANALYSIS_LIMIT * keys
}

/// Envía lo escrito. La caja solo se vacía si de verdad se envió: si no, se perdería.
fn submit_typed(input: &mut String, ask: impl FnOnce(String, String) -> bool) {
    let text = input.trim().to_string();
    if text.is_empty() {
        return;
    }
    let label = text.chars().take(80).collect();
    if ask(label, text) {
        input.clear();
    }
}

/// Sin conexión en vivo, cada clic sería otra petición HTTP: hasta que la anterior empieza a responder, no se repite.
fn blocks_repeat(live_ready: bool, busy: bool) -> bool {
    !live_ready && busy
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_typed_stays_in_the_box_when_it_cannot_be_sent() {
        let mut input = "  mi pregunta ".to_string();
        submit_typed(&mut input, |_, _| false);
        assert_eq!(input, "  mi pregunta ");
        submit_typed(&mut input, |label, text| {
            label == "mi pregunta" && text == "mi pregunta"
        });
        assert!(input.is_empty());
    }

    #[test]
    fn analysing_stays_while_another_model_may_still_answer() {
        // Tres modelos, cada uno con 15 s para conectar y 25 s sin recibir nada.
        assert!(!analysis_expired(Duration::from_secs(119), 1));
        assert!(analysis_expired(Duration::from_secs(121), 1));
        // Con una clave de repuesto, el doble.
        assert!(!analysis_expired(Duration::from_secs(239), 2));
    }

    #[test]
    fn a_quick_button_does_not_send_the_screen_because_of_its_own_instruction() {
        for action in &prompts::QUICK_ACTIONS {
            for prompt in ["es", "en"].map(|language| action.prompt(language)) {
                assert!(
                    !vision::wants_screen(
                        ScreenMode::Auto,
                        false,
                        typed_part(Origin::Button, prompt),
                        ""
                    ),
                    "{prompt}"
                );
            }
        }
        assert_eq!(typed_part(Origin::Typed, "mira"), "mira");
    }

    #[test]
    fn a_requested_screen_that_cannot_be_captured_is_said() {
        assert!(screen_reply::<u8>(true, None).is_err());
        assert_eq!(screen_reply::<u8>(false, None), Ok(None));
        assert_eq!(screen_reply(true, Some(1)), Ok(Some(1)));
    }

    #[test]
    fn a_button_is_not_repeated_while_the_fallback_answers() {
        assert!(blocks_repeat(false, true));
        assert!(!blocks_repeat(false, false));
        assert!(
            !blocks_repeat(true, true),
            "en vivo un segundo botón es legítimo"
        );
    }

    #[test]
    fn requests_leave_in_the_order_they_were_pressed() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let mut last = None;
        // La primera espera la captura de la pantalla; la segunda no captura nada.
        for (label, wait) in [("Capturar", 200u64), ("Resumir", 0)] {
            let tx = tx.clone();
            spawn_in_order(rt.handle(), &mut last, async move {
                tokio::time::sleep(Duration::from_millis(wait)).await;
                tx.send(label).unwrap();
            });
        }
        let sent: Vec<_> = (0..2)
            .map(|_| rx.recv_timeout(Duration::from_secs(5)).unwrap())
            .collect();
        assert_eq!(sent, ["Capturar", "Resumir"]);
    }
}
