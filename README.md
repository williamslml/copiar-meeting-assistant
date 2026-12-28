<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/logo-dark.svg">
  <img src="assets/logo-light.svg" alt="copIAr" width="320">
</picture>

**Tu copiloto de IA en tiempo real que escucha, observa y responde al momento en cualquier situación.**

<p>
<img src="https://img.shields.io/badge/Windows-10%20y%2011-0078D4?style=for-the-badge" alt="Windows 10 y 11">
<img src="https://img.shields.io/badge/Rust-estable-F74C00?style=for-the-badge" alt="Rust estable">
<img src="https://img.shields.io/badge/Proveedor-Gemini-4285F4?style=for-the-badge&logo=googlegemini&logoColor=white" alt="Proveedor: Gemini">
<img src="https://img.shields.io/badge/Licencia-MIT-22863A?style=for-the-badge" alt="Licencia MIT">
</p>

[Qué resuelve](#qué-resuelve) · [Instalación](#instalación) · [Funcionamiento](#funcionamiento) · [Seguridad](#seguridad) · [Desarrollo](#desarrollo)

</div>

---

## Qué resuelve

- **Elegir el modelo:** al probar tu conexión, la app prueba en vivo los modelos de Gemini que admite tu clave, con audio hablado e imagen, y recomienda el que oye, acierta más y responde antes. La prueba consume parte de tu cuota.
- **Practicar antes de la reunión real:** la IA hace de quien te entrevista, de cliente o de público en una videollamada simulada, con voz, y al colgar te dice qué fue bien y qué mejorar.
- **Seguir tu parte de la conversación:** si activas el micrófono, la IA sabe también qué dijiste tú y lo tiene en cuenta en sus respuestas y en el resumen. Está apagado de fábrica.
- **Recordar en qué quedó la reunión:** al terminar, la app guarda un título, un resumen, las decisiones, las tareas y un borrador de mensaje de seguimiento. Gasta una petición de tu cuota y se puede desactivar.
- **Quedarte sin cuota en plena reunión:** cuando una clave agota su cuota, la sesión sigue con la siguiente que hayas guardado, hasta 5. Conserva los últimos turnos y lo oído hace poco, no la reunión entera.

Las condiciones de Google piden no eludir sus límites: sumar cuentas puede considerarse eso y Google podría suspenderlas. Lee [Usar varias cuentas](docs/user-guide.md#usar-varias-cuentas) antes de agregar otra clave.

## Instalación

Necesitas Windows 10 u 11 de 64 bits y una clave gratuita de [Google AI Studio](https://aistudio.google.com/apikey). No hay instalador ni hace falta otro programa.

1. Abre la [última versión](https://github.com/williamslml/copiar-meeting-assistant/releases/latest) y descarga `copiar-rs.exe`, en **Assets**.
2. Guárdalo en una carpeta tuya y ábrelo con doble clic.
3. Elige el idioma y pulsa **Comenzar**.
4. En **Conexión**, pega tu clave y pulsa **Probar conexión**.

### Aviso de Windows

El ejecutable no está firmado, así que Windows no puede comprobar quién lo publica y SmartScreen puede mostrar «Windows protegió su PC». Antes de seguir, comprueba que es el archivo publicado. En la carpeta donde lo guardaste, haz clic derecho en un espacio vacío, elige **Abrir en Terminal** (en Windows 10, `Mayús` + clic derecho y **Abrir la ventana de PowerShell aquí**) y ejecuta:

```powershell
Get-FileHash .\copiar-rs.exe
```

El resultado debe coincidir con el `sha256` que aparece junto al archivo en la página de la versión; no importan las mayúsculas. Si no coincide, bórralo. Si coincide y confías en este proyecto, pulsa **Más información** y **Ejecutar de todas formas**.

Si Windows o tu organización lo bloquean sin darte esa opción, no desactives la protección: en ese equipo no podrás usar la app mientras no esté firmada o tu organización no la permita.

### Actualizar

La app avisa en el menú lateral cuando hay una versión más reciente.

1. Cierra copIAr: Windows no deja reemplazarlo mientras está abierto.
2. Descarga `copiar-rs.exe` de la [última versión](https://github.com/williamslml/copiar-meeting-assistant/releases/latest) y reemplaza el anterior.

Tus claves, perfiles e historial se conservan: están en `%APPDATA%\copiar-config`, no junto al ejecutable.

## Funcionamiento

Durante una reunión, una presentación o una sesión de estudio, copIAr sigue la conversación y muestra sugerencias en una ventana compacta, como apoyo para responder con claridad.

<p align="center">
  <img src="docs/images/pantallas.gif" alt="Pantallas de copIAr: inicio, sesión en vivo, perfiles, conexión e historial" width="100%">
</p>

Para hacerlo paso a paso, sigue la [guía de uso](docs/user-guide.md).

Los modos, los botones y los atajos están en la [especificación](docs/specs/asistente/spec.md).

## Seguridad

No hay cuentas, servidor propio ni telemetría. Usa la app respetando las normas de tu reunión y la ley sobre escuchar conversaciones.

| Dato | Lugar |
|---|---|
| Clave, contexto, perfiles, adjuntos e historial | `%APPDATA%\copiar-config`, cifrados con tu cuenta de Windows. |
| Todo lo que se oye en cada sesión, con respuesta o sin ella, y lo que dices si activas el micrófono | En el historial, como texto cifrado, también con el resumen y las respuestas automáticas desactivados. |
| Sesiones que guardas en un archivo | En la carpeta que elijas, **sin cifrar**. "Borrar todos los datos" no las borra. |
| Audio del equipo y capturas | Se envían a Google solo durante una sesión activa. |
| Práctica | Abre el micrófono tras avisarte. Tu voz, tus instrucciones y tus archivos se envían a Google; el audio no se guarda y el texto queda cifrado en el historial, marcado como práctica. |
| Micrófono | Apagado de fábrica. Si lo activas, lo que dices se envía a Google durante la sesión para pasarlo a texto; el audio no se guarda. |
| Texto de lo que se oyó, de lo que dijiste por el micrófono y de lo que escribiste o pediste | Se envía a Google al terminar la sesión, para resumirla, sin las respuestas de la IA. Se desactiva en **Configuración**. |
| Consulta de la última versión | Al abrirse, la app pregunta a GitHub sin enviar datos tuyos. Se desactiva en **Configuración**. |

El cifrado no protege de un programa que se ejecute con tu usuario. Los detalles están en [security.md](docs/guidelines/security.md).

## Desarrollo

| Carpeta | Contenido |
|---|---|
| `src/` | Código de la aplicación. |
| `assets/` | Recursos que se incluyen al compilar. |
| `docs/` | Arquitectura, guías y especificación. |

### Compilar

Si prefieres compilar la app desde el código, necesitas además Rust estable y las herramientas de C++ de Visual Studio (MSVC):

```powershell
git clone https://github.com/williamslml/copiar-meeting-assistant.git
cd copiar-meeting-assistant
cargo build --release
.\target\release\copiar-rs.exe
```

Para actualizar, ejecuta `git pull` y vuelve a compilar.

### Probar

```powershell
cargo test   # pruebas automáticas
```

El mapa de módulos está en [architecture.md](docs/architecture.md).

Para contribuir, lee [CONTRIBUTING.md](.github/CONTRIBUTING.md); para un problema de seguridad, [SECURITY.md](.github/SECURITY.md).

**Licencia:** [MIT](LICENSE). Los avisos de lo que incluyen [unpdf](https://github.com/iyulab/unpdf) y [undoc](https://github.com/iyulab/undoc), que convierten los adjuntos, van con cada versión en `avisos-de-terceros.txt`.
