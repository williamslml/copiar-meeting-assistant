//! Banco de casos contra Gemini real, con el mismo código de sesión que usa la app.
//! No se ejecuta solo: `COPIAR_E2E=<carpeta> cargo test live_cases -- --ignored --nocapture`.
//! La carpeta lleva `casos.json` (y los audios e imágenes que cite); escribe `resultados.json`.
//! Con `COPIAR_E2E_RELAY=<puerto>` no hace casos: atiende a la app abierta con `COPIAR_GOOGLE` (ver `desk`).
//! Usa la clave y el modelo guardados en la configuración de la app: solo los lee, y la clave nunca se muestra.
mod desk;
mod relay;
mod room;

use self::{
    desk::Desk,
    relay::{Cut, Relay},
    room::{Passed, Room},
};
use crate::attachments::{self, Attachment};
use crate::events::{self, Cmd, Emitter, Ev};
use crate::gemini::{self, Session, SessionParams, Transcriber, TranscriberParams, Voice};
use crate::heard::{SharedHeard, START, USER_SAID};
use crate::{
    audio, history, i18n::Lang, models, practice, profiles, prompts, secure, service_errors,
    settings, status::Status, store, summary,
};
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;

#[derive(Deserialize, Default)]
#[serde(default)]
struct Case {
    name: String,
    profile: String,
    context: String,
    length: String,
    language: String,
    tone: String,
    level: String,
    search: bool,
    saving: Option<bool>,
    manual: bool,
    /// Idioma de la reunión ("es-US" o "en-US").
    meeting: String,
    /// Es una práctica: con quién ("woman" o "man"). `echo` es lo que vuelve por los altavoces.
    practice: String,
    echo: f32,
    /// Segundos que tarda de más en llegar lo que manda Gemini.
    lag: f32,
    /// Instrucciones de un perfil propio, en lugar de `profile`.
    own_profile: String,
    /// Texto de un adjunto.
    attachment: String,
    steps: Vec<Step>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Step {
    /// "audio" (archivo WAV), "frame" (JPEG), "text", "http" (petición por el respaldo, con `image` opcional),
    /// "corte" (se cae la red), "sin_cuota" (la clave se agota y se pasa a otra), "microfono" (lo que dice
    /// quien usa la app: un WAV), "dicho" (un archivo de texto con un turno oído por línea, o de la persona
    /// si empieza por "[User said]: ") o "cierre" (el resumen de lo hablado hasta aquí).
    /// En una práctica: "practica" (quien practica dice un WAV; sin él, calla), "encima" (lo dice mientras
    /// habla la IA) y "cuelga" (a mitad de lo que diga la IA).
    kind: String,
    value: String,
    image: String,
    /// En "microfono", lo que suena a la vez en el equipo (otro WAV) y con qué volumen vuelve por los
    /// altavoces (0, con audífonos).
    sounding: String,
    echo: f32,
}

#[derive(Serialize, Default)]
struct Turn {
    step: String,
    heard: String,
    /// Lo que se entendió por el micrófono.
    #[serde(skip_serializing_if = "String::is_empty")]
    said: String,
    reply: String,
    seconds: f32,
    status: Vec<String>,
    /// Lo que se le contó de la conversación a la conexión nueva.
    #[serde(skip_serializing_if = "String::is_empty")]
    memory: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    summary: Option<history::Summary>,
    /// En una práctica, qué pasó con el sonido del micrófono.
    #[serde(skip_serializing_if = "Option::is_none")]
    sound: Option<Passed>,
    /// Lo que se dijeron la app y Gemini, con los segundos desde el principio del paso.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    wire: Vec<String>,
}

#[derive(Serialize)]
struct CaseResult {
    name: String,
    connected: bool,
    turns: Vec<Turn>,
}

/// Recoge lo que la app mostraría hasta que el modelo cierra su turno. Con `quick`, la siguiente
/// pregunta llega en cuanto el texto deja de crecer (como en una reunión, sin esperar al cierre).
fn wait_reply(rx: &Receiver<Ev>, turn: &mut Turn, timeout: Duration, quick: bool) {
    let started = Instant::now();
    let mut last_reply: Option<Instant> = None;
    while started.elapsed() < timeout {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Ev::Response { text: t, .. }) => {
                if turn.reply.is_empty() {
                    turn.seconds = started.elapsed().as_secs_f32();
                }
                turn.reply = t;
                last_reply = Some(Instant::now());
            }
            Ok(Ev::Heard(h)) => turn.heard = h,
            Ok(Ev::UserSaid { text, .. }) => {
                turn.said = format!("{} {text}", turn.said).trim().into()
            }
            Ok(Ev::MicrophoneFailed(why)) => turn.status.push(format!("micrófono: {why}")),
            Ok(Ev::Status(s)) => {
                if s == Status::Listening {
                    turn.status.push(format!(
                        "turno cerrado a los {:.1}s",
                        started.elapsed().as_secs_f32()
                    ));
                    if !turn.reply.is_empty() {
                        return;
                    }
                }
                turn.status.push(s.text(Lang::En));
            }
            _ => {}
        }
        if quick && last_reply.is_some_and(|t| t.elapsed() > Duration::from_millis(1500)) {
            return;
        }
    }
}

