# Cómo contribuir

## Preparar el entorno

```bash
cargo fetch --locked
```

## Proponer un cambio

1. Crea una rama `tipo/efecto-corto` desde `main`, por ejemplo `fix/total-negativo`.
2. Haz el cambio con su prueba y comprueba lo mismo que la CI: `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings` y `cargo test --locked`.
3. Escribe los commits con Conventional Commits: `tipo(ámbito): efecto`, sin punto final y sin firmas de asistentes de IA.
4. Abre una solicitud de cambios hacia `main` y completa la plantilla.
5. Con la CI en verde y una revisión, se fusiona con squash.

## Reportar un problema

Abre un issue con la plantilla correspondiente. Para un problema de seguridad, sigue [SECURITY.md](SECURITY.md).
