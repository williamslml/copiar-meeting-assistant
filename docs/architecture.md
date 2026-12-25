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
  m_core["core"]
  m_e2e["e2e"]
  m_gemini["gemini"]
  m_i18n["i18n"]
  m_keys["keys"]
  m_logo["logo"]
  m_md["md"]
  m_platform["platform"]
  m_profiles["profiles"]
  m_prompts["prompts"]
  m_screen["screen"]
  m_secure["secure"]
  m_store["store"]
  m_system["system"]
  m_testing["testing"]
  m_theme["theme"]
  m_tray["tray"]
  m_turns["turns"]
  m_ui["ui"]
  m_views["views"]
  m_vision["vision"]
  m_main --> m_app
  m_main --> m_appicon
  m_main --> m_attachments
  m_main --> m_brand
  m_main --> m_i18n
  m_main --> m_platform
  m_main --> m_store
  m_main --> m_system
  m_app --> m_appicon
  m_app --> m_attachments
  m_app --> m_audio
  m_app --> m_bench
  m_app --> m_core
  m_app --> m_gemini
  m_app --> m_i18n
  m_app --> m_logo
  m_app --> m_platform
  m_app --> m_profiles
  m_app --> m_prompts
  m_app --> m_screen
  m_app --> m_secure
  m_app --> m_store
  m_app --> m_system
  m_app --> m_theme
  m_app --> m_ui
  m_app --> m_vision
  m_appicon --> m_brand
  m_appicon --> m_i18n
  m_attachments --> m_store
  m_audio --> m_gemini
  m_bench --> m_gemini
  m_bench --> m_secure
  m_bench --> m_store
  m_core --> m_attachments
  m_core --> m_bench
  m_core --> m_gemini
  m_core --> m_store
  m_e2e --> m_core
  m_e2e --> m_gemini
  m_e2e --> m_profiles
  m_e2e --> m_prompts
  m_e2e --> m_store
  m_e2e --> m_views
  m_gemini --> m_core
  m_gemini --> m_turns
  m_md --> m_theme
  m_platform --> m_appicon
  m_profiles --> m_i18n
  m_profiles --> m_prompts
  m_profiles --> m_store
  m_screen --> m_platform
  m_store --> m_brand
  m_store --> m_gemini
  m_store --> m_keys
  m_store --> m_secure
  m_store --> m_testing
  m_system --> m_appicon
  m_system --> m_audio
  m_system --> m_core
  m_system --> m_gemini
  m_system --> m_i18n
  m_system --> m_keys
  m_system --> m_platform
  m_system --> m_screen
  m_system --> m_store
  m_system --> m_tray
  m_testing --> m_store
  m_tray --> m_appicon
  m_tray --> m_i18n
  m_turns --> m_core
  m_ui --> m_theme
  m_views --> m_app
  m_views --> m_appicon
  m_views --> m_attachments
  m_views --> m_audio
  m_views --> m_bench
  m_views --> m_i18n
  m_views --> m_keys
  m_views --> m_logo
  m_views --> m_md
  m_views --> m_platform
  m_views --> m_profiles
  m_views --> m_prompts
  m_views --> m_store
  m_views --> m_theme
  m_views --> m_ui
  m_views --> m_vision
  m_vision --> m_core
  m_vision --> m_gemini
  m_vision --> m_screen
```

| Módulo | Responsabilidad |
|---|---|
| `main` | Arranque y ventana |
| `app` | Estado, sesión, atajos globales y eventos |
| `views` | Pantallas |
| `ui` | Componentes y tipografía |
| `theme` | Colores de los temas |
| `md` | Markdown de las respuestas |
| `logo` | Dibujo del logotipo |
| `tray` | Icono de la bandeja |
| `appicon` | Iconos alternativos |
| `i18n` | Traducción inglés y español |
| `keys` | Atajos de texto a teclas |
| `core` | Tipos compartidos con los hilos de fondo |
| `gemini` | Cliente de Gemini Live y de imágenes |
| `turns` | Qué se oyó, qué se pidió y cuándo termina |
| `audio` | Captura del audio del sistema |
| `vision` | Cuándo se envía la pantalla |
| `screen` | Captura de pantalla |
| `bench` | Prueba de modelos |
| `e2e` | Casos reales contra Gemini |
| `store` | Datos locales |
| `system` | Bandeja, atajos globales, audio, pantalla y servicio de Google que usa la app |
| `testing` | Carpetas, datos y servidores simulados para las pruebas |
| `secure` | Escritura segura y cifrado |
| `attachments` | Archivos adjuntos |
| `profiles` | Perfiles propios |
| `prompts` | Instrucciones para la IA |
| `platform` | Funciones de Windows |
| `brand` | Nombre de la aplicación |

## Reglas de dependencia

El código va en `src/`, un módulo por responsabilidad. Los módulos de sesión y de datos no dependen de las pantallas (`views`).
