//! Adjuntos y notas: archivos (PDF, MD, DOCX, TXT y texto en general) que se envían como contexto a la IA.
//! El texto se extrae al agregarlos y se guarda en %APPDATA%\<slug>-config\attachments.json.
use crate::store;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Máximo de caracteres de adjuntos que se envían a la IA en cada sesión.
pub const BUDGET_CHARS: usize = 60_000;

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Attachment {
    pub name: String,
    /// Lo que se envía como mucho: los primeros `BUDGET_CHARS`.
    pub text: String,
    pub bytes: u64,
    /// Caracteres que tenía el archivo (0 en los adjuntos de versiones anteriores).
    pub chars: usize,
}

/// Añade los archivos nuevos. El mismo archivo repetido no gasta el espacio dos veces.
pub fn add_new(list: &mut Vec<Attachment>, found: Vec<Attachment>) {
    for new in found {
        if !list
            .iter()
            .any(|a| a.name == new.name && a.text == new.text)
        {
            list.push(new);
        }
    }
}

impl Attachment {
    /// Caracteres del archivo original.
    pub fn total(&self) -> usize {
        if self.chars == 0 {
            self.text.chars().count()
        } else {
            self.chars
        }
    }

    /// Guardar más de lo que se envía solo gasta memoria y disco.
    fn trimmed(mut self) -> Self {
        self.chars = self.total();
        if let Some((end, _)) = self.text.char_indices().nth(BUDGET_CHARS) {
            self.text.truncate(end);
            self.text.shrink_to_fit();
        }
        self
    }
}

const FILE: &str = "attachments.json";
/// Un archivo mayor que esto no es una nota: leerlo entero podría dejar la app sin memoria.
const MAX_FILE_BYTES: u64 = 30 * 1024 * 1024;

// Errores que ve la persona: claves en inglés, se traducen al mostrarlos (`i18n`).
pub const TOO_BIG: &str = "The file is too large (30 MB maximum).";
pub const NO_TEXT: &str = "No text was found in the file.";
pub const UNSUPPORTED: &str = "Unsupported file: save it as UTF-8 text, PDF or DOCX.";
pub const BAD_PDF: &str = "The PDF could not be read.";
pub const LOCKED_PDF: &str = "The PDF has a password: save a copy without it.";
pub const BAD_DOCX: &str = "The DOCX file is not valid. Open it and save it again as DOCX.";
pub const IS_FOLDER: &str = "That is a folder: add its files one by one.";
pub const NO_ACCESS: &str = "No permission to read the file.";
pub const IN_USE: &str = "The file could not be read. Close the program using it and try again.";
pub const NOT_FOUND: &str = "The file no longer exists.";
fn io_error(e: std::io::Error) -> &'static str {
    match e.kind() {
        std::io::ErrorKind::NotFound => NOT_FOUND,
        std::io::ErrorKind::PermissionDenied => NO_ACCESS,
        _ => IN_USE,
    }
}

/// Argumento interno: la app se relanza con él para leer un PDF en un proceso aparte.
pub const PDF_CHILD_ARG: &str = "--extract-pdf";
/// Marca que precede al texto en la salida del proceso hijo.
const PDF_MARK: &[u8] = b"\x01PDF\n";
const PDF_ENCRYPTED: i32 = 3;
const PDF_TIMEOUT: Duration = Duration::from_secs(30);
const PDF_MEMORY: usize = 1024 * 1024 * 1024;

pub fn load() -> Vec<Attachment> {
    let saved: Vec<Attachment> = store::read_json(FILE);
    saved.into_iter().map(Attachment::trimmed).collect()
}

pub fn save(list: &[Attachment]) {
    store::write_private(FILE, list);
}

