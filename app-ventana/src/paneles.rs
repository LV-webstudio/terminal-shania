// © 2026 Shania Webstudio
// SPDX-License-Identifier: GPL-3.0-only
//! Sesiones guardadas de claude y tablero de la Telaraña. Solo lectura.

use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::{json, Value};

/// Una sesión escrita hace menos de esto puede seguir abierta en otra ventana.
const EN_USO_SEG: u64 = 600;

pub struct Sesion {
    pub id: String,
    pub carpeta: String,
    pub titulo: String,
    pub hace: u64,
    ruta: PathBuf,
}

impl Sesion {
    pub fn en_uso(&self) -> bool {
        self.hace < EN_USO_SEG
    }
    pub fn a_json(&self) -> Value {
        json!({"id":self.id,"carpeta":self.carpeta,"titulo":self.titulo,"hace":self.hace,"en_uso":self.en_uso()})
    }
}

fn lineas_json(r: impl Read) -> impl Iterator<Item = Value> {
    BufReader::new(r).split(b'\n').map_while(Result::ok).filter_map(|l| serde_json::from_slice(&l).ok())
}

/// Lo que escribió una persona o contestó claude; nada de subagentes, resultados de herramientas ni avisos internos.
fn mensaje(v: &Value) -> Option<(&'static str, String)> {
    let quien = match v["type"].as_str()? {
        "user" => "u",
        "assistant" => "a",
        _ => return None,
    };
    if v["isSidechain"] == true || v["isMeta"] == true {
        return None;
    }
    let c = &v["message"]["content"];
    let texto = match c.as_str() {
        Some(s) => s.to_string(),
        None => c.as_array()?.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n"),
    };
    let t = texto.trim();
    (!t.is_empty() && !(quien == "u" && t.starts_with('<'))).then(|| (quien, t.to_string()))
}

fn corto(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect()
}

/// Carpeta y título mirando solo el principio y el final: estos ficheros pueden ser enormes.
fn leer(ruta: &Path) -> Option<(String, String)> {
    let mut f = File::open(ruta).ok()?;
    let largo = f.metadata().ok()?.len();
    let cabeza: Vec<Value> = lineas_json((&mut f).take(256 * 1024)).collect();
    f.seek(SeekFrom::Start(largo.saturating_sub(256 * 1024))).ok()?;
    let cola: Vec<Value> = lineas_json(f).collect();
    let carpeta = cabeza.iter().chain(&cola).find_map(|v| v["cwd"].as_str())?.to_string();
    let de_cola = |campo: &str| cola.iter().rev().find_map(|v| v[campo].as_str());
    let titulo = de_cola("customTitle")
        .or_else(|| de_cola("aiTitle"))
        .or_else(|| de_cola("lastPrompt"))
        .map(corto)
        .or_else(|| cabeza.iter().filter_map(mensaje).find(|m| m.0 == "u").map(|m| corto(&m.1)))?;
    Some((carpeta, titulo))
}

fn es_id(s: &str) -> bool {
    s.split('-').map(str::len).eq([8, 4, 4, 4, 12]) && s.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// Ficheros de sesión de `proyectos/*/`, el más reciente primero.
fn ficheros(proyectos: &Path) -> Vec<(u64, String, PathBuf)> {
    let mut v = Vec::new();
    for dir in std::fs::read_dir(proyectos).into_iter().flatten().flatten() {
        // Las carpetas temporales son de pruebas, no sesiones que retomar.
        if ["-private-tmp", "-private-var-folders"].iter().any(|p| dir.file_name().to_string_lossy().starts_with(p)) {
            continue;
        }
        for f in std::fs::read_dir(dir.path()).into_iter().flatten().flatten() {
            let ruta = f.path();
            let id = ruta.file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_string();
            if ruta.extension().is_none_or(|e| e != "jsonl") || !es_id(&id) {
                continue;
            }
            let Ok(m) = f.metadata().and_then(|m| m.modified()) else { continue };
            let hace = SystemTime::now().duration_since(m).map(|d| d.as_secs()).unwrap_or(0);
            v.push((hace, id, ruta));
        }
    }
    v.sort();
    v
}

/// La carpeta personal: `HOME` en Unix; en Windows no suele estar y manda `USERPROFILE`.
pub fn casa() -> String {
    std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_default()
}

fn sesion((hace, id, ruta): (u64, String, PathBuf)) -> Option<Sesion> {
    let (carpeta, titulo) = leer(&ruta)?;
    Some(Sesion { id, carpeta, titulo, hace, ruta })
}

pub fn proyectos() -> PathBuf {
    let base = std::env::var("CLAUDE_CONFIG_DIR").unwrap_or_else(|_| format!("{}/.claude", casa()));
    Path::new(&base).join("projects")
}

pub fn recientes(proyectos: &Path, n: usize) -> Vec<Sesion> {
    ficheros(proyectos).into_iter().filter_map(sesion).take(n).collect()
}

pub fn buscar(proyectos: &Path, id: &str) -> Option<Sesion> {
    ficheros(proyectos).into_iter().find(|f| f.1 == id).and_then(sesion)
}

/// Los últimos `n` mensajes, para enseñar de qué iba la sesión al retomarla.
pub fn historial(s: &Sesion, n: usize) -> Vec<Value> {
    let Ok(f) = File::open(&s.ruta) else { return Vec::new() };
    let mut v = std::collections::VecDeque::new();
    for (quien, texto) in lineas_json(f).filter_map(|v| mensaje(&v)) {
        v.push_back(json!({"quien":quien,"texto":texto}));
        if v.len() > n {
            v.pop_front();
        }
    }
    v.into()
}

pub fn carpeta_telarana() -> PathBuf {
    std::env::var("TELARANA").unwrap_or_else(|_| String::new()).into()
}

fn con_extension(dir: PathBuf, ext: &str) -> Option<Vec<PathBuf>> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|f| f.path()).collect();
    v.retain(|p| p.extension().is_some_and(|e| e == ext) && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')));
    v.sort();
    // Tope: una carpeta que crezca sin control no puede llenar la ventana.
    v.retain(|p| p.metadata().is_ok_and(|m| m.len() <= 64 * 1024));
    v.truncate(100);
    Some(v)
}