fn pcm(path: &Path) -> Vec<u8> {
    let wav = std::fs::read(path).expect("audio del caso");
    audio::wav_samples(&wav).expect("WAV sin datos").to_vec()
}

fn jpeg_b64(path: &Path) -> String {
    base64::engine::general_purpose::STANDARD.encode(std::fs::read(path).expect("imagen del caso"))
}

fn or(value: &str, default: &str) -> String {
    if value.is_empty() { default } else { value }.to_string()
}

/// Silencio que espera la app antes de responder.
const SILENCE_MS: u32 = 1200;
const REPLY_LIMIT: Duration = Duration::from_secs(30);
/// Lo que se espera a que el micrófono pase a texto, y a ver si la IA lo contesta.
const SAID_LIMIT: Duration = Duration::from_secs(12);
const RECONNECT_LIMIT: Duration = Duration::from_secs(30);

/// Un caso en marcha: la sesión y lo que hace falta para enviarle cada paso como lo haría la app.
struct Run<'a> {
    rt: &'a tokio::runtime::Runtime,
    dir: &'a Path,
    key: &'a str,
    system: String,
    /// Idioma de la reunión y el elegido para las respuestas.
    meeting: String,
    choice: String,
    em: Emitter,
    rx: Receiver<Ev>,
    relay: Relay,
    session: Session,
    heard: SharedHeard,
    /// Por dónde entra el audio del micrófono, si el caso lo usa.
    microphone: Option<UnboundedSender<Cmd>>,
    call: Option<Call>,
}

/// Lo propio de una práctica.
struct Call {
    room: Room,
    speech: audio::Speech,
    /// Lo que quedaría en el historial.
    record: std::cell::RefCell<history::Session>,
}

/// Con qué se conecta el banco: Google, o un servidor local en su propia prueba.
struct Service<'a> {
    google: String,
    key: &'a str,
    model: &'a str,
    /// El que transcribe el micrófono.
    transcription: Option<String>,
}

