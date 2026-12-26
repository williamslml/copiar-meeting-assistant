# Una comprobación lanzada con `workflow_dispatch` no cuenta en la solicitud

| Status | Date | Occurrences |
|---|---|---|
| Active | 2026-12-26 | 1 |

## Cuándo aplica
Al abrir o actualizar una solicitud desde un flujo con `GITHUB_TOKEN`, cuando la rama principal exige una comprobación.

## Problema
GitHub retiene las ejecuciones `pull_request` de esas solicitudes hasta que alguien las aprueba. Lanzar la CI con `workflow_dispatch` ejecuta las pruebas sobre el mismo commit y salen en verde, pero [GitHub no las evalúa en la solicitud](https://docs.github.com/en/pull-requests/how-tos/merge-and-close-pull-requests/troubleshooting-required-status-checks): sigue bloqueada, sin ningún error que lo explique.

## Solución
El flujo lanzado publica el resultado real de las pruebas como estado del commit, con el nombre de la comprobación exigida: trabajo `report` de `ci.yml`. El permiso `statuses: write` va solo en ese trabajo, y cualquier resultado que no sea `success` se publica como fallo. Como `main` exige la rama al día, release-please lleva `always-update`.

## Prueba
En local solo se prueba el script del trabajo, con un `gh` simulado. El recorrido completo se ve en una solicitud de versión real: `gh pr view <número> --json mergeStateStatus,statusCheckRollup` debe mostrar el estado `Pruebas` en `SUCCESS` sin haber aprobado nada.

## Evidencia
- 2026-12-25: solicitud de cambios 13; el commit tenía dos `Pruebas` en verde y la solicitud solo contaba la aprobada a mano.
