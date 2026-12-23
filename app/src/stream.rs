// © 2026 Shania Webstudio
// SPDX-License-Identifier: GPL-3.0-only
//! Parseo del flujo `--output-format stream-json` del binario oficial `claude`.
//! Solo se lee lo que llega en el flujo; si un campo no viene, queda en `None`.

use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq)]
pub enum Evento {
    /// `system/init`: datos de la sesión.
    Init {
        modelo: Option<String>,
        version: Option<String>,
        modo_permisos: Option<String>,
        sesion: Option<String>,
    },
    /// `stream_event/message_start`.
    InicioMensaje {
        id: Option<String>,
        modelo: Option<String>,
        /// Tokens de entrada + caché del mensaje (lo que ocupa el contexto).
        contexto: Option<u64>,
        subagente: bool,
    },
    /// `stream_event/content_block_start`.
    InicioBloque { tipo: TipoBloque, subagente: bool },
    /// `stream_event/content_block_delta` con `text_delta`.
    TextoDelta { texto: String, subagente: bool },
    /// `stream_event/message_delta`: tokens de salida en curso.
    SalidaParcial { tokens_salida: Option<u64>, subagente: bool },
    /// Mensaje `assistant` completo.
    Asistente {
        id: Option<String>,
        modelo: Option<String>,
        bloques: Vec<Bloque>,
        subagente: bool,
    },
    /// `rate_limit_event`: ventanas de uso tal como llegan.
    Limites(Vec<Ventana>),
    /// `system/api_retry`.
    Reintento { detalle: String },
    /// `result`.
    Resultado(Resultado),
    /// Cualquier otra cosa (hooks, estado, etc.).
    Ignorado,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TipoBloque {
    Texto,
    Pensamiento,
    Herramienta(String),
    Otro,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Bloque {
    Texto(String),
    Herramienta { nombre: String, resumen: String },
    Pensamiento,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ventana {
    pub nombre: String,
    pub utilizacion: Option<f64>,
    pub reinicio: Option<i64>,
    pub estado: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Uso {
    pub entrada: u64,
    pub salida: u64,
    pub cache_lectura: u64,
    pub cache_creacion: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Denegacion {
    pub herramienta: String,
    pub detalle: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Resultado {
    pub exito: bool,
    pub subtipo: Option<String>,
    pub coste_usd: Option<f64>,
    pub uso: Option<Uso>,
    pub ventana_contexto: Option<u64>,
    pub denegaciones: Vec<Denegacion>,
    pub duracion_ms: Option<u64>,
    pub error: Option<String>,
}

fn s(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).map(str::to_owned)
}
fn n(v: &Value, k: &str) -> Option<u64> {
    v.get(k).and_then(Value::as_u64)
}
fn es_subagente(v: &Value) -> bool {
    v.get("parent_tool_use_id").map_or(false, |p| !p.is_null())
}

fn uso(v: &Value) -> Option<Uso> {
    let u = v.as_object()?;
    let g = |k: &str| u.get(k).and_then(Value::as_u64).unwrap_or(0);
    Some(Uso {
        entrada: g("input_tokens"),
        salida: g("output_tokens"),
        cache_lectura: g("cache_read_input_tokens"),
        cache_creacion: g("cache_creation_input_tokens"),
    })
}

/// Resumen corto de la entrada de una herramienta (comando, ruta o patrón).
fn resumen_herramienta(input: &Value) -> String {
    for k in ["command", "file_path", "path", "pattern", "url", "description", "prompt"] {
        if let Some(t) = input.get(k).and_then(Value::as_str) {
            let linea = t.lines().next().unwrap_or("");
            let corto: String = linea.chars().take(80).collect();
            return if corto.len() < linea.len() { format!("{corto}…") } else { corto };
        }
    }
    String::new()
}

/// Parsea una línea del flujo. Error solo si no es JSON.
pub fn parsear_linea(linea: &str) -> Result<Evento, String> {
    let linea = linea.trim();
    if linea.is_empty() {
        return Ok(Evento::Ignorado);
    }
    let v: Value = serde_json::from_str(linea).map_err(|e| format!("JSON no válido: {e}"))?;
    let sub = es_subagente(&v);
    Ok(match v.get("type").and_then(Value::as_str) {
        Some("system") => match v.get("subtype").and_then(Value::as_str) {
            Some("init") => Evento::Init {
                modelo: s(&v, "model"),
                version: s(&v, "claude_code_version"),
                modo_permisos: s(&v, "permissionMode"),
                sesion: s(&v, "session_id"),
            },
            Some("api_retry") => {
                let intento = n(&v, "attempt").map(|a| format!("intento {a}")).unwrap_or_default();
                let err = s(&v, "error").unwrap_or_default();
                Evento::Reintento { detalle: format!("{intento} {err}").trim().to_owned() }
            }
            _ => Evento::Ignorado,
        },
        Some("stream_event") => {
            let e = v.get("event").cloned().unwrap_or(Value::Null);
            match e.get("type").and_then(Value::as_str) {
                Some("message_start") => {
                    let m = e.get("message").cloned().unwrap_or(Value::Null);
                    let contexto = m
                        .get("usage")
                        .and_then(uso)
                        .map(|u| u.entrada + u.cache_lectura + u.cache_creacion);
                    Evento::InicioMensaje { id: s(&m, "id"), modelo: s(&m, "model"), contexto, subagente: sub }
                }
                Some("content_block_start") => {
                    let b = e.get("content_block").cloned().unwrap_or(Value::Null);
                    let tipo = match b.get("type").and_then(Value::as_str) {
                        Some("text") => TipoBloque::Texto,
                        Some("thinking") | Some("redacted_thinking") => TipoBloque::Pensamiento,
                        Some("tool_use") | Some("server_tool_use") => {
                            TipoBloque::Herramienta(s(&b, "name").unwrap_or_default())
                        }
                        _ => TipoBloque::Otro,
                    };
                    Evento::InicioBloque { tipo, subagente: sub }
                }
                Some("content_block_delta") => {
                    let d = e.get("delta").cloned().unwrap_or(Value::Null);
                    match d.get("type").and_then(Value::as_str) {
                        Some("text_delta") => Evento::TextoDelta {
                            texto: s(&d, "text").unwrap_or_default(),
                            subagente: sub,
                        },
                        _ => Evento::Ignorado,
                    }
                }
                Some("message_delta") => Evento::SalidaParcial {
                    tokens_salida: e.get("usage").and_then(|u| n(u, "output_tokens")),
                    subagente: sub,
                },
                _ => Evento::Ignorado,
            }
        }
        Some("assistant") => {
            let m = v.get("message").cloned().unwrap_or(Value::Null);
            let bloques = m
                .get("content")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|b| match b.get("type").and_then(Value::as_str) {
                            Some("text") => Some(Bloque::Texto(s(b, "text").unwrap_or_default())),
                            Some("tool_use") | Some("server_tool_use") => Some(Bloque::Herramienta {
                                nombre: s(b, "name").unwrap_or_default(),
                                resumen: resumen_herramienta(b.get("input").unwrap_or(&Value::Null)),
                            }),
                            Some("thinking") | Some("redacted_thinking") => Some(Bloque::Pensamiento),
                            _ => None,
                        })
                        .collect()
                })
                .unwrap_or_default();
            Evento::Asistente { id: s(&m, "id"), modelo: s(&m, "model"), bloques, subagente: sub }
        }
        Some("rate_limit_event") => {
            let info = v.get("rate_limit_info").cloned().unwrap_or(Value::Null);
            let mut ventanas = Vec::new();
            if let Some(obj) = info.get("unifiedWindows").and_then(Value::as_object) {
                for (nombre, w) in obj {
                    ventanas.push(Ventana {
                        nombre: nombre.clone(),
                        utilizacion: w.get("utilization").and_then(Value::as_f64),
                        reinicio: w.get("resetsAt").and_then(Value::as_i64),
                        estado: s(w, "status"),
                    });
                }
            } else if let Some(t) = s(&info, "rateLimitType") {
                ventanas.push(Ventana {
                    nombre: t,
                    utilizacion: info.get("utilization").and_then(Value::as_f64),
                    reinicio: info.get("resetsAt").and_then(Value::as_i64),
                    estado: s(&info, "status"),
                });
            }
            Evento::Limites(ventanas)
        }
        Some("result") => {
            let subtipo = s(&v, "subtype");
            let es_error = v.get("is_error").and_then(Value::as_bool).unwrap_or(false);
            let exito = subtipo.as_deref() == Some("success") && !es_error;
            let ventana_contexto = v
                .get("modelUsage")
                .and_then(Value::as_object)
                .and_then(|m| m.values().filter_map(|x| n(x, "contextWindow")).max());
            let denegaciones = v
                .get("permission_denials")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .map(|d| Denegacion {
                            herramienta: s(d, "tool_name").unwrap_or_else(|| "¿?".into()),
                            detalle: resumen_herramienta(d.get("tool_input").unwrap_or(&Value::Null)),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let error = if exito {
                None
            } else {
                s(&v, "result")
                    .or_else(|| v.get("errors").map(|e| e.to_string()))
                    .or_else(|| subtipo.clone())
            };
            Evento::Resultado(Resultado {
                exito,
                subtipo,
                coste_usd: v.get("total_cost_usd").and_then(Value::as_f64),
                uso: v.get("usage").and_then(uso),
                ventana_contexto,
                denegaciones,
                duracion_ms: n(&v, "duration_ms"),
                error,
            })
        }
        _ => Evento::Ignorado,
    })
}

/// Línea JSON (sin salto) para mandar un mensaje del usuario por `--input-format stream-json`.
pub fn mensaje_usuario(texto: &str) -> String {
    json!({"type": "user", "message": {"role": "user", "content": texto}}).to_string()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const EJEMPLO: &str = include_str!("../tests/datos/ejemplo.jsonl");

    fn eventos() -> Vec<Evento> {
        EJEMPLO.lines().map(|l| parsear_linea(l).expect("línea válida")).collect()
    }

    #[test]
    fn init_trae_modelo_y_version() {
        let ev = eventos();
        assert!(ev.contains(&Evento::Init {
            modelo: Some("claude-haiku-5-5".into()),
            version: Some("2.1.353".into()),
            modo_permisos: Some("default".into()),
            sesion: Some("00000000-0000-0000-0000-000000000001".into()),
        }));
    }

    #[test]
    fn deltas_de_texto_se_unen() {
        let texto: String = eventos()
            .into_iter()
            .filter_map(|e| match e {
                Evento::TextoDelta { texto, subagente: false } => Some(texto),
                _ => None,
            })
            .collect();
        assert_eq!(texto, "hola\n\n```bash\necho hola\n```");
    }

    #[test]
    fn contexto_del_message_start() {
        let c = eventos().into_iter().find_map(|e| match e {
            Evento::InicioMensaje { contexto, .. } => contexto,
            _ => None,
        });
        assert_eq!(c, Some(2 + 12025 + 22998));
    }

    #[test]
    fn herramienta_y_subagente() {
        let ev = eventos();
        assert!(ev.iter().any(|e| matches!(e,
            Evento::Asistente { bloques, subagente: false, .. }
                if bloques.contains(&Bloque::Herramienta { nombre: "Bash".into(), resumen: "rm -rf /tmp/x".into() }))));
        assert!(ev.iter().any(|e| matches!(e, Evento::Asistente { subagente: true, .. })));
    }

    #[test]
    fn limites_del_flujo() {
        let l = eventos().into_iter().find_map(|e| match e {
            Evento::Limites(v) => Some(v),
            _ => None,
        });
        let l = l.expect("hay rate_limit_event");
        let cinco = l.iter().find(|v| v.nombre == "five_hour").unwrap();
        assert_eq!(cinco.utilizacion, Some(0.25));
        assert_eq!(l.len(), 2);
    }

    #[test]
    fn resultado_con_denegacion() {
        let r = eventos().into_iter().find_map(|e| match e {
            Evento::Resultado(r) => Some(r),
            _ => None,
        });
        let r = r.expect("hay result");
        assert!(r.exito);
        assert_eq!(r.coste_usd, Some(0.00478105));
        assert_eq!(r.ventana_contexto, Some(1_000_000));
        assert_eq!(r.uso.as_ref().unwrap().salida, 122);
        assert_eq!(r.denegaciones, vec![Denegacion { herramienta: "Bash".into(), detalle: "rm -rf /tmp/x".into() }]);
    }

    #[test]
    fn resultado_con_error() {
        let ev = parsear_linea(r#"{"type":"result","subtype":"error_max_turns","is_error":true}"#).unwrap();
        match ev {
            Evento::Resultado(r) => {
                assert!(!r.exito);
                assert_eq!(r.error.as_deref(), Some("error_max_turns"));
            }
            otro => panic!("esperaba Resultado, llegó {otro:?}"),
        }
    }

    #[test]
    fn lineas_raras() {
        assert_eq!(parsear_linea("").unwrap(), Evento::Ignorado);
        assert_eq!(parsear_linea(r#"{"type":"desconocido"}"#).unwrap(), Evento::Ignorado);
        assert!(parsear_linea("esto no es json").is_err());
    }

    #[test]
    fn mensaje_de_usuario_es_json_valido() {
        let m = mensaje_usuario("hola \"comillas\"\nsalto");
        let v: Value = serde_json::from_str(&m).unwrap();
        assert_eq!(v["type"], "user");
        assert_eq!(v["message"]["content"], "hola \"comillas\"\nsalto");
        assert!(!m.contains('\n'));
    }
}