impl<'a> Run<'a> {
    fn start(
        rt: &'a tokio::runtime::Runtime,
        dir: &'a Path,
        case: &Case,
        service: Service<'a>,
    ) -> Self {
        let Service {
            google,
            key,
            model,
            transcription,
        } = service;
        let (em, rx) = Emitter::for_test();
        let saving = case.saving.unwrap_or(true);
        let meeting = or(&case.meeting, "es-US");
        let choice = or(&case.language, "auto");
        let profile = or(&case.profile, "interview");
        let mut system = profiles::system_prompt(&[], &profile, &case.context, case.search);
        if saving {
            system = prompts::without_examples(&system);
        }
        system.push_str(&prompts::style_rules(
            &or(&case.length, "short"),
            prompts::answer_language(&meeting, &choice),
            &or(&case.tone, "default"),
            &or(&case.level, "standard"),
        ));
        let practising = (!case.practice.is_empty()).then(|| {
            let speech = audio::Speech::default();
            let partner = practice::partner(&case.practice);
            let own = [profiles::CustomProfile {
                id: "1".into(),
                name: "Propio".into(),
                instructions: case.own_profile.clone(),
            }];
            let profile = if case.own_profile.is_empty() {
                &profile
            } else {
                "custom-1"
            };
            let attached = (!case.attachment.is_empty()).then(|| Attachment {
                name: "adjunto.pdf".into(),
                text: case.attachment.clone(),
                ..Default::default()
            });
            let attached = attachments::prompt_section(attached.as_slice());
            let background = format!("{}{attached}", case.context);
            let language = prompts::answer_language(&meeting, "auto");
            system = practice::instructions(partner, &own, profile, language, &background);
            let voice = Voice {
                name: partner.voice,
                speech,
                wait: gemini::PERSON_WAIT,
            };
            (partner.name, language, voice)
        });
        let speaks = case.steps.iter().any(|step| step.kind == "microfono");
        if speaks {
            system.push_str(&prompts::microphone_rules());
        }
        let relay = rt.block_on(Relay::start(
            google.clone(),
            Duration::from_secs_f32(case.lag),
        ));
        // La misma clave hace de repuesto: basta para pasar por el cambio.
        let switches = case.steps.iter().any(|step| step.kind == "sin_cuota");
        let spare = switches.then(|| gemini::Spare {
            name: "Repuesto".into(),
            api_key: key.to_string(),
            model: model.to_string(),
        });
        let params = SessionParams {
            base_url: relay.base.clone(),
            other_side: practising
                .as_ref()
                .map_or(prompts::other_side(&profile), |_| Some("User")),
            api_key: key.to_string(),
            model: model.to_string(),
            system_prompt: system.clone(),
            language: meeting.clone(),
            google_search: case.search,
            silence_ms: SILENCE_MS,
            saving,
            response_timeout: gemini::RESPONSE_TIMEOUT,
            min_rotate: gemini::MIN_ROTATE,
            spares: spare.into_iter().collect(),
            voice: practising.as_ref().map(|(.., voice)| voice.clone()),
        };
        let heard = SharedHeard::default();
        let session = Session::start(rt.handle(), em.clone(), params, !case.manual, heard.clone());
        let microphone = transcription.filter(|_| speaks).map(|model| {
            let params = TranscriberParams {
                base_url: google,
                model,
                key: session.key_handle(),
                session: session.sender(),
            };
            Transcriber::start(rt.handle(), em.clone(), params).1
        });
        let call = practising.map(|(name, language, voice)| {
            let _ = session.sender().send(Cmd::Text {
                id: events::next_id(),
                label: START.into(),
                text: START.into(),
                frame: None,
            });
            let speech = voice.speech;
            Call {
                room: Room::open(speech.clone(), session.sender(), SILENCE_MS, case.echo),
                speech,
                record: std::cell::RefCell::new(history::Session {
                    practice: Some(name.into()),
                    language: language.into(),
                    ..Default::default()
                }),
            }
        });
        Self {
            rt,
            dir,
            key,
            system,
            meeting,
            choice,
            em,
            rx,
            relay,
            session,
            heard,
            microphone,
            call,
        }
    }

    fn connects(&self) -> bool {
        let started = Instant::now();
        while !self.session.is_ready() && started.elapsed() < Duration::from_secs(12) {
            std::thread::sleep(Duration::from_millis(100));
        }
        self.session.is_ready()
    }

    /// Los estados que dejó una conexión que no llegó a servir.
    fn failed_connection(&self) -> Turn {
        let status = self.rx.try_iter().filter_map(|ev| match ev {
            Ev::Status(s) => Some(s.text(Lang::En)),
            _ => None,
        });
        Turn {
            step: "conexión".into(),
            status: status.collect(),
            ..Default::default()
        }
    }

