# Diseño

Cómo es y cómo se comporta la interfaz para quien la usa. Manda sobre el criterio de cualquier skill de diseño.

## Identidad

<!-- Los tokens con nombre que usa el código en lugar de valores sueltos: colores, tipografía, espaciado, bordes y sombras. -->

| Token | Valor | Uso |
|---|---|---|
| `bg` | `#101010` oscuro, `#ffffff` claro | Fondo |
| `text` | `#e0e0e0` oscuro, `#1a1a1a` claro | Texto |
| `border` | `#2a2a2a` oscuro, `#e0e0e0` claro | Bordes |
| `accent` | `#ffffff` oscuro, `#000000` claro | Selección y acción principal |
| `elevated` | `bg` con 7 % de `text` | Tarjetas y controles |
| `hover` | `bg` con 12 % de `text` | Cursor encima |
| `secondary` | `text` con 35 % de `bg` | Texto secundario |
| `muted` | `text` con 42 % de `bg` (oscuro) o 36 % (claro) | Texto apagado |
| `red` | `#f87171` oscuro, `#b91c1c` claro | Errores y borrados |
| `green` | `#22c55e` oscuro, `#166534` claro | Conectado y en marcha |
| `HANG_UP` | `#b91c1c` en los dos | Colgar y micrófono silenciado, con el icono blanco |
| `ON_PICTURE` | `#ffffff` en los dos | Texto sobre una imagen, siempre con un fondo negro translúcido detrás |
| `amber` | `#f59e0b` oscuro, `#92400e` claro | Avisos |

## Componentes

- Los reutilizables (tarjetas, interruptores, tipografía) están en `src/ui/`; los colores, en `src/theme.rs`.
- Fuentes del sistema: Segoe UI y Segoe Fluent Icons.

## Imágenes de personas

Las dos personas del modo práctica (`assets/persona/`) son ficticias: las generó la persona autora del proyecto con Google Gemini y no representan a nadie real.

- Donde se ven, se lee sin pasar el ratón que son IA, y el texto descriptivo dice que es una persona simulada por IA.
- Nunca la imagen, la voz ni el nombre de alguien real.
- Cada imagen conserva en sus metadatos que es contenido generado por IA (`DigitalSourceType`) y no lleva datos del equipo ni de la cámara. Una prueba lo comprueba.
- Entre las dos, 3 MB como máximo.

## Interacción

<!-- Formularios y validación, confirmación de acciones destructivas, notificaciones, navegación. -->
Por definir.

## Textos

La voz, los botones y los mensajes de error de la interfaz: [writing.md](writing.md#interfaz).

## Accesibilidad

- Contraste mínimo 4,5:1 en texto normal.
- Foco visible en todo elemento interactivo.
- Objetivos táctiles de al menos 24 × 24 píxeles.
- Nunca se transmite información solo con el color.

## Adaptación

- Aplicación de escritorio. Durante una sesión la ventana se reduce y se coloca arriba a la derecha. Una práctica ocupa la ventana tal como estaba.
