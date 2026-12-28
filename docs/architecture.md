# Arquitectura

## Módulos

<!-- Diagrama generado con Archify desde el código real: un nodo por módulo y una flecha por dependencia. -->

```mermaid
flowchart LR
  m_main["main"]
  m_app["app"]
  m_appicon["appicon"]
  m_attachments["attachments"]
  m_audio["audio"]
  m_bench["bench"]
  m_brand["brand"]
  m_clock["clock"]
  m_dev["dev"]
  m_e2e["e2e"]
  m_evals["evals"]
  m_events["events"]
  m_gemini["gemini"]
  m_heard["heard"]
  m_history["history"]
  m_history_text["history_text"]
  m_i18n["i18n"]
  m_keys["keys"]
  m_logo["logo"]
  m_md["md"]
  m_models["models"]
  m_persona["persona"]
  m_platform["platform"]
  m_practice["practice"]
  m_profiles["profiles"]
  m_prompts["prompts"]
  m_screen["screen"]
  m_secure["secure"]
  m_service_errors["service_errors"]
  m_settings["settings"]
  m_shortcuts["shortcuts"]
  m_status["status"]
  m_store["store"]
  m_summary["summary"]
  m_system["system"]
  m_testing["testing"]
  m_tests["tests"]
  m_theme["theme"]
  m_tray["tray"]
  m_turns["turns"]
  m_ui["ui"]
  m_updates["updates"]
  m_views["views"]
  m_vision["vision"]
  m_main --> m_app
  m_main --> m_appicon
  m_main --> m_attachments
  m_main --> m_brand
  m_main --> m_dev
  m_main --> m_i18n
  m_main --> m_platform
  m_main --> m_settings
  m_main --> m_system
  m_app --> m_appicon
  m_app --> m_attachments
  m_app --> m_audio
  m_app --> m_bench
  m_app --> m_clock
  m_app --> m_dev
  m_app --> m_evals
  m_app --> m_events
  m_app --> m_gemini
  m_app --> m_heard
  m_app --> m_history
  m_app --> m_history_text
  m_app --> m_i18n
  m_app --> m_keys
  m_app --> m_logo
  m_app --> m_models
  m_app --> m_persona
  m_app --> m_platform
  m_app --> m_practice
  m_app --> m_profiles
  m_app --> m_prompts
  m_app --> m_screen
  m_app --> m_secure
  m_app --> m_service_errors
  m_app --> m_settings
  m_app --> m_shortcuts
  m_app --> m_status
  m_app --> m_store
  m_app --> m_summary
  m_app --> m_system
  m_app --> m_theme
  m_app --> m_ui
  m_app --> m_updates
  m_app --> m_vision
  m_appicon --> m_brand
  m_appicon --> m_i18n
  m_appicon --> m_settings
  m_attachments --> m_store
  m_audio --> m_clock
  m_audio --> m_events
  m_bench --> m_audio
  m_bench --> m_evals
  m_bench --> m_gemini
  m_bench --> m_service_errors
  m_e2e --> m_attachments
  m_e2e --> m_audio
  m_e2e --> m_events
  m_e2e --> m_gemini
  m_e2e --> m_heard
  m_e2e --> m_history
  m_e2e --> m_i18n
  m_e2e --> m_models
  m_e2e --> m_practice
  m_e2e --> m_profiles
  m_e2e --> m_prompts
  m_e2e --> m_secure
  m_e2e --> m_service_errors
  m_e2e --> m_settings
  m_e2e --> m_status
  m_e2e --> m_store
  m_e2e --> m_summary
  m_e2e --> m_testing
  m_evals --> m_dev
  m_evals --> m_service_errors
  m_evals --> m_store
  m_events --> m_attachments
  m_events --> m_evals
  m_events --> m_history
  m_events --> m_models
  m_events --> m_shortcuts
  m_events --> m_status
  m_gemini --> m_audio
  m_gemini --> m_events
  m_gemini --> m_heard
  m_gemini --> m_models
  m_gemini --> m_service_errors
  m_gemini --> m_status
  m_gemini --> m_turns
  m_heard --> m_clock
  m_history --> m_clock
  m_history --> m_secure
  m_history --> m_store
  m_history_text --> m_clock
  m_history_text --> m_history
  m_history_text --> m_i18n
  m_history_text --> m_md
  m_history_text --> m_profiles
  m_md --> m_theme
  m_models --> m_store
  m_persona --> m_i18n
  m_platform --> m_appicon
  m_platform --> m_brand
  m_platform --> m_dev
  m_practice --> m_heard
  m_practice --> m_persona
  m_practice --> m_profiles
  m_prompts --> m_heard
  m_profiles --> m_dev
  m_profiles --> m_i18n
  m_profiles --> m_prompts
  m_profiles --> m_store
  m_screen --> m_platform
  m_secure --> m_brand
  m_secure --> m_clock
  m_settings --> m_i18n
  m_settings --> m_store
  m_shortcuts --> m_keys
  m_shortcuts --> m_secure
  m_shortcuts --> m_store
  m_status --> m_i18n
  m_store --> m_brand
  m_store --> m_secure
  m_store --> m_testing
  m_summary --> m_events
  m_summary --> m_gemini
  m_summary --> m_heard
  m_summary --> m_history
  m_summary --> m_prompts
  m_system --> m_appicon
  m_system --> m_audio
  m_system --> m_dev
  m_system --> m_events
  m_system --> m_gemini
  m_system --> m_i18n
  m_system --> m_keys
  m_system --> m_platform
  m_system --> m_screen
  m_system --> m_secure
  m_system --> m_shortcuts
  m_system --> m_tray
  m_system --> m_updates
  m_tests --> m_app
  m_tests --> m_attachments
  m_tests --> m_audio
  m_tests --> m_dev
  m_tests --> m_events
  m_tests --> m_gemini
  m_tests --> m_history
  m_tests --> m_i18n
  m_tests --> m_models
  m_tests --> m_profiles
  m_tests --> m_settings
  m_tests --> m_shortcuts
  m_tests --> m_status
  m_tests --> m_system
  m_tests --> m_testing
  m_tests --> m_ui
  m_tray --> m_appicon
  m_tray --> m_i18n
  m_turns --> m_events
  m_ui --> m_i18n
  m_ui --> m_theme
  m_updates --> m_brand
  m_views --> m_app
  m_views --> m_appicon
  m_views --> m_attachments
  m_views --> m_audio
  m_views --> m_dev
  m_views --> m_evals
  m_views --> m_history
  m_views --> m_history_text
  m_views --> m_i18n
  m_views --> m_keys
  m_views --> m_logo
  m_views --> m_md
  m_views --> m_persona
  m_views --> m_platform
  m_views --> m_practice
  m_views --> m_profiles
  m_views --> m_prompts
  m_views --> m_settings
  m_views --> m_shortcuts
  m_views --> m_status
  m_views --> m_summary
  m_views --> m_theme
  m_views --> m_ui
  m_views --> m_vision
  m_vision --> m_events
  m_vision --> m_heard
  m_vision --> m_i18n
  m_vision --> m_screen
```