    /// Hace un paso y recoge su respuesta. Una captura suelta no espera ninguna.
    fn play(&self, step: &Step) -> Option<Turn> {
        let mut turn = Turn {
            step: format!("{} {}", step.kind, step.value),
            ..Default::default()
        };
        if self.call.is_none() {
            while self.rx.try_recv().is_ok() {}
        }
        let started = Instant::now();
        match step.kind.as_str() {
            "frame" => {
                self.send(Cmd::Frame(jpeg_b64(&self.dir.join(&step.value))));
                std::thread::sleep(gemini::FRAME_SETTLE);
                return None;
            }
            "audio" | "audio_rapido" => {
                self.speak(&step.value);
                let quick = step.kind == "audio_rapido";
                wait_reply(&self.rx, &mut turn, REPLY_LIMIT, quick);
            }
            // Exactamente lo que envía el botón de la cámara.
            "camara" => {
                let request = prompts::screenshot_request(&self.meeting, &self.choice);
                self.ask(&mut turn, "Pantalla", &request);
            }
            // Un botón rápido, con el mismo texto que envía la app.
            "boton" => {
                let button = &prompts::QUICK_ACTIONS[step.value.parse::<usize>().unwrap_or(0)];
                let language = prompts::answer_language(&self.meeting, &self.choice);
                self.ask(&mut turn, button.label, button.prompt(language));
            }
            "text" => self.ask(&mut turn, &step.value, &step.value),
            "http" => self.ask_http(&mut turn, step),
            "microfono" => match &self.microphone {
                Some(microphone) => {
                    self.speak_beside(step, microphone);
                    wait_reply(&self.rx, &mut turn, SAID_LIMIT, false);
                }
                None => turn.status.push("no hay modelo que transcriba".into()),
            },
            "practica" | "encima" | "cuelga" => self.practise(&mut turn, step),
            "corte" => self.reconnect(&mut turn, Cut::Network),
            "sin_cuota" => self.reconnect(&mut turn, Cut::Quota),
            "dicho" => {
                let script = std::fs::read_to_string(self.dir.join(&step.value));
                let mut heard = self.heard.lock().unwrap();
                for line in script.expect("guion del caso").lines() {
                    heard.set_current(line);
                    heard.finish_turn();
                }
            }
            "cierre" => self.summarize(&mut turn),
            other => turn.status.push(format!("paso desconocido: {other}")),
        }
        // Lo que quedó del paso anterior sale con el tiempo en negativo.
        let since = |when: Instant| match when.checked_duration_since(started) {
            Some(after) => after.as_secs_f32(),
            None => -(started - when).as_secs_f32(),
        };
        turn.sound = self.call.as_ref().map(|call| call.room.passed());
        for leak in turn.sound.iter_mut().flat_map(|sound| &mut sound.leaks) {
            leak.at = since(leak.when);
        }
        let news = self.relay.news().into_iter();
        turn.wire = news
            .map(|(when, what)| format!("{:.2} {what}", since(when)))
            .collect();
        Some(turn)
    }

    /// Una intervención de quien practica, o su silencio, y lo que contesta la IA hasta que deja de oírse.
    fn practise(&self, turn: &mut Turn, step: &Step) {
        let call = self.call.as_ref().expect("el caso no es una práctica");
        let started = Instant::now();
        let limit = Duration::from_secs(60);
        let nap = || std::thread::sleep(Duration::from_millis(20));
        if step.kind != "practica" {
            while !call.speech.is_speaking() && started.elapsed() < limit {
                nap();
            }
            std::thread::sleep(Duration::from_millis(1_200));
        }
        if step.kind == "cuelga" {
            turn.reply = call.speech.untold();
            call.record.borrow_mut().add_exchange("", &turn.reply);
            return self.session.close();
        }
        if !step.value.is_empty() {
            call.room.say(&pcm(&self.dir.join(&step.value)));
            while call.room.person_speaks() {
                nap();
            }
        }
        let silent = Instant::now();
        let mut answered = false;
        while silent.elapsed() < limit {
            match self.rx.try_recv() {
                Ok(Ev::Heard(text)) => turn.heard = text,
                Ok(Ev::Exchange { said, reply }) => {
                    call.record.borrow_mut().add_exchange(&said, &reply);
                    turn.said = format!("{} {said}", turn.said).trim().into();
                    turn.reply = format!("{} {reply}", turn.reply).trim().into();
                    // El de lo que se cortó no es la respuesta.
                    answered = step.value.is_empty() || !said.is_empty();
                }
                Ok(Ev::Status(s)) if s != Status::Listening => turn.status.push(s.text(Lang::En)),
                Ok(_) => {}
                Err(_) => nap(),
            }
            if turn.seconds == 0.0 && call.speech.is_speaking() && !answered {
                turn.seconds = silent.elapsed().as_secs_f32();
            }
            if answered && !call.speech.is_speaking() {
                return;
            }
        }
        turn.status.push("sin respuesta".into());
    }

    fn send(&self, cmd: Cmd) {
        let _ = self.session.sender().send(cmd); // si la sesión terminó, el paso queda sin respuesta
    }

