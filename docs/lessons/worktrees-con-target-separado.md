# Cada worktree necesita su propio directorio de compilación

| Status | Date | Occurrences |
|---|---|---|
| Active | 2026-12-24 | 1 |

## Cuándo aplica
Al compilar o probar varios worktrees del repositorio, sobre todo en paralelo.

## Problema
Con un `CARGO_TARGET_DIR` compartido, cargo puede dar por buenos los binarios de otro worktree: `cargo test` sale en verde sin haber probado el código propio. No hay ningún aviso.

## Solución
Un directorio de compilación por worktree (el `target/` propio, sin `CARGO_TARGET_DIR`, o uno distinto para cada uno). Si varios compilan a la vez, limitar `CARGO_BUILD_JOBS` a 3 o 4 para no agotar la memoria. Antes de dar por buena una prueba nueva, comprobar que falla sin el arreglo.

## Prueba
No se puede probar: depende de cómo se lanza cargo en cada máquina, no del código del repositorio.

## Evidencia
- 2026-12-24: revisión de estabilidad con varios worktrees en paralelo; una tanda de pruebas en verde correspondía al binario de otro worktree.
