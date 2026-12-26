# Varias claves de Gemini

| Status |
|---|
| Done |

Guardar hasta 5 claves y pasar a la siguiente cuando la activa agota su cuota, sin cerrar la sesión ni perder la conversación.

## Uso previsto

Una clave por cuenta de Google, cada una creada en esa cuenta desde [Google AI Studio](https://aistudio.google.com/apikey), para usar el plan gratuito de cada una. Como cada cuenta tiene su propio proyecto, sus cuotas se suman. La pantalla de *Conexión* lo indica: "Agrega claves de otras cuentas de Google".

## Límites de Google que condicionan el diseño

- **La cuota es por proyecto, no por clave** ([límites de Gemini](https://aistudio.google.com/docs/rate-limits): "Rate limits are applied per project, not per API key"). Dos claves del mismo proyecto comparten cuota: cambiar entre ellas no sirve.
- La cuota diaria se renueva a medianoche, hora del Pacífico.
- **Riesgo aceptado por quien la usa:** las [condiciones de las API de Google](https://developers.google.com/terms) (2.d) piden no eludir sus límites. Sumar proyectos o cuentas para alargar la cuota gratuita puede considerarse eludirlos, y Google podría suspender esas claves o cuentas.

## Comportamiento

### Claves

- Una clave repetida se usa una sola vez.
- La papelera quita una clave al primer clic; para recuperarla se vuelve a pegar.
- Hasta 5: la principal (la de siempre) y 4 más. Cada una de las otras tiene un nombre, la clave y su **modelo** (por defecto, el de la principal). Los demás ajustes, incluidos *Ahorrar cuota* y la búsqueda de Google, son los de *Configuración* y valen para todas.
- Se agregan, prueban, renombran, ordenan y quitan en *Conexión*, con o sin conexión previa. Cuentan desde la siguiente sesión.
- Se guardan cifradas, como la clave actual, y no se registran. Las de repuesto nunca se muestran enteras. La clave ya guardada sigue siendo la principal, sin migración.
- *Borrar todos los datos* las borra todas.

### Cambio automático

- Se cambia solo cuando Google responde que la cuota se agotó (429 o `RESOURCE_EXHAUSTED`), en la sesión en vivo (al cerrar la conexión o como mensaje) o en una petición por HTTP, aunque lo diga cualquiera de los modelos que se prueban. Un error de red no cambia de clave, salvo en una de repuesto que nunca llegó a conectar: agotados los reintentos se pasa a la siguiente, y esa no se vuelve a probar en la sesión. Uno de clave o de modelo en la principal tampoco cambia: se avisa como hoy.
- Se pasa a la siguiente de la lista que no esté agotada, con su modelo. Cada clave se intenta una vez por vuelta: no hay bucles.
- Una clave agotada vuelve a entrar en la vuelta al cabo de un minuto: si el límite era por minuto, se aprovecha otra vez; si era el diario, vuelve a fallar y se pasa a la siguiente.
- Vale cualquier clave que Google acepte. Una rechazada, o que no tenga el modelo que se prueba, se salta.
- El cambio vale para todo lo que gasta cuota: la voz, el análisis de pantalla y las pruebas de modelos.
- Si todas se agotaron en el último minuto, se muestra el aviso de cuota de siempre y la sesión termina.
- La sesión indica qué clave está en uso y avisa al cambiar.

### Conversación

- El historial de la sesión y lo que ves en pantalla no cambian: es la misma sesión.
- A la conexión nueva se le reenvían los últimos turnos (como al reconectar hoy) y lo oído reciente. No recuerda la conversación entera: solo eso.
- La petición que estaba en curso se vuelve a enviar. Con las respuestas automáticas, también lo que se preguntó de viva voz y quedó sin contestar.
- Si seguían hablando al cambiar, la frase no se pregunta dos veces: la conexión nueva recibe el principio como texto ya oído y el resto como audio, y contesta al terminar. Si no reacciona en 4 s o cierra el turno sin contestar, se le pregunta por escrito la frase entera.
- El audio que llegue durante el cambio (hasta 10 s) se guarda y se envía al reconectar. Hoy se descarta en cualquier reconexión.

## Fuera de alcance

- Cambiar de clave a mano o agregar claves desde la ventana de la sesión en vivo (se hace en *Conexión*, entre sesiones).
- Crear cuentas, proyectos o claves desde la app.
- Contar la cuota restante: Google no la informa por la API.

## Encaje en el código

| Módulo | Cambio |
|---|---|
| `settings` | `Credentials` guarda además las otras claves con su modelo; lee el formato anterior |
| `gemini` | Ante un error de cuota, toma la siguiente clave y reconecta, en vez de cerrar; guarda el audio del cambio |
| `app` | El respaldo por HTTP usa la clave activa y rota igual |
| `views`, `i18n` | Lista de claves en *Conexión* y aviso en la sesión |

## Pruebas

- Elegir la siguiente clave: 1 a 5, agotadas, última, ninguna libre.
- Servidor local: cierre por cuota → reconecta con la segunda clave, con su modelo, y reenvía los turnos; todas agotadas → termina con el aviso.
- 429 por HTTP → reintenta con la siguiente.
- Un `credentials.json` del formato anterior se lee sin claves extra.
- Ningún error ni aviso contiene una clave.

## Decisiones que puedes cambiar

- Qué ajustes van por clave (arriba: solo el modelo).
- Agregar claves solo entre sesiones. Hacerlo en plena reunión pide rediseñar la ventana compacta.
