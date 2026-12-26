//! El texto de un PDF, leído en un proceso aparte.
use super::{io_error, BAD_PDF, LOCKED_PDF, MAX_FILE_BYTES};
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

/// Argumento interno: la app se relanza con él para leer un PDF en un proceso aparte.
pub const CHILD_ARG: &str = "--extract-pdf";
/// Marca que precede al texto en la salida del proceso hijo.
const MARK: &[u8] = b"\x01PDF\n";
const ENCRYPTED: i32 = 3;
const TIMEOUT: Duration = Duration::from_secs(30);
const MEMORY: usize = 1024 * 1024 * 1024;

/// Los PDF se leen en otro proceso: uno preparado o dañado puede desbordar la pila o agotar la memoria,
/// y eso no se puede atrapar dentro de la app.
pub fn text(path: &Path) -> Result<String, &'static str> {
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

/// Lo que hace el proceso hijo: extraer, escribir el texto y salir.
pub fn child(path: &Path) -> ! {
    use std::io::Write;
    let code = match pdf_extract::extract_text(path) {
        Ok(text) => {
            let mut out = std::io::stdout().lock();
            let done = out
                .write_all(MARK)
                .and_then(|_| out.write_all(text.as_bytes()))
                .and_then(|_| out.flush());
            if done.is_ok() {
                0
            } else {
                2
            }
        }
        Err(e) if format!("{e:?}").contains("Decrypt") => ENCRYPTED,
        Err(_) => 2,
    };
    std::process::exit(code)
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
    let status = wait(&mut child, timeout);
    let out = reader.join().unwrap_or_default();
    match status {
        Some(status) if status.success() => out
            .windows(MARK.len())
            .position(|w| w == MARK)
            .map(|at| String::from_utf8_lossy(&out[at + MARK.len()..]).into_owned())
            .ok_or(BAD_PDF),
        Some(status) if status.code() == Some(ENCRYPTED) => Err(LOCKED_PDF),
        _ => Err(BAD_PDF),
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
    use crate::testing::temp_file;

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

    const CHILD: &str = "COPIAR_PDF_CHILD";

    pub(super) fn child_command(path: &Path) -> Command {
        let mut c = Command::new(std::env::current_exe().unwrap());
        c.args([
            "attachments::pdf::tests::pdf_child_process",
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
    fn extracts_pdf_text() {
        let content = "BT /F1 12 Tf 100 700 Td (Hola mundo) Tj ET";
        let p = temp_file("saludo.pdf");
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
        assert_eq!(error, LOCKED_PDF);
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