/// Lee un archivo y devuelve su texto. Admite PDF, DOCX y cualquier archivo de texto (MD, TXT, CSV, JSON...).
pub fn add_from_path(path: &Path) -> Result<Attachment, &'static str> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "archivo".into());
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let meta = std::fs::metadata(path).map_err(io_error)?;
    if meta.is_dir() {
        return Err(IS_FOLDER);
    }
    let bytes = meta.len();
    if bytes > MAX_FILE_BYTES {
        return Err(TOO_BIG);
    }
    let text = match ext.as_str() {
        "pdf" => pdf_text(path)?,
        "docx" => docx_text(path)?,
        _ => text_file(path, &ext)?,
    };
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err(NO_TEXT);
    }
    Ok(Attachment {
        name,
        text,
        bytes,
        chars: 0,
    }
    .trimmed())
}

fn text_file(path: &Path, ext: &str) -> Result<String, &'static str> {
    let data = std::fs::read(path).map_err(io_error)?;
    // El Bloc de notas y PowerShell guardan UTF-16 con marca; solo se intenta en extensiones de texto.
    let wide = matches!(ext, "txt" | "md" | "csv" | "json" | "log");
    let text = match data.as_slice() {
        [0xff, 0xfe, rest @ ..] if wide => utf16(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] if wide => utf16(rest, u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8(rest.to_vec()).ok(),
        _ => String::from_utf8(data).ok(),
    };
    // Un byte nulo delata un binario aunque pase por UTF-8.
    text.filter(|t| !t.contains('\0')).ok_or(UNSUPPORTED)
}

fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> Option<String> {
    let units: Vec<u16> = bytes
        .chunks(2)
        .map(|c| c.try_into().map(unit))
        .collect::<Result<_, _>>()
        .ok()?;
    String::from_utf16(&units).ok()
}

/// Los PDF se leen en otro proceso: uno preparado o dañado puede desbordar la pila o agotar la memoria,
/// y eso no se puede atrapar dentro de la app.
fn pdf_text(path: &Path) -> Result<String, &'static str> {
    // Si está retenido o sin permiso se dice aquí: el proceso hijo solo sabe que no pudo.
    std::fs::File::open(path).map_err(io_error)?;
    run_pdf_child(child_command(path), PDF_TIMEOUT, PDF_MEMORY)
}

#[cfg(not(test))]
fn child_command(path: &Path) -> Command {
    let mut c = Command::new(std::env::current_exe().unwrap_or_default());
    c.arg(PDF_CHILD_ARG).arg(path);
    c
}

/// En las pruebas el ejecutable es el de `cargo test`: el hijo es una prueba que hace de extractor.
#[cfg(test)]
fn child_command(path: &Path) -> Command {
    tests::child_command(path)
}

/// Lo que hace el proceso hijo: extraer, escribir el texto y salir.
pub fn pdf_child(path: &Path) -> ! {
    use std::io::Write;
    let code = match pdf_extract::extract_text(path) {
        Ok(text) => {
            let mut out = std::io::stdout().lock();
            let done = out
                .write_all(PDF_MARK)
                .and_then(|_| out.write_all(text.as_bytes()))
                .and_then(|_| out.flush());
            if done.is_ok() {
                0
            } else {
                2
            }
        }
        Err(e) if format!("{e:?}").contains("Decrypt") => PDF_ENCRYPTED,
        Err(_) => 2,
    };
    std::process::exit(code)
}

fn run_pdf_child(
    mut cmd: Command,
    timeout: Duration,
    memory: usize,
) -> Result<String, &'static str> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|_| BAD_PDF)?;
    let _limit = MemoryLimit::apply(&child, memory);
    let mut stdout = child.stdout.take().ok_or(BAD_PDF)?;
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        let _ = (&mut stdout).take(MAX_FILE_BYTES).read_to_end(&mut out);
        // Lo que sobre se descarta, para que el hijo no se quede esperando.
        let _ = std::io::copy(&mut stdout, &mut std::io::sink());
        out
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(15)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let out = reader.join().unwrap_or_default();
    match status {
        Some(status) if status.success() => out
            .windows(PDF_MARK.len())
            .position(|w| w == PDF_MARK)
            .map(|at| String::from_utf8_lossy(&out[at + PDF_MARK.len()..]).into_owned())
            .ok_or(BAD_PDF),
        Some(status) if status.code() == Some(PDF_ENCRYPTED) => Err(LOCKED_PDF),
        _ => Err(BAD_PDF),
    }
}

