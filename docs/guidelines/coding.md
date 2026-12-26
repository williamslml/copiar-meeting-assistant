# Código

Las reglas de código de este proyecto. Mandan sobre las preferencias de cualquier persona o asistente.

## Nombres

- Identificadores en inglés; comentarios en español.
- El nombre de la aplicación sale de `src/brand.rs`, nunca escrito a mano.
- Los textos de la interfaz se escriben en inglés y se traducen en `src/i18n.rs`.

## Errores

- Lo que puede fallar devuelve `Result` u `Option`, y el mensaje que ve la persona se entiende sin saber programar.
- Sí: `return Err(IN_USE)`, con un texto como "The file could not be read. Close the program using it and try again.". No: `unwrap()` sobre un archivo de la persona.

## Prohibido

- Conectar con un servidor que no sea de Google: la aplicación no tiene servidor propio ni telemetría. La única excepción es preguntar a GitHub cuál es la última versión publicada (`src/updates.rs`), sin enviar datos de la persona.
- Guardar datos personales sin cifrar: usa `secure::save_json` con `private`.
