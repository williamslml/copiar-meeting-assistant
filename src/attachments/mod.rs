//! Adjuntos y notas: archivos (PDF, Word, Excel, PowerPoint y texto en general) que se envían como contexto a la IA.
//! El texto se extrae al agregarlos y se guarda en %APPDATA%\<slug>-config\attachments.json.
pub mod convert;

use crate::store;
use serde::{Deserialize, Serialize};
use std::path::Path;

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
pub const UNSUPPORTED: &str = "Unsupported file: use PDF, Word, Excel, PowerPoint or UTF-8 text.";
pub const BAD_FILE: &str = "The file is damaged or not valid. Open it and save it again.";
pub const LOCKED: &str = "The file has a password: save a copy without it.";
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

pub fn load() -> Vec<Attachment> {
    let saved: Vec<Attachment> = store::read_json(FILE);
    saved.into_iter().map(Attachment::trimmed).collect()
}

pub fn save(list: &[Attachment]) {
    store::write_private(FILE, list);
}

/// Lee un archivo y devuelve su texto. Admite PDF, Office (los dos, en Markdown) y cualquier archivo de texto (MD, TXT, CSV, JSON...).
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
        ext if convert::KINDS.contains(&ext) => convert::markdown(path)?,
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
    use crate::testing::temp_file;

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
        let p = temp_file("nota.md");
        std::fs::write(&p, "# Título\n\nHola **mundo**").unwrap();
        let a = add_from_path(&p).unwrap();
        assert_eq!(a.name, "nota.md");
        assert!(a.text.contains("Hola **mundo**"));
    }

    #[test]
    fn rejects_binary_and_empty_files() {
        let p = temp_file("raro.bin");
        std::fs::write(&p, [0xff, 0xfe, 0x00, 0x80]).unwrap();
        assert!(add_from_path(&p).is_err());
        let e = temp_file("vacio.txt");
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
            let p = temp_file(name);
            std::fs::write(&p, data).unwrap();
            assert!(add_from_path(&p).is_err(), "{name}");
        }
    }

    #[test]
    fn keeps_only_what_will_be_sent_and_remembers_the_real_size() {
        let p = temp_file("largo.txt");
        std::fs::write(&p, "ñ".repeat(BUDGET_CHARS + 5000)).unwrap();
        let a = add_from_path(&p).unwrap();
        assert_eq!(a.text.chars().count(), BUDGET_CHARS);
        assert_eq!(total_chars(&[a]), BUDGET_CHARS + 5000);
    }

    #[test]
    fn reads_the_encodings_windows_saves_and_rejects_binaries() {
        let utf16 = |name: &str, bom: [u8; 2], bytes: fn(u16) -> [u8; 2]| {
            let p = temp_file(name);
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
        let p = temp_file("con-bom.txt");
        std::fs::write(&p, "\u{feff}hola").unwrap();
        assert_eq!(add_from_path(&p).unwrap().text, "hola");
        std::fs::write(&p, "\u{feff}").unwrap();
        assert!(add_from_path(&p).is_err(), "solo la marca no es texto");
        let p = temp_file("programa.dat");
        std::fs::write(&p, "MZ\0\0\0binario").unwrap();
        assert!(add_from_path(&p).is_err());
    }

    #[test]
    fn errors_are_english_keys_that_say_what_to_do() {
        let folder = temp_file("una-carpeta");
        std::fs::create_dir_all(&folder).unwrap();
        let broken = temp_file("roto2.docx");
        std::fs::write(&broken, b"PK\x03\x04 nada").unwrap();
        let binary = temp_file("foto.png");
        std::fs::write(&binary, [0x89, 0x50, 0x00, 0xff]).unwrap();
        for (path, expected) in [
            (folder, "That is a folder: add its files one by one."),
            (temp_file("no-existe.txt"), "The file no longer exists."),
            (broken, BAD_FILE),
            (
                binary,
                "Unsupported file: use PDF, Word, Excel, PowerPoint or UTF-8 text.",
            ),
        ] {
            let error = add_from_path(&path).err().map(|e| e.to_string());
            assert_eq!(error.as_deref(), Some(expected));
        }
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
}
