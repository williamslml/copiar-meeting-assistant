//! Adjuntos y notas: archivos (PDF, MD, DOCX, TXT y texto en general) que se envían como contexto a la IA.
//! El texto se extrae al agregarlos y se guarda en %APPDATA%\<slug>-config\attachments.json.
use crate::store;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::Path;

/// Máximo de caracteres de adjuntos que se envían a la IA en cada sesión.
pub const BUDGET_CHARS: usize = 60_000;

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Attachment {
    pub name: String,
    pub text: String,
    pub bytes: u64,
}

const FILE: &str = "attachments.json";
/// Un archivo mayor que esto no es una nota: leerlo entero podría dejar la app sin memoria.
const MAX_FILE_BYTES: u64 = 30 * 1024 * 1024;

pub fn load() -> Vec<Attachment> {
    store::read_json(FILE)
}

pub fn save(list: &[Attachment]) {
    store::write_private(FILE, list);
}

/// Lee un archivo y devuelve su texto. Admite PDF, DOCX y cualquier archivo de texto (MD, TXT, CSV, JSON...).
pub fn add_from_path(path: &Path) -> Result<Attachment, String> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "archivo".into());
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let bytes = std::fs::metadata(path)
        .map(|m| m.len())
        .map_err(|e| e.to_string())?;
    if bytes > MAX_FILE_BYTES {
        return Err("el archivo es demasiado grande (máximo 30 MB)".into());
    }
    let text = match ext.as_str() {
        "pdf" => pdf_text(path)?,
        "docx" => docx_text(path)?,
        _ => text_file(path)?,
    };
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("no se encontró texto en el archivo".into());
    }
    Ok(Attachment { name, text, bytes })
}

fn text_file(path: &Path) -> Result<String, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    String::from_utf8(data)
        .map_err(|_| "formato no soportado (no es un archivo de texto, PDF ni DOCX)".to_string())
}

fn pdf_text(path: &Path) -> Result<String, String> {
    let p = path.to_path_buf();
    // Algunos PDF hacen fallar al extractor: se aísla para que no cierre la app.
    std::panic::catch_unwind(move || pdf_extract::extract_text(&p))
        .map_err(|_| "no se pudo leer el PDF".to_string())?
        .map_err(|e| format!("no se pudo leer el PDF: {e}"))
}

fn docx_text(path: &Path) -> Result<String, String> {
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(f).map_err(|_| "no es un DOCX válido".to_string())?;
    let mut xml = String::new();
    // Se limita lo que se descomprime: un DOCX malicioso podría ocupar gigas.
    zip.by_name("word/document.xml")
        .map_err(|_| "no es un DOCX válido".to_string())?
        .take(MAX_FILE_BYTES)
        .read_to_string(&mut xml)
        .map_err(|e| e.to_string())?;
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
    Ok(out
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'"))
}

pub fn total_chars(list: &[Attachment]) -> usize {
    list.iter().map(|a| a.text.chars().count()).sum()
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
}
