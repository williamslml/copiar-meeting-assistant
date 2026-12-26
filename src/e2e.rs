//! Banco de casos contra Gemini real, con el mismo código de sesión que usa la app.
//! No se ejecuta solo: `COPIAR_E2E=<carpeta> cargo test live_cases -- --ignored --nocapture`.
//! La carpeta lleva `casos.json` (y los audios e imágenes que cite); escribe `resultados.json`.
//! Usa la clave y el modelo guardados en la configuración de la app: solo los lee, y la clave nunca se muestra.
mod relay;

use self::relay::{Cut, Relay};
use crate::events::{self, Cmd, Emitter, Ev};
use crate::gemini::{self, Session, SessionParams};
use crate::heard::SharedHeard;
use crate::{
    audio, history, i18n::Lang, models, profiles, prompts, secure, service_errors, settings,
    status::Status, store, summary,
};
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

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
    steps: Vec<Step>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Step {
    /// "audio" (archivo WAV), "frame" (JPEG), "text", "http" (petición por el respaldo, con `image` opcional),
    /// "corte" (se cae la red), "sin_cuota" (la clave se agota y se pasa a otra), "dicho" (un archivo de
    /// texto con un turno oído por línea) o "cierre" (el resumen de lo oído hasta aquí).
    kind: String,
    value: String,
    image: String,
}

#[derive(Serialize, Default)]
struct Turn {
    step: String,
    heard: String,
    reply: String,
    seconds: f32,
    status: Vec<String>,
    /// Lo que se le contó de la conversación a la conexión nueva.
    #[serde(skip_serializing_if = "String::is_empty")]
    memory: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    summary: Option<history::Summary>,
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
}

impl<'a> Run<'a> {
    fn start(
        rt: &'a tokio::runtime::Runtime,
        dir: &'a Path,
        case: &Case,
        key: &'a str,
        model: &str,
    ) -> Self {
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
        let relay = rt.block_on(Relay::start(gemini::Endpoint::google().live));
        // La misma clave hace de repuesto: basta para pasar por el cambio.
        let switches = case.steps.iter().any(|step| step.kind == "sin_cuota");
        let spare = switches.then(|| gemini::Spare {
            name: "Repuesto".into(),
            api_key: key.to_string(),
            model: model.to_string(),
        });
        let params = SessionParams {
            base_url: relay.base.clone(),
            other_side: prompts::other_side(&profile),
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
        };
        let heard = SharedHeard::default();
        let session = Session::start(rt.handle(), em.clone(), params, !case.manual, heard.clone());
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
        while self.rx.try_recv().is_ok() {}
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
        Some(turn)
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
        let said = self.heard.lock().unwrap().transcript(usize::MAX);
        said.lines().for_each(|line| session.add_turn(line, ""));
        turn.heard = format!("{} turnos, {} caracteres", said.lines().count(), said.len());
        if !summary::has_content(&session) {
            return turn.status.push("sin nada oído: no se pide".into());
        }
        let google = gemini::Endpoint::google();
        let found = self.rt.block_on(gemini::list_models(&google, self.key));
        let models = found.map(|list| models::vision_candidates(&list.vision));
        let (keys, models) = ([self.key.to_string()], models.unwrap_or_default());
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
    key: &str,
    model: &str,
) -> CaseResult {
    let run = Run::start(rt, dir, case, key, model);
    let connected = run.connects();
    let turns = if connected {
        case.steps
            .iter()
            .filter_map(|step| run.play(step))
            .collect()
    } else {
        vec![run.failed_connection()]
    };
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
    let mut results = Vec::new();
    for case in cases
        .iter()
        .filter(|c| only.is_empty() || only.split(',').any(|o| o == c.name))
    {
        let result = run_case(&rt, &dir, case, &key, &model);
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
