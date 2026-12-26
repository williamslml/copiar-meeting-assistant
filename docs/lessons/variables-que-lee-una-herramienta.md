# Una variable de entorno propia puede ser una orden para la herramienta

| Status | Date | Occurrences |
|---|---|---|
| Active | 2026-12-25 | 1 |

## Cuándo aplica
Al definir una variable de entorno en un flujo de CI o en un script que después lanza una herramienta.

## Problema
En `ci.yml` se guardó la versión de la herramienta de cobertura en una variable llamada `LLVM_COV`. `cargo-llvm-cov` lee ese nombre como la ruta del programa `llvm-cov`, así que intentó ejecutar `0.9.4`. Las pruebas pasaban y solo fallaba el informe final, con un mensaje (`program not found`) que no nombraba la variable.

## Solución
Antes de nombrar una variable, buscar en la documentación de las herramientas del paso las variables de entorno que leen. Ante la duda, un nombre que diga para qué es en el flujo (`COVERAGE_TOOL`), no el de la herramienta.

## Prueba
No se puede probar en local: el fallo solo aparece en el flujo de GitHub.

## Evidencia
- 2026-12-25: la comprobación "Pruebas" de la solicitud de cambios 12 falló con las 282 pruebas en verde.
