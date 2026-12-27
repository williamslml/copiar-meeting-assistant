//! Convierte a Markdown un PDF o un documento de Office, en un proceso aparte.
use super::{io_error, BAD_FILE, LOCKED, MAX_FILE_BYTES, UNSUPPORTED};
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

/// Argumento interno: la app se relanza con él para convertir un documento en un proceso aparte.
pub const CHILD_ARG: &str = "--convert";
/// Extensiones que se convierten; lo demás se lee como texto.
pub const KINDS: &[&str] = &[
    "pdf", "docx", "docm", "doc", "xlsx", "xlsm", "xls", "pptx", "pptm", "ppt",
];
/// Marca que precede al texto en la salida del proceso hijo.
const MARK: &[u8] = b"\x01MD\n";
/// Códigos de salida del proceso hijo.
const DAMAGED: i32 = 2;
const ENCRYPTED: i32 = 3;
const OTHER_KIND: i32 = 4;
const TIMEOUT: Duration = Duration::from_secs(30);
const MEMORY: usize = 1024 * 1024 * 1024;

/// Los documentos se leen en otro proceso: uno preparado o dañado puede desbordar la pila o agotar la memoria,
/// y eso no se puede atrapar dentro de la app.
pub fn markdown(path: &Path) -> Result<String, &'static str> {
    // Si está retenido o sin permiso se dice aquí: el proceso hijo solo sabe que no pudo.
    std::fs::File::open(path).map_err(io_error)?;
    run_child(child_command(path), TIMEOUT, MEMORY)
}

#[cfg(not(test))]
fn child_command(path: &Path) -> Command {
    let mut c = Command::new(std::env::current_exe().unwrap_or_default());
    c.arg(CHILD_ARG).arg(path);
    c
}

/// En las pruebas el ejecutable es el de `cargo test`: el hijo es una prueba que hace de extractor.
#[cfg(test)]
fn child_command(path: &Path) -> Command {
    tests::child_command(path)
}

/// Lo que hace el proceso hijo: convertir, escribir el Markdown y salir.
pub fn child(path: &Path) -> ! {
    use std::io::Write;
    let code = match convert(path) {
        Ok(text) => {
            let mut out = std::io::stdout().lock();
            let done = out
                .write_all(MARK)
                .and_then(|_| out.write_all(text.as_bytes()))
                .and_then(|_| out.flush());
            if done.is_ok() {
                0
            } else {
                DAMAGED
            }
        }
        Err(code) => code,
    };
    std::process::exit(code)
}

/// El documento en Markdown, o el código de salida que explica por qué no se pudo.
/// Lo que es se mira en su contenido: hay PDF guardados como `.docx` y al revés.
fn convert(path: &Path) -> Result<String, i32> {
    let data = std::fs::read(path).map_err(|_| DAMAGED)?;
    // Un documento de Office puede llevar un PDF dentro: su propia firma manda.
    if data.starts_with(b"PK\x03\x04") || data.starts_with(b"\xd0\xcf\x11\xe0") {
        return office(&data);
    }
    let start = &data[..data.len().min(1024)];
    match start.windows(5).position(|w| w == b"%PDF-") {
        Some(at) => pdf(&data[at..]),
        None => office(&data),
    }
}

/// De un PDF cortado o al que le faltan páginas se avisa, en vez de enviar solo una parte sin decirlo.
fn pdf(data: &[u8]) -> Result<String, i32> {
    let end = &data[data.len().saturating_sub(1024)..];
    if !end.windows(5).any(|w| w == b"%%EOF") {
        return Err(DAMAGED);
    }
    let options = unpdf::ParseOptions::new().with_resources(false);
    let mut doc = unpdf::parse_bytes_with_options(data, options).map_err(|e| match e {
        unpdf::Error::Encrypted | unpdf::Error::InvalidPassword => ENCRYPTED,
        _ => DAMAGED,
    })?;
    let unreadable = |p: &unpdf::Page| p.undecodable_content_streams > 0 && p.elements.is_empty();
    if doc.extraction_quality.pages_incomplete || doc.pages.iter().any(unreadable) {
        return Err(DAMAGED);
    }
    // Lo que se ve de un formulario ya está en su página; esta lista añade también los campos ocultos.
    doc.form_fields.clear();
    unpdf::render::to_markdown(&doc, &Default::default()).map_err(|_| DAMAGED)
}

