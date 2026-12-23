// © 2026 Shania Webstudio
// SPDX-License-Identifier: GPL-3.0-only
//! Terminal Shania en ventana. Envuelve el binario oficial `claude` sin modificarlo, con su propio login:
//! no lee credenciales ni toca ajustes, y nunca salta los permisos. Lo que `-p` deniegue se muestra.

// En Windows, sin una consola vacía detrás de la ventana.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[allow(dead_code)]
#[path = "../../app/src/stream.rs"]
mod stream;
mod inicio;
mod paneles;
mod pty;

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use stream::{Bloque, Evento, TipoBloque};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
struct Claude {
    proceso: Mutex<Option<(Child, Arc<Mutex<ChildStdin>>, u64)>>,
    turno: Mutex<u64>,
    /// Permisos que esperan respuesta: id → entrada de la herramienta. La interfaz solo dice sí o no.
    pendientes: Mutex<HashMap<String, Value>>,
    /// Carpeta de la sesión retomada; sin ella, la de arranque.
    carpeta: Mutex<Option<String>>,
    primero_dado: Mutex<bool>,
}

/// Una app abierta desde el Finder no hereda el PATH del terminal: se prueban las rutas habituales.
fn binario() -> String {
    if let Ok(b) = std::env::var("CLAUDE_BIN") {
        return b;
    }
    // «claude» a secas guardado en los ajustes también se busca: ver `buscar`.
    inicio::ajustes().claude.filter(|c| c != "claude").unwrap_or_else(detectado)
}

fn detectado() -> String {
    let camino = std::env::var_os("PATH").unwrap_or_default();
    buscar(&paneles::casa(), std::env::split_paths(&camino), cfg!(windows))
}

/// En Windows nunca se devuelve «claude» a secas: el sistema miraría antes en la carpeta actual y podría
/// abrir un claude.exe ajeno. Si no está en ningún sitio, la ruta habitual, y el arranque da el error.
fn buscar(casa: &str, camino: impl Iterator<Item = PathBuf>, windows: bool) -> String {
    let habituales: Vec<String> = if windows {
        vec![format!("{casa}/.local/bin/claude.exe")]
    } else {
        vec![format!("{casa}/.local/bin/claude"), "/opt/homebrew/bin/claude".into(), "/usr/local/bin/claude".into()]
    };
    if let Some(r) = habituales.iter().find(|r| Path::new(r).exists()) {
        return r.clone();
    }
    if !windows {
        return "claude".into();
    }
    camino
        .filter(|d| d.is_absolute())
        .flat_map(|d| [d.join("claude.exe"), d.join("claude.cmd")])
        .find(|r| r.is_file())
        .map(|r| r.to_string_lossy().into_owned())
        .unwrap_or_else(|| habituales[0].clone())
}

fn carpeta() -> String {
    std::env::var("CARPETA").ok().or_else(|| inicio::ajustes().carpeta).or_else(|| Some(paneles::casa()).filter(|c| !c.is_empty())).unwrap_or_else(|| ".".into())
}

fn real(r: &str) -> PathBuf {
    std::fs::canonicalize(r).unwrap_or_else(|_| PathBuf::from(r))
}

/// La carpeta personal o una que se haya marcado como de confianza. Con `-p`, claude no pregunta.
fn confiable(carpeta: &str, casa: &str, lista: &str) -> bool {
    let c = real(carpeta);
    c == real(casa) || lista.lines().any(|l| Path::new(l) == c)
}

fn fichero_confianza(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_config_dir().map(|d| d.join("confianza.txt")).map_err(|e| e.to_string())
}

/// Indicadores del modo no interactivo; los permisos se preguntan por el propio flujo. Sin confianza, no se
/// aplican los ajustes, hooks ni servidores MCP de la carpeta.
fn argumentos(sin_ajustes: bool) -> Vec<&'static str> {
    let mut a = vec!["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--include-partial-messages", "--permission-prompt-tool", "stdio"];
    if sin_ajustes {
        a.extend(["--setting-sources", "user", "--strict-mcp-config"]);
    }
    a
}

/// Lo que un lanzador le pasa a la app para `claude`. Solo estas opciones: nada que toque los permisos.
#[derive(Default, Debug, PartialEq)]
struct Opciones {
    remoto: Option<String>,
    modelo: Option<String>,
    plugins: Vec<String>,
    primero: Option<String>,
}

const CON_VALOR: [&str; 19] = [
    "--permission-mode", "--effort", "--name", "-n", "--settings", "--setting-sources", "--mcp-config", "--add-dir", "--allowedTools",
    "--allowed-tools", "--disallowedTools", "--disallowed-tools", "--agent", "--agents", "--append-system-prompt", "--system-prompt",
    "--fallback-model", "--session-id", "--tools",
];

