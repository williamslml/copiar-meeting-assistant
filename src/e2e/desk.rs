//! La app abierta contra Gemini real sin darle la clave: un servidor local pone la suya, y dice los WAV que
//! se dejen en la carpeta como si salieran del micrófono. Lo que oye el micrófono de verdad no se envía: solo
//! se cuenta.
use super::pcm;
use crate::gemini::Endpoint;
use crate::testing::{handshake, Server};
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{connect_async, tungstenite::Message};

/// Se deja aquí lo que se quiere decir; al empezar a decirlo, desaparece.
const TO_SAY: &str = "di.wav";
/// Con este archivo, la llamada se cae una vez.
const CUT: &str = "corta";

pub struct Desk {
    pub dir: PathBuf,
    pub google: Endpoint,
    pub key: String,
}

impl Desk {
    pub async fn attend(self, port: u16) {
        let listener = TcpListener::bind(("127.0.0.1", port)).await.unwrap();
        println!("MESA en 127.0.0.1:{port}");
        let desk = Arc::new(self);
        while let Ok((stream, _)) = listener.accept().await {
            let desk = desk.clone();
            tokio::spawn(async move {
                let mut start = [0u8; 8];
                let _ = stream.peek(&mut start).await;
                if start.starts_with(b"GET /ws/") {
                    desk.call(stream).await;
                } else {
                    desk.request(stream).await;
                }
            });
        }
    }

    async fn call(&self, stream: TcpStream) {
        let (app, uri) = handshake(stream).await;
        let path = uri.split("?key=").next().unwrap_or_default();
        let url = format!("{}{path}?key={}", self.google.live, self.key);
        let Ok((google, _)) = connect_async(url).await else {
            println!("MESA sin conexión con Google");
            return;
        };
        println!("MESA llamada");
        self.pass(app, google).await;
        println!("MESA fin de la llamada");
    }

    async fn pass(
        &self,
        mut app: Server,
        mut google: impl StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>>
            + SinkExt<Message>
            + Unpin,
    ) {
        let mut to_say: Vec<Vec<u8>> = Vec::new();
        let mut blocks = 0;
        let mut beat = tokio::time::interval(Duration::from_millis(100));
        loop {
            tokio::select! {
                _ = beat.tick() => {
                    if take(&self.dir, CUT).is_some() {
                        return;
                    }
                    if let Some(wav) = take(&self.dir, TO_SAY) {
                        let quiet = vec![0u8; 4_800 * 15];
                        to_say = [wav, quiet].concat().chunks(4_800).rev().map(Vec::from).collect();
                    }
                    if let Some(block) = to_say.pop() {
                        let data = base64::engine::general_purpose::STANDARD.encode(block);
                        let audio = json!({ "data": data, "mimeType": "audio/pcm;rate=24000" });
                        let mut sent = vec![json!({ "realtimeInput": { "audio": audio } })];
                        if to_say.is_empty() {
                            sent.push(json!({ "realtimeInput": { "audioStreamEnd": true } }));
                        }
                        for value in sent {
                            if google.send(Message::text(value.to_string())).await.is_err() {
                                return;
                            }
                        }
                    }
                }
                sent = app.next() => {
                    let Some(Ok(message)) = sent else { return };
                    let text = message.to_text().unwrap_or_default();
                    let value: Value = serde_json::from_str(text).unwrap_or_default();
                    if value.pointer("/realtimeInput/audio").is_some() {
                        blocks += 1;
                        println!("MESA el micrófono envió un bloque ({blocks}): no pasa");
                    } else if value.pointer("/realtimeInput/audioStreamEnd").is_none()
                        && google.send(message).await.is_err()
                    {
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

    /// Una petición por HTTP, con la clave cambiada.
    async fn request(&self, mut stream: TcpStream) {
        let mut request = Vec::new();
        let mut part = [0u8; 16_384];
        let (head, body) = loop {
            let Ok(n) = stream.read(&mut part).await else {
                return;
            };
            request.extend_from_slice(&part[..n]);
            let end = request.windows(4).position(|w| w == b"\r\n\r\n");
            if let Some(end) = end {
                let head = String::from_utf8_lossy(&request[..end]).to_string();
                let length = head.to_lowercase();
                let length = length
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length:"));
                let length = length.and_then(|l| l.trim().parse().ok()).unwrap_or(0);
                if request.len() >= end + 4 + length {
                    break (head, request[end + 4..].to_vec());
                }
            }
            if n == 0 {
                return;
            }
        };
        let mut words = head.split_whitespace();
        let (method, path) = (words.next(), words.next().unwrap_or("/"));
        let url = format!("{}{path}", self.google.http);
        let client = reqwest::Client::new();
        let request = if method == Some("POST") {
            let json = "application/json";
            client.post(url).header("content-type", json).body(body)
        } else {
            client.get(url)
        };
        let Ok(answer) = request.header("x-goog-api-key", &self.key).send().await else {
            return;
        };
        let status = answer.status();
        println!("MESA {} {path}: {status}", method.unwrap_or_default());
        let kind = answer.headers().get("content-type").cloned();
        let kind = kind.and_then(|k| k.to_str().ok().map(String::from));
        let Ok(body) = answer.bytes().await else {
            return;
        };
        let head = format!(
            "HTTP/1.1 {status}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            kind.unwrap_or_default(),
            body.len()
        );
        let _ = stream.write_all(&[head.as_bytes(), &body].concat()).await;
    }
}

/// Lo que hay en el archivo, si está, y lo borra.
fn take(dir: &Path, name: &str) -> Option<Vec<u8>> {
    let path = dir.join(name);
    if !path.exists() {
        return None;
    }
    let sound = if name == TO_SAY {
        pcm(&path)
    } else {
        Vec::new()
    };
    std::fs::remove_file(path).ok()?;
    Some(sound)
}