fn office(data: &[u8]) -> Result<String, i32> {
    let failed = |e| match e {
        undoc::Error::Encrypted => ENCRYPTED,
        undoc::Error::UnknownFormat | undoc::Error::UnsupportedFormat(_) => OTHER_KIND,
        _ => DAMAGED,
    };
    let doc = undoc::parse_bytes(data).map_err(failed)?;
    // Sin los comentarios de revisión, que son internos, ni los nombres de las imágenes, que la IA no recibe.
    let mut options = undoc::render::RenderOptions::default().with_images(false);
    options.include_comments = false;
    let text = undoc::render::to_markdown(&doc, &options).map_err(failed)?;
    // Cada diapositiva y cada hoja lleva su título aunque esté vacía: solo con eso, no hay texto.
    let written = |t: &str| t.contains(char::is_alphanumeric);
    let body = text
        .lines()
        .any(|l| !l.starts_with('#') && l != "> **Notes:**" && written(l));
    Ok(if body || written(&doc.plain_text()) {
        text
    } else {
        String::new()
    })
}

fn run_child(mut cmd: Command, timeout: Duration, memory: usize) -> Result<String, &'static str> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|_| BAD_FILE)?;
    let _limit = MemoryLimit::apply(&child, memory);
    let mut stdout = child.stdout.take().ok_or(BAD_FILE)?;
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        let _ = (&mut stdout).take(MAX_FILE_BYTES).read_to_end(&mut out);
        // Lo que sobre se descarta, para que el hijo no se quede esperando.
        let _ = std::io::copy(&mut stdout, &mut std::io::sink());
        out
    });
    let status = wait(&mut child, timeout);
    let out = reader.join().unwrap_or_default();
    match status {
        Some(status) if status.success() => out
            .windows(MARK.len())
            .position(|w| w == MARK)
            .map(|at| String::from_utf8_lossy(&out[at + MARK.len()..]).into_owned())
            .ok_or(BAD_FILE),
        Some(status) if status.code() == Some(ENCRYPTED) => Err(LOCKED),
        Some(status) if status.code() == Some(OTHER_KIND) => Err(UNSUPPORTED),
        _ => Err(BAD_FILE),
    }
}

