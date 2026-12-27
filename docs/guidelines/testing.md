# Pruebas

Qué se prueba en este proyecto y cómo.

## Qué se prueba

- Flujos y pantallas: la app entera sin ventana, bandeja ni atajos, contra un Gemini local (`src/tests/`).
- Lógica: turnos, visión, datos, cifrado, instrucciones, atajos y cliente de Gemini contra un servidor local.
- Las pruebas marcadas con `#[ignore]` necesitan equipo o servicios reales y no corren en la CI.

## Tipos

| Tipo | Carpeta | Herramienta |
|---|---|---|
| Unitarias | En cada archivo de `src/` (`mod tests`) | `cargo test` |
| De la app entera | `src/tests/`: la app es un solo ejecutable, sin biblioteca que probar desde `tests/` | `cargo test tests::flows` y `cargo test tests::screens` |
| De extremo a extremo, a mano | `src/e2e.rs` | `cargo test -- --ignored`, con `COPIAR_E2E` y una clave real |

## Reglas

- Cada cambio lleva su prueba, y cada error corregido una prueba que lo reproduce.
- Una prueba por comportamiento, con un nombre que lo describa.
- Sin red real ni servicios externos en las unitarias.
- Los archivos temporales y los datos de la app salen de `src/testing.rs`: se borran solos y una prueba nunca toca los datos reales.
- Una prueba nunca escucha el audio, captura la pantalla ni llama a Google: usa `System::fake`.
- Para cambiar pantallas sin cambiar su aspecto, ejecuta `cargo test every_screen` con `COPIAR_SHAPES=<carpeta>` antes y después, y compara las dos carpetas.
- El banco de `src/e2e.rs` lee la clave y el modelo guardados por la app, sin escribir nada. Los pasos `corte` y `sin_cuota` cortan de verdad la conexión con Gemini para probar qué pasa al reconectar. `microfono` dice un WAV por el micrófono, con otro sonando a la vez (`sounding`) y su eco (`echo`) si se quiere. `dicho` añade turnos oídos desde un archivo de texto (los que empiezan por `[User said]: `, de la persona) y `cierre` pide el resumen, con otro modelo si se indica en `COPIAR_E2E_SUMMARY_MODEL`.
- Las pruebas con el micrófono real cuentan niveles y bloques, nunca guardan audio. Las voces son sintéticas.
- Comando: `cargo test`.