    /// Corta la conexión y espera a que la sesión vuelva sola.
    fn reconnect(&self, turn: &mut Turn, how: Cut) {
        let started = Instant::now();
        self.relay.cut(how);
        while started.elapsed() < RECONNECT_LIMIT {
            match self.rx.recv_timeout(Duration::from_millis(100)) {
                Ok(Ev::Status(s)) => {
                    turn.status.push(s.text(Lang::En));
                    if s == Status::Reconnected {
                        break;
                    }
                }
                Ok(Ev::KeySwitched(name)) => turn.status.push(format!("clave: {name}")),
                _ => {}
            }
        }
        turn.seconds = started.elapsed().as_secs_f32();
        let told = self.relay.instructions();
        let memory = told.find("Session reconnected.").map(|at| &told[at..]);
        turn.memory = memory.unwrap_or_default().to_string();
    }

    /// Igual que la app: bloques de 100 ms, un poco de silencio de cola y aviso de fin.
    fn speak(&self, file: &str) {
        let mut data = pcm(&self.dir.join(file));
        data.extend(std::iter::repeat_n(
            0u8,
            4800 * audio::hangover_chunks(SILENCE_MS) as usize,
        ));
        for chunk in data.chunks(4800) {
            self.send(Cmd::Audio(chunk.to_vec()));
            std::thread::sleep(Duration::from_millis(100));
        }
        self.send(Cmd::AudioEnd);
    }

    /// Lo que dice quien usa la app, a la vez que suena otra cosa, por el mismo camino que en la app.
    fn speak_beside(&self, step: &Step, microphone: &UnboundedSender<Cmd>) {
        const BLOCK: usize = 2_400; // 100 ms
        let sound = |file: &str| -> Vec<f32> {
            let bytes = if file.is_empty() {
                Vec::new()
            } else {
                pcm(&self.dir.join(file))
            };
            let (samples, _) = bytes.as_chunks::<2>();
            samples
                .iter()
                .map(|b| f32::from(i16::from_le_bytes(*b)) / 32_768.0)
                .collect()
        };
        let (said, sounding) = (sound(&step.value), sound(&step.sounding));
        let mut ears = audio::Ears::new(self.session.sender(), microphone.clone(), SILENCE_MS);
        let blocks = said.len().max(sounding.len()) / BLOCK + 25; // y el silencio que cierra la frase
        let started = Instant::now();
        for block in 0..blocks {
            let at = |sound: &[f32], i: usize| sound.get(i).copied().unwrap_or_default();
            let span = block * BLOCK..(block + 1) * BLOCK;
            let output: Vec<f32> = span.clone().map(|i| at(&sounding, i)).collect();
            // El eco tarda 80 ms en volver.
            let echo = |i: usize| i.checked_sub(1_920).map_or(0.0, |i| at(&sounding, i));
            let input: Vec<f32> = span.map(|i| at(&said, i) + step.echo * echo(i)).collect();
            ears.hear(100 * block as u64, &output, &input);
            // Al ritmo del sonido, también si el equipo va cargado.
            let due = Duration::from_millis(100 * (block as u64 + 1));
            std::thread::sleep(due.saturating_sub(started.elapsed()));
        }
    }

    fn ask(&self, turn: &mut Turn, label: &str, text: &str) {
        self.send(Cmd::Text {
            id: events::next_id(),
            label: label.into(),
            text: text.into(),
            frame: None,
        });
        wait_reply(&self.rx, turn, REPLY_LIMIT, false);
    }

    /// Lo mismo que hace la app al terminar una sesión.
    fn summarize(&self, turn: &mut Turn) {
        let started = Instant::now();
        let mut session = history::Session {
            language: prompts::answer_language(&self.meeting, &self.choice).into(),
            ..Default::default()
        };
        let mut said = self.heard.lock().unwrap().transcript(usize::MAX);
        if let Some(call) = &self.call {
            session = call.record.borrow().clone(); // aquí ya consta quién dijo qué
            said.clear();
        }
        let own = format!("[{USER_SAID}]: ");
        for (n, line) in (1..).zip(said.lines()) {
            match line.strip_prefix(&own) {
                Some(text) => session.add_user_words(n, text),
                None => session.add_turn(line, ""),
            }
        }
        turn.heard = format!("{} turnos, {} caracteres", said.lines().count(), said.len());
        if !summary::has_content(&session) {
            return turn.status.push("sin nada oído: no se pide".into());
        }
        let google = gemini::Endpoint::google();
        let found = self.rt.block_on(gemini::list_models(&google, self.key));
        let models = found.map(|list| models::vision_candidates(&list.vision));
        let (keys, mut models) = ([self.key.to_string()], models.unwrap_or_default());
        println!("MODELOS DE TEXTO {models:?}");
        if let Ok(chosen) = std::env::var("COPIAR_E2E_SUMMARY_MODEL") {
            models = vec![chosen]; // los de la app pueden no tener cuota ese día
        }
        let asked = summary::ask(&google, &keys, &models, &session, &self.em);
        match self.rt.block_on(asked) {
            Ok((summary, model)) => {
                turn.status.push(format!("modelo: {model}"));
                turn.summary = Some(summary);
            }
            Err(e) => turn.status.push(format!("Error: {e}")),
        }
        turn.seconds = started.elapsed().as_secs_f32();
    }

