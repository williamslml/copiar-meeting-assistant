//! El texto de un DOCX.
use super::{io_error, BAD_DOCX, MAX_FILE_BYTES};
use std::io::Read;
use std::path::Path;

pub fn text(path: &Path) -> Result<String, &'static str> {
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

#[cfg(test)]
mod tests {
    use super::super::add_from_path;
    use crate::testing::temp_file;
    use std::io::Write;

    /// Un DOCX con ese documento dentro.
    fn docx(name: &str, xml: &[u8]) -> crate::testing::TempFile {
        let path = temp_file(name);
        let mut file = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        file.start_file("word/document.xml", options).unwrap();
        file.write_all(xml).unwrap();
        file.finish().unwrap();
        path
    }

    #[test]
    fn docx_leaves_out_deleted_text_and_field_codes() {
        let xml = concat!(
            r#"<w:document><w:body><w:p><w:del w:id="1"><w:r><w:delText xml:space="preserve">SECRETO </w:delText></w:r></w:del>"#,
            r#"<w:r><w:instrText> HYPERLINK "http://oculto" </w:instrText></w:r><w:r><w:t>visible</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t>A &amp;lt; B &#233;&#x41; &amp; &nada; &</w:t></w:r></w:p></w:body></w:document>"#
        );
        let text = add_from_path(&docx("cambios.docx", xml.as_bytes()))
            .unwrap()
            .text;
        assert_eq!(text, "visible\nA &lt; B éA & &nada; &");
    }

    #[test]
    fn extracts_docx_text() {
        let xml = b"<w:document><w:body><w:p><w:r><w:t>Primera &amp; l\xc3\xadnea</w:t></w:r></w:p><w:p><w:r><w:t>Segunda</w:t></w:r></w:p></w:body></w:document>";
        let a = add_from_path(&docx("doc.docx", xml)).unwrap();
        assert!(
            a.text.contains("Primera & línea") && a.text.contains("Segunda"),
            "texto: {}",
            a.text
        );
    }

    #[test]
    fn a_docx_longer_than_the_limit_is_cut_between_letters() {
        // Con un byte delante, el corte cae en mitad de una "ñ".
        let xml = format!("a{}", "ñ".repeat(16 * 1024 * 1024));
        let p = docx("enorme.docx", xml.as_bytes());
        assert!(add_from_path(&p).unwrap().text.starts_with("añ"));
    }
}