| Módulo | Responsabilidad |
|---|---|
| `main` | Arranque y ventana |
| `app` | Estado y reglas: sesión, preguntas, conexión, guardado y ventana. No pinta |
| `views` | Pantallas, una por archivo, y la ventana de la reunión en `live/` |
| `ui` | Componentes compartidos, iconos y tipografía |
| `theme` | Colores de los temas |
| `md` | Markdown de las respuestas |
| `logo` | Dibujo del logotipo |
| `tray` | Icono de la bandeja |
| `appicon` | Iconos alternativos |
| `i18n` | Traducción inglés y español |
| `keys` | Atajos de texto a teclas |
| `shortcuts` | Atajos globales: acciones, combinaciones de fábrica y elegidas |
| `status` | En qué está la sesión y cómo se cuenta |
| `events` | Órdenes a la sesión y eventos de los hilos de fondo |
| `heard` | Memoria de lo oído en la reunión, de lo que quedó sin respuesta y de lo que dijo la persona |
| `gemini` | Cliente de Gemini Live, también con voz en una práctica, de imágenes y de la transcripción del micrófono |
| `turns` | Qué se oyó, qué se pidió y cuándo termina |
| `audio` | Captura del audio del sistema y del micrófono sin su eco, y la salida por la que habla la IA en una práctica |
| `vision` | Cuándo se envía la pantalla |
| `screen` | Captura de pantalla |
| `service_errors` | Qué significan los errores de Google y qué se le dice a la persona |
| `models` | Modelos disponibles, elección sin pruebas y el que transcribe |
| `evals` | Resultados de probar los modelos y recomendación |
| `bench` | Prueba de modelos |
| `e2e` | Casos reales contra Gemini |
| `store` | Carpeta de datos: leer, escribir y borrar |
| `settings` | Ajustes, claves y estado de la app |
| `history` | Historial de sesiones |
| `summary` | El resumen de una sesión: qué se le envía a la IA, quién dijo cada cosa y cómo se lee |
| `system` | Bandeja, atajos globales, audio, pantalla, navegador y servicios de Google y GitHub que usa la app |
| `updates` | Última versión publicada en GitHub y si es más nueva |
| `history_text` | El historial en palabras: fechas, resumen, búsqueda, y texto y nombre de archivo para copiar o guardar |
| `tests` | Pruebas de los flujos y las pantallas completas |
| `testing` | Carpetas, datos y servidores simulados para las pruebas |
| `secure` | Escritura segura y cifrado |
| `attachments` | Archivos adjuntos y su conversión a Markdown |
| `profiles` | Perfiles propios |
| `prompts` | Instrucciones para la IA en una reunión, y para resumirla o repasar una práctica |
| `platform` | Funciones de Windows |
| `practice` | Con quién se practica, su voz y su papel según el perfil |
| `persona` | La persona animada del modo práctica: imágenes, movimiento y boca que sigue a la voz |
| `brand` | Nombre de la aplicación |
| `clock` | La hora de los archivos y la del reloj del equipo |
| `dev` | Ayudas de desarrollo |

## Reglas de dependencia

El código va en `src/`, un módulo por responsabilidad. Los módulos de sesión y de datos no dependen de las pantallas (`views`).
