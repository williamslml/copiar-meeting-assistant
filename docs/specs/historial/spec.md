# Historial

| Status |
|---|
| Done |

Las sesiones guardadas: qué se puede hacer con ellas después de la reunión.

## Buscar

El buscador del historial encuentra una sesión por lo que se habló en ella, no solo por su fecha.

### Comportamiento

- Encuentra lo que se ve de una sesión: su fecha y su perfil, su [resumen](../resumen/spec.md) con el título, lo oído (o lo que se pidió), lo que dijiste por el [micrófono](../microfono/spec.md), las respuestas y los análisis de pantalla.
- Una [práctica](../modo-practica/spec.md) lleva «Práctica:» delante de su perfil en la fila, en el detalle, al copiar y en el nombre del archivo; `practica` las encuentra.
- No distingue mayúsculas ni acentos: `migracion` encuentra "Migración".
- La **ñ** cuenta como **n**: `manana` encuentra "mañana", también desde un teclado sin ñ. A cambio, `ano` encuentra también "año".
- Lo escrito es una frase seguida y literal: `.*`, `[`, `\` o `%` se buscan tal cual. Los espacios del principio y del final no cuentan.
- Las marcas de negrita, de código y de fórmulas de una respuesta no estorban: `en un 30 %` encuentra `en un **30 %**`, y `derivada de x^2`, `derivada de $x^2$`. Si se escriben en el buscador, se buscan. Un `$` que el detalle deja a la vista, como el de un precio, forma parte de la frase.
- Con el buscador vacío se ven todas las sesiones.
- Los resultados salen a medida que se encuentran, en el orden de siempre. Mientras no hay ninguno se lee "Buscando..."; si al terminar no hay, "No hay sesiones que coincidan.".
- Al borrar una sesión mientras se busca, las demás siguen en su sitio. Al borrar dentro de una sesión lo único que coincidía, la sesión sale de los resultados.
- Con `Tab` se pasa del buscador al primer resultado y con `Enter` se abre. Al volver, la búsqueda sigue puesta.
- Al borrar con el teclado, el foco pasa a `Cancelar` y, tras contestar, al buscador.

### Rendimiento

La búsqueda se reparte entre fotogramas, 6 ms en cada uno, y lo ya encontrado no se vuelve a calcular mientras no cambien lo escrito o las sesiones. No hay índice ni copia del texto en memoria.

Medido el 2026-12-26 sobre la app entera sin ventana, optimizada como la publicada pero sin LTO, con 40 turnos de 1 KB por sesión en la primera y la segunda fila y 10 en la tercera:

| Sesiones | Búsqueda | Total | Peor fotograma | Fotograma después |
|---|---|---|---|---|
| 3000 (129 MB) | Sin resultados | 1,3 s | 7 ms | 0,1 ms |
| 3000 (129 MB) | Coinciden todas | 0,06 s | 8 ms | 2 ms |
| 10 000 (108 MB) | Sin resultados | 1,2 s | 7 ms | 0,1 ms |

Una sesión se mira entera de una vez: 40 KB tardan 0,4 ms. Solo una de miles de turnos (11 MB) pasaría del plazo, con 0,1 s.

Un texto con marcas que no contiene lo buscado se compara dos veces, la segunda sin ellas, con la misma limpieza que usa el detalle (`md::without_latex_marks`). Medido el mismo día con el equipo ocupado en otras tareas, por lo que solo vale la proporción, una sesión de 40 KB sin coincidencias:

| Texto | Tiempo | Proporción |
|---|---|---|
| Sin marcas | 1,0 ms | 1 |
| Negrita y código en cada frase | 1,3 ms | 1,4 |
| Además, fórmulas en cada frase | 3,2 a 4,0 ms | 3,3 a 4,1 |

El plazo de cada fotograma no cambia: lo que sube, en el peor caso hasta cuatro veces, es el tiempo total de una búsqueda sin resultados, y solo si todas las respuestas llevan fórmulas. Un texto sin `$` ni `\` no pasa por la limpieza de fórmulas.

### Fuera de alcance

- Buscar en lo que el detalle de la sesión no muestra: las instrucciones personalizadas, el modelo y la petición que acompañó a una captura.
- Buscar palabras sueltas en cualquier orden, señalar la coincidencia dentro de la sesión u ordenar por relevancia.

### Criterios de aceptación

- Una palabra que solo aparece en lo oído, en una respuesta o en un análisis de pantalla deja a la vista su sesión y ninguna otra.
- `MIGRACION`, `migración` y `migracion` encuentran lo mismo.
- `.*` no encuentra nada si nadie lo escribió.
- Con 3000 sesiones largas se puede seguir escribiendo mientras busca.
- Las sesiones guardadas por versiones anteriores se encuentran igual; un archivo dañado no impide buscar en los demás.
- "Borrar todos los datos" vacía también el buscador y lo encontrado.

## Exportar

Cada fila del historial tiene, junto al botón de copiar, uno que guarda la sesión en un archivo `.md`.

### Comportamiento

- El archivo tiene el mismo texto que la acción de copiar: UTF-8 sin marca de orden de bytes y saltos de línea `LF`. El Bloc de notas lo abre bien: comprobado en Windows 11; el de Windows 10 entiende ese formato desde la versión 1903.
- Una sesión vacía también se guarda: solo lleva su título.
- La carpeta y el nombre se eligen en el diálogo de Windows, que añade `.md` si falta y pregunta antes de reemplazar. Mientras está abierto, la ventana se sigue pintando; un doble clic no abre dos.
- El nombre propuesto es la fecha, la hora y el perfil: `2023-11-14 17-13 Ventas.md`. La fecha va primero para que los archivos salgan en orden y para que ningún perfil dé un nombre reservado de Windows (`CON`, `NUL`).
- Del perfil se quitan los caracteres que Windows no admite, los invisibles y `%` (el diálogo cambia `%TEMP%` por esa carpeta), y se usan 60 caracteres como máximo.
- Se escribe en segundo plano y de una pieza: si algo falla, el archivo anterior queda como estaba y no hay uno a medias. Salir de la app espera a que termine, también desde la bandeja y con el borrado de emergencia, que borra antes los datos.
- Al terminar se lee el nombre del archivo y que no está cifrado; si falla, qué pasó y cómo seguir. Los avisos largos duran más, para que dé tiempo a leerlos.
- Cancelar no hace nada ni dice nada.
- El archivo es de la persona: "Borrar todos los datos" y el borrado de emergencia no lo tocan, y la app no recuerda dónde está.

Si la carpeta no admite escritura, casi siempre lo dice antes el propio diálogo de Windows; el aviso de la app cubre lo que el diálogo no ve.

### Fuera de alcance

- Exportar varias sesiones a la vez, una sola reunión del detalle u otros formatos.
- Cifrar el archivo o incluir lo que copiar no incluye: las instrucciones personalizadas y el modelo.

### Criterios de aceptación

- El archivo es idéntico a lo que se copia, con una sesión normal, vacía o de 5000 turnos, con acentos, emojis y Markdown.
- Un perfil llamado `CON: "%TEMP%" /\*?` propone un nombre que Windows acepta.
- Si el archivo que se reemplaza está en uso, la carpeta no admite escritura (aunque el archivo ya exista) o ya no existe, se dice y no cambia nada.
- Al cerrar la ventana, salir desde la bandeja o usar el borrado de emergencia a mitad de una escritura, el archivo queda entero y sin ningún `.tmp`.
- Con el diálogo abierto, la ventana sigue respondiendo a los eventos; al cancelar no aparece ningún aviso ni archivo.
- El botón se alcanza con `Tab`, enseña el foco y un lector de pantalla lee "Guardar en un archivo".
- Tras "Borrar todos los datos", el archivo sigue ahí.

## Encaje en el código

| Módulo | Qué hace |
|---|---|
| `history_text` | `folded` prepara un texto para compararlo; `Search` busca por partes; `markdown` y `file_name` dan el texto y el nombre del archivo |
| `secure` | `write_outside` escribe de una pieza fuera de la carpeta de la app; `exit` cierra la app sin cortarlo |
| `md` | `without_latex_marks` quita los delimitadores de fórmulas, para el detalle y para buscar |
| `app` | Guarda la búsqueda en `HistoryScreen` y la corrige al borrar; `export` pide dónde guardar y escribe por detrás |
| `views` | Avanza la búsqueda en cada fotograma y pinta lo encontrado; `frame` abre el diálogo |
