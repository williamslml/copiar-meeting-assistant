# Aviso de versión nueva

| Status |
|---|
| Done |

La app avisa cuando hay publicada una versión más reciente que la instalada y abre su página de descarga. Issue: [#16](https://github.com/williamslml/copiar-meeting-assistant/issues/16).

## Qué hace

- Al abrirse, pregunta una vez a GitHub cuál es la última versión publicada. Lo hace por detrás, con un plazo de 5 segundos para toda la consulta y un máximo de 1 MB de respuesta (la real ocupa unos pocos KB).
- Si es más nueva, muestra un aviso en el menú lateral, encima del estado de la conexión: `Versión 0.2.0 disponible`, con **Descargar** y **Descartar**.
- **Descargar** abre en el navegador la página de esa versión. Si no hay navegador que la abra, se ve la dirección.
- **Descartar** quita el aviso y no vuelve a salir para esa versión, tampoco tras *Restablecer toda la configuración*. La siguiente versión sí avisa.
- Se desactiva en *Configuración → Privacidad y datos → Avisar de versiones nuevas*. Desactivada, no se consulta nada y el aviso que hubiera desaparece.

## Qué no hace

- No descarga ni instala nada.
- No envía ningún dato de la persona, ni la versión instalada. Como en cualquier conexión, GitHub ve la dirección IP.
- No avisa durante una sesión ni en la bienvenida. Si la respuesta llega a media sesión, el aviso aparece al terminarla.
- No consulta en la primera ejecución, antes de pasar la bienvenida: así se puede desactivar antes de la primera consulta.
- No avisa tras *Borrar todos los datos*: la respuesta a una consulta hecha antes de borrar se descarta, aunque llegue después.
- No reintenta ni cuenta nada si falla: sin red, con una respuesta lenta, vacía, inesperada o de más de 1 MB, o con el límite de GitHub agotado, no se ve nada. Se vuelve a preguntar la próxima vez que se abra.

## Consulta

`GET https://api.github.com/repos/williamslml/copiar-meeting-assistant/releases/latest`

| Condición | Consecuencia |
|---|---|
| [Devuelve la última versión publicada](https://docs.github.com/en/rest/releases/releases#get-the-latest-release), sin borradores ni versiones previas. | No hay que filtrarlas. |
| [Exige `User-Agent`](https://docs.github.com/en/rest/using-the-rest-api/getting-started-with-the-rest-api#user-agent) y recomienda `Accept: application/vnd.github+json`. | Se envían las dos; `User-Agent` es `copiar`, igual para todo el mundo. |
| [Sin autenticar, 60 peticiones por hora y dirección IP](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api); al pasarse, 403 o 429. | Una consulta por arranque, sin reintentos. |
| [Una versión de la API que se retira contesta 410](https://docs.github.com/en/rest/about-the-rest-api/api-versions) si se pide con `X-GitHub-Api-Version`. | No se envía esa cabecera: una app instalada hace años seguiría avisando. |

De la respuesta solo se lee `tag_name`, y solo vale con la forma `vX.Y.Z`. Se compara número a número: `0.10.0` es más nueva que `0.9.0`. La dirección que se abre se forma en la app con esos números, sin usar la de la respuesta.

## Datos

En `preferences.json`: `checkUpdates` (activado si falta, como en los archivos de versiones anteriores) y `dismissedVersion`. *Borrar todos los datos* y el borrado de emergencia los borran.

## Criterios de aceptación

- Con una versión publicada más nueva, el aviso dice cuál es en todas las pantallas del menú y **Descargar** abre su página.
- Con la misma versión o una más antigua, no hay aviso.
- Sin red, con una respuesta lenta, vacía, con otro formato, o 403 o 429, no se ve nada.
- Una respuesta de más de 1 MB se abandona, diga o no cuánto ocupa; si lo dice, sin leerla.
- Una respuesta que llega después de *Borrar todos los datos* no deja aviso.
- Desactivada, GitHub no recibe ninguna consulta.
- Una versión descartada no vuelve a avisar al abrir la app; la siguiente, sí.
- GitHub sin contestar no retrasa el arranque ni una sesión, y durante la sesión no se ve el aviso.
- El aviso cabe en la ventana mínima, en los dos idiomas, y se usa con el teclado.

## Pruebas

- Automáticas, con un GitHub local: `cargo test updates::`.
- A mano, con el binario de depuración: `COPIAR_RELEASES=http://127.0.0.1:<puerto>` consulta un servidor propio en lugar de GitHub. El binario final no lee esa variable.
