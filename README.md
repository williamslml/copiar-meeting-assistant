<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/logo-dark.svg">
  <img src="docs/images/logo-light.svg" alt="copIAr" width="320">
</picture>

**Tu copiloto de IA en tiempo real que escucha, observa y te ofrece claridad y respuestas al momento, adaptándose a cualquier situación.**

<p>
<img src="https://img.shields.io/badge/Windows-10%20y%2011-0078D4?style=for-the-badge" alt="Windows 10 y 11">
<img src="https://img.shields.io/badge/Rust-estable-F74C00?style=for-the-badge" alt="Rust estable">
<img src="https://img.shields.io/badge/Proveedor-Gemini-4285F4?style=for-the-badge&logo=googlegemini&logoColor=white" alt="Proveedor: Gemini">
<img src="https://img.shields.io/badge/Licencia-MIT-22863A?style=for-the-badge" alt="Licencia MIT">
</p>

[Instalación](#instalación) · [Funcionamiento](#funcionamiento) · [Seguridad](#seguridad) · [Desarrollo](#desarrollo)

</div>

---

## Instalación

Necesitas Windows 10 u 11, Rust estable, las herramientas de C++ de Visual Studio (MSVC) y una clave gratuita de [Google AI Studio](https://aistudio.google.com/apikey).

```powershell
git clone https://github.com/williamslml/copiar-meeting-assistant.git
cd copiar-meeting-assistant
cargo build --release
.\target\release\copiar-rs.exe
```

La primera vez, pega tu clave en **Conexión** y pulsa *Probar conexión*. Para actualizar, ejecuta `git pull` y vuelve a compilar.

## Funcionamiento

Durante una reunión, una presentación o una sesión de estudio, copIAr sigue la conversación y muestra sugerencias en una ventana compacta, como apoyo para responder con claridad.

<p align="center">
  <img src="docs/images/pantallas.gif" alt="Pantallas de copIAr: inicio, sesión en vivo, perfiles, conexión e historial" width="100%">
</p>

| Características | Contenido |
|---|---|
| Comenzar | Perfil, modo de audio o audio y pantalla, idioma, contexto y archivos. |
| Sesión | Pregunta detectada, respuesta y botones para responder, resumir, explicar, acortar o sugerir. |
| Perfiles | Los incluidos y los tuyos, con sus instrucciones. |
| Atajos | Teclas para mover, ocultar, capturar y borrar, que puedes cambiar. |

Los modos, los botones y los atajos están en la [especificación](docs/specs/asistente/spec.md).

## Seguridad

No hay cuentas, servidor propio ni telemetría. Usa la app respetando las normas de tu reunión y la ley sobre escuchar conversaciones.

| Dato | Lugar |
|---|---|
| Clave, contexto, perfiles, adjuntos e historial | `%APPDATA%\copiar-config`, cifrados con tu cuenta de Windows. |
| Audio y capturas | Se envían a Google solo durante una sesión activa. |

El cifrado no protege de un programa que se ejecute con tu usuario. Los detalles están en [security.md](docs/guidelines/security.md).

## Desarrollo

| Carpeta | Contenido |
|---|---|
| `src/` | Código de la aplicación. |
| `assets/` | Recursos que se incluyen al compilar. |
| `docs/` | Arquitectura, guías y especificación. |

Pruebas:

```powershell
cargo test   # pruebas automáticas
```

El mapa de módulos está en [architecture.md](docs/architecture.md).

Para usar la aplicación paso a paso, sigue la [guía de uso](docs/user-guide.md).

Para contribuir, lee [CONTRIBUTING.md](.github/CONTRIBUTING.md); para un problema de seguridad, [SECURITY.md](.github/SECURITY.md).

**Licencia:** [MIT](LICENSE).
