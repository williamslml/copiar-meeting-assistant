# Decisiones de arquitectura

Una decisión por archivo, `NNNN-titulo-en-kebab-case.md`, numerado desde `0001` y sin reutilizar números.

## Vigentes

<!-- Una fila por ADR: | [0001](0001-titulo.md) | Qué se decidió | Accepted | -->

| Número | Decisión | Estado |
|---|---|---|
| [0001](0001-modulos-por-capas.md) | Módulos por capas, con dependencias en un solo sentido | Accepted |
| [0002](0002-microfono-en-su-propia-conexion.md) | El micrófono, en su propia conexión que solo transcribe | Accepted |
| [0003](0003-practica-en-la-conexion-en-vivo.md) | La práctica usa la misma conexión en vivo, con voz de ida y vuelta | Accepted |

## Reemplazadas

| Número | Decisión | Reemplazo |
|---|---|---|

## Formato

```markdown
# NNNN. Título de la decisión

| Status | Date |
|---|---|
| Proposed | AAAA-MM-DD |

## Contexto
Qué problema hay y qué restricciones lo condicionan.

## Decisión
Qué se elige, en una o dos frases.

## Alternativas
- Opción considerada: por qué no se eligió.

## Consecuencias
- Qué se gana, qué se pierde y qué cambia para quien trabaja en el proyecto.
```

`Status`: `Proposed`, `Accepted`, `Deprecated` o `Superseded by NNNN`. Un ADR reemplazado no se borra: pasa a "Reemplazadas".