fn opciones(args: impl Iterator<Item = String>) -> Opciones {
    let mut o = Opciones::default();
    let mut args = args.peekable();
    while let Some(a) = args.next() {
        // Un valor nunca empieza por guion: así no se cuela otra opción detrás.
        let mut valor = || args.next_if(|v| !v.starts_with('-'));
        match a.as_str() {
            "--remote-control" => o.remoto = valor(),
            "--model" => o.modelo = valor(),
            // Solo rutas completas: una relativa saldría de la carpeta de la sesión.
            "--plugin-dir" => o.plugins.extend(valor().filter(|v| Path::new(v).is_absolute())),
            // Opciones de claude que la app no admite pero llevan valor: se descarta con ellas, no es el primer mensaje.
            x if CON_VALOR.contains(&x) => {
                valor();
            }
            x if !x.starts_with('-') => o.primero = Some(a),
            _ => {}
        }
    }
    o
}

/// Argumentos completos. «--remote-control nombre» va el primero: el autorrelevo busca el proceso por ese principio.
fn linea_de_orden(o: &Opciones, sin_ajustes: bool) -> Vec<String> {
    let mut a = linea_de_lanzador(o);
    a.extend(argumentos(sin_ajustes).iter().map(|x| x.to_string()));
    a
}

/// Lo que pidió el lanzador, común a las dos vistas.
fn linea_de_lanzador(o: &Opciones) -> Vec<String> {
    let mut a: Vec<String> = Vec::new();
    let mut par = |k: &str, v: &str| a.extend([k.to_string(), v.to_string()]);
    if let Some(n) = &o.remoto {
        par("--remote-control", n);
        par("--name", n);
    }
    if let Some(x) = &o.modelo {
        par("--model", x);
    }
    o.plugins.iter().for_each(|p| par("--plugin-dir", p));
    a
}

/// Lo que entra sin haberlo escrito aquí: mensajes de otras sesiones y avisos de tareas.
fn ajeno(v: &Value) -> Option<Value> {
    if v["type"] != "user" || v["isReplay"] != true {
        return None;
    }
    let o = v.get("origin").filter(|o| o.is_object())?;
    let texto = o["body"].as_str().or_else(|| v["message"]["content"].as_str()).unwrap_or_default();
    let de = o["name"].as_str().or_else(|| o["kind"].as_str()).unwrap_or("otra sesión");
    Some(json!({"t":"ajeno","de":de,"texto":texto}))
}

/// Contestación a las preguntas con opciones: la misma entrada más lo elegido.
fn con_respuestas(mut entrada: Value, respuestas: Value) -> Value {
    entrada["answers"] = respuestas;
    entrada
}

/// Contestación a una petición de permiso, en el formato de control del flujo.
fn respuesta_permiso(id: &str, entrada: Option<Value>) -> Value {
    let r = match entrada {
        Some(e) => json!({"behavior":"allow","updatedInput":e}),
        None => json!({"behavior":"deny","message":"La persona no ha dado permiso."}),
    };
    json!({"type":"control_response","response":{"subtype":"success","request_id":id,"response":r}})
}

fn escribir(estado: &Claude, linea: &str) -> Result<(), String> {
    // El cerrojo del proceso se suelta antes de escribir: si la tubería se llena, la salida tiene que seguir leyéndose.
    let stdin = estado.proceso.lock().unwrap().as_ref().map(|x| x.1.clone()).ok_or("claude no está en marcha")?;
    let mut stdin = stdin.lock().unwrap();
    writeln!(stdin, "{linea}").and_then(|_| stdin.flush()).map_err(|e| format!("No se pudo enviar: {e}"))
}

/// Todo lo que se va a aprobar: la orden tal cual y, detrás, cualquier otro parámetro.
fn detalle_permiso(entrada: &Value) -> String {
    let todo = |v: &Value| serde_json::to_string_pretty(v).unwrap_or_default();
    let Some(orden) = entrada["command"].as_str() else { return todo(entrada) };
    let mut resto = entrada.clone();
    if let Some(o) = resto.as_object_mut() {
        o.remove("command");
        o.remove("description");
        if !o.is_empty() {
            return format!("{orden}\n\nOtros parámetros:\n{}", todo(&resto));
        }
    }
    orden.to_owned()
}

