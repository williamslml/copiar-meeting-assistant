//! Traducción inglés <-> español. Los textos del código están en inglés.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Es,
    En,
}

impl Lang {
    /// El de las preferencias. Sin reconocerlo, español.
    pub fn from_key(key: &str) -> Self {
        if key == "en" {
            Self::En
        } else {
            Self::Es
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Es => "es",
        }
    }

    pub fn tr(self, s: &str) -> &str {
        if self == Lang::En {
            return s;
        }
        match s {
            "character" => "carácter",
            "characters" => "caracteres",
            "message" => "mensaje",
            "messages" => "mensajes",
            "Connecting..." => "Conectando...",
            "Live session connected" => "Sesión en vivo conectada",
            "Listening..." => "Escuchando...",
            "Reconnecting..." => "Reconectando...",
            "Reconnected! Listening..." => "¡Reconectado! Escuchando...",
            "Session closed" => "Sesión cerrada",
            "Google Search is not available for your key; continuing without it" => {
                "Tu clave no tiene búsqueda de Google; sigo sin ella"
            }
            "Message sent..." => "Mensaje enviado...",
            // Navegación y títulos
            "History" => "Historial",
            "Settings" => "Configuración",
            "Quit" => "Salir",
            // Inicio
            "Start session" => "Empezar",
            "Gemini API key" => "Clave API de Gemini",
            "Paste your key first." => "Pega primero tu clave.",
            "Screen: sent only when it helps" => "Pantalla: la envía solo cuando ayuda",
            "Screen: always sent when it changes" => "Pantalla: se envía siempre que cambia",
            "Screen: not sent (audio only)" => "Pantalla: no se envía (solo audio)",
            "Conversation" => "Conversación",
            "{n} screen" => "{n} de pantalla",
            "{total} characters: only the first {max} are sent" => {
                "{total} caracteres: solo se enviarán los primeros {max}"
            }
            "{total} of {max} characters will be sent" => "Se enviarán {total} de {max} caracteres",
            // Acciones rápidas
            "Reply" => "Responder",
            "Summarize" => "Resumir",
            "Explain" => "Explicar",
            "Shorten" => "Acortar",
            "Questions" => "Preguntas",
            // Bienvenida
            "Your real-time AI copilot that listens, watches and gives you clarity and instant answers, adapting to any situation." => {
                "Tu copiloto de IA en tiempo real que escucha, observa y te ofrece claridad y respuestas al momento, adaptándose a cualquier situación."
            }
            "Continue" => "Continuar",
            "Go to Connection" => "Ir a Conexión",
            "No sessions yet. Start one from Get Started." => "Aún no hay sesiones. Inicia una desde Comenzar.",
            "Copy conversation" => "Copiar conversación",
            "Save to a file" => "Guardar en un archivo",
            "Save session" => "Guardar sesión",
            "Session saved in {file}. The file is not encrypted." => {
                "Sesión guardada en {file}. El archivo no está cifrado."
            }
            "Could not save. You do not have permission in that folder. Choose another one." => {
                "No se pudo guardar. No tienes permiso en esa carpeta. Elige otra."
            }
            "Could not save. That folder is no longer there. Choose another one." => {
                "No se pudo guardar. Esa carpeta ya no está. Elige otra."
            }
            "Could not save. There is no space left. Free up some or choose another folder." => {
                "No se pudo guardar. No queda espacio. Libera un poco o elige otra carpeta."
            }
            "Could not replace the file. Close the program using it or choose another name." => {
                "No se pudo reemplazar el archivo. Cierra el programa que lo usa o elige otro nombre."
            }
            "Could not save the file. Try again or choose another folder." => {
                "No se pudo guardar el archivo. Vuelve a intentarlo o elige otra carpeta."
            }
            "Profiles" => "Perfiles",
            "Create your own and choose it in Get Started." => "Crea los tuyos y elígelos en Comenzar.",
            "New profile" => "Nuevo perfil",
            "Edit profile" => "Editar perfil",
            "Name" => "Nombre",
            "Instructions" => "Instrucciones",
            "How it should answer: role, tone and goal." => "Cómo debe responder: papel, tono y objetivo.",
            "Save" => "Guardar",
            "My profiles" => "Mis perfiles",
            "Included" => "Incluidos",
            "You have not created any profile yet." => "Aún no creaste ningún perfil.",
            "Write a name and the instructions." => "Escribe un nombre y las instrucciones.",
            "That name already exists." => "Ya existe un perfil con ese nombre.",
            "Profile saved" => "Perfil guardado",
            "Getting the assistant ready... you can continue meanwhile." => "Preparando el asistente... mientras tanto puedes continuar.",
            "The assistant could not finish getting ready. Try again later." => "El asistente no pudo terminar de prepararse. Inténtalo más tarde.",
            "Your key has no option that works with this app." => "Tu clave no tiene ninguna opción que funcione con esta app.",
            "Model" => "Modelo",
            "Opacity" => "Opacidad",
            "Response type" => "Tipo de respuesta",
            "Answer language" => "Idioma de las respuestas",
            "Tone" => "Tono",
            "Level" => "Nivel",
            "Standard" => "Normal",
            "Professional" => "Formal",
            "Straightforward" => "Directo",
            "Friendly" => "Amigable",
            "Human" => "Humano",
            "Plain" => "Sencillo",
            "Technical" => "Técnico",
            "Short" => "Corta",
            "Long" => "Larga",
            "Test audio" => "Probar audio",
            "Test" => "Probar",
            "Stop" => "Detener",
            "Play something and watch the bar." => "Reproduce algo y mira la barra.",
            "Audio is heard." => "Se oye el audio.",
            "Too quiet to be picked up. Turn the volume up." => "Suena muy bajo para captarlo. Sube el volumen.",
            "Could not open the audio output. Check that speakers or headphones are connected and free." => "No se pudo abrir la salida de audio. Revisa que los altavoces o audífonos estén conectados y libres.",
            "Nothing was heard. Check your output device." => "No se oyó nada. Revisa el dispositivo de salida.",
            "Save quota" => "Ahorrar cuota",
            "API keys" => "Claves de API",
            "If one runs out, the session continues with the next." => "Si una se agota, la sesión sigue con la siguiente.",
            "Account" => "Cuenta",
            "Move up" => "Subir",
            "Remove key" => "Quitar clave",
            "Same model as the main key" => "El mismo modelo que la principal",
            "Add key" => "Agregar clave",
            "Show or hide details" => "Mostrar u ocultar detalles",
            "For example, the account email" => "Por ejemplo, el correo de la cuenta",
            "Main key" => "Clave principal",
            "Now using:" => "Ahora se usa:",
            "Uses less per conversation so your free quota lasts longer. Applies to the next session." => "Gasta menos en cada conversación para que la cuota gratuita dure más. Se aplica en la próxima sesión.",
            "Recommended" => "Recomendado",
            "The app picks the best option for you." => "La app elige sola la mejor opción.",
            "No model available. Test the connection again." => "No hay ningún modelo disponible. Prueba la conexión de nuevo.",
            "Answers ready to say in a job interview." => "Respuestas listas para decir en una entrevista de trabajo.",
            "Phrases and objection handling for sales calls." => "Frases y manejo de objeciones en llamadas de ventas.",
            "Clear contributions for work meetings." => "Intervenciones claras en reuniones de trabajo.",
            "Answers for the audience during a talk." => "Respuestas al público durante una exposición.",
            "Strategic replies about price and terms." => "Réplicas estratégicas sobre precios y condiciones.",
            "Direct answer with a short reason." => "Respuesta directa con una justificación breve.",
            "Get started" => "Comenzar",
            "Back" => "Atrás",
            // Personalización de IA
            "Profile" => "Perfil",
            "Custom instructions" => "Instrucciones personalizadas",
            "Sent as context at session start. Keep it short." => "Se envían como contexto al iniciar la sesión. Sé breve.",
            "Resume details, role requirements, constraints..." => "Detalles del currículum, requisitos del puesto, restricciones...",
            "Interview" => "Entrevista",
            "Sales" => "Ventas",
            "Presentation" => "Presentación",
            "Negotiation" => "Negociación",
            "Exam" => "Examen",
            // Sesión en vivo
            "End session" => "Detener",
            "[click through]" => "[clic a través]",
            "Previous response" => "Respuesta anterior",
            "Next response" => "Respuesta siguiente",
            "Type a message..." => "Escribe un mensaje...",
            "Analyze screen" => "Analizar pantalla",
            "Analyzing..." => "Analizando...",
            // Historial
            "Search sessions..." => "Buscar sesiones...",
            "Searching..." => "Buscando...",
            "No matching sessions." => "No hay sesiones que coincidan.",
            "Session details" => "Detalle de la sesión",
            "Session" => "Sesión",
            "Empty session" => "Sesión vacía",
            "Summary" => "Resumen",
            "Decisions" => "Decisiones",
            "Tasks" => "Tareas",
            "Follow-up draft" => "Borrador de seguimiento",
            "Copy draft" => "Copiar borrador",
            "No decisions were made." => "No se tomaron decisiones.",
            "No tasks came up." => "No surgieron tareas.",
            "The session was so long that part of the middle was left out of the summary." => "La sesión fue tan larga que el resumen no incluye una parte de en medio.",
            "Summarizing..." => "Resumiendo...",
            "You can leave this screen: it is saved when it is ready." => "Puedes salir de esta pantalla: se guarda cuando esté listo.",
            "This session has no summary." => "Esta sesión no tiene resumen.",
            "Nothing was heard in this session: there is nothing to summarize." => "En esta sesión no se oyó nada: no hay qué resumir.",
            "What was said and what you asked is sent to Google. It uses one request of your quota." => "Se envía a Google lo que se dijo y lo que pediste. Gasta una petición de tu cuota.",
            "Automatic summaries are off. You can turn them on in Settings." => "Los resúmenes automáticos están desactivados. Puedes activarlos en Configuración.",
            "Could not summarize the session" => "No se pudo resumir la sesión",
            "Create summary" => "Crear resumen",
            "Try again" => "Volver a intentar",
            "Summary when a session ends" => "Resumen al terminar la sesión",
            "Title, decisions, tasks and a follow-up draft, in History. Sends what was said and what you asked to Google and uses one request of your quota." => "Título, decisiones, tareas y un borrador de seguimiento, en Historial. Envía a Google lo que se dijo y lo que pediste, y gasta una petición de tu cuota.",
            "No conversation data." => "No hay datos de conversación.",
            "No screen analysis data." => "No hay análisis de pantalla.",
            "Context" => "Contexto",
            "Delete" => "Borrar",
            // Ajustes
            "Capture" => "Captura",
            "Image quality" => "Calidad de imagen",
            "Language" => "Idioma",
            "App language" => "Idioma de la app",
            "Meeting language" => "Idioma de la reunión",
            "Appearance" => "Apariencia",
            "Theme" => "Tema",
            "App icon" => "Icono de la app",
            "Change the icon and name shown in the taskbar and the notification area." => "Cambia el icono y el nombre que se muestran en la barra de tareas y en la zona de notificaciones.",
            "Show in" => "Mostrar en",
            "Both" => "Ambas",
            "Taskbar" => "Tareas",
            "Tray" => "Bandeja",
            "Taskbar: the app button. Tray: the notification area icon." => "Barra de tareas: el botón de la app. Bandeja: el icono de la zona de notificaciones.",
            "File Explorer" => "Explorador de archivos",
            "Windows Settings" => "Configuración",
            "Notepad" => "Bloc de notas",
            "Control Panel" => "Panel de control",
            "Task Manager" => "Administrador de tareas",
            "Windows Security" => "Seguridad de Windows",
            "Hide the window in screenshots" => "Ocultar la ventana en capturas de pantalla",
            "Turn off to be able to take screenshots of the app." => "Desactívalo para poder tomar capturas de la app.",
            "Use Google Search in answers" => "Usar Google Search en las respuestas",
            "Shortcuts" => "Atajos",
            "Reset to defaults" => "Restablecer valores",
            "Click a shortcut to change it. Esc cancels." => "Haz clic en un atajo para cambiarlo. Esc cancela.",
            "Press keys..." => "Presiona las teclas...",
            "Add Ctrl or Alt to the key" => "Añade Ctrl o Alt a la tecla",
            "That key cannot be used" => "Esa tecla no se puede usar",
            "The app could not start. Update your graphics driver and try again." => {
                "La app no pudo arrancar. Actualiza el controlador de vídeo y vuelve a intentarlo."
            }
            "That shortcut is already in use" => "Ese atajo ya está en uso",
            "Some shortcuts are used by another app" => "Otra app ya usa algunos atajos",
            "Could not open the audio output; retrying" => "No pude abrir la salida de audio; reintentando",
            "Gemini quota exhausted. Try again later or choose another model." => "Se agotó la cuota de Gemini. Prueba más tarde o elige otro modelo.",
            "The connection was lost. Start the session again." => "Se perdió la conexión. Vuelve a empezar la sesión.",
            "Some files are in use and could not be deleted" => "Algunos archivos están en uso y no se pudieron borrar",
            "No connection to check your key" => "Sin conexión para comprobar tu clave",
            "Version {v} available" => "Versión {v} disponible",
            "Download" => "Descargar",
            "Dismiss" => "Descartar",
            "Announce new versions" => "Avisar de versiones nuevas",
            "On opening, asks GitHub for the latest version. None of your data is sent." => "Al abrirse, pregunta a GitHub cuál es la última versión. No envía ningún dato tuyo.",
            "Privacy and data" => "Privacidad y datos",
            "Restore all settings" => "Restablecer toda la configuración",
            "Settings restored" => "Configuración restablecida",
            "Delete all data" => "Borrar todos los datos",
            "This cannot be undone." => "No se puede deshacer.",
            "Confirm" => "Confirmar",
            "Cancel" => "Cancelar",
            "You" => "Tú",
            "Microphone" => "Micrófono",
            "Listen to my microphone too" => "Escuchar también mi micrófono",
            "So the AI also knows what you said. It is only open during a session, and you can turn it off at any time." => "Para que la IA sepa también qué dijiste tú. Solo se abre durante una sesión y puedes apagarlo en cualquier momento.",
            "During a session your microphone will be open, and what you say will be sent to Google to turn it into text. Your words, not the audio, are kept in the history." => "Durante una sesión, tu micrófono estará abierto y lo que digas se enviará a Google para pasarlo a texto. En el historial quedan tus palabras, no el audio.",
            "Anyone near you can be heard. Follow the rules of your meeting and the law on recording conversations." => "También se puede oír a quien esté cerca de ti. Respeta las normas de tu reunión y la ley sobre escuchar conversaciones.",
            "Use headphones: with speakers, the app discards the other person's voice, but it can miss what you say at the same time." => "Usa audífonos: con altavoces, la app descarta la voz de la otra persona, pero puede perder lo que digas a la vez.",
            "Activate microphone" => "Activar micrófono",
            "Turn the microphone on or off" => "Encender o apagar el micrófono",
            "Microphone on" => "Micrófono encendido",
            "Microphone off" => "Micrófono apagado",
            "Mic off" => "Micro apagado",
            "Opening mic..." => "Abriendo micro...",
            "Mic open" => "Micro abierto",
            "Mic paused" => "Micro en pausa",
            "No mic" => "Sin micro",
            "Mic blocked" => "Micro bloqueado",
            "The microphone is off. Click to turn it on." => "El micrófono está apagado. Haz clic para encenderlo.",
            "Opening the microphone. Click to turn it off." => "Abriendo el micrófono. Haz clic para apagarlo.",
            "Your microphone is open and what you say is sent to Google. Click to turn it off." => "Tu micrófono está abierto y lo que dices se envía a Google. Haz clic para apagarlo.",
            "While paused, nothing you say is sent. Click to turn it off." => "En pausa no se envía nada de lo que dices. Haz clic para apagarlo.",
            "No microphone available. The session goes on; connect one and it will be used." => "No hay ningún micrófono disponible. La sesión sigue; conecta uno y se usará.",
            "Windows is blocking the microphone. Allow it in Windows Settings > Privacy > Microphone, for desktop apps too." => "Windows bloquea el micrófono. Permítelo en Configuración de Windows > Privacidad > Micrófono, también para las aplicaciones de escritorio.",
            "Your key has no model that transcribes the microphone; the session goes on without it." => "Tu clave no tiene un modelo que transcriba el micrófono; la sesión sigue sin él.",
            "The session has ended. Start it again to use the microphone." => "La sesión terminó. Empiézala de nuevo para usar el micrófono.",
            "The microphone is not activated. Turn it on in Settings." => "El micrófono no está activado. Actívalo en Configuración.",
            "Dark" => "Oscuro",
            "Light" => "Claro",
            // Atajos
            "Move window up" => "Mover ventana arriba",
            "Move window down" => "Mover ventana abajo",
            "Move window left" => "Mover ventana a la izquierda",
            "Move window right" => "Mover ventana a la derecha",
            "Show or hide" => "Mostrar u ocultar",
            "Toggle click-through" => "Alternar clic a través",
            "Ask for the next step" => "Pedir siguiente paso",
            "Scroll response up" => "Desplazar respuesta arriba",
            "Scroll response down" => "Desplazar respuesta abajo",
            "Emergency erase" => "Borrado de emergencia",
            "Answers" => "Respuestas",
            "Meeting" => "Reunión",
            "Answer" => "Respuesta",
            "Hide" => "Ocultar",
            "Send" => "Enviar",
            "Attachments and notes" => "Archivos adjuntos",
            "Drop files here or click to add" => "Arrastra archivos aquí o haz clic para agregar",
            "Remove" => "Quitar",
            "Test connection" => "Probar conexión",
            "Testing..." => "Probando...",
            "Connection" => "Conexión",
            "Connected" => "Conectado",
            "Disconnected" => "Desconectado",
            "Paste" => "Pegar",
            "Paste your key here" => "Pega tu clave aquí",
            "Show key" => "Mostrar clave",
            "Hide key" => "Ocultar clave",
            "Edit" => "Editar",
            "Verifying connection..." => "Verificando conexión...",
            "Next" => "Siguiente",
            "Connect your Gemini key" => "Conecta tu clave de Gemini",
            "Paste it in the Connection menu and test it to continue." => "Pégala en el menú Conexión y pruébala para continuar.",
            "Could not connect" => "No se pudo conectar",
            "Check your key in the Connection menu." => "Revisa tu clave en el menú Conexión.",
            "How to connect" => "Cómo conectar",
            "Get a free key from Google AI Studio." => "Obtén una clave gratuita en Google AI Studio.",
            "Paste it and press Test connection." => "Pégala aquí y presiona Probar conexión.",
            "Open Google AI Studio" => "Abrir Google AI Studio",
            "Your key stays on this computer and is only sent to Google." => "Tu clave se queda en este equipo y solo se envía a Google.",
            "Heard" => "Escuchado",
            "Copy" => "Copiar",
            "Pause listening" => "Pausar escucha",
            "Resume listening" => "Reanudar escucha",
            "Paused" => "En pausa",
            "Not connected" => "Desconectado",
            "Copied" => "Copiado",
            "No system audio detected. Play something or check your output device." => "No se detecta audio del sistema. Reproduce algo o revisa el dispositivo de salida.",
            "Low" => "Baja",
            "Medium" => "Media",
            "High" => "Alta",
            "Quality of the screenshots sent for analysis." => "Calidad de las capturas que se envían para analizar.",
            "Text size" => "Tamaño del texto",
            "Screen" => "Pantalla",
            "Capture screen" => "Capturar",
            "Simulate" => "Simular",
            "Preview the session window with sample data" => "Muestra la ventana de sesión con datos de ejemplo",
            "Auto" => "Auto",
            "Answers automatically when the other person stops talking" => "Responde solo cuando la otra persona termina de hablar",
            "Automatic answers" => "Respuestas automáticas",
            "Answers on its own when the other person stops talking." => "Responde por sí sola cuando la otra persona termina de hablar.",
            "Reply delay" => "Espera antes de responder",
            "Silence to wait before answering. Applies to the next session." => "Silencio que espera antes de responder. Se aplica en la próxima sesión.",
            "Fast" => "Rápida",
            "Balanced" => "Equilibrada",
            "Patient" => "Paciente",
            "Automatic answers on" => "Respuestas automáticas activadas",
            "Automatic answers off" => "Respuestas automáticas desactivadas",
            "Always" => "Siempre",
            "Never" => "Nunca",
            "Screen context" => "Contexto de pantalla",
            "When the assistant looks at your screen. Auto sends it only when it helps." => "Cuándo usa el asistente tu pantalla. Auto la envía solo cuando ayuda.",
            "(The answer was cut off: the connection was interrupted. Ask again.)" => "(La respuesta quedó a medias: se cortó la conexión. Vuelve a preguntar.)",
            "This key has no model compatible with Gemini Live. Check it or use another one." => "Esta clave no tiene ningún modelo compatible con Gemini Live. Revísala o usa otra.",
            "Quota exhausted. Try again later or choose another model." => "Se agotó la cuota. Inténtalo más tarde o elige otro modelo.",
            "The key was rejected. Check it in Connection." => "La clave fue rechazada. Revísala en Conexión.",
            "That model is no longer available. Test the connection and choose another one." => "Ese modelo ya no está disponible. Prueba la conexión y elige otro.",
            "The answer came back empty. Ask again." => "La respuesta llegó vacía. Vuelve a preguntar.",
            "Google is busy right now. Try again in a moment." => "Google está saturado. Inténtalo en un momento.",
            "Could not reach Google. Check your connection and try again." => "No se pudo contactar con Google. Revisa tu conexión e inténtalo de nuevo.",
            "Something went wrong. Try again." => "Algo salió mal. Inténtalo de nuevo.",
            "Could not capture the screen. Unlock it and try again." => "No se pudo capturar la pantalla. Desbloquéala y vuelve a intentarlo.",
            "Could not save. Free up space or close the program using the file, then reopen the app." => "No se pudo guardar. Libera espacio o cierra el programa que usa el archivo y vuelve a abrir la app.",
            "Could not delete. Close the program using the file." => "No se pudo borrar. Cierra el programa que usa el archivo.",
            "Reading the files..." => "Leyendo los archivos...",
            "Loading..." => "Cargando...",
            "The file is too large (30 MB maximum)." => "El archivo es demasiado grande (máximo 30 MB).",
            "No text was found in the file." => "No se encontró texto en el archivo.",
            "Unsupported file: save it as UTF-8 text, PDF or DOCX." => "Formato no soportado: guárdalo como texto UTF-8, PDF o DOCX.",
            "The PDF could not be read." => "No se pudo leer el PDF.",
            "The PDF has a password: save a copy without it." => "El PDF tiene contraseña: guarda una copia sin ella.",
            "The DOCX file is not valid. Open it and save it again as DOCX." => {
                "El DOCX no es válido. Ábrelo y vuelve a guardarlo como DOCX."
            }
            "AltGr sends Ctrl+Alt, so this shortcut would stop you from typing symbols like @. Use another one." => {
                "AltGr envía Ctrl+Alt: con este atajo no podrías escribir signos como @. Usa otro."
            }
            "That is a folder: add its files one by one." => "Es una carpeta: agrega sus archivos uno por uno.",
            "No permission to read the file." => "No hay permiso para leer el archivo.",
            "The file no longer exists." => "El archivo ya no existe.",
            "The file could not be read. Close the program using it and try again." => "No se pudo leer el archivo. Cierra el programa que lo usa y vuelve a intentarlo.",
            // Modo práctica
            "Practice first" => "Practicar",
            "The AI plays the other person, with voice, before the real meeting" => "La IA hace de la otra persona, con voz, antes de la reunión real",
            "Practice" => "Práctica",
            "AI" => "IA",
            "Practice with AI" => "Práctica con IA",
            "Choose who to practice with" => "Elige con quién practicar",
            "Your name (optional)" => "Tu nombre (opcional)",
            "Only for the initials in your picture. It is not sent to anyone." => "Solo para las iniciales de tu recuadro. No se envía a nadie.",
            "Woman · simulated by AI" => "Mujer · simulada por IA",
            "Man · simulated by AI" => "Hombre · simulado por IA",
            "Before you start" => "Antes de empezar",
            "Your microphone opens, and your voice, your instructions and your attachments are sent to Google. Better with headphones." => "Se abre tu micrófono, y tu voz, tus instrucciones y tus adjuntos se envían a Google. Mejor con audífonos.",
            "Your microphone opens during the call. What you say is sent to Google, which answers with the voice of the simulated person. The app does not keep the audio." => "Tu micrófono se abre durante la llamada. Lo que dices se envía a Google, que contesta con la voz de la persona simulada. La app no guarda el audio.",
            "Your profile, your instructions and your attachments are sent too, so that the questions fit. With the free plan, Google can use what you send to improve its products." => "También se envían tu perfil, tus instrucciones y tus adjuntos, para que las preguntas vengan al caso. Con el plan gratuito, Google puede usar lo que envías para mejorar sus productos.",
            "What you both say is kept as encrypted text in History, marked as a practice." => "Lo que dicen los dos queda en Historial como texto cifrado, marcado como práctica.",
            "When you hang up, the text is sent to Google once more to write your review. It uses one request of your quota." => "Al colgar, el texto se envía otra vez a Google para escribir tu repaso. Gasta una petición de tu cuota.",
            "Use headphones: with speakers, the app removes the voice of the AI, but it can miss what you say at the same time." => "Usa audífonos: con altavoces, la app quita la voz de la IA, pero puede perder lo que digas a la vez.",
            "Start practice" => "Empezar práctica",
            "Accept and start" => "Aceptar y empezar",
            "Plays the person who interviews you." => "Hace de quien te entrevista.",
            "Plays a customer you want to sell to." => "Hace de un cliente al que quieres vender.",
            "Plays a colleague in a work meeting." => "Hace de colega en una reunión de trabajo.",
            "Plays the audience that asks you questions." => "Hace del público que te pregunta.",
            "Plays the other side of the negotiation." => "Hace de la otra parte de la negociación.",
            "Plays the person who examines you." => "Hace de quien te examina.",
            "Plays the other person of your own profile." => "Hace de la otra persona de tu perfil.",
            "None of your models can hold a conversation. Test the connection again." => "Ninguno de tus modelos puede conversar. Vuelve a probar la conexión.",
            "Practice saved in History" => "Práctica guardada en Historial",
            "Calling {name}..." => "Llamando a {name}...",
            "The call dropped. The practice goes on as soon as it is back." => "Se cortó la llamada. La práctica sigue en cuanto vuelva.",
            "What was said is kept in History when you hang up." => "Lo que se dijo queda en Historial al colgar.",
            "The practice stopped" => "La práctica se detuvo",
            "Your picture, without camera." => "Tu recuadro, sin cámara.",
            "Mute" => "Silenciar",
            "Unmute" => "Activar micro",
            "Muted" => "Silenciado",
            "Captions" => "Subtítulos",
            "Hide the captions" => "Ocultar los subtítulos",
            "Show the captions" => "Mostrar los subtítulos",
            "Hang up" => "Colgar",
            "End the practice and save it in History" => "Terminar la práctica y guardarla en Historial",
            "What went well" => "Qué fue bien",
            "Nothing stood out this time." => "Esta vez no destacó nada.",
            "What to improve" => "Qué mejorar",
            "Nothing to point out this time." => "Esta vez no hay nada que señalar.",
            "You did not say anything in this practice: there is nothing to review." => "No dijiste nada en esta práctica: no hay nada que repasar.",
            // Persona del modo práctica
            "A woman simulated by AI: not a real person." => "Una mujer simulada por IA: no es una persona real.",
            "A man simulated by AI: not a real person." => "Un hombre simulado por IA: no es una persona real.",
            "Speaking" => "Hablando",
            "Listening" => "Escuchando",
            "Reduce motion" => "Reducir el movimiento",
            _ => s,
        }
    }
}

