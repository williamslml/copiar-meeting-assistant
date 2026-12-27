//! Un servidor local entre la sesión y Gemini: deja pasar todo y corta la conexión cuando se le pide.
use crate::testing::{handshake, refuse, Server};
use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tokio::net::TcpListener;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio_tungstenite::{connect_async, tungstenite::Message};

pub enum Cut {
    /// Se cae la red.
    Network,
    /// Google responde que la clave no tiene cuota.
    Quota,
}

/// Lo que ha pasado por aquí.
#[derive(Default)]
struct Seen {
    /// Lo que se le cuenta a la última conexión que se abrió (sin clave: esa va en la dirección).
    instructions: String,
    /// Lo que cambia algo en la conversación y cuándo pasó. Los bloques de audio seguidos cuentan una vez.
    news: Vec<(Instant, String)>,
}

pub struct Relay {
    /// Dirección que recibe la sesión en lugar de la de Google.
    pub base: String,
    cuts: UnboundedSender<Cut>,
    seen: Arc<Mutex<Seen>>,
}

impl Relay {
    /// `lag` es lo que tarda de más en llegar todo lo que manda Gemini.
    pub async fn start(upstream: String, lag: Duration) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("ws://{}", listener.local_addr().unwrap());
        let (cuts, mut orders) = unbounded_channel();
        let seen = Arc::<Mutex<Seen>>::default();
        let noted = seen.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let (app, uri) = handshake(stream).await;
                pass(app, &format!("{upstream}{uri}"), &mut orders, &noted, lag).await;
            }
        });
        Self { base, cuts, seen }
    }

    pub fn cut(&self, how: Cut) {
        let _ = self.cuts.send(how); // si el servidor ya no está, el paso queda sin reconexión
    }

    pub fn instructions(&self) -> String {
        lock(&self.seen).instructions.clone()
    }

    /// Lo que pasó desde la última vez que se preguntó.
    pub fn news(&self) -> Vec<(Instant, String)> {
        std::mem::take(&mut lock(&self.seen).news)
    }
}

fn lock(seen: &Mutex<Seen>) -> std::sync::MutexGuard<'_, Seen> {
    seen.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Lleva los mensajes de un lado a otro hasta que uno cierra o llega un corte.
async fn pass(
    mut app: Server,
    url: &str,
    orders: &mut UnboundedReceiver<Cut>,
    seen: &Mutex<Seen>,
    lag: Duration,
) {
    let Ok((mut google, _)) = connect_async(url).await else {
        return;
    };
    let mut late = VecDeque::new();
    loop {
        let due = late.front().map_or_else(Instant::now, |(due, _)| *due);
        tokio::select! {
            () = tokio::time::sleep_until(due.into()), if !late.is_empty() => {
                let Some((_, message)) = late.pop_front() else { return };
                note(&message, "Gemini", seen);
                if app.send(message).await.is_err() {
                    return;
                }
            }
            order = orders.recv() => {
                if matches!(order, Some(Cut::Quota)) {
                    refuse(&mut app, "You exceeded your current quota").await;
                }
                return;
            }
            sent = app.next() => {
                let Some(Ok(message)) = sent else { return };
                note(&message, "app", seen);
                if google.send(message).await.is_err() {
                    return;
                }
            }
            received = google.next() => {
                let Some(Ok(message)) = received else { return };
                late.push_back((Instant::now() + lag, message));
            }
        }
    }
}

/// Anota lo que dice un mensaje. Gemini los manda en texto o en binario.
fn note(message: &Message, from: &str, seen: &Mutex<Seen>) {
    let value: Value = serde_json::from_slice(&message.clone().into_data()).unwrap_or_default();
    let text = |path: &str| value.pointer(path).and_then(Value::as_str);
    let has = |path: &str| value.pointer(path).is_some();
    let mut seen = lock(seen);
    if let Some(text) = text("/setup/systemInstruction/parts/0/text") {
        seen.instructions = text.to_string();
    }
    let sounds = ["/realtimeInput/audio", "/serverContent/modelTurn"];
    let mut news = Vec::new();
    for (path, what) in [
        ("/realtimeInput/text", "pide"),
        ("/serverContent/inputTranscription/text", "oyó"),
        ("/voiceActivity/type", "voz"),
    ] {
        news.extend(text(path).map(|text| format!("{what} {text}")));
    }
    for (path, what) in [
        ("/realtimeInput/audioStreamEnd", "fin del audio"),
        ("/serverContent/interrupted", "interrupted"),
        ("/serverContent/generationComplete", "generationComplete"),
        ("/serverContent/turnComplete", "turnComplete"),
    ] {
        news.extend(has(path).then(|| what.to_string()));
    }
    news.extend(sounds.iter().any(|path| has(path)).then(|| "audio".into()));
    for what in news {
        let what = format!("{from}: {what}");
        let again = |last: &(Instant, String)| last.1 == what && what.ends_with(": audio");
        // El audio de un lado se cruza con el del otro: se mira lo último de cada uno.
        let mut own = seen.news.iter().rev().filter(|(_, w)| w.starts_with(from));
        if !own.next().is_some_and(again) {
            seen.news.push((Instant::now(), what));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{accept_at, read, say};
    use serde_json::json;

    #[tokio::test]
    async fn everything_goes_through_until_the_cut_and_the_next_connection_too() {
        let upstream = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let lag = Duration::from_millis(200);
        let relay = Relay::start(format!("ws://{}", upstream.local_addr().unwrap()), lag).await;
        let url = format!("{}/ws/servicio?key=k", relay.base);
        for (how, text) in [(Cut::Network, "uno"), (Cut::Quota, "dos")] {
            let quota = matches!(how, Cut::Quota);
            let (app, server) = tokio::join!(connect_async(&url), accept_at(&upstream));
            let (mut app, (mut server, uri)) = (app.unwrap().0, server);
            assert_eq!(uri, "/ws/servicio?key=k");
            let setup =
                json!({ "setup": { "systemInstruction": { "parts": [{ "text": text }] } } });
            app.send(Message::text(setup.to_string())).await.unwrap();
            assert_eq!(read(&mut server).await, setup);
            assert_eq!(relay.instructions(), text);
            let sent = Instant::now();
            say(&mut server, json!({ "setupComplete": {} })).await;
            let answer = app.next().await.unwrap().unwrap();
            assert!(sent.elapsed() >= lag);
            assert!(answer.to_text().unwrap().contains("setupComplete"));
            for voice in ["AA==", "AAA="] {
                let audio = json!({ "realtimeInput": { "audio": { "data": voice } } });
                app.send(Message::text(audio.to_string())).await.unwrap();
                assert_eq!(read(&mut server).await, audio);
            }
            say(
                &mut server,
                json!({ "serverContent": { "interrupted": true } }),
            )
            .await;
            app.next().await.unwrap().unwrap();
            let news: Vec<String> = relay.news().into_iter().map(|(_, what)| what).collect();
            assert_eq!(news, ["app: audio", "Gemini: interrupted"]);
            relay.cut(how);
            let end = app.next().await;
            let reason = match end {
                Some(Ok(Message::Close(Some(frame)))) => frame.reason.to_string(),
                _ => String::new(),
            };
            assert_eq!(reason.contains("quota"), quota, "{reason}");
        }
    }
}
