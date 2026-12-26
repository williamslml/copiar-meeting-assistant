# Importar con comodín en los dos sentidos cuelga la revisión de arquitectura

| Status | Date | Occurrences |
|---|---|---|
| Active | 2026-12-25 | 1 |

## Cuándo aplica
Al dividir un módulo en archivos y reexportar su contenido desde `mod.rs`.

## Problema
`src/ui/mod.rs` reexportaba a sus hijos con comodín (`pub use self::{buttons::*, …}`) y los hijos importaban al padre con comodín (`use super::*`). Es Rust válido y compila, pero el analizador de Archify no termina de resolver esos nombres: agota su plazo de 2 minutos y la comprobación "architecture" falla con `ETIMEDOUT`, sin decir qué archivo lo causa. Parecía lentitud de la máquina de GitHub.

## Solución
Un módulo que reexporta a sus hijos con comodín no se importa con comodín desde ellos: cada hijo nombra lo que usa (`use super::layout::focus_ring`). Si la comprobación agota el plazo, repetirla en local con el mismo comando del flujo y vaciar carpetas hasta dar con la que la cuelga.

## Prueba
La comprobación "architecture" de la CI: con el círculo no termina; sin él tarda unos 15 segundos.

## Evidencia
- 2026-12-25: solicitud de cambios 12; el fallo empezó en el commit que dividió `ui.rs` en una carpeta.
