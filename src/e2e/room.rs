//! La sala de una práctica del banco: suena la voz de la IA, habla quien practica y, si se quiere, los
//! altavoces vuelven por el micrófono. Todo a su ritmo real y por el mismo camino que en la app.
use crate::audio::{Ears, Speech};
use crate::events::Cmd;
use serde::Serialize;
use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

/// 100 ms a 24 kHz.
const BLOCK: usize = 2_400;
/// Lo que tarda el eco en volver: 80 ms.
const DELAY: usize = 1_920;

/// Bloques que el filtro de eco retiene antes de decidir.
const HELD: usize = 5;
/// Nivel a partir del cual un bloque de quien practica cuenta como voz.
const LOUD: f32 = 0.02;

/// Un bloque que llegó a Gemini mientras sonaba la IA y sin nadie hablando.
#[derive(Clone, Serialize)]
pub struct Leak {
    #[serde(skip)]
    pub when: Instant,
    /// Cuándo se envió, en segundos desde el principio del paso.
    pub at: f32,
    pub level: f32,
    /// Lo que se parecía a lo que sonaba y el retraso que se conocía del eco, en ms.
    pub likeness: f32,
    pub delay_ms: Option<i64>,
    /// Lo más que tardó en llegar un bloque de los que se compararon: 100 ms si el banco fue puntual.
    pub gap_ms: u64,
}

/// Lo que pasó con el sonido durante un paso.
#[derive(Clone, Default, Serialize)]
pub struct Passed {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub leaks: Vec<Leak>,
    /// Bloques con voz de quien practica, y cuántos no llegaron a Gemini.
    pub spoken: usize,
    pub lost: usize,
    pub longest_gap_ms: u64,
}

/// Un bloque de los que entraron por el micrófono.
struct Block {
    came: Instant,
    /// Nivel de la IA y de quien practica.
    sounding: f32,
    own: f32,
}

#[derive(Default)]
struct Sound {
    /// Lo que falta por decir de quien practica.
    to_say: VecDeque<f32>,
    /// Todo lo que ha sonado, y lo que entró por el micrófono.
    heard: Vec<f32>,
    microphone: Vec<f32>,
    blocks: Vec<Block>,
    passed: Passed,
    over: bool,
}

fn level(samples: &[f32]) -> f32 {
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32).sqrt()
}

impl Sound {
    /// Anota un bloque recién enviado. `at` es el suyo entre todos los que han entrado.
    fn sent(&mut self, at: usize, pcm: &[u8], (likeness, delay_ms): (f32, Option<i64>)) {
        let (samples, _) = pcm.as_chunks::<2>();
        let sent = |b: &[u8; 2]| f32::from(i16::from_le_bytes(*b)) / 32_768.0;
        let level = level(&samples.iter().map(sent).collect::<Vec<_>>());
        let near = &self.blocks[at.saturating_sub(1)..(at + 2).min(self.blocks.len())];
        if level == 0.0 {
            return;
        }
        if self.blocks[at].own >= LOUD {
            self.passed.lost = self.passed.lost.saturating_sub(1);
        }
        let quiet = near.iter().all(|b| b.own == 0.0);
        if quiet && near.iter().any(|b| b.sounding > 0.0) {
            let compared = &self.blocks[at.saturating_sub(HELD + 1)..];
            let gaps = compared.windows(2).map(|w| w[1].came - w[0].came);
            self.passed.leaks.push(Leak {
                when: Instant::now(),
                at: 0.0,
                level,
                likeness,
                delay_ms,
                gap_ms: gaps.max().unwrap_or_default().as_millis() as u64,
            });
        }
    }
}

#[derive(Clone, Default)]
pub struct Room(Arc<Mutex<Sound>>);

