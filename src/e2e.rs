//! Banco de casos contra Gemini real, con el mismo código de sesión que usa la app.
//! No se ejecuta solo: `COPIAR_E2E=<carpeta> cargo test live_cases -- --ignored --nocapture`.
//! La carpeta lleva `casos.json` (y los audios e imágenes que cite); escribe `resultados.json`.
//! Usa la clave y el modelo guardados en la configuración de la app (nunca se muestran).

use crate::events::{self, Cmd, Emitter, Ev};
use crate::gemini::{self, Session, SessionParams};
use crate::heard::SharedHeard;
use crate::{models, profiles, prompts, service_errors, settings};
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver};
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
    /// "audio" (archivo WAV), "frame" (JPEG), "text" o "http" (petición por el respaldo, con `image` opcional).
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
                if s == "Listening..." {
                    turn.status.push(format!(
                        "turno cerrado a los {:.1}s",
                        started.elapsed().as_secs_f32()
                    ));
                    if !turn.reply.is_empty() {
                        return;
                    }
                }
                turn.status.push(s);
            }
            _ => {}
        }
        if quick && last_reply.is_some_and(|t| t.elapsed() > Duration::from_millis(1500)) {
            return;
        }
    }
}

fn pcm(path: &Path) -> Vec<u8> {
    let bytes = std::fs::read(path).expect("audio del caso");
    let start = bytes
        .windows(4)
        .position(|w| w == b"data")
        .expect("WAV sin datos")
        + 8;
    bytes[start..].to_vec()
}

fn jpeg_b64(path: &Path) -> String {
    base64::engine::general_purpose::STANDARD.encode(std::fs::read(path).expect("imagen del caso"))
}