/// Las esperas pendientes y los avisos. `None` si la carpeta no está (disco sin montar).
pub fn telarana(dir: &Path) -> Option<Value> {
    let esperas: Vec<Value> = con_extension(dir.join("espera/pendiente"), "json")?
        .iter()
        .filter_map(|p| {
            let v: Value = serde_json::from_slice(&std::fs::read(p).ok()?).ok()?;
            let quien = p.file_stem()?.to_str()?.split('-').next()?.to_string();
            Some(json!({"quien":quien,"tipo":v["tipo"],"que":v["que"],"detalle":v["detalle"]}))
        })
        .collect();
    let avisos: Vec<Value> = con_extension(dir.join("mensajes"), "md")
        .unwrap_or_default()
        .iter()
        .filter_map(|p| {
            let texto = std::fs::read_to_string(p).ok()?;
            let quien = p.file_stem()?.to_str()?.split('-').next()?.to_string();
            let titulo = texto.lines().next()?.trim_start_matches('#').trim().to_string();
            Some(json!({"quien":quien,"titulo":titulo,"detalle":texto}))
        })
        .collect();
    Some(json!({"esperas":esperas,"avisos":avisos}))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// A mano: `cargo test --release reales -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn reales() {
        let t = std::time::Instant::now();
        for s in recientes(&proyectos(), 20) {
            println!("{} | {} | {} | en uso {} | {} mensajes", s.hace, s.carpeta, s.titulo, s.en_uso(), historial(&s, 40).len());
        }
        let v = telarana(&carpeta_telarana()).unwrap();
        println!("telaraña {} esperas {} avisos; {:?}", v["esperas"].as_array().unwrap().len(), v["avisos"].as_array().unwrap().len(), t.elapsed());
    }

    #[test]
    fn lista_y_retoma_con_datos_sinteticos() {
        let base = std::env::temp_dir().join(format!("terminal-paneles-{}", std::process::id()));
        let dir = base.join("-casa-x");
        std::fs::create_dir_all(&dir).unwrap();
        let id = "00000000-0000-0000-0000-000000000001";
        let lineas = [
            r#"{"type":"user","cwd":"/casa/x","message":{"content":"<system-reminder>interno</system-reminder>"}}"#,
            r#"{"type":"user","cwd":"/casa/x","message":{"content":"hola"}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash"},{"type":"text","text":"qué tal"}]}}"#,
            r#"{"type":"assistant","isSidechain":true,"message":{"content":[{"type":"text","text":"subagente"}]}}"#,
            r#"{"type":"last-prompt","lastPrompt":"hola   otra\nvez"}"#,
        ];
        std::fs::write(dir.join(format!("{id}.jsonl")), lineas.join("\n")).unwrap();
        std::fs::write(dir.join("notas.jsonl"), "no es una sesión").unwrap();
        let v = recientes(&base, 10);
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].carpeta.as_str(), v[0].titulo.as_str()), ("/casa/x", "hola otra vez"));
        assert!(v[0].en_uso());
        let h = historial(buscar(&base, id).as_ref().unwrap(), 10);
        assert_eq!(h, vec![json!({"quien":"u","texto":"hola"}), json!({"quien":"a","texto":"qué tal"})]);
        assert!(buscar(&base, "../../etc").is_none());
        assert!(telarana(&base).is_none());
        std::fs::remove_dir_all(base).unwrap();
    }
}