impl Room {
    pub fn open(speech: Speech, session: UnboundedSender<Cmd>, silence_ms: u32, echo: f32) -> Self {
        let room = Self::default();
        let inside = room.clone();
        std::thread::spawn(move || {
            // Lo que suena no se envía: el receptor queda sin leer.
            let (unsent, _sounds) = unbounded_channel();
            let (microphone, mut sent) = unbounded_channel();
            let mut ears = Ears::new(unsent, microphone, silence_ms);
            let started = Instant::now();
            for n in 1u64.. {
                let mut voice = vec![0.0; BLOCK];
                speech.fill(&mut voice, 24_000.0, Instant::now());
                let said: Vec<f32> = {
                    let mut sound = inside.sound();
                    if sound.over {
                        return;
                    }
                    let from = sound.heard.len();
                    sound.heard.extend(&voice);
                    let back = |i: usize| {
                        (from + i)
                            .checked_sub(DELAY)
                            .map_or(0.0, |i| sound.heard[i])
                    };
                    let echoes: Vec<f32> = (0..BLOCK).map(|i| echo * back(i)).collect();
                    let next = |_| sound.to_say.pop_front().unwrap_or_default();
                    let own: Vec<f32> = (0..BLOCK).map(next).collect();
                    let said: Vec<f32> = echoes.iter().zip(&own).map(|(e, o)| e + o).collect();
                    sound.microphone.extend(&said);
                    let block = Block {
                        came: Instant::now(),
                        sounding: level(&voice),
                        own: level(&own),
                    };
                    let gap = sound.blocks.last().map(|last| block.came - last.came);
                    let gap = gap.unwrap_or_default().as_millis() as u64;
                    sound.passed.longest_gap_ms = sound.passed.longest_gap_ms.max(gap);
                    if block.own >= LOUD {
                        sound.passed.spoken += 1;
                        sound.passed.lost += 1; // hasta que se envíe
                    }
                    sound.blocks.push(block);
                    said
                };
                // Con su hora, como Windows, aunque el banco se atrase.
                ears.hear(100 * n, &voice, &said);
                let cmds: Vec<Cmd> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
                let mut left = cmds.iter().filter(|c| matches!(c, Cmd::Audio(_))).count();
                for cmd in cmds {
                    if let Cmd::Audio(pcm) = &cmd {
                        left -= 1; // los que salen juntos, del más antiguo al último
                        let mut sound = inside.sound();
                        if let Some(at) = sound.blocks.len().checked_sub(HELD + 1 + left) {
                            sound.sent(at, pcm, ears.known_of(left));
                        }
                    }
                    let _ = session.send(cmd); // si la sesión terminó, ya no lo espera nadie
                }
                let due = Duration::from_millis(100 * n);
                std::thread::sleep(due.saturating_sub(started.elapsed()));
            }
        });
        room
    }

    fn sound(&self) -> MutexGuard<'_, Sound> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Quien practica dice esto (PCM de 16 bits a 24 kHz). No espera a que termine.
    pub fn say(&self, pcm: &[u8]) {
        let (samples, _) = pcm.as_chunks::<2>();
        let samples = samples
            .iter()
            .map(|b| f32::from(i16::from_le_bytes(*b)) / 32_768.0);
        self.sound().to_say.extend(samples);
    }

    pub fn person_speaks(&self) -> bool {
        !self.sound().to_say.is_empty()
    }

    /// Lo que pasó con el sonido desde la última vez que se preguntó.
    pub fn passed(&self) -> Passed {
        std::mem::take(&mut self.sound().passed)
    }

    /// Cierra la sala y guarda, con sus pausas, lo que sonó y lo que entró por el micrófono: así se puede
    /// repetir el filtro sin conexión.
    pub fn close(&self, voice: &Path, microphone: &Path) {
        let mut sound = self.sound();
        sound.over = true;
        save(&sound.heard, voice);
        save(&sound.microphone, microphone);
    }
}

fn save(samples: &[f32], wav: &Path) {
    let data: Vec<u8> = samples
        .iter()
        .flat_map(|s| ((s * 32_767.0) as i16).to_le_bytes())
        .collect();
    let size = data.len() as u32;
    let mut file = Vec::with_capacity(data.len() + 44);
    file.extend(b"RIFF");
    file.extend((36 + size).to_le_bytes());
    file.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    file.extend(24_000u32.to_le_bytes());
    file.extend(48_000u32.to_le_bytes());
    file.extend(b"\x02\0\x10\0data");
    file.extend(size.to_le_bytes());
    file.extend(data);
    let _ = std::fs::write(wav, file); // sin él, los textos del caso siguen valiendo
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_nobody_said_while_the_ai_sounds_counts_as_a_leak() {
        let start = Instant::now();
        let block = |i: u64, sounding, own| Block {
            came: start + Duration::from_millis(if i < 4 { 100 * i } else { 100 * i + 250 }),
            sounding,
            own,
        };
        let mut sound = Sound::default();
        // Suena la IA; en el bloque 6 habla la persona y en el 9 no hay nadie.
        for (i, (sounding, own)) in [(0.1, 0.0); 6]
            .into_iter()
            .chain([(0.1, 0.1), (0.1, 0.0), (0.0, 0.0), (0.0, 0.0)])
            .enumerate()
        {
            sound.blocks.push(block(i as u64, sounding, own));
        }
        sound.passed.lost = 1;
        let loud = 3_000i16.to_le_bytes().repeat(1_600);
        sound.sent(3, &[0; 3_200], (0.0, None)); // el filtro lo calló
        sound.sent(4, &loud, (0.3, Some(80)));
        sound.sent(6, &loud, (0.0, Some(80)));
        sound.sent(9, &loud, (0.0, Some(80)));
        let leaks = &sound.passed.leaks;
        assert_eq!(leaks.len(), 1);
        assert_eq!((leaks[0].gap_ms, leaks[0].delay_ms), (350, Some(80)));
        assert_eq!(sound.passed.lost, 0);
    }
}
