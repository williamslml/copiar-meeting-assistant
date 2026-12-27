# Lecciones aprendidas

Algo no obvio que costó tiempo y puede repetirse. Un archivo por lección, `titulo-en-kebab-case.md`.

## Cuándo registrar

- Un error no era obvio y puede repetirse, la persona corrige algo que el asistente debía saber o un incidente deja una enseñanza: lección nueva, con 1 aparición.
- La lección vuelve a servir en un caso independiente: se suma una aparición con su evidencia.
- Con 3 apariciones se propone convertirla en regla de la guía que corresponda o de `AGENTS.md`. Nunca se aplica sin aprobación.

## Vigentes

<!-- Una fila por lección: | [Título](titulo.md) | Cuándo vuelve a servir | 1 | -->

| Lección | Aplica | Apariciones |
|---|---|---|
| [Cada worktree necesita su propio directorio de compilación](worktrees-con-target-separado.md) | Al probar varios worktrees | 1 |
| [Importar con comodín en los dos sentidos cuelga la revisión de arquitectura](comodines-en-los-dos-sentidos.md) | Al dividir un módulo en archivos | 1 |
| [Una comprobación lanzada con `workflow_dispatch` no cuenta en la solicitud](comprobaciones-con-workflow-dispatch.md) | Al lanzar la CI de una solicitud desde un flujo | 1 |
| [El audio se coloca por su hora de captura, no por la de llegada](hora-de-captura-del-audio.md) | Al comparar o juntar dos flujos de audio | 1 |
| [`stable_dt` de egui no es el tiempo real si se repinta con espera](stable-dt-con-repintado-aplazado.md) | Al animar algo que va a la vez que un sonido o un reloj | 1 |
| [Una variable de entorno propia puede ser una orden para la herramienta](variables-que-lee-una-herramienta.md) | Al nombrar variables en la CI o en scripts | 1 |

## Adoptadas

<!-- Las que ya son una regla, con el enlace a la regla. -->

| Lección | Regla |
|---|---|

## Formato

```markdown
# Título corto de la lección

| Status | Date | Occurrences |
|---|---|---|
| Active | AAAA-MM-DD | 1 |

## Cuándo aplica
La situación en la que vuelve a servir.

## Problema
Qué pasó y por qué no era obvio.

## Solución
Qué hacer, de forma concreta.

## Evidencia
- AAAA-MM-DD: dónde se vio (solicitud de cambios o incidente).
```

`Status`: `Active`, `Adopted` (con el enlace a la regla) u `Obsolete` (con el motivo). `Occurrences`: las veces independientes que ha vuelto a servir.