/// Peticiones de control del flujo. Devuelve el mensaje para la interfaz, o `None` si la línea no es de control.
fn control(estado: &Claude, linea: &str) -> Option<Option<Value>> {
    let v: Value = serde_json::from_str(linea).ok()?;
    let id = v["request_id"].as_str().unwrap_or_default().to_string();
    match v["type"].as_str()? {
        "control_request" if v["request"]["subtype"] == "can_use_tool" => {
            let r = &v["request"];
            let entrada = r["input"].clone();
            let aviso = if r["tool_name"] == "AskUserQuestion" {
                json!({"t":"pregunta","id":id,"preguntas":entrada["questions"]})
            } else {
                json!({"t":"permiso","id":id,"herramienta":r["tool_name"],"detalle":detalle_permiso(&entrada),"motivo":r["description"]})
            };
            estado.pendientes.lock().unwrap().insert(id, entrada);
            Some(Some(aviso))
        }
        "control_request" => {
            let _ = escribir(estado, &json!({"type":"control_response","response":{"subtype":"error","request_id":id,"error":"no admitido"}}).to_string());
            Some(None)
        }
        "control_cancel_request" => {
            estado.pendientes.lock().unwrap().remove(&id);
            Some(Some(json!({"t":"permiso_anulado","id":id})))
        }
        "control_response" if v["response"]["request_id"] == "remoto" => {
            let r = &v["response"];
            Some(Some(match r["response"]["session_url"].as_str() {
                Some(url) => json!({"t":"remoto","url":url}),
                None => json!({"t":"aviso","texto":format!("Sin control remoto: {}", r["error"].as_str().unwrap_or("no ha contestado"))}),
            }))
        }
        "control_response" => Some(None),
        _ => None,
    }
}

/// Emite solo si el proceso sigue siendo el que está en uso (no uno ya reemplazado).
fn emitir(app: &AppHandle, turno: u64, v: Value) {
    if app.state::<Claude>().proceso.lock().unwrap().as_ref().map(|x| x.2) == Some(turno) {
        let _ = app.emit("flujo", v);
    }
}

fn a_json(e: Evento) -> Option<Value> {
    Some(match e {
        Evento::Init { modelo, version, modo_permisos, .. } => json!({"t":"inicio","modelo":modelo,"version":version,"permisos":modo_permisos}),
        Evento::InicioMensaje { id, contexto, subagente, .. } => json!({"t":"mensaje","id":id,"contexto":contexto,"sub":subagente}),
        Evento::InicioBloque { tipo: TipoBloque::Pensamiento, subagente: false } => json!({"t":"pensando"}),
        Evento::TextoDelta { texto, subagente: false } => json!({"t":"delta","texto":texto}),
        Evento::Asistente { id, bloques, subagente, .. } => {
            let bloques: Vec<Value> = bloques
                .into_iter()
                .filter_map(|b| match b {
                    Bloque::Texto(x) => Some(json!({"texto":x})),
                    Bloque::Herramienta { nombre, resumen } => Some(json!({"herramienta":nombre,"resumen":resumen})),
                    Bloque::Pensamiento => None,
                })
                .collect();
            json!({"t":"asistente","id":id,"bloques":bloques,"sub":subagente})
        }
        Evento::Limites(v) => json!({"t":"cuota","ventanas": v.into_iter().map(|w| json!({"nombre":w.nombre,"uso":w.utilizacion,"reinicio":w.reinicio,"estado":w.estado})).collect::<Vec<_>>()}),
        Evento::Reintento { detalle } => json!({"t":"aviso","texto":format!("Reintentando: {detalle}")}),
        Evento::Resultado(r) => json!({"t":"fin","exito":r.exito,"error":r.error,"coste":r.coste_usd,"ventana":r.ventana_contexto,"ms":r.duracion_ms,
            "denegadas": r.denegaciones.into_iter().map(|d| json!({"herramienta":d.herramienta,"detalle":d.detalle})).collect::<Vec<_>>()}),
        _ => return None,
    })
}

