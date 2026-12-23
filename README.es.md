<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-wordmark-dark.svg">
    <img src="assets/brand/logo-wordmark-light.svg" alt="DeskUse" height="56">
  </picture>
</h1>

<p align="center">
  <b>Controla tu PC con Windows desde Gemini, Claude, ChatGPT o cualquier cliente MCP, y ve en tu pantalla lo que hace.</b><br>
  El Computer Use oficial de Gemini solo está disponible en Mac. DeskUse lleva el control de Windows a la app de Gemini (web y móvil), claude.ai, ChatGPT, Claude Code, Cursor y Codex. Un solo ejecutable nativo en Rust (<code>.exe</code>), sin Python ni Node.js.
</p>

<p align="center">
  <b>Estado:</b> flujos principales de stdio y HTTP/OAuth verificados de extremo a extremo en Windows 11 (2026-12-07); los fragmentos por cliente siguen la documentación oficial. Los binarios aún no tienen firma de código.<br>
  Un proyecto independiente de código abierto, no afiliado a Google.
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-blue"></a>
  <img alt="Platform: Windows" src="https://img.shields.io/badge/platform-Windows-0078D4">
  <img alt="Built with Rust" src="https://img.shields.io/badge/built%20with-Rust-orange">
  <img alt="Zero Python / Node" src="https://img.shields.io/badge/runtime-Zero%20Python%20%2F%20Node-10b981">
</p>

<p align="center">
  <a href="README.md">English</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <b>Español</b> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.de.md">Deutsch</a>
</p>

<p align="center">
  <sub>La interfaz de la aplicación y el sitio de documentación solo están disponibles en inglés, chino simplificado y japonés; en un Windows en español, la interfaz aparece en inglés. Este README es una traducción: si difiere del <a href="README.md">README en inglés</a>, prevalece la versión en inglés.</sub>
</p>

<p align="center">
  <img src="assets/readme/demo.webp" width="830" alt="Animación. Un puntero con una luz ámbar vuela a un campo de búsqueda y escribe, exporta las dos facturas encontradas, suelta el control cuando la persona mueve el mouse, sigue después de Resume y señala una de las facturas.">
  <br><sub><b>Lo que ves mientras la IA trabaja.</b> Encuentra el campo, escribe, exporta el resultado, suelta el control en cuanto tocas el mouse y sigue cuando pulsas <b>Resume</b> o diez segundos después de tu última acción. Dibujado con el código de la superposición de DeskUse; la aplicación es de muestra.</sub>
</p>

<p align="center">
  <a href="#inicio-rápido">Inicio rápido</a> ·
  <a href="#conecta-tu-cliente-de-ia">Clientes</a> ·
  <a href="#seguridad">Seguridad</a> ·
  <a href="#cómo-funciona">Cómo funciona</a> ·
  <a href="#comparación-con-otros-proyectos">Comparativa</a> ·
  <a href="#preguntas-frecuentes">Preguntas frecuentes</a> ·
  <a href="https://huuufu.github.io/deskuse/">Documentación</a>
</p>

## ¿Qué es?

DeskUse es un **servidor MCP de *computer use* para Windows** de código abierto: para apps de IA alojadas (**app de Gemini**, **claude.ai**, **ChatGPT**) por HTTPS y para agentes de programación locales (**Claude Code**, **Cursor**, **Codex**, **VS Code**) por stdio.

- **Nombra el control en lugar de buscarlo en una captura.** La IA dice `click` con `find: "Save"`. Si varios controles encajan igual de bien, recibe una lista y no adivina.
- **La imagen llega cuando la pantalla está quieta.** Una acción devuelve una captura cuando la pantalla deja de cambiar, e indica qué se ha tocado y qué ha cambiado.
- **Ves lo que hace la IA.** Tiene su propio puntero, con una luz suave y las palabras «Controlling the pointer». Un marco señala su objetivo y un indicador de estado dice qué está pasando.
- **Tomas el control al tocar el mouse.** Tu entrada pausa a la IA mientras hace clic o escribe en la ventana en primer plano, y el indicador muestra entonces «Resume» (reanudar) y «Stop» (parar).
- **Cubre el hueco de Windows (diciembre de 2026):** el computer use integrado en las apps de escritorio de Claude y ChatGPT se adueña del cursor en primer plano; la CLI de Claude Code no tiene computer use con interfaz gráfica; Windows-MCP requiere Python 3.14+ y `uv`.
- **Un solo `.exe` nativo en Rust:** sin Python ni Node.js. El `deskuse-tsfunnel.exe` incluido añade una dirección HTTPS `*.ts.net` con OAuth 2.1 y un código de emparejamiento de 6 dígitos.
- **Interfaz en varios idiomas:** inglés, chino simplificado y japonés; la extensión de Chrome, en ocho idiomas. Lo que lee el modelo está solo en inglés.

