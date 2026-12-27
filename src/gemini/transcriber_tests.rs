//! La transcripción del micrófono contra un servidor local.
use super::transcriber::*;
use crate::events::{Cmd, Emitter, Ev};
use crate::testing::{accept_at, read, refuse, say, Server};
use serde_json::{json, Value};
use std::sync::{mpsc::Receiver, Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

struct Mic {
    listener: TcpListener,
    key: Arc<Mutex<String>>,
    audio: UnboundedSender<Cmd>,
    /// Lo que se le cuenta a la sesión.
    told: UnboundedReceiver<Cmd>,
    events: Receiver<Ev>,
}

impl Mic {
    async fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (em, events) = Emitter::for_test();
        let (session, told) = tokio::sync::mpsc::unbounded_channel();
        let key = Arc::new(Mutex::new("k-uno".to_string()));
        let params = TranscriberParams {
            base_url: format!("ws://{}", listener.local_addr().unwrap()),
            model: "transcribe".into(),
            key: key.clone(),
            session,
        };
        let rt = tokio::runtime::Handle::current();
        let (_, audio) = Transcriber::start(&rt, em, params);
        Self {
            listener,
            key,
            audio,
            told,
            events,
        }
    }

    fn speak(&self) {
        let _ = self.audio.send(Cmd::Audio(vec![1; 3_200]));
    }

    /// Acepta la conexión y su configuración. Devuelve también la dirección, que lleva la clave.
    async fn accept(&self) -> (Server, String) {
        let (mut ws, uri) = accept_at(&self.listener).await;
        let setup = read(&mut ws).await;
        assert_eq!(setup["setup"]["model"], "models/transcribe");
        say(&mut ws, json!({ "setupComplete": {} })).await;
        (ws, uri)
    }

    async fn said(&mut self) -> String {
        let next = tokio::time::timeout(Duration::from_secs(10), self.told.recv()).await;
        match next.expect("no llegó la frase") {
            Some(Cmd::UserSaid(text)) => text,
            _ => panic!("se esperaba lo que dijo la persona"),
        }
    }

    async fn failure(&self) -> &'static str {
        for _ in 0..500 {
            if let Ok(Ev::MicrophoneFailed(advice)) = self.events.try_recv() {
                return advice;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("no se avisó del fallo")
    }

    /// ¿Se abre una conexión en ese tiempo?
    async fn connects_within(&self, time: Duration) -> bool {
        tokio::time::timeout(time, self.listener.accept())
            .await
            .is_ok()
    }
}

fn heard(text: &str) -> Value {
    json!({ "serverContent": { "inputTranscription": { "text": text } } })
}

fn turn_end() -> Value {
    json!({ "serverContent": { "turnComplete": true } })
}

#[tokio::test]
async fn it_connects_only_when_the_person_speaks_and_tells_each_phrase() {
    let mut mic = Mic::new().await;
    let _ = mic.audio.send(Cmd::AudioEnd);
    assert!(!mic.connects_within(Duration::from_millis(300)).await);
    mic.speak();
    let (mut ws, uri) = mic.accept().await;
    assert!(uri.contains(".v1beta.") && uri.ends_with("key=k-uno"));
    let sent = read(&mut ws).await;
    let kind = &sent["realtimeInput"]["audio"]["mimeType"];
    assert_eq!(kind, "audio/pcm;rate=16000");
    let _ = mic.audio.send(Cmd::AudioEnd);
    assert_eq!(read(&mut ws).await["realtimeInput"]["audioStreamEnd"], true);
    say(&mut ws, heard("Cuesta diez soles.")).await;
    say(&mut ws, heard("Y empieza el martes.")).await;
    say(&mut ws, turn_end()).await;
    assert_eq!(mic.said().await, "Cuesta diez soles. Y empieza el martes.");
    // Sin el aviso de fin, la frase se da por terminada tras una pausa. Un ruido no es una frase.
    say(&mut ws, heard("Sí")).await;
    assert_eq!(mic.said().await, "Sí");
    say(&mut ws, heard("...")).await;
    say(&mut ws, turn_end()).await;
    say(&mut ws, heard("Vale")).await;
    assert_eq!(mic.said().await, "Vale");
}

#[tokio::test]
async fn a_connection_closed_after_a_while_is_opened_again_without_warning() {
    let mut mic = Mic::new().await;
    for (n, key) in ["k-uno", "k-dos", "k-dos", "k-dos", "k-dos"]
        .iter()
        .enumerate()
    {
        mic.speak();
        let (mut ws, uri) = mic.accept().await;
        assert!(uri.ends_with(key), "usa la clave de la sesión: {uri}");
        say(&mut ws, heard(&format!("frase {n}"))).await;
        drop(ws); // Google cierra la conexión cada pocos minutos
        assert_eq!(mic.said().await, format!("frase {n}"));
        *mic.key.lock().unwrap() = "k-dos".into(); // la sesión cambió de clave
    }
    assert!(mic.events.try_recv().is_err());
}

#[tokio::test]
async fn a_goodbye_changes_the_connection_between_phrases() {
    let mut mic = Mic::new().await;
    mic.speak();
    let (mut ws, _) = mic.accept().await;
    say(&mut ws, json!({ "goAway": { "timeLeft": "10s" } })).await;
    say(&mut ws, heard("hasta el final")).await;
    let _ = mic.audio.send(Cmd::AudioEnd);
    say(&mut ws, turn_end()).await;
    assert_eq!(mic.said().await, "hasta el final");
    mic.speak();
    mic.accept().await;
}

#[tokio::test]
async fn without_quota_it_stops_at_once_and_says_so() {
    let mic = Mic::new().await;
    mic.speak();
    let (mut ws, _) = mic.accept().await;
    refuse(&mut ws, "You exceeded your current quota").await;
    assert!(mic.failure().await.contains("Quota"));
    assert!(mic.audio.is_closed(), "ya no se escucha en balde");
}

#[tokio::test]
async fn a_network_that_does_not_come_back_is_not_tried_for_ever() {
    let mic = Mic::new().await;
    for _ in 0..3 {
        mic.speak();
        drop(accept_at(&mic.listener).await); // se cae antes de aceptar la configuración
    }
    assert!(mic.failure().await.contains("connection"));
}

#[tokio::test]
async fn turning_it_off_still_delivers_the_last_phrase_and_closes() {
    let mut mic = Mic::new().await;
    mic.speak();
    let (mut ws, _) = mic.accept().await;
    read(&mut ws).await;
    mic.audio = tokio::sync::mpsc::unbounded_channel().0; // se suelta el micrófono
    assert_eq!(read(&mut ws).await["realtimeInput"]["audioStreamEnd"], true);
    say(&mut ws, heard("y eso es todo")).await;
    say(&mut ws, turn_end()).await;
    assert_eq!(mic.said().await, "y eso es todo");
    assert!(mic.told.recv().await.is_none(), "terminó");
    assert!(mic.events.try_recv().is_err());
}

/// La sesión terminó sola (cuota, red o clave), también a mitad de una frase.
#[tokio::test]
async fn when_the_session_ends_it_stops_at_once() {
    for speaking in [false, true] {
        let mut mic = Mic::new().await;
        let mut open = None;
        if speaking {
            mic.speak();
            open = Some(mic.accept().await.0);
        }
        mic.told = tokio::sync::mpsc::unbounded_channel().1;
        let closed = tokio::time::timeout(Duration::from_secs(2), mic.audio.closed()).await;
        assert!(closed.is_ok(), "se sigue escuchando");
        mic.speak();
        assert!(!mic.connects_within(Duration::from_millis(200)).await);
        assert!(
            mic.events.try_recv().is_err(),
            "no es un fallo del micrófono"
        );
        drop(open);
    }
}
