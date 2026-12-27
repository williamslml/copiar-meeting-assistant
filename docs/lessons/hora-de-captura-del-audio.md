# El audio se coloca por su hora de captura, no por la de llegada

| Status | Date | Occurrences |
|---|---|---|
| Active | 2026-12-27 | 1 |

## Cuándo aplica
Al comparar o juntar dos flujos de audio, como el micrófono y lo que suena por la salida.

## Problema
El filtro de eco colocaba cada bloque según cuándo llegaba. Con el equipo ocupado, los bloques llegan tarde y de golpe, los dos lados dejaban de casar y la IA se cortaba con su propia voz. No era obvio porque con el equipo libre no falla. Deducir el retraso a partir de la llegada tampoco bastó: con el equipo saturado hubo 6 cortes en 72 intervenciones.

## Solución
Usar la hora de captura que da Windows en cada búfer (`InputCallbackInfo::timestamp` en `cpal`): la salida y el micrófono comparten reloj y no varía más de 1 ms, aunque el búfer llegue medio segundo tarde.

## Prueba
`audio_delivered_late_and_all_at_once_is_still_an_echo`, en `src/audio/echo.rs`.

## Evidencia
- 2026-12-27: cortes de la IA con altavoces en el modo práctica (issue #21).