/// Cierra la entrada y espera un poco a que claude recoja sus herramientas; si no, lo mata.
fn cerrar(estado: &Claude) {
    let anterior = estado.proceso.lock().unwrap().take();
    estado.pendientes.lock().unwrap().clear();
    if let Some((mut hijo, stdin, _)) = anterior {
        drop(stdin);
        let limite = Instant::now() + Duration::from_secs(2);
        while Instant::now() < limite {
            if !matches!(hijo.try_wait(), Ok(None)) {
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
        let _ = hijo.kill();
        let _ = hijo.wait();
    }
}

#[tauri::command]
async fn arrancar(app: AppHandle, estado: State<'_, Claude>, sin_ajustes: bool, sesion: Option<String>) -> Result<Value, String> {
    cerrar(&estado);
    app.state::<pty::Pty>().cerrar();
    // La interfaz solo manda el identificador: la carpeta sale del propio fichero de la sesión.
    let sesion = match sesion {
        Some(id) => Some(paneles::buscar(&paneles::proyectos(), &id).ok_or("esa sesión ya no está")?),
        None => None,
    };
    let dir = sesion.as_ref().map(|s| s.carpeta.clone()).unwrap_or_else(carpeta);
    *estado.carpeta.lock().unwrap() = sesion.as_ref().map(|s| s.carpeta.clone());
    if !Path::new(&dir).is_dir() {
        return Err(format!("La carpeta {dir} no está."));
    }
    let lista = fichero_confianza(&app).ok().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
    if !sin_ajustes && !confiable(&dir, &paneles::casa(), &lista) {
        return Ok(json!({"carpeta": dir, "pide_confianza": true}));
    }
    let historial = sesion.as_ref().map(|s| paneles::historial(s, 40));
    let copia = sesion.as_ref().is_some_and(|s| s.en_uso());
    let bin = binario();
    let mut orden = Command::new(&bin);
    let pedido = opciones(std::env::args().skip(1));
    orden.args(linea_de_orden(&pedido, sin_ajustes)).arg("--replay-user-messages");
    if let Some(s) = &sesion {
        orden.args(["--resume", &s.id]);
        // Si puede estar abierta en otra ventana, se sigue en una copia para no escribir los dos en la misma.
        if copia {
            orden.arg("--fork-session");
        }
    }
    // Solo en el ensayo: forzar un modo de permisos para ver la pregunta en pantalla.
    if cfg!(feature = "prueba") {
        if let Ok(m) = std::env::var("TERMINAL_PRUEBA_MODO") {
            orden.args(["--permission-mode", &m]);
        }
    }
    inicio::sin_consola(&mut orden);
    let mut hijo = orden
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("No se pudo lanzar «{bin}»: {e}"))?;
    let stdin = hijo.stdin.take().ok_or("sin entrada")?;
    let salida = hijo.stdout.take().ok_or("sin salida")?;
    let errores = hijo.stderr.take().ok_or("sin salida de errores")?;
    let turno = {
        let mut n = estado.turno.lock().unwrap();
        *n += 1;
        *n
    };
    *estado.proceso.lock().unwrap() = Some((hijo, Arc::new(Mutex::new(stdin)), turno));
    let a = app.clone();
    thread::spawn(move || {
        for l in BufReader::new(salida).lines().map_while(Result::ok) {
            if let Some(v) = control(&a.state::<Claude>(), &l) {
                if let Some(v) = v {
                    emitir(&a, turno, v);
                }
                continue;
            }
            if let Some(v) = serde_json::from_str(&l).ok().as_ref().and_then(ajeno) {
                emitir(&a, turno, v);
                continue;
            }
            match stream::parsear_linea(&l) {
                Ok(e) => {
                    if let Some(v) = a_json(e) {
                        emitir(&a, turno, v);
                    }
                }
                Err(e) => emitir(&a, turno, json!({"t":"aviso","texto":format!("Línea no entendida: {e}")})),
            }
        }
        emitir(&a, turno, json!({"t":"cerrado"}));
    });
    thread::spawn(move || {
        for l in BufReader::new(errores).lines().map_while(Result::ok).filter(|l| !l.trim().is_empty()) {
            emitir(&app, turno, json!({"t":"aviso","texto":format!("claude: {l}")}));
        }
    });
    if let Some(n) = &pedido.remoto {
        escribir(&estado, &json!({"type":"control_request","request_id":"remoto","request":{"subtype":"remote_control","enabled":true,"name":n}}).to_string()).ok(); // si no entra, ya avisará el cierre del proceso
    }
    Ok(json!({"carpeta": dir, "sin_ajustes": sin_ajustes, "historial": historial, "copia": copia}))
}

/// Recuerda que la carpeta actual es de confianza (fichero propio de la app).
#[tauri::command]
fn confiar(app: AppHandle, estado: State<'_, Claude>) -> Result<(), String> {
    let dir = estado.carpeta.lock().unwrap().clone().unwrap_or_else(carpeta);
    let f = fichero_confianza(&app)?;
    let mut lista = std::fs::read_to_string(&f).unwrap_or_default();
    let ruta = real(&dir).display().to_string();
    if ruta.contains(['\n', '\r']) {
        return Err("Esa carpeta tiene un salto de línea en el nombre: no se guarda como de confianza.".into());
    }
    lista.push_str(&format!("{ruta}\n"));
    std::fs::create_dir_all(f.parent().ok_or("sin carpeta")?).and_then(|_| std::fs::write(&f, lista)).map_err(|e| e.to_string())
}

#[tauri::command]
async fn enviar(texto: String, estado: State<'_, Claude>) -> Result<(), String> {
    escribir(&estado, &stream::mensaje_usuario(&texto))
}

#[tauri::command]
async fn responder(id: String, permitir: bool, estado: State<'_, Claude>) -> Result<(), String> {
    let entrada = estado.pendientes.lock().unwrap().remove(&id).ok_or("esa petición ya no está pendiente")?;
    escribir(&estado, &respuesta_permiso(&id, permitir.then_some(entrada)).to_string())
}

#[tauri::command]
async fn contestar(id: String, respuestas: Value, estado: State<'_, Claude>) -> Result<(), String> {
    let mut pendientes = estado.pendientes.lock().unwrap();
    // Solo preguntas: un permiso no se aprueba por esta vía.
    if !pendientes.get(&id).is_some_and(|e| e["questions"].is_array()) {
        return Err("esa pregunta ya no está pendiente".into());
    }
    let entrada = pendientes.remove(&id).ok_or("esa pregunta ya no está pendiente")?;
    drop(pendientes);
    escribir(&estado, &respuesta_permiso(&id, Some(con_respuestas(entrada, respuestas))).to_string())
}

/// El primer mensaje del lanzador, una sola vez.
#[tauri::command]
fn primero(estado: State<'_, Claude>) -> Option<String> {
    let mut dado = estado.primero_dado.lock().unwrap();
    let ya = std::mem::replace(&mut *dado, true);
    if ya { None } else { opciones(std::env::args().skip(1)).primero }
}

#[tauri::command]
async fn interrumpir(estado: State<'_, Claude>) -> Result<(), String> {
    estado.pendientes.lock().unwrap().clear();
    escribir(&estado, &json!({"type":"control_request","request_id":"parar","request":{"subtype":"interrupt"}}).to_string())
}

/// Argumentos del claude interactivo: los del lanzador y, si se retoma, la sesión. Nada más.
fn linea_interactiva(o: &Opciones, sesion: Option<(&str, bool)>, primero: Option<String>) -> Vec<String> {
    let mut a = linea_de_lanzador(o);
    if let Some((id, copia)) = sesion {
        a.extend(["--resume".into(), id.into()]);
        if copia {
            a.push("--fork-session".into());
        }
    }
    a.extend(primero);
    a
}

#[tauri::command]
async fn pty_abrir(app: AppHandle, estado: State<'_, Claude>, sesion: Option<String>, cols: u16, filas: u16) -> Result<(), String> {
    cerrar(&estado);
    let sesion = match sesion {
        Some(id) => Some(paneles::buscar(&paneles::proyectos(), &id).ok_or("esa sesión ya no está")?),
        None => None,
    };
    let dir = sesion.as_ref().map(|s| s.carpeta.clone()).unwrap_or_else(carpeta);
    if !Path::new(&dir).is_dir() {
        return Err(format!("La carpeta {dir} no está."));
    }
    let o = opciones(std::env::args().skip(1));
    // El primer mensaje del lanzador, solo en la primera sesión que se abre.
    let primero = match (std::mem::replace(&mut *estado.primero_dado.lock().unwrap(), true), &sesion) {
        (false, None) => o.primero.clone(),
        _ => None,
    };
    let args = linea_interactiva(&o, sesion.as_ref().map(|s| (s.id.as_str(), s.en_uso())), primero);
    pty::abrir(&app, &binario(), &args, &dir, cols, filas, o.remoto.is_some())
}

/// Lo que la pantalla de primer arranque necesita. Las ventanas de un lanzador no la enseñan.
#[tauri::command]
async fn inicio_estado(app: AppHandle) -> Value {
    if opciones(std::env::args().skip(1)).remoto.is_some() {
        return json!({"pendiente": false});
    }
    let claude = binario();
    let sesion = inicio::sesion_iniciada(&claude);
    json!({"pendiente": !inicio::guardado(&app) || sesion != Some(true), "claude": claude, "carpeta": carpeta(), "sesion": sesion})
}

#[tauri::command]
async fn inicio_sesion(claude: String) -> Result<Option<bool>, String> {
    if !inicio::es_claude(&claude) {
        return Err("Esa ruta no es el programa claude.".into());
    }
    Ok(inicio::sesion_iniciada(&claude))
}

/// El inicio de sesión oficial, a la vista en la propia ventana.
#[tauri::command]
async fn inicio_entrar(app: AppHandle, claude: String, cols: u16, filas: u16) -> Result<(), String> {
    if !inicio::es_claude(&claude) {
        return Err("Esa ruta no es el programa claude.".into());
    }
    pty::abrir(&app, &claude, &["auth".into(), "login".into()], &carpeta(), cols, filas, false)
}

#[tauri::command]
fn inicio_guardar(app: AppHandle, claude: String, carpeta: String) -> Result<(), String> {
    inicio::guardar(&app, &claude, &carpeta)
}

#[tauri::command]
fn pty_escribir(datos: String, pty: State<'_, pty::Pty>) {
    pty.escribir(datos.into_bytes());
}

#[tauri::command]
fn pty_tam(cols: u16, filas: u16, pty: State<'_, pty::Pty>) {
    pty.tamano(cols, filas);
}

/// Solo direcciones web: nada de rutas, `file:` ni esquemas que abran otras aplicaciones.
fn es_web(url: &str) -> bool {
    (url.starts_with("https://") || url.starts_with("http://")) && !url.chars().any(|c| c.is_control() || c.is_whitespace())
}

#[tauri::command]
fn abrir_enlace(url: String) -> Result<(), String> {
    if !es_web(&url) {
        return Err("Solo se abren direcciones http o https.".into());
    }
    let (orden, antes): (&str, &[&str]) = if cfg!(target_os = "macos") {
        ("/usr/bin/open", &[])
    } else if cfg!(windows) {
        ("rundll32", &["url.dll,FileProtocolHandler"])
    } else {
        ("xdg-open", &[])
    };
    Command::new(orden).args(antes).arg(&url).spawn().map(|_| ()).map_err(|e| format!("No se pudo abrir el enlace: {e}"))
}

/// Abierta por un lanzador de rol: su relevo necesita la vista de terminal.
#[tauri::command]
fn de_rol() -> bool {
    opciones(std::env::args().skip(1)).remoto.is_some()
}

#[tauri::command]
fn pty_vivo(pty: State<'_, pty::Pty>) -> bool {
    pty.vivo()
}

/// El «Salir» del menú por defecto llama a `terminate:` y no deja preguntar: menú propio con ⌘Q.
#[cfg(target_os = "macos")]
fn menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{AboutMetadata, Menu, MenuItem, PredefinedMenuItem as P, Submenu};
    let salir = MenuItem::with_id(app, "salir", "Salir de Terminal Shania", true, Some("CmdOrCtrl+Q"))?;
    let de_app = Submenu::with_items(app, "Terminal Shania", true, &[&P::about(app, None, Some(AboutMetadata { copyright: Some("© 2026 Shania Webstudio".into()), ..Default::default() }))?, &P::separator(app)?, &P::hide(app, None)?, &P::hide_others(app, None)?, &P::separator(app)?, &salir])?;
    let editar = Submenu::with_items(app, "Editar", true, &[&P::undo(app, None)?, &P::redo(app, None)?, &P::separator(app)?, &P::cut(app, None)?, &P::copy(app, None)?, &P::paste(app, None)?, &P::select_all(app, None)?])?;
    let ventana = Submenu::with_items(app, "Ventana", true, &[&P::minimize(app, None)?, &P::fullscreen(app, None)?, &P::close_window(app, None)?])?;
    Menu::with_items(app, &[&de_app, &editar, &ventana])
}

