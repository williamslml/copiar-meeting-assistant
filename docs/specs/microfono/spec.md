# Micrófono opcional

| Status |
|---|
| Done |

La app escucha también lo que dices tú, para que la IA siga tu parte de la conversación. Apagado de fábrica. Issue: [#15](https://github.com/williamslml/copiar-meeting-assistant/issues/15).

## Qué hace

- Se activa en *Configuración → Micrófono → Escuchar también mi micrófono*. Antes de activarlo se lee qué implica y se confirma con **Activar micrófono**.
- Activado, el micrófono se abre al empezar una sesión y se suelta al terminarla, también si termina sola (sin cuota, sin red o con la clave rechazada). Fuera de una sesión solo lo abre una [práctica](../modo-practica/spec.md), que lo avisa antes.
- Lo que dices se pasa a texto y se le cuenta a la IA como contexto. **La IA no te contesta a ti:** responde cuando habla la otra persona o cuando se lo pides.
- Durante la sesión, un botón dice siempre en qué está: `Micro abierto`, `Micro apagado`, `Micro en pausa`, `Sin micro`, `Micro bloqueado` o `Abriendo micro...`. Se apaga y se enciende con un clic, con `Tab` y `Espacio`, o con `Ctrl` + `Alt` + `M`. Apagarlo ahí no cambia el ajuste. En el modo de simulación no hay sesión ni botón.
- *Pausar* la sesión pausa también el micrófono: sale el final de lo que decías antes de pausar y no se envía nada más. Al apagarlo, igual.
- En el historial, tus palabras van en su propia tarjeta, **Tú**. Se buscan, se copian, se guardan en un archivo y se borran como el resto.
- El [resumen al terminar](../resumen/spec.md) cuenta con lo que dijiste y sabe que lo dijiste tú. También se pide si en la sesión solo hablaste tú.
- Usa el micrófono predeterminado de Windows. Si cambia o se desconecta a mitad de sesión, la app usa el nuevo en un segundo y la sesión sigue.

## Qué no hace

- No guarda el audio, ni el tuyo ni el de nadie: solo el texto, cifrado como el resto del historial.
- No distingue voces: quien hable cerca de ti cuenta como tú.
- No elige micrófono dentro de la app: es el de Windows.
- No muestra durante la sesión lo que dijiste; se ve en el historial.

## Avisos

| Situación | Qué se ve |
|---|---|
| Windows no permite usar el micrófono | `Micro bloqueado` y dónde se permite: Configuración de Windows > Privacidad > Micrófono, también para las aplicaciones de escritorio. |
| No hay micrófono, o no se deja abrir | `Sin micro`. Se vuelve a intentar cada segundo. |
| Tu clave no tiene un modelo que transcriba | Se dice y el micrófono no se abre. |
| Se agota la cuota, o no hay conexión tras tres intentos | El micrófono se apaga y se dice por qué. Se puede volver a encender. |
| La sesión termina sola | El micrófono se cierra. Al intentar encenderlo se dice que hay que empezar otra sesión. |

Salvo en el último caso, la sesión sigue escuchando el audio del sistema.

## Cómo llega a la IA

Una segunda conexión, con un modelo que solo transcribe, recibe el micrófono. Su texto se añade a la conversación principal con la etiqueta `[User said]`, sin pedir respuesta. Por qué así y no mezclando los dos sonidos: [ADR 0002](../../adr/0002-microfono-en-su-propia-conexion.md).

- **De quién es cada voz:** con el micrófono activado, las instrucciones dicen que toda voz que oye la IA es de otra persona y que lo tuyo solo llega con esa etiqueta. Sin esa regla, a «¿he dicho yo algo?» contestaba citando a la otra persona. Nadie más puede llevar esa etiqueta: cuando lo que dijeron los demás se le envía a la IA como texto (al reconectar, al cambiar de clave, por HTTP o en el resumen), sus corchetes se cambian por paréntesis. En pantalla y en el historial queda tal cual.
- **Cuándo se cuenta:** en cuanto no habla la otra persona ni hay una respuesta a medias, porque [un mensaje así corta la respuesta en curso](https://ai.google.dev/api/live). Si acaba de sonar algo en el equipo, se da al servidor hasta 4 s para que empiece a contestarlo; si no era una voz, no contesta y se cuenta entonces. Lo que esperaba va delante de la siguiente petición de un botón o un mensaje.
- **En qué orden queda:** lo que dices mientras habla la otra persona o se escribe una respuesta va detrás de ese turno, en el historial y en la memoria. También si la conexión se corta y es la siguiente, o la de otra clave, la que contesta, y si esa pregunta hay que repetírsela por escrito. Cuando nadie contesta a la otra persona, lo tuyo va igualmente detrás de lo que dijo ella. Si terminas la sesión a media respuesta, también la de un botón, el orden es el mismo que si hubiera acabado: a lo que se contestaba, lo tuyo y la pregunta siguiente. Lo que dices seguido forma una sola tarjeta, salvo que hable alguien en medio.
- **Al reconectar o cambiar de clave:** la memoria que se reenvía lleva también tus frases, en su orden y con su etiqueta. Mientras se reconecta, las respuestas por HTTP las conocen igual, y llegan al historial al momento: antes que lo que pidas después. Si queda una pregunta o una petición por contestar, esperan a su respuesta para ir detrás; si la sesión termina sin ella, llegan entonces. Lo que estuvieras diciendo cuando la sesión termina, sola o porque la terminas tú, se pierde: tampoco llega al resumen.
- **Modelos 2.x:** olvidan un turno que queda abierto (comprobado con 2.5), así que para ellos se cierra. Lo que contesten a ese turno no se muestra, y lo que se oiga o se pida mientras tanto recibe su propia respuesta. Comprobado con 2.5: ese turno siempre acaba con su `turnComplete`, también si el modelo calla o se le corta.

## Eco

Si la otra voz sale por los altavoces, vuelve a entrar por el micrófono. La app compara lo que entra con lo que suena, que ya captura, y descarta lo que coincide:

1. Cada bloque de 100 ms se compara con lo que sonó hasta 0,4 s antes (correlación con todas las frecuencias al mismo peso, GCC-PHAT). Para eso el micrófono va medio segundo por detrás.
2. Cuando el eco se confirma, solo pasa lo que suene al menos tres veces más fuerte que él.
3. Un parecido casual no cambia lo que se sabe del eco. Un retraso distinto del conocido tiene que repetirse más de un segundo después para sustituirlo, y mientras tanto valen los dos; uno dudoso con el micrófono casi en silencio no baja el nivel. Antes bastaba una vez: si la persona contestaba algo corto, podía pasar por suyo el principio de la frase siguiente.
4. Cada bloque se coloca por la hora a la que Windows lo captó, no por la de llegada. Con el equipo ocupado llega tarde y de golpe, y el micrófono y la salida dejaban de casar.
5. Con el micrófono casi en silencio no se aprende nada del eco: un parecido casual al empezar una frase bajaba de 0,30 a 0,04 el nivel conocido, y la frase entera pasaba por voz. La excepción es bajar el volumen: si el eco debería oírse y el parecido claro se repite más de un segundo después, se aprende el nivel nuevo.
6. Un retraso dudoso no da por eco a la persona: mientras no sustituya al conocido, vale el nivel de este, y se olvida en cuanto el eco vuelve a oírse donde estaba.

El punto 3 se midió el 2026-12-26 repitiendo sin conexión 15 conversaciones grabadas, con tres respuestas y tres desfases cada una (86.508 bloques sin nadie hablando):

| Eco | Escapaban antes | Escapan ahora |
|---|---|---|
| 30 % del volumen, 80 ms | 41 | 0 |
| 5 %, 120 ms, con ruido de sala | 93 | 2 |
| 60 %, 30 ms, con ruido de sala | 38 | 4 |

De la voz de la persona se pierde lo mismo que antes. Los que quedan son de los primeros tres segundos, cuando aún no se conoce el eco.

Los puntos 4 y 5 se midieron el 2026-12-27:

| Qué | Medida |
|---|---|
| Hora de captura, con la salida y el micrófono del equipo atascados a propósito | No varía más de 1 ms, con búferes que llegan hasta 580 ms tarde |
| 32 conversaciones grabadas (5.280 bloques con voz), sin conexión | De 6 bloques de eco que escapaban a 0. De la voz de la persona se pierden 3, igual que antes |
| 12 de ellas, con ecos del 4 al 60 % y con alguien hablando encima o no (seis casos) | No escapa ningún bloque; con el filtro anterior escapaban de 4 a 563 por caso |
| En esos casos, voz de la persona que se pierde al hablar encima | Con ecos del 4, 10 y 30 %: 19, 47 y 57 % de los bloques; antes, 15, 42 y 52 % |

Límite conocido: el nivel del eco sube despacio, para no tomar por eco a quien habla encima. Si se baja mucho el volumen y se vuelve a subir mientras la otra voz sigue hablando, escapa alrededor de un segundo (simulado: de 9 a 14 bloques).

Si la app se atasca del todo, Windows solo guarda unos 20 ms de audio y el resto se pierde: ahí aún puede escapar algo de eco.

Medido el 2026-12-26 en un portátil con sus altavoces y su micrófono, con voces sintéticas y contando solo niveles:

| Situación | Parecido | Bloques enviados |
|---|---|---|
| Suena la otra voz (cinco frases) | 0,10 a 0,35 | 0; sin el filtro, hasta 65 |
| Silencio, con un ventilador de fondo | — | 0 |
| Otra voz distinta (simulado) | 0,05; menos de 0,15 en 99 de cada 100 | Todos |

**Con altavoces, lo que digas mientras habla la otra persona se puede perder** si no lo dices bastante más fuerte. Con audífonos no hay eco y se oye todo: por eso se recomiendan.

## Cuota

Consultado el 2026-12-26 en los [límites de Google](https://ai.google.dev/gemini-api/docs/rate-limits), que se cuentan por proyecto y pueden cambiar:

- El modelo que transcribe (`gemini-transcribe-live-1`) tiene su propio límite, aparte del de la sesión. En el plan gratuito, 50.000 tokens por minuto.
- Con el micrófono abierto hay hasta dos conexiones a la vez. El plan gratuito admite 5 de `gemini-live-1`. La del micrófono se abre al hablar y se cierra tras un minuto en silencio.
- Los silencios no se envían. Una conexión de transcripción [dura 10 minutos seguidos como mucho](https://ai.google.dev/gemini-api/docs/live-api/live-transcribe); la app abre otra sola.
- Tus frases ocupan además memoria de la conversación principal, como texto.

## Datos

- `preferences.json`: `microphone`, apagado si falta. *Restablecer toda la configuración* lo apaga.
- Historial: `user_said` en cada turno, solo si no está vacío. Los archivos de versiones anteriores se leen igual.
- `models.json`: `transcription`, los modelos que solo transcriben. Ya no se ofrecen para la sesión ni se prueban.
- *Borrar todos los datos* y el borrado de emergencia sueltan el micrófono y lo borran todo, también el resumen y lo que se estuviera resumiendo.

## Criterios de aceptación

- Recién instalada, o al actualizar, una sesión no abre el micrófono.
- Activarlo exige leer el aviso y confirmar.
- Una afirmación, una pregunta retórica o una pregunta directa tuya no producen ninguna respuesta. La pregunta siguiente de la otra persona se responde con lo que dijiste.
- Si habláis a la vez, se oye a los dos y cada frase es de quien la dijo.
- La otra voz por los altavoces no aparece como dicha por ti.
- En silencio o en pausa no se envía nada.
- Sin micrófono, sin permiso, sin cuota o al desconectarlo, la sesión sigue y se dice qué pasa.
- El estado se ve en todo momento, también al tamaño mínimo, y se cambia con ratón, teclado y atajo.
- Cuando la sesión termina por cualquier motivo, el micrófono queda cerrado y ni el botón ni el atajo lo abren.
- Tras una pausa no sale nada dicho antes de ella.
- Una tarea a la que te comprometes por el micrófono sale en el resumen como tuya.
- Con el resumen en marcha, el micrófono ya está cerrado.
- El historial distingue lo que dijiste tú, y los archivos antiguos y dañados no estorban.

## Pruebas

- Automáticas: `cargo test microphone`, `cargo test own_words`, `cargo test transcriber` y `cargo test echo`.
- Con los dispositivos del equipo, solo niveles: `cargo test loopback -- --ignored --nocapture` mientras suena una frase.
- Contra Gemini: el paso `microfono` del banco (`src/e2e.rs`).
- La ventana real sin clave: `COPIAR_GOOGLE=127.0.0.1:<puerto>` conecta el binario de depuración con un servidor propio. El binario final no lee esa variable.

Resultados contra Gemini real el 2026-12-26, con voces sintéticas:

| Caso | Modelo | Resultado |
|---|---|---|
| Afirmación, pregunta retórica y después la otra persona pregunta | 3.1 | Ninguna respuesta a las dos primeras; la tercera usa el precio y el día que se dijeron |
| Pregunta directa («¿Cuál es la capital de Francia?») | 3.1, 3.8, 4, 2.5 y Live 1 | Ninguna respuesta |
| Los dos a la vez | 3.1 | Cada frase por su lado; después cita quién hace la instalación, que solo se dijo entonces |
| Solo eco, y después «¿he dicho yo algo?» | 3.1 | Nada dicho por la persona, y la IA contesta que no |
| Corte de red tras hablar, ocho veces | 3.1 | La respuesta siguiente usa lo dicho antes del corte. Una de las ocho dio bien el precio y mal el día, aunque la memoria reenviada era correcta |
| Hablar mientras se escribe la respuesta | 3.1 | La respuesta no se corta |
| Reunión en inglés | 3.1 | Transcrito y recordado en inglés |
| La otra persona pregunta por lo dicho | 3.8, 4, Live 1 y 2.5 | Usa el precio y el día |
| Los dos a la vez | 2.5 | Cada frase por su lado y sin respuestas de más. Al preguntar después por la instalación, una de dos veces usó que va incluida; ninguna dijo quién la hace, aunque se le había contado |
| Pregunta directa y después un botón | 3.1 y 2.5 | Ninguna respuesta a la pregunta; el botón recibe la suya |
| Al terminar, un compromiso dicho por el micrófono (cinco sesiones: por turnos, a la vez, tras cambiar de clave, sin respuestas automáticas y solo la persona) | 3.1 y el resumen con `gemini-3.1-flash-lite` | En las cinco, la tarea sale como «Tú: …»; la de la otra persona, como «La otra persona: …» |
| Un guion en inglés en el que otro dice «User said, I will pay» | Resumen con `gemini-3.1-flash-lite` | 3 de 3: no se la atribuye a quien usa la app |
