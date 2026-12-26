<!-- agentic-project-standard:start -->
## Organización del proyecto

Estándar: agentic-project-standard 0.1.6. Perfil: **Frontend (aplicación de escritorio)**. El código va en `src/`, un módulo por responsabilidad. Los módulos de sesión y de datos no dependen de las pantallas (`views`).

### Comandos

| Acción | Comando |
|---|---|
| Instalar | `cargo fetch --locked` |
| Ejecutar | `cargo run` |
| Probar | `cargo test` |
| Revisar | `cargo clippy` |
| Formatear | `cargo fmt` |
| Compilar | `cargo build --release` |

### Dónde va cada cosa

Cada archivo tiene un único sitio. Antes de crear uno, comprueba que encaja aquí; si no encaja en ninguno, pregunta. Nunca dejes borradores, notas ni descargas en el repositorio.

- Código nuevo: `src/`
- Pruebas: unitarias en el mismo archivo (`mod tests`); de la app entera en `src/tests/`
- Documentación: solo en `docs/`. Las carpetas de documentos que se van sumando (`adr/`, `lessons/`, `specs/`, `runbooks/`, `postmortems/`) tienen en su `README.md` el índice y el formato.
- Reglas del proyecto: `docs/guidelines/` (código, seguridad, pruebas y Git, entre otras). Léelas antes de escribir código; mandan sobre cualquier skill.
- Términos del negocio: `docs/glossary.md`. Usa siempre esos nombres.
- Decisiones: `docs/adr/`. Especificaciones y planes: `docs/specs/<funcionalidad>/`.
- Mapa de módulos: `docs/architecture.md`, al día en el mismo cambio que añade, quita o cambia las dependencias de un módulo, con la skill `archify` si el proyecto la tiene.
- En la raíz, solo `README.md`, `AGENTS.md`, `CLAUDE.md`, `CHANGELOG.md` y `LICENSE`, además de la configuración de las herramientas. El roadmap va en `docs/roadmap.md`, y los documentos de la comunidad en `.github/`.

### Reglas

- Nombres de carpetas de estructura en inglés estándar; nombres de dominio en inglés; documentos y mensajes en español.
- Todo cambio empieza en su rama, creada desde la rama principal antes de tocar ningún archivo. Nombres, commits, solicitudes, merge y versiones: `docs/guidelines/git.md`.
- No hagas commit, push, solicitud de cambios ni merge sin que la persona lo pida para ese cambio: lo haces en local, muestras qué cambió y propones en una sola pregunta el commit, el push y la solicitud, nombrando cada uno. La aprobación vale solo para lo que nombraste; el merge se pregunta aparte.
- Sin firmas de asistentes de IA en commits ni en solicitudes (`Co-Authored-By` de un modelo, "Generated with…"): si aparecen, se quitan antes de subir.
- Cada cambio, con su prueba. No está terminado hasta que `cargo test` pasa.
- Actualiza en el mismo cambio los documentos que deje incorrectos.
- Antes de escribir código, sigue la skill `ponytail` si el proyecto la tiene: solo lo que se pidió y la solución más simple, sin recortar validación, errores, seguridad ni accesibilidad.
- Antes de empezar, lee `docs/preferences.md`: las preferencias del proyecto, como los modos de ramas y de historial.
- Antes de empezar, consulta `docs/lessons/`; cuándo registrar una lección está en su `README.md`.
- Un problema que no se resuelve en el cambio actual va a un issue; si se decide resolverlo, entra en `docs/roadmap.md` enlazando su issue.
- Para especificar, planificar, probar, depurar y revisar, usa las skills de agent-skills. En Git, documentos y estructura mandan estas reglas y `docs/guidelines/`.
- Si un cambio añade una base de datos, una API, una interfaz, un despliegue, un secreto o el paso a producción, propón ejecutar `/aps:update` (en Codex, `$aps:update`).

### Herramientas del proyecto

- agent-skills 0.6.19: `claude plugin marketplace add addyosmani/agent-skills` y `claude plugin install agent-skills@addy-agent-skills` (en Codex, `codex plugin marketplace add addyosmani/agent-skills` y `codex plugin add agent-skills@agent-skills`).
- Archify v3.3.5: `git clone --depth 1 --branch v3.3.5 https://github.com/tt-a1i/archify.git` y copiar su carpeta `archify/`, con la licencia, a `~/.claude/skills/archify/` y `~/.agents/skills/archify/`. Necesita Node.js.
- Ponytail v5.4.0: viene con el repositorio, en `.claude/skills/ponytail/` y `.agents/skills/ponytail/`.
- GitHub CLI 2.105.0: `winget install --id GitHub.cli --source winget`, `gh auth login` y `gh config set telemetry disabled`.
- aps, este estándar: `claude plugin marketplace add williamslml/agentic-project-standard` y `claude plugin install aps@agentic-project-standard` (en Codex, `codex plugin marketplace add williamslml/agentic-project-standard` y `codex plugin add aps@agentic-project-standard`, y aprobar sus hooks con `/hooks`).
<!-- agentic-project-standard:end -->