#[tauri::command]
fn salir(app: AppHandle) {
    app.state::<pty::Pty>().cerrar();
    app.exit(0);
}

/// Cada sesión en su mitad de la pantalla, según su nombre o la variable LV_LADO.
fn lado(o: &Opciones) -> Option<bool> {
    let pedido = std::env::var("LV_LADO").ok().or_else(|| o.remoto.clone())?;
    if pedido.starts_with("izquierda") {
        Some(false)
    } else if pedido.starts_with("derecha") {
        Some(true)
    } else {
        None
    }
}

fn colocar(app: &tauri::App) {
    let o = opciones(std::env::args().skip(1));
    let Some(v) = app.get_webview_window("main") else { return };
    if let Some(rol) = o.remoto.as_deref().and_then(|n| n.split('-').next()) {
        // La máquina la dice el lanzador (LV_MAQUINA); sin ella, el sistema.
        let sistema = if cfg!(target_os = "macos") { "Mac" } else if cfg!(windows) { "Windows" } else { "Linux" };
        let maquina = std::env::var("LV_MAQUINA").ok().filter(|m| !m.is_empty() && m != "mac").unwrap_or_else(|| sistema.into());
        let _ = v.set_title(&format!("{} · {maquina}", rol.to_uppercase()));
    }
    if let (Some(derecha), Ok(Some(m))) = (lado(&o), v.current_monitor()) {
        let area = m.work_area();
        let mitad = area.size.width / 2;
        let _ = v.set_position(tauri::PhysicalPosition::new(area.position.x + if derecha { mitad as i32 } else { 0 }, area.position.y));
        let _ = v.set_size(tauri::PhysicalSize::new(mitad, area.size.height));
    }
}

