# 0001. Módulos por capas, con dependencias en un solo sentido

| Status | Date |
|---|---|
| Accepted | 2026-12-25 |

## Contexto

`views.rs`, `gemini.rs` y `app.rs` sumaban la mitad del código y mezclaban pantallas, reglas, datos y red. Seis módulos dependían unos de otros en círculo, porque los eventos llevaban tipos definidos en quien los emitía. Crear la app en una prueba exigía la bandeja y los atajos de Windows.

## Decisión

Cada módulo tiene una sola responsabilidad y solo usa los de capas inferiores:

1. **Base:** textos, tema, teclas, cifrado de archivos y significado de los errores de Google.
2. **Datos:** ajustes, historial, perfiles, adjuntos, atajos, modelos y resultados de sus pruebas.
3. **Eventos:** las órdenes a la sesión y lo que vuelve de ella.
4. **Servicios:** Gemini, audio, pantalla y prueba de modelos.
5. **App:** el estado y las reglas. No conoce las pantallas.
6. **Pantallas:** un módulo por pantalla, con componentes compartidos en `ui`.

Lo que la app toma de Windows y de la red entra por `System`, que las pruebas sustituyen.

## Alternativas

- Dividir en varios paquetes de Cargo: el compilador haría cumplir las capas, pero complica la compilación para una sola app.
- Un trait por cada servicio externo: más código que tres funciones y una dirección, sin ninguna ventaja hoy.
- Partir los archivos solo por tamaño: seguirían mezclando tareas.

## Consecuencias

- Las reglas se prueban sin abrir la app, y las pantallas, sin bandeja ni atajos.
- Un tipo que viaja en un evento se define en la capa de datos, no en quien lo emite.
- Hay más archivos. El mapa de `docs/architecture.md` dice qué hace cada uno.
- El compilador no impide un ciclo entre módulos: se comprueba al revisar el mapa.