/// Espera a que el hijo termine; si se pasa del plazo, lo detiene.
fn wait(child: &mut Child, timeout: Duration) -> Option<ExitStatus> {
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(15)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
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
        // SAFETY: `info` vive hasta el final de la llamada y su tamaño es el del tipo que se anuncia;
        // el proceso hijo sigue abierto porque `child` está prestado. `job` se cierra al soltarse.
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
        // SAFETY: el identificador lo creó `apply` y solo se cierra aquí.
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

#[cfg(test)]
mod tests {
    use super::super::{add_from_path, IN_USE};
    use super::*;
    use crate::testing::{temp_file, TempFile};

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
        let p = temp_file("ciclo.pdf");
        std::fs::write(&p, self_referencing_pdf()).unwrap();
        assert!(add_from_path(&p).is_err());
    }

    const CHILD: &str = "COPIAR_CONVERT_CHILD";

    pub(super) fn child_command(path: &Path) -> Command {
        let test = "attachments::convert::tests::convert_child_process";
        crate::testing::child_test(test, CHILD, path)
    }

    /// Hace de proceso hijo cuando lo lanza otra prueba; suelta, no hace nada.
    #[test]
    fn convert_child_process() {
        use std::io::Write;
        let Some(order) = std::env::var_os(CHILD) else {
            return;
        };
        match order.to_str() {
            Some("sleep") => std::thread::sleep(Duration::from_secs(60)),
            Some("hungry") => {
                let big = vec![1u8; 400 * 1024 * 1024];
                let mut out = std::io::stdout().lock();
                out.write_all(MARK).unwrap();
                out.write_all(&big[..3]).unwrap();
                out.flush().unwrap();
                std::process::exit(0);
            }
            Some("password") => std::process::exit(ENCRYPTED),
            _ => child(Path::new(&order)),
        }
    }

    #[test]
    fn a_pdf_cut_short_is_rejected_instead_of_sent_in_part() {
        let whole = std::fs::read("assets/test-table.pdf").unwrap();
        let p = temp_file("tabla.pdf");
        std::fs::write(&p, &whole).unwrap();
        let text = add_from_path(&p).unwrap().text;
        assert!(text.contains("# Informe de riego"), "{text}");
        assert!(text.contains("| Maceta de cerámica | 12 |"), "{text}");
        std::fs::write(&p, &whole[..whole.len() / 2]).unwrap();
        assert_eq!(add_from_path(&p).err(), Some(BAD_FILE));
    }

    /// Un documento de Office con esas partes; `main` es la principal y `kind`, su tipo.
    fn package(name: &str, main: &str, kind: &str, parts: &[(&str, &str)]) -> TempFile {
        const RELS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006";
        let types = format!(
            r#"<Types xmlns="{PACKAGE}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/{main}" ContentType="application/vnd.openxmlformats-officedocument.{kind}.main+xml"/></Types>"#
        );
        let rels = format!(
            r#"<Relationships xmlns="{PACKAGE}/relationships"><Relationship Id="rId1" Type="{RELS}/officeDocument" Target="{main}"/></Relationships>"#
        );
        let path = temp_file(name);
        let mut file = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let own = [("[Content_Types].xml", &*types), ("_rels/.rels", &*rels)];
        for (part, xml) in own.iter().chain(parts) {
            let options = zip::write::SimpleFileOptions::default();
            file.start_file(*part, options).unwrap();
            std::io::Write::write_all(&mut file, xml.as_bytes()).unwrap();
        }
        file.finish().unwrap();
        path
    }

    fn docx(name: &str, body: &str) -> TempFile {
        let xml = format!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#
        );
        let kind = "wordprocessingml.document";
        package(
            name,
            "word/document.xml",
            kind,
            &[("word/document.xml", &xml)],
        )
    }

    #[test]
    fn word_keeps_its_tables_and_leaves_out_deleted_text() {
        let cell = |t: &str| format!("<w:tc><w:p><w:r><w:t>{t}</w:t></w:r></w:p></w:tc>");
        let row = |a: &str, b: &str| format!("<w:tr>{}{}</w:tr>", cell(a), cell(b));
        let body = format!(
            r#"<w:p><w:del w:id="1"><w:r><w:delText>SECRETO</w:delText></w:r></w:del><w:r><w:t>Viveros Muñoz &amp; hijos</w:t></w:r><w:r><w:instrText> PAGEREF oculto </w:instrText></w:r></w:p><w:tbl>{}{}</w:tbl>"#,
            row("Idioma", "Nivel"),
            row("Inglés", "C1")
        );
        let text = add_from_path(&docx("cv.docx", &body)).unwrap().text;
        assert!(text.contains("Viveros Muñoz & hijos"), "{text}");
        assert!(text.contains("| Idioma | Nivel |"), "{text}");
        assert!(text.contains("| Inglés | C1 |"), "{text}");
        assert!(
            !text.contains("SECRETO") && !text.contains("oculto"),
            "{text}"
        );
    }

    #[test]
    fn excel_becomes_a_table_under_the_name_of_its_sheet() {
        const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
        const RELS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let book = format!(
            r#"<workbook xmlns="{MAIN}" xmlns:r="{RELS}"><sheets><sheet name="Año 2027" sheetId="1" r:id="rId1"/></sheets></workbook>"#
        );
        let rels = format!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{RELS}/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#
        );
        let text =
            |at: &str, t: &str| format!(r#"<c r="{at}" t="inlineStr"><is><t>{t}</t></is></c>"#);
        let sheet = format!(
            r#"<worksheet xmlns="{MAIN}"><sheetData><row r="1">{}{}</row><row r="2">{}<c r="B2"><v>12</v></c></row></sheetData></worksheet>"#,
            text("A1", "Mes"),
            text("B1", "Meta"),
            text("A2", "Enero")
        );
        let p = package(
            "metas.xlsx",
            "xl/workbook.xml",
            "spreadsheetml.sheet",
            &[
                ("xl/workbook.xml", &book),
                ("xl/_rels/workbook.xml.rels", &rels),
                ("xl/worksheets/sheet1.xml", &sheet),
            ],
        );
        let text = add_from_path(&p).unwrap().text;
        assert!(text.contains("## Año 2027"), "{text}");
        assert!(text.contains("| Mes | Meta |"), "{text}");
        assert!(text.contains("| Enero | 12 |"), "{text}");
    }

    /// Un PDF que dice «Hola mundo», con lo que se añada a su catálogo, a su página y al final.
    fn hello(catalog: &str, count: u8, page: &str, more: &[String]) -> Vec<u8> {
        let content = "BT /F1 12 Tf 100 700 Td (Hola mundo) Tj ET";
        let mut objects = vec![
            format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>"),
            format!("<< /Type /Pages /Kids [3 0 R] /Count {count} >>"),
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> {page} >>"),
            format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        ];
        objects.extend_from_slice(more);
        pdf(&objects)
    }

    fn read_pdf(data: Vec<u8>) -> Result<String, &'static str> {
        let p = temp_file("prueba.pdf");
        std::fs::write(&p, data).unwrap();
        add_from_path(&p).map(|a| a.text)
    }

    #[test]
    fn a_pdf_with_missing_or_unreadable_pages_is_rejected() {
        assert_eq!(read_pdf(hello("", 1, "", &[])).unwrap(), "Hola mundo");
        assert_eq!(read_pdf(hello("", 2, "", &[])), Err(BAD_FILE));
        let mut broken = String::from_utf8(hello("", 1, "", &[])).unwrap();
        broken = broken.replace("<< /Length 42 >>", "<</Filter/FlateDecode/Length 42>>");
        assert!(broken.contains("FlateDecode"));
        assert_eq!(read_pdf(broken.into_bytes()), Err(BAD_FILE));
    }

    #[test]
    fn a_form_is_read_without_its_hidden_fields() {
        // Una casilla con dos estados y sin decir cuál, y un campo de texto oculto (/F 2).
        let state =
            "<< /Type /XObject /Subtype /Form /BBox [0 0 9 9] /Length 0 >>\nstream\n\nendstream";
        let text = read_pdf(hello(
            "/AcroForm << /Fields [6 0 R 7 0 R] >>",
            1,
            "/Annots [6 0 R 7 0 R]",
            &[
                "<< /Type /Annot /Subtype /Widget /FT /Btn /T (acepto) /Rect [9 9 20 20] /AP << /N << /Si 8 0 R /Off 8 0 R >> >> >>".into(),
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (interno) /V (SECRETO) /F 2 /Rect [9 9 20 20] >>".into(),
                state.into(),
            ],
        ));
        assert_eq!(text.as_deref(), Ok("Hola mundo"));
    }

    #[test]
    fn an_old_word_file_keeps_its_table() {
        // Ejemplo de las pruebas de undoc (licencia MIT).
        let text = add_from_path(Path::new("assets/test-table.doc"))
            .unwrap()
            .text;
        assert!(text.contains("| North | 10 | 12 |"), "{text}");
    }

    #[test]
    fn what_a_file_is_goes_by_its_content_and_not_by_its_name() {
        let pdf = std::fs::read("assets/test-table.pdf").unwrap();
        for (name, data) in [
            ("en-realidad-pdf.docx", pdf.clone()),
            ("con-lineas-delante.pdf", [b"\r\n\r\n", &pdf[..]].concat()),
        ] {
            let p = temp_file(name);
            std::fs::write(&p, data).unwrap();
            let text = add_from_path(&p).unwrap().text;
            assert!(text.contains("Informe de riego"), "{name}: {text}");
        }
        let p = temp_file("exportado.xls");
        std::fs::write(&p, "<table><tr><td>1</td></tr></table>").unwrap();
        assert_eq!(add_from_path(&p).err(), Some(UNSUPPORTED));
    }

    #[test]
    fn a_word_file_with_a_password_says_so() {
        let p = temp_file("clave.docx");
        let mut file = cfb::create(&p).unwrap();
        file.create_stream("/EncryptedPackage").unwrap();
        file.flush().unwrap();
        drop(file);
        assert_eq!(add_from_path(&p).err(), Some(LOCKED));
    }

    #[test]
    fn slides_keep_their_text_and_notes_and_blank_ones_have_no_text() {
        const RELS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
        const NS: &str = r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
        let show = format!(
            r#"<p:presentation {NS}><p:sldIdLst><p:sldId id="256" r:id="rId1"/></p:sldIdLst></p:presentation>"#
        );
        let link = |kind: &str, to: &str| {
            format!(
                r#"<Relationships xmlns="{PACKAGE}"><Relationship Id="rId1" Type="{RELS}/{kind}" Target="{to}"/></Relationships>"#
            )
        };
        let (slides, notes_link) = (
            link("slide", "slides/slide1.xml"),
            link("notesSlide", "../notesSlides/notesSlide1.xml"),
        );
        let page = |tag: &str, kind: &str, text: &str| {
            format!(
                r#"<p:{tag} {NS}><p:cSld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id="2" name="x"/><p:cNvSpPr/><p:nvPr><p:ph type="{kind}"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:{tag}>"#
            )
        };
        let read = |title: &str, note: &str| {
            let (slide, notes) = (page("sld", "title", title), page("notes", "body", note));
            let p = package(
                "plan.pptx",
                "ppt/presentation.xml",
                "presentationml.presentation",
                &[
                    ("ppt/presentation.xml", &show),
                    ("ppt/_rels/presentation.xml.rels", &slides),
                    ("ppt/slides/slide1.xml", &slide),
                    ("ppt/slides/_rels/slide1.xml.rels", &notes_link),
                    ("ppt/notesSlides/notesSlide1.xml", &notes),
                ],
            );
            add_from_path(&p).map(|a| a.text)
        };
        let text = read("Plan de otoño", "Hablar del presupuesto").unwrap();
        assert!(text.contains("# Plan de otoño"), "{text}");
        assert!(text.contains("Hablar del presupuesto"), "{text}");
        assert_eq!(read("", " ").err(), Some(super::super::NO_TEXT));
    }

    #[test]
    fn word_comments_stay_out() {
        const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
        let body = format!(
            r#"<w:document {W}><w:body><w:p><w:commentRangeStart w:id="0"/><w:r><w:t>Contrato</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p></w:body></w:document>"#
        );
        let comments = format!(
            r#"<w:comments {W}><w:comment w:id="0" w:author="Ana"><w:p><w:r><w:t>No bajar de 40k</w:t></w:r></w:p></w:comment></w:comments>"#
        );
        let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="comments.xml"/></Relationships>"#;
        let p = package(
            "contrato.docx",
            "word/document.xml",
            "wordprocessingml.document",
            &[
                ("word/document.xml", &body),
                ("word/comments.xml", &comments),
                ("word/_rels/document.xml.rels", rels),
            ],
        );
        let raw = undoc::to_markdown(&*p).unwrap();
        assert!(
            raw.contains("No bajar"),
            "el ejemplo ya no lleva comentario"
        );
        assert_eq!(add_from_path(&p).unwrap().text, "Contrato");
    }

    #[test]
    fn a_document_that_unpacks_to_gigabytes_is_given_up() {
        let body = format!("<w:p><w:r><w:t>{}", "a".repeat(200 * 1024 * 1024));
        let p = docx("bomba.docx", &body);
        assert!(run_child(child_command(&p), TIMEOUT, 150 * 1024 * 1024).is_err());
    }

    #[test]
    fn a_pdf_that_hangs_or_hogs_memory_is_given_up() {
        let started = Instant::now();
        let hung = run_child(
            child_command(Path::new("sleep")),
            Duration::from_millis(500),
            MEMORY,
        );
        assert!(hung.is_err() && started.elapsed() < Duration::from_secs(20));
        let hungry = child_command(Path::new("hungry"));
        assert!(run_child(hungry, TIMEOUT, 150 * 1024 * 1024).is_err());
        let locked = child_command(Path::new("password"));
        let error = run_child(locked, TIMEOUT, MEMORY).unwrap_err();
        assert_eq!(error, LOCKED);
    }

    #[test]
    fn a_pdf_held_by_another_program_says_so() {
        use std::os::windows::fs::OpenOptionsExt;
        let p = temp_file("retenido.pdf");
        std::fs::write(&p, "%PDF-1.4").unwrap();
        let _lock = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&p)
            .unwrap();
        assert_eq!(add_from_path(&p).err(), Some(IN_USE));
    }
}