    /// La petición por el respaldo, con hasta tres modelos de imagen.
    fn ask_http(&self, turn: &mut Turn, step: &Step) {
        let started = Instant::now();
        let google = gemini::Endpoint::google();
        let found = self.rt.block_on(gemini::list_models(&google, self.key));
        let candidates = found.map(|l| models::vision_candidates(&l.vision));
        let request = gemini::Analysis {
            id: events::next_id(),
            prompt: step.value.clone(),
            system: Some(self.system.clone()),
            jpeg_b64: (!step.image.is_empty()).then(|| jpeg_b64(&self.dir.join(&step.image))),
            cut_note: "[cortada]".into(),
            schema: None,
        };
        let keys = [self.key.to_string()];
        for vision in candidates.unwrap_or_default().into_iter().take(3) {
            turn.status.push(format!("modelo de imagen: {vision}"));
            let model = [vision];
            let answer = gemini::analyze(&google, &keys, &model, &request, &self.em);
            match self.rt.block_on(answer) {
                Ok((text, _)) => {
                    turn.reply = text;
                    break;
                }
                Err(e) => {
                    let short: String = e.chars().take(120).collect();
                    turn.status.push(format!("Error: {short}"));
                    if !service_errors::is_transient(&e) {
                        break;
                    }
                }
            }
        }
        turn.seconds = started.elapsed().as_secs_f32();
    }
}

fn run_case(
    rt: &tokio::runtime::Runtime,
    dir: &Path,
    case: &Case,
    service: Service<'_>,
) -> CaseResult {
    let run = Run::start(rt, dir, case, service);
    let connected = run.connects();
    let turns = if connected {
        case.steps
            .iter()
            .filter_map(|step| run.play(step))
            .collect()
    } else {
        vec![run.failed_connection()]
    };
    if let Some(call) = &run.call {
        let wav = |what: &str| dir.join(format!("{what}-{}.wav", case.name));
        call.room.close(&wav("voz"), &wav("micro"));
    }
    run.session.close();
    CaseResult {
        name: case.name.clone(),
        connected,
        turns,
    }
}

/// Lo guardado por la app de verdad. Solo se lee: ni se aparta un archivo dañado ni se escribe nada.
fn saved<T: serde::de::DeserializeOwned + Default>(name: &str) -> T {
    let var = std::env::var_os;
    let dir = store::config_dir_in(var("APPDATA"), var("USERPROFILE"));
    secure::peek_json(&dir.join(name)).unwrap_or_default()
}

