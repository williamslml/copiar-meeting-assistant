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
