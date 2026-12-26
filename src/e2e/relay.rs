//! Un servidor local entre la sesión y Gemini: deja pasar todo y corta la conexión cuando se le pide.
use crate::testing::{handshake, refuse, Server};
use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use std::sync::{Arc, Mutex, PoisonError};
use tokio::net::TcpListener;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio_tungstenite::{connect_async, tungstenite::Message};

pub enum Cut {
    /// Se cae la red.
    Network,
    /// Google responde que la clave no tiene cuota.
    Quota,
}

pub struct Relay {
    /// Dirección que recibe la sesión en lugar de la de Google.
    pub base: String,
    cuts: UnboundedSender<Cut>,
    /// Lo que se le cuenta a la última conexión que se abrió (sin clave: esa va en la dirección).
    instructions: Arc<Mutex<String>>,
}

impl Relay {
    pub async fn start(upstream: String) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("ws://{}", listener.local_addr().unwrap());
        let (cuts, mut orders) = unbounded_channel();
        let instructions = Arc::<Mutex<String>>::default();
        let seen = instructions.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let (app, uri) = handshake(stream).await;
                pass(app, &format!("{upstream}{uri}"), &mut orders, &seen).await;
            }
        });
        Self {
            base,
            cuts,
            instructions,
        }
    }

    pub fn cut(&self, how: Cut) {
        let _ = self.cuts.send(how); // si el servidor ya no está, el paso queda sin reconexión
    }

    pub fn instructions(&self) -> String {
        let seen = self.instructions.lock();
        seen.unwrap_or_else(PoisonError::into_inner).clone()
    }
}

/// Lleva los mensajes de un lado a otro hasta que uno cierra o llega un corte.
async fn pass(
    mut app: Server,
    url: &str,
    orders: &mut UnboundedReceiver<Cut>,
    seen: &Mutex<String>,
) {
    let Ok((mut google, _)) = connect_async(url).await else {
        return;
    };
    loop {
        tokio::select! {
            order = orders.recv() => {
                if matches!(order, Some(Cut::Quota)) {
                    refuse(&mut app, "You exceeded your current quota").await;
                }
                return;
            }
            sent = app.next() => {
                let Some(Ok(message)) = sent else { return };
                note_instructions(&message, seen);
                if google.send(message).await.is_err() {
                    return;
                }
            }
            received = google.next() => {
                let Some(Ok(message)) = received else { return };
                if app.send(message).await.is_err() {
                    return;
                }
            }
        }
    }
}

fn note_instructions(message: &Message, seen: &Mutex<String>) {
    let Message::Text(text) = message else { return };
    let value: Value = serde_json::from_str(text).unwrap_or_default();
    let path = "/setup/systemInstruction/parts/0/text";
    if let Some(text) = value.pointer(path).and_then(Value::as_str) {
        *seen.lock().unwrap_or_else(PoisonError::into_inner) = text.to_string();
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
        let relay = Relay::start(format!("ws://{}", upstream.local_addr().unwrap())).await;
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
            say(&mut server, json!({ "setupComplete": {} })).await;
            let answer = app.next().await.unwrap().unwrap();
            assert!(answer.to_text().unwrap().contains("setupComplete"));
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
