# Frontend

Cómo se construye la interfaz de este proyecto.

## Componentes

- Interfaz con `egui` y `eframe`. Cada pantalla tiene su archivo en `src/views/`; lo que usan varias está en `src/ui/`.

## Estado

- El estado vive en `App` (`src/app/`), que no pinta nada: las pantallas leen ese estado y llaman a sus métodos.
- Los hilos de fondo avisan a la interfaz con los eventos `Ev` de `src/events.rs`.

## Pantallas

- Toda pantalla que pide datos tiene estado de carga, de error y vacío.

## Rendimiento

- El ejecutable se compila pequeño: `opt-level = "z"`, `lto` y `strip` en `Cargo.toml`.

## Compatibilidad

- Windows 10 y 11.