/// Tope de memoria del proceso hijo; además el hijo muere si la app se cierra.
#[cfg(windows)]
struct MemoryLimit(windows::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl MemoryLimit {
    fn apply(child: &std::process::Child, bytes: usize) -> Option<Self> {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
        };
        unsafe {
            let job = MemoryLimit(CreateJobObjectW(None, windows::core::PCWSTR::null()).ok()?);
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags =
                JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            info.ProcessMemoryLimit = bytes;
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&info).cast(),
                std::mem::size_of_val(&info) as u32,
            )
            .ok()?;
            AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle())).ok()?;
            Some(job)
        }
    }
}

#[cfg(windows)]
impl Drop for MemoryLimit {
    fn drop(&mut self) {
        let _ = unsafe { windows::Win32::Foundation::CloseHandle(self.0) };
    }
}

#[cfg(not(windows))]
struct MemoryLimit;

#[cfg(not(windows))]
impl MemoryLimit {
    fn apply(_: &std::process::Child, _: usize) -> Option<Self> {
        None
    }
}

fn docx_text(path: &Path) -> Result<String, &'static str> {
    let f = std::fs::File::open(path).map_err(io_error)?;
    let mut zip = zip::ZipArchive::new(f).map_err(|_| BAD_DOCX)?;
    let mut bytes = Vec::new();
    // Se limita lo que se descomprime: un DOCX malicioso podría ocupar gigas.
    zip.by_name("word/document.xml")
        .map_err(|_| BAD_DOCX)?
        .take(MAX_FILE_BYTES)
        .read_to_end(&mut bytes)
        .map_err(|_| BAD_DOCX)?;
    // El límite puede partir una letra por la mitad: se descarta ese final.
    if let Err(e) = std::str::from_utf8(&bytes) {
        if e.error_len().is_some() {
            return Err(BAD_DOCX);
        }
        bytes.truncate(e.valid_up_to());
    }
    let xml = String::from_utf8(bytes).map_err(|_| BAD_DOCX)?;
    // Lo borrado con control de cambios y los códigos de campo no se ven en el documento: no se envían.
    let xml = without_element(&without_element(&xml, "w:delText"), "w:instrText");
    let xml = xml
        .replace("</w:p>", "\n")
        .replace("<w:tab/>", "\t")
        .replace("<w:br/>", "\n");
    let mut out = String::with_capacity(xml.len() / 2);
    let mut in_tag = false;
    for c in xml.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    Ok(unescape(&out))
}

/// Quita un elemento XML con todo lo que lleva dentro.
fn without_element(xml: &str, tag: &str) -> String {
    let (open, close) = (format!("<{tag}"), format!("</{tag}>"));
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(at) = rest.find(&open) {
        let after = &rest[at + open.len()..];
        let same = after.starts_with(|c: char| c == '>' || c == '/' || c.is_whitespace());
        let Some(end) = after.find('>').filter(|_| same) else {
            // Otra etiqueta que empieza igual.
            out.push_str(&rest[..at + open.len()]);
            rest = after;
            continue;
        };
        out.push_str(&rest[..at]);
        rest = if after[..end].ends_with('/') {
            &after[end + 1..]
        } else {
            after.find(&close).map_or("", |c| &after[c + close.len()..])
        };
    }
    out.push_str(rest);
    out
}

/// Entidades XML, de una sola pasada: `&amp;lt;` es el texto `&lt;`, no `<`.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        match entity(rest) {
            Some((c, len)) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// La entidad con la que empieza `s` y cuántos bytes ocupa.
fn entity(s: &str) -> Option<(char, usize)> {
    let (end, _) = s[1..].char_indices().take(10).find(|(_, c)| *c == ';')?;
    let c = match &s[1..1 + end] {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        name => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix('x') {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(code)?
        }
    };
    Some((c, end + 2))
}

pub fn total_chars(list: &[Attachment]) -> usize {
    list.iter().map(Attachment::total).sum()
}

