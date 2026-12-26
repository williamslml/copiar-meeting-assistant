# Seguridad

Las reglas de seguridad de este proyecto.

## Secretos

- Nunca en el código ni en el repositorio. La clave de Gemini la escribe cada persona en la aplicación.
- Un secreto que llegó a un commit se da por expuesto y se cambia.

## Entradas

- Adjuntos: 30 MB por archivo como máximo, y se envían los primeros 60 000 caracteres (`src/attachments/`).
- Perfiles: se validan con `profiles::validate`.

## Acceso

- No hay cuentas. El acceso a Gemini usa la clave propia de cada persona.

## Dependencias

Cómo se eligen y se actualizan, con las de seguridad primero: [dependencies.md](dependencies.md).

## Datos

- Las claves, el contexto, los perfiles, los adjuntos y el historial se guardan cifrados con DPAPI en `%APPDATA%\copiar-config`.
- Una sesión exportada desde el historial es un archivo `.md` **sin cifrar**, en la carpeta que elige la persona y fuera de la de la app. "Borrar todos los datos" y el borrado de emergencia no lo borran.
- El audio y las capturas se envían a Google solo durante una sesión activa.
- Al abrirse, la app pregunta a GitHub cuál es la última versión publicada (`src/updates.rs`). No envía ningún dato de la persona ni la versión instalada; GitHub ve la dirección IP, como en cualquier conexión. Se desactiva en *Configuración → Privacidad y datos*, y no ocurre antes de pasar la bienvenida.
- De esa respuesta solo se usa el número de versión: ni se descarga nada ni se abre una dirección que venga en ella. Se lee como mucho 1 MB y durante 5 segundos; pasado cualquiera de los dos, se abandona.
- Se protege de otro usuario y de la copia a otro equipo, no de un programa que se ejecute con el mismo usuario.
