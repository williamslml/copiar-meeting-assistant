# Frontend

Cómo se construye la interfaz de este proyecto.

## Componentes

- Interfaz con `egui` y `eframe`. Las pantallas están en `src/views.rs` y lo compartido en `src/ui.rs`.

## Estado

- El estado vive en `App` (`src/app.rs`).
- Los hilos de fondo avisan a la interfaz con los eventos `Ev` de `src/core.rs`.

## Pantallas

- Toda pantalla que pide datos tiene estado de carga, de error y vacío.

## Rendimiento

- El ejecutable se compila pequeño: `opt-level = "z"`, `lto` y `strip` en `Cargo.toml`.

## Compatibilidad

- Windows 10 y 11.