/// Texto de los adjuntos para el prompt, respetando el límite de caracteres.
pub fn prompt_section(list: &[Attachment]) -> String {
    if list.is_empty() {
        return String::new();
    }
    let mut out = String::from("\n\nAttached documents and notes (use them as reference):\n");
    let mut left = BUDGET_CHARS;
    for a in list {
        if left == 0 {
            break;
        }
        let take: String = a.text.chars().take(left).collect();
        left -= take.chars().count();
        out.push_str(&format!("\n--- {} ---\n{}\n", a.name, take));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("copiar-test-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d.join(name)
    }

    #[test]
    fn the_same_file_attached_twice_counts_once() {
        let file = |name: &str, text: &str| Attachment {
            name: name.into(),
            text: text.into(),
            bytes: 1,
            chars: 1,
        };
        let mut list = vec![file("cv.txt", "a")];
        add_new(
            &mut list,
            vec![
                file("cv.txt", "a"),
                file("cv.txt", "nuevo"),
                file("b.txt", "a"),
            ],
        );
        assert_eq!(list.len(), 3);
    }

    #[test]
    fn reads_markdown_and_text() {
        let p = temp("nota.md");
        std::fs::write(&p, "# Título\n\nHola **mundo**").unwrap();
        let a = add_from_path(&p).unwrap();
        assert_eq!(a.name, "nota.md");
        assert!(a.text.contains("Hola **mundo**"));
    }

    #[test]
    fn rejects_binary_and_empty_files() {
        let p = temp("raro.bin");
        std::fs::write(&p, [0xff, 0xfe, 0x00, 0x80]).unwrap();
        assert!(add_from_path(&p).is_err());
        let e = temp("vacio.txt");
        std::fs::write(&e, "   \n").unwrap();
        assert!(add_from_path(&e).is_err());
    }

    #[test]
    fn damaged_documents_are_rejected_without_closing_the_app() {
        for (name, data) in [
            (
                "roto.pdf",
                &b"%PDF-1.7\n1 0 obj << /Type /Catalog >> endobj garbage"[..],
            ),
            ("vacio.pdf", b""),
            ("roto.docx", b"PK\x03\x04 nada"),
        ] {
            let p = temp(name);
            std::fs::write(&p, data).unwrap();
            assert!(add_from_path(&p).is_err(), "{name}");
        }
    }

    /// PDF mínimo cuyo formulario se dibuja a sí mismo: el extractor recurre sin fin.
    fn self_referencing_pdf() -> Vec<u8> {
        let stream = |dict: &str, body: &str| {
            format!(
                "<< {dict} /Length {} >>\nstream\n{body}\nendstream",
                body.len()
            )
        };
        let form = "/Type /XObject /Subtype /Form /BBox [0 0 10 10] /Resources << /XObject << /X 5 0 R >> >>";
        pdf(&[
            "<< /Type /Catalog /Pages 2 0 R >>".into(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /XObject << /X 5 0 R >> >> >>".into(),
            stream("", "/X Do"),
            stream(form, "/X Do"),
        ])
    }

    /// Arma un PDF con esos objetos (numerados desde 1) y su tabla de referencias.
    fn pdf(objects: &[String]) -> Vec<u8> {
        let mut out = b"%PDF-1.5\n".to_vec();
        let mut offsets = Vec::new();
        for (i, body) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend(format!("{} 0 obj\n{body}\nendobj\n", i + 1).into_bytes());
        }
        let xref = out.len();
        out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).into_bytes());
        for o in offsets {
            out.extend(format!("{o:010} 00000 n \n").into_bytes());
        }
        out.extend(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objects.len() + 1
            )
            .into_bytes(),
        );
        out
    }

    #[test]
    fn a_self_referencing_pdf_is_rejected_without_closing_the_app() {
        let p = temp("ciclo.pdf");
        std::fs::write(&p, self_referencing_pdf()).unwrap();
        assert!(add_from_path(&p).is_err());
    }

    const CHILD: &str = "COPIAR_PDF_CHILD";

    pub(super) fn child_command(path: &Path) -> Command {
        let mut c = Command::new(std::env::current_exe().unwrap());
        c.args([
            "attachments::tests::pdf_child_process",
            "--exact",
            "--nocapture",
            "--quiet",
        ])
        .env(CHILD, path);
        c
    }

    /// Hace de proceso hijo cuando lo lanza otra prueba; suelta, no hace nada.
    #[test]
    fn pdf_child_process() {
        use std::io::Write;
        let Some(order) = std::env::var_os(CHILD) else {
            return;
        };
        match order.to_str() {
            Some("sleep") => std::thread::sleep(Duration::from_secs(60)),
            Some("hungry") => {
                let big = vec![1u8; 400 * 1024 * 1024];
                let mut out = std::io::stdout().lock();
                out.write_all(PDF_MARK).unwrap();
                out.write_all(&big[..3]).unwrap();
                out.flush().unwrap();
                std::process::exit(0);
            }
            Some("password") => std::process::exit(PDF_ENCRYPTED),
            _ => pdf_child(Path::new(&order)),
        }
    }

    #[test]
    fn keeps_only_what_will_be_sent_and_remembers_the_real_size() {
        let p = temp("largo.txt");
        std::fs::write(&p, "ñ".repeat(BUDGET_CHARS + 5000)).unwrap();
        let a = add_from_path(&p).unwrap();
        assert_eq!(a.text.chars().count(), BUDGET_CHARS);
        assert_eq!(total_chars(&[a]), BUDGET_CHARS + 5000);
    }

    #[test]
    fn reads_the_encodings_windows_saves_and_rejects_binaries() {
        let utf16 = |name: &str, bom: [u8; 2], bytes: fn(u16) -> [u8; 2]| {
            let p = temp(name);
            let mut data = bom.to_vec();
            data.extend("Año nuevo".encode_utf16().flat_map(bytes));
            std::fs::write(&p, data).unwrap();
            add_from_path(&p).map(|a| a.text)
        };
        assert_eq!(
            utf16("le.txt", [0xff, 0xfe], u16::to_le_bytes).as_deref(),
            Ok("Año nuevo")
        );
        assert_eq!(
            utf16("be.md", [0xfe, 0xff], u16::to_be_bytes).as_deref(),
            Ok("Año nuevo")
        );
        let p = temp("con-bom.txt");
        std::fs::write(&p, "\u{feff}hola").unwrap();
        assert_eq!(add_from_path(&p).unwrap().text, "hola");
        std::fs::write(&p, "\u{feff}").unwrap();
        assert!(add_from_path(&p).is_err(), "solo la marca no es texto");
        let p = temp("programa.dat");
        std::fs::write(&p, "MZ\0\0\0binario").unwrap();
        assert!(add_from_path(&p).is_err());
    }

    #[test]
    fn errors_are_english_keys_that_say_what_to_do() {
        let folder = temp("una-carpeta");
        std::fs::create_dir_all(&folder).unwrap();
        let broken = temp("roto2.docx");
        std::fs::write(&broken, b"PK nada").unwrap();
        let binary = temp("foto.png");
        std::fs::write(&binary, [0x89, 0x50, 0x00, 0xff]).unwrap();
        for (path, expected) in [
            (folder, "That is a folder: add its files one by one."),
            (temp("no-existe.txt"), "The file no longer exists."),
            (broken, BAD_DOCX),
            (
                binary,
                "Unsupported file: save it as UTF-8 text, PDF or DOCX.",
            ),
        ] {
            let error = add_from_path(&path).err().map(|e| e.to_string());
            assert_eq!(error.as_deref(), Some(expected));
        }
    }

    #[test]
    fn docx_leaves_out_deleted_text_and_field_codes() {
        let p = temp("cambios.docx");
        let f = std::fs::File::create(&p).unwrap();
        let mut z = zip::ZipWriter::new(f);
        z.start_file(
            "word/document.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        let xml = concat!(
            r#"<w:document><w:body><w:p><w:del w:id="1"><w:r><w:delText xml:space="preserve">SECRETO </w:delText></w:r></w:del>"#,
            r#"<w:r><w:instrText> HYPERLINK "http://oculto" </w:instrText></w:r><w:r><w:t>visible</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t>A &amp;lt; B &#233;&#x41; &amp; &nada; &</w:t></w:r></w:p></w:body></w:document>"#
        );
        z.write_all(xml.as_bytes()).unwrap();
        z.finish().unwrap();
        let text = add_from_path(&p).unwrap().text;
        assert_eq!(text, "visible\nA &lt; B éA & &nada; &");
    }

    #[test]
    fn extracts_pdf_text() {
        let content = "BT /F1 12 Tf 100 700 Td (Hola mundo) Tj ET";
        let p = temp("saludo.pdf");
        std::fs::write(
            &p,
            pdf(&[
                "<< /Type /Catalog /Pages 2 0 R >>".into(),
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".into(),
                format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
                "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
            ]),
        )
        .unwrap();
        assert!(add_from_path(&p).unwrap().text.contains("Hola mundo"));
    }

    #[test]
    fn a_pdf_that_hangs_or_hogs_memory_is_given_up() {
        let started = Instant::now();
        let hung = run_pdf_child(
            child_command(Path::new("sleep")),
            Duration::from_millis(500),
            PDF_MEMORY,
        );
        assert!(hung.is_err() && started.elapsed() < Duration::from_secs(20));
        let hungry = child_command(Path::new("hungry"));
        assert!(run_pdf_child(hungry, PDF_TIMEOUT, 150 * 1024 * 1024).is_err());
        let locked = child_command(Path::new("password"));
        let error = run_pdf_child(locked, PDF_TIMEOUT, PDF_MEMORY).unwrap_err();
        assert_eq!(error, LOCKED_PDF);
    }

    #[test]
    fn extracts_docx_text() {
        let p = temp("doc.docx");
        let f = std::fs::File::create(&p).unwrap();
        let mut z = zip::ZipWriter::new(f);
        z.start_file(
            "word/document.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        z.write_all(b"<w:document><w:body><w:p><w:r><w:t>Primera &amp; l\xc3\xadnea</w:t></w:r></w:p><w:p><w:r><w:t>Segunda</w:t></w:r></w:p></w:body></w:document>").unwrap();
        z.finish().unwrap();
        let a = add_from_path(&p).unwrap();
        assert!(
            a.text.contains("Primera & línea") && a.text.contains("Segunda"),
            "texto: {}",
            a.text
        );
    }

    #[test]
    fn prompt_section_respects_the_budget() {
        let big = Attachment {
            name: "grande.txt".into(),
            text: "x".repeat(BUDGET_CHARS + 5000),
            ..Default::default()
        };
        let other = Attachment {
            name: "otro.txt".into(),
            text: "no debe entrar".into(),
            ..Default::default()
        };
        let s = prompt_section(&[big, other]);
        assert!(s.contains("grande.txt") && !s.contains("no debe entrar"));
        assert!(s.chars().count() < BUDGET_CHARS + 500);
        assert_eq!(prompt_section(&[]), "");
    }

    #[test]
    fn a_pdf_held_by_another_program_says_so() {
        use std::os::windows::fs::OpenOptionsExt;
        let p = temp("retenido.pdf");
        std::fs::write(&p, "%PDF-1.4").unwrap();
        let _lock = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&p)
            .unwrap();
        assert_eq!(add_from_path(&p).err(), Some(IN_USE));
    }

    #[test]
    fn a_docx_longer_than_the_limit_is_cut_between_letters() {
        let p = temp("enorme.docx");
        let f = std::fs::File::create(&p).unwrap();
        let mut z = zip::ZipWriter::new(f);
        z.start_file(
            "word/document.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        // Con un byte delante, el corte cae en mitad de una "ñ".
        z.write_all(b"a").unwrap();
        let block = "ñ".repeat(1024 * 1024);
        for _ in 0..16 {
            z.write_all(block.as_bytes()).unwrap();
        }
        z.finish().unwrap();
        assert!(add_from_path(&p).unwrap().text.starts_with("añ"));
    }
}
