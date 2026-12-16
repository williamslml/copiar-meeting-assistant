# Escritura

Cómo se escribe en este proyecto: documentos, respuestas del asistente, issues y textos de la interfaz. Los commits y las solicitudes de cambios siguen además [git.md](git.md).

## Voz

- En español, de tú y en presente.
- Directo: primero lo que pasa y qué significa; la jerga se explica o se evita.
- Sin adjetivos de venta (increíble, potente, fácil), sin emojis y sin voseo.

## Forma

- Frases cortas y párrafos de tres líneas como mucho.
- Listas de una idea por línea; tablas para comparar o para listar cosas del mismo tipo, con títulos de columna de una palabra.
- Títulos de una palabra cuando se puede; un solo título principal y sin saltar niveles.
- Archivos, carpetas y comandos entre acentos graves; los comandos que hay que ejecutar, en su propio bloque.

## Documentos

Un documento del proyecto dice qué se hace aquí, con un ejemplo; no es un informe ni una investigación.

- Sin introducción, conclusión ni resumen ejecutivo: empieza por lo que hay que saber.
- Sin relleno: ni `Es importante destacar que`, ni `Cabe señalar`, ni `En este documento se describe`.
- Lo que no se sabe queda `Por definir`; no se inventa para completar.
- Lo largo se enlaza a su documento en vez de repetirlo.

## Respuestas

Lo que el asistente responde en el chat:

- Una primera línea con lo esencial.
- Bloques con un título de una palabra, en este orden y solo los que tengan algo: **Cambios**, **Pruebas**, **Hallazgos**, **Avisos**, **Riesgos**, **Pendiente** y **Siguiente**.
- Si hay que decidir algo, una sola pregunta al final, sola en su línea.

## Interfaz

- De tú. Los botones dicen la acción: `Empezar`, `Probar`.
- Un error dice qué pasó y cómo seguir, sin culpar a quien lo lee.
- Los textos se escriben en inglés en el código y se traducen en `src/i18n.rs`.

## Ejemplos

| Mal | Bien |
|---|---|
| ¡Nuestra potente herramienta lo hace todo fácil! | La herramienta crea los eventos que apruebas. |
| Error 500: fallo interno. | No se pudo guardar. Revisa la conexión y vuelve a intentarlo. |
| Para poder llevar a cabo la instalación, es necesario que ejecutes… | Para instalar, ejecuta… |
