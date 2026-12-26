//! Apoyo para las pruebas: carpetas temporales que se borran solas, datos separados de los de la persona
//! y servidores locales en lugar de Google.
use eframe::egui;
use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use std::io::{Read, Write};
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;

/// Carpeta temporal propia, que se borra al terminar la prueba.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("copiar-test-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Deref for TempDir {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Ruta de un archivo dentro de su propia carpeta temporal.
pub struct TempFile {
    path: PathBuf,
    _dir: TempDir,
}

pub fn temp_file(name: &str) -> TempFile {
    let dir = TempDir::new();
    TempFile {
        path: dir.join(name),
        _dir: dir,
    }
}

impl Deref for TempFile {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<Path> for TempFile {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

static DATA_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Datos de la app para una prueba. Mientras vive, las demás pruebas que los usan esperan.
pub struct AppData {
    pub dir: TempDir,
    _turn: MutexGuard<'static, ()>,
}

pub fn app_data() -> AppData {
    static TURN: Mutex<()> = Mutex::new(());
    let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let dir = TempDir::new();
    *DATA_DIR.lock().unwrap_or_else(PoisonError::into_inner) = Some(dir.to_path_buf());
    AppData { dir, _turn: turn }
}

impl Drop for AppData {
    fn drop(&mut self) {
        *DATA_DIR.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

/// La carpeta de datos de la prueba en curso. Sin `app_data()` falla: nunca se usan los datos reales.
pub fn data_dir() -> PathBuf {
    DATA_DIR
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .expect("esta prueba toca los datos de la app: debe empezar con testing::app_data()")
}

/// Lanza `test` en otro proceso, con `value` en la variable `var`: para lo que cierra o mata el proceso.
pub fn child_test(test: &str, var: &str, value: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut child = Command::new(std::env::current_exe().unwrap());
    child
        .args([test, "--exact", "--nocapture", "--quiet"])
        .env(var, value);
    child
}

pub type Server = tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>;

/// Con plazo: si la sesión no vuelve a conectar, la prueba falla en vez de quedarse colgada.
async fn accept_tcp(
    listener: &tokio::net::TcpListener,
) -> (tokio::net::TcpStream, std::net::SocketAddr) {
    tokio::time::timeout(Duration::from_secs(10), listener.accept())
        .await
        .expect("la sesión no volvió a conectar")
        .unwrap()
}

pub async fn accept(listener: &tokio::net::TcpListener) -> Server {
    let (stream, _) = accept_tcp(listener).await;
    tokio_tungstenite::accept_async(stream).await.unwrap()
}

pub async fn read(ws: &mut Server) -> Value {
    loop {
        // Con plazo: un mensaje que no llega es un fallo, no una prueba colgada.
        let next = tokio::time::timeout(Duration::from_secs(10), ws.next()).await;
        match next
            .expect("no llegó el mensaje")
            .expect("mensaje")
            .unwrap()
        {
            Message::Text(t) => return serde_json::from_str(&t).unwrap(),
            Message::Binary(b) => return serde_json::from_slice(&b).unwrap(),
            _ => {}
        }
    }
}

pub async fn say(ws: &mut Server, value: Value) {
    ws.send(Message::text(value.to_string())).await.unwrap();
}

/// Acepta y devuelve también la dirección pedida (lleva la clave).
pub async fn accept_at(listener: &tokio::net::TcpListener) -> (Server, String) {
    let (stream, _) = accept_tcp(listener).await;
    handshake(stream).await
}

/// El saludo de una conexión ya aceptada: devuelve también la dirección pedida.
pub async fn handshake(stream: tokio::net::TcpStream) -> (Server, String) {
    use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
    let mut uri = String::new();
    #[allow(clippy::result_large_err)] // lo fija la biblioteca
    let ws = tokio_tungstenite::accept_hdr_async(stream, |req: &Request, res: Response| {
        uri = req.uri().to_string();
        Ok::<_, ErrorResponse>(res)
    })
    .await
    .unwrap();
    (ws, uri)
}

/// Cierra como lo hace Google: con el motivo en la trama de cierre.
pub async fn refuse(ws: &mut Server, reason: &str) {
    use tokio_tungstenite::tungstenite::protocol::{frame::coding::CloseCode, CloseFrame};
    let _ = ws
        .close(Some(CloseFrame {
            code: CloseCode::Error,
            reason: reason.to_string().into(),
        }))
        .await;
    while let Some(Ok(_)) = ws.next().await {}
}

/// Trozos de la respuesta y la pausa (ms) antes de cada uno.
pub type Script = Vec<(Vec<u8>, u64)>;

/// Atiende cada petición con lo que diga `script` (recibe el número de petición). Devuelve la base y el contador.
pub fn http_server(
    script: impl Fn(usize) -> Script + Send + 'static,
) -> (String, Arc<AtomicUsize>) {
    let (base, count, _) = http_server_logged(script);
    (base, count)
}

/// Como `http_server`, y además guarda las peticiones recibidas.
pub fn http_server_logged(
    script: impl Fn(usize) -> Script + Send + 'static,
) -> (String, Arc<AtomicUsize>, Arc<Mutex<Vec<String>>>) {
    let log = Arc::new(Mutex::new(Vec::new()));
    let received = log.clone();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let count = Arc::new(AtomicUsize::new(0));
    let served = count.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut request = Vec::new();
            let mut buf = [0u8; 4096];
            // cabeceras y cuerpo completos antes de contestar
            loop {
                let n = stream.read(&mut buf).unwrap_or(0);
                request.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&request).to_lowercase();
                let Some(end) = text.find("\r\n\r\n") else {
                    if n == 0 {
                        break;
                    }
                    continue;
                };
                let length = text
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length:"))
                    .and_then(|v| v.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                if n == 0 || request.len() >= end + 4 + length {
                    break;
                }
            }
            received
                .lock()
                .unwrap()
                .push(String::from_utf8_lossy(&request).to_lowercase());
            for (bytes, pause) in script(served.fetch_add(1, Ordering::SeqCst)) {
                std::thread::sleep(Duration::from_millis(pause));
                if stream
                    .write_all(&bytes)
                    .and_then(|()| stream.flush())
                    .is_err()
                {
                    break;
                }
            }
        }
    });
    (base, count, log)
}

pub fn plain(status: &str, kind: &str, body: &str) -> Script {
    let head = format!("HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    vec![([head.as_bytes(), body.as_bytes()].concat(), 0)]
}

/// Lo que recibe una interfaz sin ventana del tamaño pedido.
pub fn screen(size: egui::Vec2) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
        ..Default::default()
    }
}

/// Pinta un fotograma sin ventana: las texturas no tienen dónde cargarse.
pub fn paint(
    ctx: &egui::Context,
    input: egui::RawInput,
    add: impl FnMut(&mut egui::Ui),
) -> egui::FullOutput {
    let mut output = ctx.run_ui(input, add);
    output.textures_delta.clear();
    output
}