#[test]
#[ignore]
fn live_cases() {
    let Some(dir) = std::env::var_os("COPIAR_E2E") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let key = saved::<settings::Credentials>("credentials.json").api_key;
    assert!(
        !key.trim().is_empty(),
        "no hay clave en la configuración indicada por APPDATA"
    );
    if let Ok(port) = std::env::var("COPIAR_E2E_RELAY") {
        let google = gemini::Endpoint::google();
        let desk = Desk { dir, google, key };
        let rt = tokio::runtime::Runtime::new().unwrap();
        return rt.block_on(desk.attend(port.parse().expect("puerto")));
    }
    let model = std::env::var("COPIAR_E2E_MODEL")
        .unwrap_or_else(|_| saved::<settings::Config>("config.json").gemini_live_model);
    let only = std::env::var("COPIAR_E2E_ONLY").unwrap_or_default();
    let text = std::fs::read_to_string(
        dir.join(std::env::var("COPIAR_E2E_CASES").unwrap_or_else(|_| "casos.json".into())),
    )
    .expect("casos.json");
    let cases: Vec<Case> =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).expect("casos.json válido");
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let google = gemini::Endpoint::google();
    let found = rt.block_on(gemini::list_models(&google, &key));
    let transcription = found.map(|list| models::transcription_model(&list.transcription));
    let transcription = transcription.unwrap_or_default();
    println!("TRANSCRIPCIÓN {transcription:?}");
    let mut results = Vec::new();
    for case in cases
        .iter()
        .filter(|c| only.is_empty() || only.split(',').any(|o| o == c.name))
    {
        let service = Service {
            google: google.live.clone(),
            key: &key,
            model: &model,
            transcription: transcription.clone(),
        };
        let result = run_case(&rt, &dir, case, service);
        println!(
            "CASO {} conectado={} turnos={}",
            result.name,
            result.connected,
            result.turns.len()
        );
        results.push(result);
        std::fs::write(
            dir.join("resultados.json"),
            serde_json::to_string_pretty(&results).unwrap(),
        )
        .unwrap();
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// El paso del micrófono, contra un servidor local: lo que suena va a la sesión y lo que se dice, a la
/// transcripción; sin eco y como contexto.
#[test]
fn the_microphone_step_keeps_both_voices_apart() {
    use crate::testing::{accept_at, read, say, TempDir};
    use serde_json::json;
    let dir = TempDir::new();
    // Dos sonidos distintos de un segundo, con la cabecera mínima de un WAV.
    for (name, seed) in [("otra.wav", 7u32), ("yo.wav", 99)] {
        let mut state = seed;
        let noise = (0..24_000).flat_map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (((state >> 16) as i16) / 4).to_le_bytes()
        });
        let wav: Vec<u8> = b"data\0\0\0\0".iter().copied().chain(noise).collect();
        std::fs::write(dir.join(name), wav).unwrap();
    }
    let rt = tokio::runtime::Runtime::new().unwrap();
    let listener = rt
        .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
        .unwrap();
    let google = format!("ws://{}", listener.local_addr().unwrap());
    // Cuenta los bloques de la transcripción y contesta con una frase cuando se deja de hablar.
    let server = rt.spawn(async move {
        let (mut main, _) = accept_at(&listener).await;
        read(&mut main).await;
        say(&mut main, json!({ "setupComplete": {} })).await;
        let (mut mic, _) = accept_at(&listener).await;
        read(&mut mic).await;
        say(&mut mic, json!({ "setupComplete": {} })).await;
        let mut blocks = 0;
        while read(&mut mic).await["realtimeInput"]["audio"].is_object() {
            blocks += 1;
        }
        let phrase = json!({ "inputTranscription": { "text": "hola" }, "turnComplete": true });
        say(&mut mic, json!({ "serverContent": phrase })).await;
        // La sesión oye lo que suena y después se entera de lo que dijo la persona.
        loop {
            let message = read(&mut main).await;
            if message["clientContent"].is_object() {
                return (blocks, message);
            }
            assert!(message["realtimeInput"].is_object(), "{message}");
        }
    });
    let step = |value: &str, sounding: &str, echo| Step {
        kind: "microfono".into(),
        value: value.into(),
        sounding: sounding.into(),
        echo,
        ..Default::default()
    };
    let case = Case {
        steps: vec![step("yo.wav", "otra.wav", 0.0)],
        ..Default::default()
    };
    let service = Service {
        google,
        key: "k",
        model: "m",
        transcription: Some("t".into()),
    };
    let run = Run::start(&rt, &dir, &case, service);
    assert!(run.connects());
    let microphone = run.microphone.as_ref().unwrap();
    // Solo el eco de la otra voz: no se transcribe nada, ni se abre la conexión.
    run.speak_beside(&step("", "otra.wav", 0.4), microphone);
    let dictated = |ev| matches!(ev, Ev::UserSaid { .. });
    assert!(!run.rx.try_iter().any(dictated), "el eco no es la persona");
    run.speak_beside(&case.steps[0], microphone);
    let mut turn = Turn::default();
    wait_reply(&run.rx, &mut turn, Duration::from_secs(3), false);
    assert_eq!((turn.said.as_str(), turn.reply.as_str()), ("hola", ""));
    let (blocks, context) = rt.block_on(server).unwrap();
    // El segundo que habló y el silencio de cola, sin nada del eco de antes.
    assert!((10..=30).contains(&blocks), "{blocks} bloques");
    assert_eq!(context["clientContent"]["turnComplete"], false);
    run.session.close();
}