/// "1 mensaje", "3 mensajes": una cantidad con su palabra, en singular o en plural.
pub fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Extrae los textos literales de las llamadas `.tr("...")` de un archivo fuente.
    fn literals(src: &str) -> Vec<String> {
        let mut out = Vec::new();
        for call in src.split(".tr(").skip(1) {
            // rustfmt puede dejar el texto en la línea siguiente.
            let Some(s) = call.trim_start().strip_prefix('"') else {
                continue;
            };
            let b = s.as_bytes();
            let mut end = 0;
            while end < b.len() && !(b[end] == b'"' && (end == 0 || b[end - 1] != b'\\')) {
                end += 1;
            }
            out.push(s[..end].replace("\\\"", "\""));
        }
        out
    }

    #[test]
    fn a_single_item_is_not_called_in_plural() {
        let characters = |lang: Lang, n| count(n, lang.tr("character"), lang.tr("characters"));
        assert_eq!(characters(Lang::Es, 1), "1 carácter");
        assert_eq!(characters(Lang::En, 1), "1 character");
        assert_eq!(characters(Lang::Es, 0), "0 caracteres");
        assert_eq!(characters(Lang::En, 2), "2 characters");
    }

    #[test]
    fn no_text_of_the_app_is_a_question() {
        // La parte de la tabla, sin las pruebas.
        let table = include_str!("i18n.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        assert!(!table.contains('¿') && !table.contains("?\" =>"));
    }

    #[test]
    fn every_ui_string_has_a_spanish_translation() {
        let sources = sources(std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src"
        )));
        let mut missing = Vec::new();
        let total: usize = sources.iter().map(|s| literals(s).len()).sum();
        assert!(
            total > 80,
            "el lector de textos no encontró suficientes llamadas ({total})"
        );
        for src in &sources {
            for key in literals(src) {
                let es = Lang::Es.tr(&key);
                // "Auto" se escribe igual en los dos idiomas.
                if key != "Auto" && es == key {
                    missing.push(key);
                }
            }
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "textos sin traducir: {missing:?}");
    }

    #[test]
    fn profiles_themes_and_lists_are_translated() {
        let mut names: Vec<&str> = crate::prompts::PROFILES.iter().map(|p| p.label).collect();
        names.extend(crate::prompts::PROFILES.iter().map(|p| p.about));
        names.extend(crate::prompts::QUICK_ACTIONS.iter().map(|a| a.label));
        names.extend(crate::theme::THEMES.iter().map(|(_, n)| *n));
        names.extend(crate::shortcuts::ALL.iter().map(|s| s.label));
        let summary = crate::history::Summary::default();
        for practice in [false, true] {
            for (title, none, _) in crate::history_text::lists(&summary, practice) {
                names.extend([title, none]);
            }
        }
        names.extend([
            crate::history_text::PARTIAL,
            crate::history_text::FOLLOW_UP,
            "Get started",
            "Connection",
            "History",
            "Settings",
            "Shortcuts",
        ]);
        let missing: Vec<&&str> = names.iter().filter(|n| Lang::Es.tr(n) == **n).collect();
        assert!(missing.is_empty(), "sin traducir: {missing:?}");
    }

    #[test]
    fn service_errors_are_translated() {
        use crate::{gemini::CUT_NOTE, models::NO_COMPATIBLE_MODEL, service_errors::error_advice};
        let mut keys = vec![CUT_NOTE, NO_COMPATIBLE_MODEL];
        keys.extend(
            [
                "429",
                "403 Forbidden",
                "404 Not Found",
                "la respuesta llegó vacía",
                "503 Service Unavailable",
                "connection refused",
                "xyz",
            ]
            .map(error_advice),
        );
        for key in keys {
            assert_ne!(Lang::Es.tr(key), key, "sin traducir");
        }
    }

    /// El código de toda la app: un archivo nuevo también se revisa.
    fn sources(dir: &std::path::Path) -> Vec<String> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                found.extend(sources(&path));
            } else if path.file_name().is_some_and(|name| name != "i18n.rs") {
                found.push(std::fs::read_to_string(&path).unwrap());
            }
        }
        found
    }
}
