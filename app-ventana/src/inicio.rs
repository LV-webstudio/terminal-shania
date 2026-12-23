// © 2026 Shania Webstudio
// SPDX-License-Identifier: GPL-3.0-only
//! Primer arranque: rutas de `claude` y de trabajo, e inicio de sesión con el propio `claude auth`.
//! No se leen credenciales: de `auth status` solo se mira si hay sesión.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::RwLock;

use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

#[derive(Default, Clone)]
pub struct Ajustes {
    pub claude: Option<String>,
    pub carpeta: Option<String>,
}

static AJUSTES: RwLock<Ajustes> = RwLock::new(Ajustes { claude: None, carpeta: None });

pub fn ajustes() -> Ajustes {
    AJUSTES.read().unwrap().clone()
}

fn fichero(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_config_dir().map(|d| d.join("ajustes.json")).map_err(|e| e.to_string())
}

fn leer(texto: &str) -> Ajustes {
    let v: Value = serde_json::from_str(texto).unwrap_or_default();
    let campo = |k: &str| v[k].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
    Ajustes { claude: campo("claude"), carpeta: campo("carpeta") }
}

pub fn cargar(app: &AppHandle) {
    if let Some(t) = fichero(app).ok().and_then(|f| std::fs::read_to_string(f).ok()) {
        *AJUSTES.write().unwrap() = leer(&t);
    }
}

pub fn guardado(app: &AppHandle) -> bool {
    fichero(app).is_ok_and(|f| f.exists())
}

/// Solo un programa que se llame `claude` (con o sin extensión): la interfaz no puede elegir otro.
pub fn es_claude(ruta: &str) -> bool {
    let p = Path::new(ruta);
    ruta == "claude" || (p.is_absolute() && p.is_file() && p.file_stem().is_some_and(|n| n == "claude"))
}

pub fn guardar(app: &AppHandle, claude: &str, carpeta: &str) -> Result<(), String> {
    if !es_claude(claude) {
        return Err("Esa ruta no es el programa claude.".into());
    }
    if !Path::new(carpeta).is_absolute() || !Path::new(carpeta).is_dir() {
        return Err("La carpeta de trabajo no existe o no es una ruta completa.".into());
    }
    let f = fichero(app)?;
    std::fs::create_dir_all(f.parent().ok_or("sin carpeta")?)
        .and_then(|_| std::fs::write(&f, json!({"claude": claude, "carpeta": carpeta}).to_string()))
        .map_err(|e| e.to_string())?;
    *AJUSTES.write().unwrap() = Ajustes { claude: Some(claude.into()), carpeta: Some(carpeta.into()) };
    Ok(())
}

/// En Windows, un programa de consola lanzado desde una app de ventana abriría la suya.
pub fn sin_consola(orden: &mut Command) {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(orden, 0x0800_0000); // CREATE_NO_WINDOW
    #[cfg(not(windows))]
    let _ = orden;
}

/// `None` si el programa no se puede ejecutar.
pub fn sesion_iniciada(claude: &str) -> Option<bool> {
    let mut orden = Command::new(claude);
    orden.args(["auth", "status"]).stdin(Stdio::null());
    sin_consola(&mut orden);
    let s = orden.output().ok()?;
    Some(serde_json::from_slice::<Value>(&s.stdout).ok().and_then(|v| v["loggedIn"].as_bool()).unwrap_or(false))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn los_ajustes_se_leen_y_lo_roto_se_ignora() {
        let a = leer(r#"{"claude":"/x/claude","carpeta":""}"#);
        assert_eq!((a.claude.as_deref(), a.carpeta), (Some("/x/claude"), None));
        assert!(leer("no es json").claude.is_none());
    }

    #[test]
    fn solo_se_acepta_el_programa_claude() {
        assert!(es_claude("claude"));
        for no in ["/bin/sh", "sh", "./claude", "/no/existe/claude"] {
            assert!(!es_claude(no), "{no}");
        }
    }
}