fn run_case(
    rt: &tokio::runtime::Runtime,
    dir: &Path,
    case: &Case,
    key: &str,
    model: &str,
) -> CaseResult {
    let (tx, rx) = channel();
    let em = Emitter::new(tx, eframe::egui::Context::default());
    let or = |v: &str, d: &str| {
        if v.is_empty() {
            d.to_string()
        } else {
            v.to_string()
        }
    };
    let saving = case.saving.unwrap_or(true);
    let meeting = or(&case.meeting, "es-US");
    let choice = or(&case.language, "auto");
    let language = prompts::answer_language(&meeting, &choice);
    let mut system = profiles::system_prompt(
        &[],
        &or(&case.profile, "interview"),
        &case.context,
        case.search,
    );
    if saving {
        system = prompts::without_examples(&system);
    }
    system.push_str(&prompts::style_rules(
        &or(&case.length, "short"),
        language,
        &or(&case.tone, "default"),
        &or(&case.level, "standard"),
    ));
    let params = SessionParams {
        base_url: gemini::Endpoint::google().live,
        api_key: key.to_string(),
        model: model.to_string(),
        system_prompt: system.clone(),
        language: meeting.clone(),
        google_search: case.search,
        silence_ms: 1200,
        saving,
        response_timeout: gemini::RESPONSE_TIMEOUT,
        spares: Vec::new(),
    };
    let session = Session::start(
        rt.handle(),
        em.clone(),
        params,
        !case.manual,
        SharedHeard::default(),
    );
    let started = Instant::now();
    while !session.is_ready() && started.elapsed() < Duration::from_secs(12) {
        std::thread::sleep(Duration::from_millis(100));
    }
    let mut result = CaseResult {
        name: case.name.clone(),
        connected: session.is_ready(),
        turns: Vec::new(),
    };
    if !result.connected {
        let mut status = Vec::new();
        while let Ok(ev) = rx.try_recv() {
            if let Ev::Status(s) = ev {
                status.push(s);
            }
        }
        result.turns.push(Turn {
            step: "conexión".into(),
            status,
            ..Default::default()
        });
        session.close();
        return result;
    }
    let send = session.sender();
    for step in &case.steps {
        let mut turn = Turn {
            step: format!("{} {}", step.kind, step.value),
            ..Default::default()
        };
        while rx.try_recv().is_ok() {}
        match step.kind.as_str() {
            "frame" => {
                let _ = send.send(Cmd::Frame(jpeg_b64(&dir.join(&step.value))));
                std::thread::sleep(gemini::FRAME_SETTLE);
                continue;
            }
            "audio" | "audio_rapido" => {
                // Igual que la app: bloques de 100 ms, un poco de silencio de cola y aviso de fin.
                let mut data = pcm(&dir.join(&step.value));
                data.extend(std::iter::repeat_n(0u8, 4800 * 9));
                for chunk in data.chunks(4800) {
                    let _ = send.send(Cmd::Audio(chunk.to_vec()));
                    std::thread::sleep(Duration::from_millis(100));
                }
                let _ = send.send(Cmd::AudioEnd);
                wait_reply(
                    &rx,
                    &mut turn,
                    Duration::from_secs(30),
                    step.kind == "audio_rapido",
                );
            }
            "camara" => {
                // Exactamente lo que envía el botón de la cámara.
                let request = prompts::screenshot_request(&meeting, &choice);
                let _ = send.send(Cmd::Text {
                    label: "Pantalla".into(),
                    text: request,
                    frame: None,
                });
                wait_reply(&rx, &mut turn, Duration::from_secs(30), false);
            }
            "boton" => {
                // Un botón rápido, con el mismo texto que envía la app.
                let q = &crate::views::QUICK_ACTIONS[step.value.parse::<usize>().unwrap_or(0)];
                let (label, text) = if language == "es" {
                    (q.0, q.2)
                } else {
                    (q.1, q.3)
                };
                let _ = send.send(Cmd::Text {
                    label: label.into(),
                    text: text.into(),
                    frame: None,
                });
                wait_reply(&rx, &mut turn, Duration::from_secs(30), false);
            }
            "text" => {
                let _ = send.send(Cmd::Text {
                    label: step.value.clone(),
                    text: step.value.clone(),
                    frame: None,
                });
                wait_reply(&rx, &mut turn, Duration::from_secs(30), false);
            }
            "http" => {
                let image = (!step.image.is_empty()).then(|| jpeg_b64(&dir.join(&step.image)));
                let t0 = Instant::now();
                let google = gemini::Endpoint::google();
                let candidates = rt
                    .block_on(gemini::list_models(&google, key))
                    .map(|l| models::vision_candidates(&l.vision))
                    .unwrap_or_default();
                for vision in candidates.into_iter().take(3) {
                    turn.status.push(format!("modelo de imagen: {vision}"));
                    let request = gemini::Analysis {
                        id: events::next_id(),
                        prompt: step.value.clone(),
                        system: Some(system.clone()),
                        jpeg_b64: image.clone(),
                        cut_note: "[cortada]".into(),
                    };
                    let models = std::slice::from_ref(&vision);
                    let keys = [key.to_string()];
                    let answer = gemini::analyze(&google, &keys, models, &request, &em);
                    match rt.block_on(answer) {
                        Ok((t, _)) => {
                            turn.reply = t;
                            break;
                        }
                        Err(e) => {
                            let retry = service_errors::is_transient(&e);
                            turn.status.push(format!(
                                "Error: {}",
                                e.chars().take(120).collect::<String>()
                            ));
                            if !retry {
                                break;
                            }
                        }
                    }
                }
                turn.seconds = t0.elapsed().as_secs_f32();
            }
            other => turn.status.push(format!("paso desconocido: {other}")),
        }
        result.turns.push(turn);
    }
    session.close();
    result
}

#[test]
#[ignore]
fn live_cases() {
    let Some(dir) = std::env::var_os("COPIAR_E2E") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let key = settings::load_credentials().api_key;
    assert!(
        !key.trim().is_empty(),
        "no hay clave en la configuración indicada por APPDATA"
    );
    let model = std::env::var("COPIAR_E2E_MODEL")
        .unwrap_or_else(|_| settings::load_config().gemini_live_model);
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
