<p align="center"><img src="media/banner.png" alt="Terminal Shania: una terminal de escritorio para varias sesiones. Ilustración con dos ventanas, una al lado de la otra." width="100%"></p>

# Terminal Shania

Una ventana de escritorio que ejecuta [Claude Code](https://code.claude.com/docs/en/overview), hecha en Rust con Tauri. Ejecuta el programa oficial `claude` **sin modificarlo**, con tu sesión iniciada: las órdenes, los menús, los permisos y la barra de estado son los suyos.

> Proyecto independiente de Shania Webstudio. No está hecho, revisado ni respaldado por Anthropic. «Claude» y «Claude Code» son marcas de Anthropic. Necesitas tu propia cuenta de Claude o tu clave de API, y el uso de Claude Code se rige por las condiciones de Anthropic. El inicio de sesión es el oficial de Anthropic; esta terminal no lee, guarda ni transmite tus credenciales.

## Qué mejora frente a la consola de siempre

**Varias sesiones a la vista**
- La ventana cabe en media pantalla (desde 560 px de ancho), así que dos sesiones trabajan lado a lado.
- Cada ventana lleva en el título su nombre y la máquina en la que corre.
- Cuando una sesión lanzada con `--remote-control` termina, por ejemplo al relevarla por otra nueva, su ventana se cierra sola.

**Menos sustos**
- Si cierras con una sesión en marcha, pregunta antes. También al usar «Salir» desde el Dock.
- Un proceso que ignora el cierre termina igualmente: no quedan sesiones huérfanas.
- Antes de trabajar en una carpeta nueva pide confianza, y nunca usa `--dangerously-skip-permissions`.

**Más cómoda**
- Letra grande desde el primer momento; `⌘ +`, `⌘ −` y `⌘ 0` para ajustarla.
- Puedes arrastrar ficheros a la ventana y pegar imágenes con `⌘/Ctrl + V`.
- Los emojis y los caracteres anchos se alinean bien (Unicode 11).
- Tres temas: Travertino (claro), Noche ámbar y Cuero y latón.
- Una segunda vista, «Vista conversación», muestra el historial de sesiones y permite retomarlas.

## La primera vez

La terminal pide la ruta del programa `claude` y la carpeta de trabajo, y si no has iniciado sesión abre el inicio de sesión oficial (`claude auth login`) en la propia ventana. No lee ni guarda tus credenciales.

## Requisitos

- Claude Code instalado y con la sesión iniciada.
- [Rust](https://rustup.rs) estable. No necesita Node.
- En Windows, WebView2. En Linux, las dependencias de [Tauri 2](https://tauri.app/start/prerequisites/).

## Instalar

En macOS, para tenerla en el Dock:

```sh
cd app-ventana
./EMPAQUETAR.command      # compila y deja «Terminal Shania.app» en ~/Applications
```

En cualquier sistema:

```sh
cd app-ventana
cargo build --release
```

Acepta los mismos argumentos de arranque que usa `claude`: `--remote-control <nombre>`, `--model`, `--plugin-dir` y un primer mensaje. Con la variable `CARPETA` eliges la carpeta de trabajo y con `CLAUDE_BIN`, el ejecutable.

## Estado

| Sistema | Situación |
|---|---|
| macOS | En uso diario |
| Linux | Compila y arranca; faltan pruebas de teclado y una sesión real |
| Windows | En pruebas, todavía sin verificar |

Es un proyecto joven. Quedan sin comprobar a mano el `⌘ + clic` en enlaces y el pegado de imágenes en todos los sistemas.

## Autoría

© 2026 Shania Webstudio.

## Licencia

Terminal Shania es software libre: puedes usarlo, estudiarlo, modificarlo y compartirlo según la [GNU General Public License, versión 3](LICENSE) (`GPL-3.0-only`). Si distribuyes una versión modificada, tiene que llevar la misma licencia e ir acompañada de su código fuente. Se ofrece sin ninguna garantía.

La licencia cubre el código de este repositorio. No cubre el programa `claude`, que se instala aparte y tiene sus propias condiciones, ni concede derechos sobre las marcas de Anthropic.

## Para terceros

La terminal incluye [xterm.js](https://xtermjs.org) (licencia MIT, en `app-ventana/ui/vendor/LICENSE-xterm`). Las dependencias de Rust, entre ellas [Tauri](https://tauri.app) y [ratatui](https://ratatui.rs), se descargan al compilar y conservan sus propias licencias, compatibles con la GPL-3.0.