## Inicio rápido

> [!IMPORTANT]
> Los avisos de aprobación están **desactivados de forma predeterminada**: la IA actúa en tu PC real sin preguntar, con los permisos de tu cuenta de Windows. Lee primero [Seguridad](#seguridad) y usa un equipo o una máquina virtual en los que no te importe experimentar.

Para un cliente de IA en el mismo equipo, como Claude Code, Cursor o Codex: sin túnel y sin cuenta. Se ha desarrollado en Windows 11; Windows 10 está sin probar.

**1. Descarga y descomprime.** Descarga el zip para Windows de la [página de versiones (Releases)][releases], [verifica su suma de comprobación][docs-verify] y descomprímelo en una carpeta como `C:\Tools\deskuse`, o [compila desde el código fuente](#compilar-desde-el-código-fuente).

<a href="https://huuufu.github.io/deskuse/help/smartscreen/"><img alt="Binaries: not code-signed yet" src="https://img.shields.io/badge/binaries-not%20code--signed%20yet-yellow"></a> Por eso SmartScreen de Windows muestra una advertencia la primera vez que lo ejecutas: [qué vas a ver][docs-smartscreen].

**2. Agrégalo a tu cliente.** En PowerShell, `connect` muestra los clientes de IA que encuentra en este PC; si añades un nombre, agrega DeskUse a ese cliente. Después, reinicia el cliente.

```powershell
cd C:\Tools\deskuse
.\deskuse.exe connect
.\deskuse.exe connect claude-code
```

Agrega una sola entrada a la configuración del propio cliente y deja el resto como está: [cómo funciona][docs-connect]. Si no conoce tu cliente, [agrega la entrada a mano](#conecta-tu-cliente-de-ia).

**3. Empieza con una tarea segura.** `List my open windows and describe the screen. Do not click anything.` Después, algo pequeño: `Open Notepad and type "Hello from my AI client".`

Si algo no funciona, `.\deskuse.exe doctor` muestra un informe sobre tu PC y no cambia nada. Más información: [solución de problemas][docs-troubleshooting].

**Ctrl+Alt+F12** lo detiene todo; «Resume» en el indicador de estado deja que la IA continúe. Iniciado así (stdio), el servidor no abre ningún puerto de red y no tiene Consola ni icono en la bandeja. [Limitaciones del modo stdio][docs-stdio-limits] · [guía completa][docs-quickstart]

**O bien desde una app alojada** (la app de Gemini, claude.ai, ChatGPT para escritorio): el servidor se ejecuta de forma independiente, el programa auxiliar incluido da a tu PC una dirección pública `*.ts.net` (requiere una cuenta de Tailscale) y un código de emparejamiento de 6 dígitos, que solo aparece en tu PC, aprueba cada cliente nuevo. Lee antes [acceso remoto][docs-remote] y, para la app de Gemini, [quién puede usarlo hoy][docs-gemini-who].

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/consent-dark.png">
    <img src="assets/readme/consent-light.png" width="830" alt="Captura de pantalla de la página de consentimiento, con el título «Let this client control this PC?». A la izquierda: quién lo solicita, qué permites y una advertencia de que los avisos de aprobación están desactivados salvo que este equipo funcione en modo de aprobaciones estrictas. A la derecha: el campo del código de emparejamiento y los botones «Allow connection» y «Deny».">
  </picture>
  <br><sub>La página de consentimiento que un cliente remoto abre en tu navegador. Página real, datos ficticios: el nombre del cliente y su dirección son valores de ejemplo.</sub>
</p>

## Conecta tu cliente de IA

El servidor en sí (stdio, HTTP con OAuth y emparejamiento, `observe`, `type`, `click`, `--strict-approvals`, parada de emergencia) se ha **verificado de extremo a extremo en Windows 11 Build 26200 (2026-12-07)**. Las entradas para cada cliente, las escriba `connect` o las agregues a mano, **se basan en la documentación del proveedor** (consultada el 2026-12-07) y esperan informes de ejecución. [Cuéntanos la tuya][docs-report].

| Cliente y su guía | Local (stdio) | Remoto (HTTPS + OAuth) |
|---|---|---|
| [Claude Code][docs-claude-code] | Sí | Sí |
| [Claude Desktop y claude.ai][docs-claude-desktop] | Sí (Claude Desktop) | Sí (conector personalizado) |
| [Cursor][docs-cursor] | Sí | Sí |
| [VS Code con GitHub Copilot][docs-vscode] | Sí | Sí (inicio de sesión sin verificar) |
| [Codex CLI y ChatGPT para escritorio][docs-codex] | Sí | Sí |
| [Gemini CLI][docs-gemini-cli] | Sí | Sí |
| [Antigravity][docs-antigravity] | Sí | Sí |
| [Cline][docs-cline] | Sí | Sí (inicio de sesión sin verificar) |
| [App de Gemini][docs-gemini-app] | No | Sí, solo para [cuentas que cumplen los requisitos][docs-gemini-who] |
| [Devin Desktop (antes Windsurf)][docs-devin] | Aún sin fragmento de configuración | Aún sin fragmento de configuración |
| [Cualquier otro cliente MCP][docs-other] | Comando genérico | Endpoint genérico |

`deskuse.exe connect` configura la conexión local de los clientes de esta tabla que van de Claude Code a Cline. Si DeskUse se ejecuta de forma independiente, su Consola hace lo mismo con un botón, en **Connect**. Si mueves el programa a otra carpeta, vuelve a conectarlo.

Para cualquier otro cliente local, o a mano: la mayoría acepta este bloque en su archivo de configuración MCP; [excepciones y reglas para las rutas de Windows][docs-clients].

```json
{
  "mcpServers": {
    "deskuse": {
      "command": "C:\\Tools\\deskuse\\deskuse.exe",
      "args": ["serve", "--stdio"]
    }
  }
}
```

## Qué puede hacer

| Área | Qué puede pedir la IA | Conviene saber |
|---|---|---|
| **Ver** | Una captura de pantalla con los elementos numerados (`observe`), un control por lo que dice (`find`), el texto de una ventana (`read`), una parte pequeña ampliada (`zoom`), la lista de ventanas | Una captura numera hasta 120 elementos de la ventana en primer plano o de la ventana de destino; `find` busca más allá. El OCR de Windows ayuda cuando una aplicación expone pocos controles, sin conexión, en los idiomas que tengas instalados. Requiere el escritorio desbloqueado. |
| **Actuar** | Hacer clic, escribir, desplazarse, arrastrar o dejar el puntero sobre un control indicado por lo que dice, por número o por posición; elegir una opción de un menú en una sola llamada (`menu: "File > Export as PDF"`); con `type`, elegir una opción de una lista desplegable, rellenar una fecha o ajustar un control deslizante; atajos de teclado, ventanas, portapapeles (texto y archivos), abrir aplicaciones | `role`, `near` («Delete» cerca de «Invoice 42») y `nth` distinguen controles parecidos. Se intenta primero UI Automation, así que muchas acciones no mueven tu puntero. Las opciones de menú también se pueden elegir en segundo plano, incluso en programas clásicos. |
| **Trabajar en segundo plano** | Usar una ventana que está detrás de la tuya (`background: true`) mientras trabajas en otra y conservas el mouse, el teclado y el foco | Nombra la ventana y di «en segundo plano» en tu mensaje, o haz que sea lo predeterminado en los ajustes. Ahí tu entrada no pausa a la IA; el atajo de parada sigue funcionando. Arrastrar y hacer clic derecho requieren la ventana en primer plano, y un navegador que otras ventanas tapan por completo deja de dibujar. [Guía][docs-background]. |
| **Esperar y repetir** | Esperar un control, una ventana, una descarga terminada o una pantalla quieta; ejecutar hasta 50 pasos en un `batch`; guardarlos como receta | Lo que no ocurre a tiempo termina con `TIMEOUT`. Una receta no admite números de elemento, coordenadas de captura ni pasos en una página de Chrome, ni texto que parezca un secreto. En la vista **Recipes** de la Consola puedes leer, ejecutar y eliminar recetas por tu cuenta, sin una IA. |
| **Mostrarte y pedirte** | Señalar algo (`point`), mostrar una línea en el indicador de estado (`notify`), cederte el control para una contraseña o un CAPTCHA (`request_human`) | `point` no hace clic en nada. Después de `request_human`, la IA solo sigue cuando le devuelves el control. |
| **Shell** | Sesiones de PowerShell, `pwsh` y `cmd` | Con los permisos de tu cuenta de Windows. |
| **Archivos** | Listar, leer, escribir, editar, buscar | Las herramientas de archivos rechazan las escrituras en `C:\Windows`, `C:\Program Files` y otras cuatro carpetas del sistema; esa regla no cubre los comandos de shell. |
| **Documentos** | Leer Excel, Word, el texto de PDF y CSV; escribir `.xlsx` y `.docx` | No hace falta Office. Al escribir, sustituye sin preguntar un archivo existente con el mismo nombre; no edita documentos existentes ni lee PDF escaneados. |
| **Navegador** | Listar pestañas, abrir una dirección, leer el texto de la página en Chrome | Solo en un Chrome que inicies con un puerto de depuración, que Chrome 136 y posteriores solo abren para un perfil aparte: no es tu Chrome de todos los días (para eso, mira la fila siguiente). Sin probar. [Guía][docs-chrome]. |
| **Tu Chrome** | Abrir, leer, hacer clic, escribir, rellenar formularios y hacer capturas de pantalla en tu Chrome de todos los días, con la sesión iniciada, en segundo plano | Requiere la extensión de DeskUse (2.1.0 o posterior): está desactivada hasta que ejecutes `deskuse.exe chrome-install` y cargues la extensión en Chrome (Modo de desarrollador, «Cargar descomprimida»). Solo funciona en las pestañas del grupo de pestañas «DeskUse»; se rechazan los sitios de banca, de pagos y de casas de cambio de criptomonedas y los campos de contraseña; ejecutar JavaScript sigue desactivado salvo que lo actives. Probado en un solo PC con Chrome 158. [Guía][docs-chrome-ext]. |

De forma predeterminada, el cliente ve una sola herramienta, `deskuse`, así que permitirla una vez permite todas las acciones, incluidos los comandos de shell. Con `--full-tools`, el servidor ofrece 41 herramientas: `deskuse` y otras 40 más específicas ([referencia][docs-tools]). Un `batch` de pasos termina, de forma predeterminada, con una captura de lo que ha producido el último paso; si solo hay archivos y comandos, no devuelve captura.

## Seguridad

Estos son los valores predeterminados ([tabla completa][docs-defaults]).

| Qué hace la IA | De forma predeterminada | Con `--strict-approvals` |
|---|---|---|
| Mirar la pantalla, leer archivos, hacer clic y escribir en ventanas normales | Se ejecuta | Se ejecuta |
| Crear, sobrescribir o editar archivos con las herramientas de archivos; ejecutar un comando de shell que no coincide con ningún patrón de alto riesgo (ejecutar un script, `Copy-Item`, `Invoke-WebRequest`, `git push`) | Se ejecuta | **Se ejecuta: nunca pregunta** |
| Hacer clic en «Pay», «Delete» o «Send», escribir en una ventana de terminal, cerrar una ventana, ejecutar `Remove-Item` o `taskkill`, iniciar una aplicación que no está en la lista de permitidos | **Se ejecuta sin preguntar** | Te pregunta antes. Se deniega si no respondes en 60 segundos. |
| Actuar sobre la ventana de un gestor de contraseñas o una solicitud de inicio de sesión de Windows; hacer clic en un campo de contraseña, o escribir en uno al que apunta la llamada o que tiene el foco del teclado; ejecutar texto que coincide con un patrón destructivo (formatear una unidad, `diskpart`, eliminar instantáneas de volumen); escribir en `C:\Windows` con las herramientas de archivos; leer los secretos del propio servidor | Denegado | Denegado |

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-approval-dark.webp">
    <img src="assets/readme/console-approval-light.webp" width="830" alt="Captura de pantalla de la Consola. La IA pide aprobación para ejecutar un comando de PowerShell en una carpeta. La tarjeta muestra el comando, el programa, el motivo que da el modelo, por qué pregunta DeskUse, el tiempo que queda hasta que se deniegue la solicitud y los botones «Allow once», «Deny» y «Allow similar for 10 min».">
  </picture>
  <br><sub>Un comando de alto riesgo esperando en la Consola, algo que solo ocurre con <code>--strict-approvals</code>. Página real, datos ficticios: el comando, la carpeta y el motivo son valores de ejemplo.</sub>
</p>

**Conoce estos límites antes de instalarlo**

- **Los avisos de aprobación están desactivados de forma predeterminada.** Con `--strict-approvals`, un cuadro de diálogo de Windows pregunta antes de las acciones de alto riesgo, y también lo hace la Consola cuando el servidor se ejecuta de forma independiente.
- **Las aprobaciones estrictas no cubren las escrituras de archivos ni los comandos de shell normales.** Escribir un script y luego ejecutarlo nunca pide confirmación sobre su contenido. La excepción son los archivos que le dicen a un cliente de IA qué programas iniciar.
- **«Denegado» es un filtro de patrones, no un sandbox.** Las rutas se leen tal como están escritas: `Remove-Item C:\projects\build -Recurse -Force` se deniega, y el mismo comando con `.\build`, no. La regla de las carpetas del sistema solo cubre las herramientas de archivos, y algunas reglas no miran dentro de `cmd /c …` ni de `powershell -Command …`.
- **Campos de contraseña:** los atajos de teclado y el pegado en un campo de contraseña con el foco no se comprueban.
- **El modo de túnel predeterminado es `auto`.** Si el programa se inicia de forma independiente, y no por stdio, aunque sea con un doble clic, puede publicar en internet un endpoint de tu PC protegido con OAuth; `--tunnel none` lo mantiene en local.
- **Software de control remoto:** la entrada que envía no pausa a la IA, salvo que actives `control_guard.count_remote_input`.
- **Solo tres idiomas.** Las palabras clave de riesgo y los títulos de las ventanas sensibles existen en inglés, japonés y chino simplificado; los números de documento nacional de identidad se ocultan en dos formatos (el My Number japonés y el documento de identidad de residente de China continental). En un Windows en otro idioma, la mayoría de los botones no coinciden con ninguna palabra clave de riesgo, así que las aprobaciones estrictas no preguntan antes de hacer clic en ellos.
- **Todo lo que se ve en tu pantalla se envía al cliente de IA como imagen.** Las ventanas de los gestores de contraseñas se tapan en negro; nada analiza la imagen en busca de datos personales.
- **La extensión de Chrome actúa como tú.** Una vez instalada, todos los clientes de IA conectados, también los remotos, pueden usar los sitios en los que el perfil de tu Chrome tiene la sesión iniciada, en las pestañas de DeskUse. De forma predeterminada, un clic en «Pay» o «Send» allí se ejecuta sin preguntar, igual que en el escritorio. [Qué rechaza][docs-chrome-ext].
- **Inyección de prompts.** El texto de la pantalla, de las páginas web y de los archivos puede intentar dar instrucciones al modelo. El servidor marca el texto de la pantalla y de la web como contenido no fiable para el cliente, pero no el contenido de los archivos ni la salida de los comandos de shell: es una mitigación, no una garantía.

**Lo que ves:** mientras la IA trabaja en el escritorio, DeskUse dibuja su puntero, un marco alrededor de su objetivo, una luz en los bordes de la pantalla y el indicador de estado; cuando trabaja en segundo plano, solo el indicador. Solo los botones del indicador reciben clics. Las capturas de la IA no contienen esta superposición. Las acciones de shell, archivos, documentos y navegador no se muestran.

**Tomar el control:** usa el mouse o el teclado mientras la IA hace clic, escribe, se desplaza o arrastra, y se pausará. Tras diez segundos sin entrada tuya, que el indicador cuenta hacia atrás, el control vuelve a ella (`control_guard.resume_after_idle_sec` en `config.json`; 0 lo desactiva). Si la interrumpes otra vez en los 30 segundos siguientes, espera hasta que pulses «Resume». Lo que hace en segundo plano no se pausa: para interrumpirla, detenla.

**Detenerlo:** pulsa **Ctrl+Alt+F12**, o usa «Stop» en la Consola o «Emergency stop» (parada de emergencia) en la bandeja. La IA se detiene en todas las aplicaciones que usan DeskUse en este escritorio, hasta que pulses «Resume» en la Consola, en la bandeja o en el indicador de estado, que vuelve a aparecer cuando la IA intenta continuar. Si otro programa ocupa el atajo de teclado, este solo funciona mientras la IA está trabajando y durante el minuto siguiente.

**Solo mirar:** activa «Look, but do not touch» en el menú de la bandeja o en la Consola (`control_guard.look_only` en `config.json`), y la IA ve la pantalla y lee archivos, documentos y páginas web, pero no cambia nada: no usa el mouse ni el teclado, no modifica ventanas ni archivos, no abre programas, no ejecuta comandos y no actúa en el navegador.

Lee esto antes de confiar en él: [modelo de seguridad][docs-security] · [limitaciones conocidas][docs-limits] · [SECURITY.md](SECURITY.md) · [modelo de amenazas][docs-threat] · [mantener el control][docs-control] · [qué sale de tu PC][docs-privacy] · [aprobaciones estrictas][docs-strict]

## Cómo funciona

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/how-it-works-dark.png">
    <img src="assets/readme/how-it-works-light.png" width="830" alt="Diagrama. Un cliente de IA llega a DeskUse por stdio o por HTTPS con OAuth. Una llamada a herramienta pasa los controles de seguridad y la política, y va al escritorio o a shell, archivos, documentos y navegador. El resultado vuelve al cliente. La Consola, la bandeja y el atajo de parada quedan en manos de la persona.">
  </picture>
</p>

1. **Tu cliente de IA llama a `deskuse`,** por stdio o por HTTPS con un token de OAuth.
2. **El servidor comprueba primero:** la parada de emergencia, tu entrada reciente, la ventana de destino, el elemento y la política.
3. **Para encontrar un control,** pregunta a UI Automation por las palabras y después las busca en los píxeles con el OCR de Windows. **Para ver,** captura la pantalla, tapa en negro las ventanas sensibles, lee los controles, agrega texto de OCR si hace falta y numera cada elemento.
4. **Para hacer clic,** intenta una acción de UI Automation, luego un mensaje al control y, por último, el mouse real. **Para escribir,** hace clic en el campo y envía un carácter tras otro, como desde un teclado. En segundo plano no usa ni tu mouse ni tu teclado.
5. **Devuelve la respuesta** cuando la pantalla está quieta: el resultado, qué se ha tocado, qué ha cambiado y una captura nueva. Más: [cómo funciona][docs-how].

En el PC en el que se midió, observar una ventana pequeña tarda de 50 a 55 ms (de 460 a 485 en la 2.1.1), y una página en Chrome, unos 100 ms (de 285 a 320 en la 2.1.1). Una vez que la pantalla está quieta, la imagen posterior a una acción tarda de 28 a 45 ms (de 93 a 102 en la 2.1.1).

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-dark.webp">
    <img src="assets/readme/console-light.webp" width="830" alt="Captura de pantalla de la Consola mientras trabaja una IA. Una imagen del escritorio muestra el puntero de la IA, su luz ámbar y un marco alrededor de la entrada de menú en la que hace clic. Al lado hay una línea de tiempo de las últimas acciones con lo que tardó cada una. Una barra en la parte superior dice qué ocurre en este momento y tiene los botones «Pause» y «Stop».">
  </picture>
  <br><sub>La Consola en <code>http://127.0.0.1:18765/ui</code>, que aparece cuando el servidor se ejecuta de forma independiente, no por stdio. Página real, datos ficticios: la aplicación, las entradas del registro y las duraciones son valores de ejemplo, no mediciones.</sub>
</p>

## Comparación con otros proyectos

Última comprobación: 2026-12-03. Nuestra columna sale del código fuente; la otra, del README del propio proyecto. «No encontrado» significa que no vimos la función allí, no que falte. [Todas las filas, más proyectos y las fuentes][docs-compare].

| | DeskUse | [Windows-MCP][c-windows-mcp] |
|---|---|---|
| Runtime que hay que instalar | Ninguno: un `.exe` nativo; el túnel integrado usa un segundo `.exe` incluido | Python 3.14+ y `uv` |
| Dirección HTTPS pública integrada | Sí, mediante un sidecar de Tailscale Funnel incluido; requiere una cuenta de Tailscale | No encontrado |
| Preguntar antes de acciones arriesgadas | **Desactivado de forma predeterminada**; `--strict-approvals` activa avisos para una lista de acciones de alto riesgo | Un aviso de consentimiento con temporizador antes de cada periodo de control de la IA; si se agota sin respuesta, empieza el control |
| Telemetría | No se encontró ninguna propia en el código fuente (2026-12-03); el programa auxiliar de Tailscale incluido sube los registros del cliente de Tailscale | Datos de uso anónimos, activados de forma predeterminada, desactivables |
| Trayectoria | Proyecto nuevo, primera versión el 2026-12-07 | 21 versiones desde 2025-06; presente en el directorio de conectores de Claude |

En qué destacan los demás: Windows-MCP es el servidor para Windows consolidado, con una base de usuarios mucho mayor; si quieres la opción contrastada y tienes Python, empieza por ahí. [Desktop Commander][c-dc] edita archivos de Excel y Word existentes. [clawdcursor][c-clawdcursor] y [agent-desktop][c-agent-desktop] también funcionan en macOS y Linux. Los cuatro se instalan mediante un gestor de paquetes, un registro o un directorio. El computer use [integrado en Claude Desktop y en la app de escritorio de ChatGPT][docs-builtin] es del propio fabricante y no requiere configuración.

## Preguntas frecuentes

**¿Puede Gemini controlar mi PC con Windows?**
Sí, mediante el modo remoto: tu PC obtiene una dirección `*.ts.net/mcp`, protegida con OAuth 2.1 y un código de emparejamiento, y la agregas en **Settings → Connectors → + Custom** en Gemini web (después se puede usar en la web y en el móvil). La página de ayuda de Google indica EE. UU. / 18 años o más / cuenta personal / historial activado / inglés; a fecha de diciembre de 2026, algunas cuentas personales de fuera de EE. UU. también ven la interfaz de conectores personalizados, así que revisa el menú de ajustes de tu Gemini. El flujo con la propia app de Gemini todavía no se ha probado de extremo a extremo.

**¿Puedo ver lo que hace la IA y usar mi PC mientras tanto?**
Sí. Su puntero y el indicador de estado muestran lo que hace en el escritorio. Pídele que trabaje [en segundo plano][docs-background] y usará una ventana detrás de la tuya, mientras el mouse y el teclado siguen siendo tuyos. Si no, los compartes con ella: tu entrada la pausa mientras actúa y, entre dos acciones, la siguiente espera hasta que lleves 1,5 segundos sin tocar nada, o falla al cabo de unos cuatro. [Mantener el control][docs-control].

**¿Necesita la IA una captura de pantalla antes de cada clic?**
No. Puede nombrar el control y recibe una captura nueva. Un icono sin nombre sigue necesitando una antes.

**¿Envía telemetría? ¿Qué sale de mi PC?**
No tiene telemetría, informes de fallos ni comprobación de actualizaciones propios (auditoría del código fuente, 2026-12-03). El programa auxiliar de Tailscale incluido, que cualquier inicio sin `--stdio` ni `--tunnel none` puede lanzar, sube los registros del propio cliente de Tailscale. Todo lo que observa la IA va al cliente de IA que hayas conectado. [Qué sale de tu PC][docs-privacy].

Más: [preguntas frecuentes][docs-faq] · [solución de problemas][docs-troubleshooting]

## Compilar desde el código fuente

Windows 11, Rust 1.89 o posterior (stable, destino MSVC) y Microsoft C++ Build Tools; Go solo para el programa auxiliar de Tailscale.

```powershell
git clone https://github.com/huuufu/deskuse.git
cd deskuse
cargo build --release --locked -p winuse-cli
```

El resultado es `target\release\deskuse.exe`; continúa en esa carpeta con el paso 2 del [inicio rápido](#inicio-rápido). `scripts\build-release.ps1` empaqueta un zip como el de la versión publicada, pero sin los archivos de licencia, que solo agrega el workflow de publicación. Detalles: [compilar desde el código fuente][docs-build] y [CONTRIBUTING.md](CONTRIBUTING.md).

## Carencias conocidas

La lista completa está en [limitaciones conocidas][docs-limits] y en [SECURITY.md](SECURITY.md#known-limitations). Las carencias más importantes:

- **Todavía no hay:** instalador, presencia en winget, Scoop ni el MCP Registry ([archivos preparados](packaging/README.md), no se ha enviado nada), una ficha de la extensión en la Chrome Web Store, una versión mínima de Windows conocida ni cifras de rendimiento de más de un PC.
- **Acceso remoto:** los scopes de OAuth no se hacen cumplir, así que un cliente emparejado puede usar todas las acciones; los tokens se guardan sin cifrar; no hay ninguna pantalla para listar o revocar los clientes emparejados.
- **Aislamiento:** solo el modo `host` está completo, y las acciones de shell y de archivos siempre se ejecutan en el host. Para tener un límite real, [ejecútalo en una VM][docs-vm] o en una cuenta de Windows aparte.

Cambios: [CHANGELOG.md](CHANGELOG.md).

## Contribuciones, seguridad y soporte

- **Contribuir:** [CONTRIBUTING.md](CONTRIBUTING.md) y el [Código de conducta](CODE_OF_CONDUCT.md). Lo que más ayuda son los informes de compatibilidad con clientes y las traducciones de la interfaz.
- **Comunicar una vulnerabilidad:** en privado, como se describe en [SECURITY.md](SECURITY.md), no en un issue público.
- **Obtener ayuda:** [SUPPORT.md](SUPPORT.md), la [documentación][docs] y [Discussions][discussions].

## Comunidad

<a href="https://linux.do"><img src="https://linux.do/logo-128.svg" alt="LINUX DO" height="24" align="absmiddle"></a> Este proyecto reconoce y apoya a la comunidad [LINUX DO](https://linux.do).

## Licencia y avisos

Se publica con la [licencia MIT](LICENSE). Los componentes de terceros se enumeran en [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md); el programa auxiliar incluido incorpora la biblioteca `tsnet` de Tailscale. Las marcas numeradas siguen la técnica de prompting Set-of-Mark.

**DeskUse es un proyecto independiente de código abierto. No está afiliado a Google ni cuenta con su respaldo ni su patrocinio.** Gemini es una marca comercial de Google LLC. Windows es una marca comercial de Microsoft. Todos los demás nombres de productos son marcas comerciales de sus respectivos propietarios y aquí se usan solo para describir la compatibilidad.

[releases]: https://github.com/huuufu/deskuse/releases
[discussions]: https://github.com/huuufu/deskuse/discussions
[docs]: https://huuufu.github.io/deskuse/
[docs-quickstart]: https://huuufu.github.io/deskuse/start/quickstart/
[docs-verify]: https://huuufu.github.io/deskuse/start/install/#verify-the-download
[docs-smartscreen]: https://huuufu.github.io/deskuse/help/smartscreen/
[docs-remote]: https://huuufu.github.io/deskuse/guides/remote-access/
[docs-strict]: https://huuufu.github.io/deskuse/guides/strict-approvals/
[docs-background]: https://huuufu.github.io/deskuse/guides/work-in-background/
[docs-chrome]: https://huuufu.github.io/deskuse/guides/chrome-cdp/
[docs-chrome-ext]: https://huuufu.github.io/deskuse/guides/chrome-extension/
[docs-vm]: https://huuufu.github.io/deskuse/guides/run-in-a-vm/
[docs-build]: https://huuufu.github.io/deskuse/guides/build-from-source/
[docs-clients]: https://huuufu.github.io/deskuse/clients/
[docs-connect]: https://huuufu.github.io/deskuse/clients/#with-one-command
[docs-stdio-limits]: https://huuufu.github.io/deskuse/clients/#limits-of-stdio-mode
[docs-report]: https://huuufu.github.io/deskuse/clients/#report-your-result
[docs-claude-code]: https://huuufu.github.io/deskuse/clients/claude-code/
[docs-claude-desktop]: https://huuufu.github.io/deskuse/clients/claude-desktop/
[docs-cursor]: https://huuufu.github.io/deskuse/clients/cursor/
[docs-vscode]: https://huuufu.github.io/deskuse/clients/vscode-copilot/
[docs-codex]: https://huuufu.github.io/deskuse/clients/codex/
[docs-gemini-cli]: https://huuufu.github.io/deskuse/clients/gemini-cli/
[docs-antigravity]: https://huuufu.github.io/deskuse/clients/antigravity/
[docs-cline]: https://huuufu.github.io/deskuse/clients/cline/
[docs-devin]: https://huuufu.github.io/deskuse/clients/devin-desktop/
[docs-other]: https://huuufu.github.io/deskuse/clients/other-clients/
[docs-gemini-app]: https://huuufu.github.io/deskuse/clients/gemini-app/
[docs-gemini-who]: https://huuufu.github.io/deskuse/clients/gemini-app/#who-can-use-this-today
[docs-tools]: https://huuufu.github.io/deskuse/reference/tools/
[docs-defaults]: https://huuufu.github.io/deskuse/concepts/security-model/#what-runs-without-asking
[docs-security]: https://huuufu.github.io/deskuse/concepts/security-model/
[docs-threat]: https://huuufu.github.io/deskuse/concepts/threat-model/
[docs-control]: https://huuufu.github.io/deskuse/concepts/human-control/
[docs-privacy]: https://huuufu.github.io/deskuse/concepts/privacy/
[docs-how]: https://huuufu.github.io/deskuse/concepts/how-it-works/
[docs-compare]: https://huuufu.github.io/deskuse/compare/
[docs-builtin]: https://huuufu.github.io/deskuse/compare/built-in-computer-use/
[docs-faq]: https://huuufu.github.io/deskuse/help/faq/
[docs-troubleshooting]: https://huuufu.github.io/deskuse/help/troubleshooting/
[docs-limits]: https://huuufu.github.io/deskuse/help/known-limitations/
[c-windows-mcp]: https://github.com/CursorTouch/Windows-MCP
[c-clawdcursor]: https://github.com/AmrDab/clawdcursor
[c-dc]: https://github.com/wonderwhy-er/DesktopCommanderMCP
[c-agent-desktop]: https://github.com/vercel-labs/agent-desktop
