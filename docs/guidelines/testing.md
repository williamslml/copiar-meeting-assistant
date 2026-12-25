# Pruebas

Qué se prueba en este proyecto y cómo.

## Qué se prueba

- Flujos y pantallas: la app entera sin ventana, bandeja ni atajos, contra un Gemini local (`src/app/flow_tests.rs`).
- Lógica: turnos, visión, datos, cifrado, instrucciones, atajos y cliente de Gemini contra un servidor local.
- Las pruebas marcadas con `#[ignore]` necesitan equipo o servicios reales y no corren en la CI.

## Tipos

| Tipo | Carpeta | Herramienta |
|---|---|---|
| Unitarias | En cada archivo de `src/` (`mod tests`) | `cargo test` |
| De flujo | `src/app/flow_tests.rs` | `cargo test flow_tests` |
| De extremo a extremo, a mano | `src/e2e.rs` | `cargo test -- --ignored`, con `COPIAR_E2E` y una clave real |

## Reglas

- Cada cambio lleva su prueba, y cada error corregido una prueba que lo reproduce.
- Una prueba por comportamiento, con un nombre que lo describa.
- Sin red real ni servicios externos en las unitarias.
- Los archivos temporales y los datos de la app salen de `src/testing.rs`: se borran solos y una prueba nunca toca los datos reales.
- Una prueba nunca escucha el audio, captura la pantalla ni llama a Google: usa `System::fake`.
- Para cambiar pantallas sin cambiar su aspecto, ejecuta `cargo test every_screen` con `COPIAR_SHAPES=<carpeta>` antes y después, y compara las dos carpetas.
- Comando: `cargo test`.