#[tauri::command]
async fn sesiones() -> Vec<Value> {
    paneles::recientes(&paneles::proyectos(), 20).iter().map(paneles::Sesion::a_json).collect()
}

#[tauri::command]
async fn telarana() -> Option<Value> {
    paneles::telarana(&paneles::carpeta_telarana())
}

/// Solo en la compilación de prueba (`--features prueba`): un turno escrito en la ventana y su resultado a un fichero.
#[tauri::command]
fn prueba() -> Option<Value> {
    if !cfg!(feature = "prueba") {
        return None;
    }
    std::env::var("TERMINAL_PRUEBA").ok().map(|t| json!({"texto": t, "parar": std::env::var("TERMINAL_PRUEBA_PARAR").is_ok()}))
}

#[tauri::command]
fn informe(texto: String) {
    if cfg!(feature = "prueba") {
        if let Ok(f) = std::env::var("TERMINAL_PRUEBA_SALIDA") {
            let _ = std::fs::write(f, texto);
        }
    }
}

/// «Salir» del Dock manda `terminate:`, que no pasa por el menú y tao no atiende: se le añade la respuesta
/// al delegado. Con sesión viva se cancela y se pregunta, como al cerrar la ventana.
#[cfg(target_os = "macos")]
fn preguntar_al_salir_del_dock(app: &AppHandle) {
    use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
    use objc2::{class, msg_send, sel};
    static APP: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();
    extern "C-unwind" fn debe_terminar(_: &AnyObject, _: Sel, _: *mut AnyObject) -> usize {
        match APP.get() {
            Some(app) if app.state::<pty::Pty>().vivo() => {
                if let Some(v) = app.get_webview_window("main") {
                    let _ = v.unminimize();
                    let _ = v.set_focus();
                }
                let _ = app.emit("cerrar", ());
                0 // NSTerminateCancel
            }
            _ => 1, // NSTerminateNow
        }
    }
    let _ = APP.set(app.clone());
    // En `setup` estamos en el hilo principal y tao ya ha puesto su delegado.
    unsafe {
        let nsapp: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let delegado: *mut AnyObject = msg_send![nsapp, delegate];
        let Some(delegado) = delegado.as_ref() else {
            eprintln!("Terminal Shania: sin delegado de la app; «Salir» del Dock no preguntará.");
            return;
        };
        let imp: Imp = std::mem::transmute(debe_terminar as extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> usize);
        let clase = delegado.class() as *const AnyClass as *mut AnyClass;
        // Falla si la clase ya lo tiene (una versión nueva de tao): que se sepa.
        if !objc2::ffi::class_addMethod(clase, sel!(applicationShouldTerminate:), imp, c"Q@:@".as_ptr()).as_bool() {
            eprintln!("Terminal Shania: el delegado ya responde a «Salir»; el aviso del Dock no se ha puesto.");
        }
    }
}

