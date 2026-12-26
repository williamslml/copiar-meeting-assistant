# Historial

| Status |
|---|
| Done |

Las sesiones guardadas: qué se puede hacer con ellas después de la reunión.

## Buscar

El buscador del historial encuentra una sesión por lo que se habló en ella, no solo por su fecha.

### Comportamiento

- Encuentra lo que se ve de una sesión: su fecha y su resumen, lo oído (o lo que se pidió), las respuestas y los análisis de pantalla.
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

## Encaje en el código

| Módulo | Qué hace |
|---|---|
| `history_text` | `folded` prepara un texto para compararlo; `Search` busca por partes |
| `md` | `without_latex_marks` quita los delimitadores de fórmulas, para el detalle y para buscar |
| `app` | Guarda la búsqueda en `HistoryScreen` y la corrige al borrar |
| `views` | Avanza la búsqueda en cada fotograma y pinta lo encontrado |
