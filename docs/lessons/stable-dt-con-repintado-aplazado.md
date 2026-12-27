# `stable_dt` de egui no es el tiempo real si se repinta con espera

| Status | Date | Occurrences |
|---|---|---|
| Active | 2026-12-26 | 1 |

## Cuándo aplica
Al animar algo que tiene que ir a la vez que un sonido o un reloj, sobre todo si los fotogramas se piden con `request_repaint_after`.

## Problema
La boca de la persona del modo práctica iba a media velocidad en la ventana real, y las pruebas pasaban. `stable_dt` solo mide el tiempo entre fotogramas si el anterior pidió repintar de inmediato; si no, vale `predicted_dt`, siempre 1/60 s. A 30 fotogramas por segundo, la animación avanza la mitad. Las pruebas daban el tiempo a mano y no lo veían.

## Solución
Calcular el avance con `ui.input(|i| i.time)`, guardando el instante anterior, como hace `Lips::follow`. Probarlo con un `egui::Context` cuyo `RawInput.time` avance al ritmo de la ventana.

## Evidencia
- 2026-12-26: revisión de la persona animada (issue #21).