fn main() {
    tauri::Builder::default()
        .manage(Claude::default())
        .manage(pty::Pty::default())
        .setup(|app| {
            inicio::cargar(app.handle());
            #[cfg(target_os = "macos")]
            {
                app.set_menu(menu(app.handle())?)?;
                preguntar_al_salir_del_dock(app.handle());
                app.on_menu_event(|app, e| {
                    if e.id() == "salir" {
                        if app.state::<pty::Pty>().vivo() {
                            let _ = app.emit("cerrar", ());
                        } else {
                            app.exit(0);
                        }
                    }
                });
            }
            colocar(app);
            Ok(())
        })
        // Cerrar la ventana mata la sesión: antes se pregunta.
        .on_window_event(|v, e| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                if v.state::<pty::Pty>().vivo() {
                    api.prevent_close();
                    let _ = v.emit("cerrar", ());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![arrancar, confiar, enviar, responder, interrumpir, pty_abrir, pty_escribir, pty_tam, pty_vivo, de_rol, abrir_enlace, salir, contestar, primero, sesiones, telarana, prueba, informe, inicio_estado, inicio_sesion, inicio_entrar, inicio_guardar])
        .build(tauri::generate_context!())
        .expect("no se pudo abrir la ventana")
        .run(|app, e| {
            if let tauri::RunEvent::Exit = e {
                cerrar(&app.state::<Claude>());
                app.state::<pty::Pty>().cerrar();
            }
        });
}

#[cfg(test)]
mod pruebas_enlaces {
    #[test]
    fn solo_se_abre_la_web() {
        assert!(super::es_web("https://claude.ai/code/x?a=1&b=2"));
        for no in ["file:///etc/passwd", "javascript:alert(1)", "-a Calculator", "https://a b", "http://x\n", "vscode://x"] {
            assert!(!super::es_web(no), "{no}");
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// El flujo de ejemplo (sintético) se convierte en los mensajes que espera la interfaz.
    #[test]
    fn en_windows_no_se_abre_un_claude_de_la_carpeta_actual() {
        let base = std::env::temp_dir().join(format!("ts-buscar-{}", std::process::id()));
        let (casa, otra) = (base.join("casa"), base.join("otra"));
        std::fs::create_dir_all(casa.join(".local/bin")).unwrap();
        std::fs::create_dir_all(&otra).unwrap();
        let c = casa.to_string_lossy().into_owned();
        let habitual = format!("{c}/.local/bin/claude.exe");
        let camino = || vec![PathBuf::from("."), PathBuf::new(), otra.clone()].into_iter();
        // En ningún sitio: ruta completa, nunca el nombre suelto.
        assert_eq!(buscar(&c, camino(), true), habitual);
        // En el PATH, solo carpetas absolutas; el .exe antes que el .cmd.
        std::fs::write(otra.join("claude.cmd"), "").unwrap();
        assert_eq!(buscar(&c, camino(), true), otra.join("claude.cmd").to_string_lossy());
        std::fs::write(otra.join("claude.exe"), "").unwrap();
        assert_eq!(buscar(&c, camino(), true), otra.join("claude.exe").to_string_lossy());
        // La instalación habitual manda.
        std::fs::write(&habitual, "").unwrap();
        assert_eq!(buscar(&c, camino(), true), habitual);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn el_ejemplo_llega_a_la_interfaz() {
        let v: Vec<Value> = include_str!("../../app/tests/datos/ejemplo.jsonl").lines().filter_map(|l| stream::parsear_linea(l).ok()).filter_map(a_json).collect();
        for t in ["inicio", "delta", "asistente", "cuota", "fin"] {
            assert!(v.iter().any(|x| x["t"] == t), "falta {t}");
        }
        if let Ok(ruta) = std::env::var("VOLCAR") {
            std::fs::write(ruta, serde_json::to_string(&v).unwrap()).unwrap();
        }
    }

    #[test]
    fn solo_la_carpeta_personal_o_las_confiadas() {
        let t = std::env::temp_dir().display().to_string();
        assert!(confiable(&t, &t, ""));
        assert!(!confiable(&t, "/no/es/esta", ""));
        assert!(confiable(&t, "/no/es/esta", &format!("{}\n", real(&t).display())));
    }

    #[test]
    fn sin_confianza_no_se_cargan_los_ajustes_de_la_carpeta_ni_se_saltan_permisos() {
        assert!(argumentos(true).windows(2).any(|w| w == ["--setting-sources", "user"]));
        assert!(argumentos(true).contains(&"--strict-mcp-config"));
        assert!(argumentos(false).iter().chain(argumentos(true).iter()).all(|a| !a.contains("skip-permissions")));
    }

    #[test]
    fn las_opciones_del_lanzador_llegan_y_el_autorrelevo_las_encuentra() {
        let a = ["--remote-control", "derecha-mac", "--model", "sonnet", "--plugin-dir", "/p", "--dangerously-skip-permissions", "hola, retoma"];
        let o = opciones(a.iter().map(|x| x.to_string()));
        assert_eq!((o.remoto.as_deref(), o.primero.as_deref()), (Some("derecha-mac"), Some("hola, retoma")));
        let l = linea_de_orden(&o, false);
        assert_eq!(l[..2], ["--remote-control", "derecha-mac"]);
        assert!(l.iter().all(|x| !x.contains("skip-permissions")));
    }

    #[test]
    fn la_vista_terminal_no_anade_nada_que_salte_permisos() {
        let o = opciones(["--remote-control", "izquierda-mac", "--permission-mode", "bypassPermissions"].iter().map(|x| x.to_string()));
        assert_eq!(linea_interactiva(&o, None, None), ["--remote-control", "izquierda-mac", "--name", "izquierda-mac"]);
        let o = opciones(["--effort", "high", "--permission-mode", "plan", "hola"].iter().map(|x| x.to_string()));
        assert_eq!(o.primero.as_deref(), Some("hola"));
        assert!(linea_interactiva(&Opciones::default(), Some(("abc", true)), Some("hola".into())).ends_with(&["--fork-session".to_string(), "hola".to_string()]));
    }

    #[test]
    fn preguntas_y_mensajes_de_otras_sesiones() {
        let estado = Claude::default();
        let v = control(&estado, r#"{"type":"control_request","request_id":"q","request":{"subtype":"can_use_tool","tool_name":"AskUserQuestion","input":{"questions":[{"question":"¿Cuál?"}]}}}"#).unwrap().unwrap();
        assert_eq!(v["t"], "pregunta");
        let e = estado.pendientes.lock().unwrap().remove("q").unwrap();
        assert_eq!(con_respuestas(e, json!({"¿Cuál?":"A"}))["answers"]["¿Cuál?"], "A");
        let m = json!({"type":"user","isReplay":true,"origin":{"kind":"peer","name":"otra","body":"hola"}});
        assert_eq!(ajeno(&m).unwrap(), json!({"t":"ajeno","de":"otra","texto":"hola"}));
        assert!(ajeno(&json!({"type":"user","isReplay":true,"message":{"content":"mío"}})).is_none());
    }

    #[test]
    fn una_peticion_de_permiso_llega_entera_y_se_contesta_con_su_misma_entrada() {
        let estado = Claude::default();
        let v = control(&estado, r#"{"type":"control_request","request_id":"r1","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{"command":"echo uno\necho dos"}}}"#).unwrap().unwrap();
        assert_eq!(v["detalle"], "echo uno\necho dos");
        let entrada = estado.pendientes.lock().unwrap().remove("r1").unwrap();
        assert_eq!(respuesta_permiso("r1", Some(entrada.clone()))["response"]["response"]["updatedInput"], entrada);
        assert_eq!(respuesta_permiso("r1", None)["response"]["response"]["behavior"], "deny");
        assert!(control(&estado, r#"{"type":"assistant"}"#).is_none());
        assert!(detalle_permiso(&json!({"command":"ls","dangerouslyDisableSandbox":true})).contains("dangerouslyDisableSandbox"));
        assert_eq!(detalle_permiso(&json!({"command":"ls","description":"lista"})), "ls");
    }
}
