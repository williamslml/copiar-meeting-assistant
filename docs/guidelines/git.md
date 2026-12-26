# Git

Cómo se nombran y se suben los cambios en este proyecto. Las reglas que el asistente cumple siempre (trabajar en una rama, subir solo con aprobación y sin firmas de IA) están en `AGENTS.md`.

## Ramas

- Desarrollo troncal: `main` siempre lista para publicar y ramas cortas que vuelven con squash. En modo con versiones, además una rama `release/X.Y` por versión mantenida, solo con arreglos (`docs/preferences.md`).
- `tipo/efecto-corto`, en minúsculas y con guiones: `feat/exportar-pedidos`, `fix/total-negativo`.
- El tipo es el mismo que el de los commits. Salen de la rama principal y se borran después del merge.
- Cuántas ramas se abren depende del historial de `docs/preferences.md`: por cambio, una por cambio grande y los pequeños en la rama abierta, cada uno en su commit; por día, una rama por día que se fusiona al final del día.

## Commits

- Conventional Commits: `tipo(ámbito): efecto`. El tipo y el ámbito en inglés; el asunto dice qué notará alguien, sin punto final.
- Un cambio no trivial lleva cuerpo: qué pasaba, qué cambia, qué no cambia y cómo probarlo.

## Solicitudes

- Una por funcionalidad o arreglo completo, no una por cada paso, con su plantilla.
- El asistente espera la CI y, al terminar, avisa y pregunta por el merge; no pide a la persona que vuelva más tarde.
- Antes del merge: la CI en verde y una revisión contra `docs/guidelines/`, de otra persona o, si se trabaja en solitario, de otra sesión del asistente.

## Merge

- Con squash. El asunto se escribe sin el número de la solicitud: GitHub añade `(#42)` y hay que quitarlo (`gh pr merge <número> --squash --subject "<asunto>"`, o editando el título en la web antes de confirmar).
- El mensaje sigue el formato de commit, y la rama se borra después.

## Versiones

- SemVer y tag `vX.Y.Z`, publicadas solo cuando hay algo que entregar y cuando la persona lo decide.
- El CHANGELOG lo escribe release-please desde los commits.
- La solicitud de versión no necesita que apruebes ninguna ejecución, aunque GitHub muestre el aviso: `Pruebas` llega como estado del commit, desde la CI que lanza `release-please.yml`.
