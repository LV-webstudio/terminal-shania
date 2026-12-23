// © 2026 Shania Webstudio
// SPDX-License-Identifier: GPL-3.0-only
//! Terminal de verdad dentro de la ventana: el `claude` interactivo, sin modificar, en un pseudoterminal.
//! Los permisos, el aviso de confianza, las órdenes y los menús son los del propio claude.

use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use tauri::{AppHandle, Emitter, Manager};

struct Activo {
    /// `None` en Windows cuando el hijo ya ha terminado: soltarlo cierra la consola y acaba la lectura.
    maestro: Option<Box<dyn MasterPty + Send>>,
    entrada: Sender<Vec<u8>>,
    matar: Box<dyn ChildKiller + Send + Sync>,
    pid: Option<u32>,
    terminado: Arc<AtomicBool>,
    vuelta: u64,
}

/// En Unix `kill` de portable-pty manda solo SIGHUP: si no basta en 2 s, SIGKILL.
fn acabar(mut a: Activo) {
    let _ = a.matar.kill();
    #[cfg(unix)]
    if let Some(pid) = a.pid {
        let limite = Instant::now() + Duration::from_secs(2);
        while !a.terminado.load(Ordering::SeqCst) {
            if Instant::now() >= limite {
                unsafe { libc::kill(pid as i32, libc::SIGKILL) };
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
}

#[derive(Default)]
pub struct Pty {
    activo: Mutex<Option<Activo>>,
    vuelta: Mutex<u64>,
}

impl Pty {
    pub fn vivo(&self) -> bool {
        self.activo.lock().unwrap().is_some()
    }
    pub fn cerrar(&self) {
        // El cerrojo se suelta antes de esperar.
        let anterior = self.activo.lock().unwrap().take();
        if let Some(a) = anterior {
            acabar(a);
        }
    }
    pub fn escribir(&self, datos: Vec<u8>) {
        if let Some(a) = self.activo.lock().unwrap().as_ref() {
            let _ = a.entrada.send(datos);
        }
    }
    pub fn tamano(&self, cols: u16, filas: u16) {
        if let Some(a) = self.activo.lock().unwrap().as_ref() {
            if let Some(m) = &a.maestro {
                let _ = m.resize(medida(cols, filas));
            }
        }
    }
    fn es_actual(&self, vuelta: u64) -> bool {
        self.activo.lock().unwrap().as_ref().map(|a| a.vuelta) == Some(vuelta)
    }
}

fn medida(cols: u16, filas: u16) -> PtySize {
    PtySize { rows: filas.max(2), cols: cols.max(2), pixel_width: 0, pixel_height: 0 }
}

/// Lo que ya forma caracteres completos; el resto espera al siguiente trozo.
fn completo(pendiente: &mut Vec<u8>) -> String {
    let mut fin = pendiente.len();
    // Solo puede quedar a medias el último carácter (como mucho, 3 octetos de un carácter de 4).
    for atras in 1..=pendiente.len().min(3) {
        let b = pendiente[pendiente.len() - atras];
        if b & 0b1100_0000 == 0b1100_0000 {
            let largo = b.leading_ones() as usize;
            if largo > atras {
                fin = pendiente.len() - atras;
            }
            break;
        }
        if b & 0b1000_0000 == 0 {
            break;
        }
    }
    let texto = String::from_utf8_lossy(&pendiente[..fin]).into_owned();
    pendiente.drain(..fin);
    texto
}

/// Une varios PATH sin repetir y sin huecos; manda el primero.
#[cfg(unix)]
fn unir_rutas(listas: &[&str]) -> String {
    let mut vistas = std::collections::HashSet::new();
    listas.iter().flat_map(|l| l.split(':')).filter(|r| !r.is_empty() && vistas.insert(*r)).collect::<Vec<_>>().join(":")
}

/// Con `.local/bin` el PATH propio ya viene de un lanzador y manda; desde el Finder manda el de la consola,
/// para que lo del sistema no tape a lo instalado por el usuario.
#[cfg(unix)]
fn ordenar_rutas(propia: &str, consola: &str) -> String {
    let (primero, segundo) = if propia.contains(".local/bin") { (propia, consola) } else { (consola, propia) };
    unir_rutas(&[primero, segundo, "/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"])
}

/// Ejecuta `orden` y devuelve lo que escriba en una línea `<<…>>`. Si no llega antes de `limite` (un .zshrc que
/// espera, por ejemplo) la corta con todo su grupo: la sesión se abre igual, sin ese dato.
#[cfg(unix)]
fn leer_marcado(mut orden: std::process::Command, limite: std::time::Duration) -> Option<String> {
    use std::io::BufRead;
    use std::os::unix::process::CommandExt;
    orden.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
    // Sesión propia: sin terminal de control, un intérprete interactivo no puede quedar parado por ella.
    unsafe {
        orden.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut hijo = orden.spawn().ok()?;
    let salida = std::io::BufReader::new(hijo.stdout.take()?);
    let (envia, recibe) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for linea in salida.split(b'\n').map_while(Result::ok) {
            let linea = String::from_utf8_lossy(&linea);
            if let Some(dato) = linea.strip_prefix("<<").and_then(|l| l.strip_suffix(">>")) {
                let _ = envia.send(dato.to_owned());
                return;
            }
        }
    });
    let dato = recibe.recv_timeout(limite).ok();
    if dato.is_none() {
        unsafe { libc::kill(-(hijo.id() as libc::pid_t), libc::SIGKILL) };
    }
    std::thread::spawn(move || hijo.wait());
    dato
}

/// Una app abierta desde el Finder o por un lanzador no hereda el PATH del terminal; los hooks y las órdenes `!` lo necesitan.
/// `-i` carga también .zshrc (ahí está node) y las carpetas del sistema se añaden siempre.
#[cfg(unix)]
fn ruta_de_la_consola() -> Option<String> {
    let propia = std::env::var("PATH").unwrap_or_default();
    let mut zsh = std::process::Command::new("/bin/zsh");
    zsh.args(["-ilc", "printf '\\n<<%s>>\\n' \"$PATH\""]);
    let consola = leer_marcado(zsh, std::time::Duration::from_secs(5)).unwrap_or_default();
    Some(ordenar_rutas(&propia, &consola))
}

#[cfg(not(unix))]
fn ruta_de_la_consola() -> Option<String> {
    None
}

pub fn abrir(app: &AppHandle, bin: &str, args: &[String], carpeta: &str, cols: u16, filas: u16, cerrar_al_salir: bool) -> Result<(), String> {
    let pty = app.state::<Pty>();
    pty.cerrar();
    let par = native_pty_system().openpty(medida(cols, filas)).map_err(|e| e.to_string())?;
    let mut orden = CommandBuilder::new(bin);
    orden.args(args);
    orden.cwd(carpeta);
    // Si la app la abre otra sesión, la nueva no es «hija» suya.
    for v in ["CLAUDECODE", "CLAUDE_CODE_CHILD_SESSION", "CLAUDE_CODE_SESSION_ID", "CLAUDE_CODE_BRIDGE_SESSION_ID", "CLAUDE_CODE_MESSAGING_SOCKET", "CLAUDE_CODE_MESSAGING_TOKEN", "CLAUDE_PID"] {
        orden.env_remove(v);
    }
    orden.env("TERM", "xterm-256color");
    orden.env("COLORTERM", "truecolor");
    if std::env::var("LANG").is_err() {
        orden.env("LANG", "es_ES.UTF-8");
    }
    if let Some(p) = ruta_de_la_consola() {
        orden.env("PATH", p);
    }
    let mut hijo = par.slave.spawn_command(orden).map_err(|e| format!("No se pudo lanzar «{bin}»: {e}"))?;
    drop(par.slave);
    let mut salida = par.master.try_clone_reader().map_err(|e| e.to_string())?;
    let mut escritor = par.master.take_writer().map_err(|e| e.to_string())?;
    let (entrada, cola) = channel::<Vec<u8>>();
    let vuelta = {
        let mut n = pty.vuelta.lock().unwrap();
        *n += 1;
        *n
    };
    let terminado = Arc::new(AtomicBool::new(false));
    let nuevo = Activo { maestro: Some(par.master), entrada, matar: hijo.clone_killer(), pid: hijo.process_id(), terminado: terminado.clone(), vuelta };
    // Dos aperturas a la vez: la que se pisa no puede quedar oculta y viva.
    let pisado = pty.activo.lock().unwrap().replace(nuevo);
    // Se espera al hijo aparte: la salida puede seguir abierta por un nieto aunque claude ya no esté.
    let (fin, estado_final) = channel::<u32>();
    #[cfg(windows)]
    let de_espera = app.clone();
    thread::spawn(move || {
        let estado = hijo.wait().map(|e| e.exit_code()).unwrap_or(1);
        terminado.store(true, Ordering::SeqCst);
        let _ = fin.send(estado);
        // ConPTY no da fin de lectura al morir el hijo: hay que soltar la consola, fuera del cerrojo
        // porque al cerrarse vacía lo pendiente y quien lee también lo necesita.
        #[cfg(windows)]
        {
            let consola = de_espera.state::<Pty>().activo.lock().unwrap().as_mut().filter(|a| a.vuelta == vuelta).and_then(|a| a.maestro.take());
            drop(consola);
        }
    });
    // Se escribe aparte: un pegado grande no puede parar la ventana.
    thread::spawn(move || {
        for d in cola {
            if escritor.write_all(&d).and_then(|_| escritor.flush()).is_err() {
                break;
            }
        }
    });
    if let Some(a) = pisado {
        acabar(a);
    }
    let app = app.clone();
    let desde = Instant::now();
    thread::spawn(move || {
        let mut trozo = [0u8; 16 * 1024];
        let mut pendiente = Vec::new();
        while let Ok(n @ 1..) = salida.read(&mut trozo) {
            pendiente.extend_from_slice(&trozo[..n]);
            let texto = completo(&mut pendiente);
            if app.state::<Pty>().es_actual(vuelta) && !texto.is_empty() {
                let _ = app.emit("pty", texto);
            }
        }
        let estado = estado_final.recv().unwrap_or(1);
        let pty = app.state::<Pty>();
        if !pty.es_actual(vuelta) {
            return;
        }
        pty.activo.lock().unwrap().take();
        // Sesión de un lanzador que ya estaba en marcha (relevo): su ventana se va con ella. Si cae al arrancar, se queda el error.
        if cerrar_al_salir && desde.elapsed().as_secs() > 30 {
            app.exit(0);
        } else {
            let _ = app.emit("pty_fin", estado);
        }
    });
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::completo;

    #[cfg(unix)]
    #[test]
    fn la_consola_que_no_contesta_no_bloquea() {
        use super::leer_marcado;
        let sh = |guion: &str| {
            let mut c = std::process::Command::new("/bin/sh");
            c.args(["-c", guion]);
            c
        };
        let antes = std::time::Instant::now();
        assert_eq!(leer_marcado(sh("sleep 30; echo '<<tarde>>'"), std::time::Duration::from_millis(300)), None);
        assert!(antes.elapsed() < std::time::Duration::from_secs(5));
        // Contesta aunque el arranque escriba otras cosas y deje un proceso con la salida abierta.
        let ruta = leer_marcado(sh("echo hola; sleep 2 & echo '<</a:/b>>'"), std::time::Duration::from_secs(5));
        assert_eq!(ruta.as_deref(), Some("/a:/b"));
        assert_eq!(leer_marcado(sh("echo nada"), std::time::Duration::from_secs(5)), None);
    }

    #[test]
    fn un_caracter_partido_espera_al_siguiente_trozo() {
        let todo = "a·é⚙🕸".as_bytes();
        for corte in 0..=todo.len() {
            let mut p = todo[..corte].to_vec();
            let mut s = completo(&mut p);
            p.extend_from_slice(&todo[corte..]);
            s.push_str(&completo(&mut p));
            assert_eq!(s, "a·é⚙🕸", "corte {corte}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn el_path_se_une_sin_repetir_y_con_las_carpetas_del_sistema() {
        assert_eq!(super::unir_rutas(&["/a:/usr/bin", "", "/usr/bin::/b", "/usr/sbin:/a"]), "/a:/usr/bin:/b:/usr/sbin");
    }

    #[cfg(unix)]
    #[test]
    fn manda_el_path_del_lanzador_y_si_no_el_de_la_consola() {
        assert!(super::ordenar_rutas("/usr/bin", "/opt/homebrew/bin:/usr/bin").starts_with("/opt/homebrew/bin:/usr/bin"));
        assert!(super::ordenar_rutas("/h/.local/bin:/a", "/b").starts_with("/h/.local/bin:/a:/b"));
    }

    #[cfg(unix)]
    #[test]
    fn lo_que_ignora_sighup_muere_igual() {
        use super::*;
        let par = native_pty_system().openpty(medida(80, 24)).unwrap();
        let mut orden = CommandBuilder::new("/bin/sh");
        orden.args(["-c", "trap '' HUP; echo listo; while :; do sleep 1; done"]);
        let mut hijo = par.slave.spawn_command(orden).unwrap();
        let mut salida = par.master.try_clone_reader().unwrap();
        let mut visto = Vec::new();
        let mut trozo = [0u8; 64];
        while !visto.windows(5).any(|v| v == b"listo") {
            let n = salida.read(&mut trozo).unwrap();
            assert!(n > 0);
            visto.extend_from_slice(&trozo[..n]);
        }
        let terminado = Arc::new(AtomicBool::new(false));
        let a = Activo { entrada: channel().0, matar: hijo.clone_killer(), pid: hijo.process_id(), terminado: terminado.clone(), maestro: Some(par.master), vuelta: 1 };
        let espera = thread::spawn(move || {
            let e = hijo.wait().unwrap();
            terminado.store(true, Ordering::SeqCst);
            e
        });
        let desde = Instant::now();
        acabar(a);
        assert!(!espera.join().unwrap().success());
        assert!(desde.elapsed() >= Duration::from_secs(2));
    }
}
