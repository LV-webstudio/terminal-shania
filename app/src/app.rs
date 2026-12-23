// © 2026 Shania Webstudio
// SPDX-License-Identifier: GPL-3.0-only
//! Estado de la conversación y del panel. Todo lo del panel sale del flujo de `claude`.

use std::collections::HashSet;

use crate::stream::{Bloque, Evento, TipoBloque, Uso, Ventana};

#[derive(Debug, Clone, PartialEq)]
pub enum Entrada {
    Usuario(String),
    Asistente { texto: String, subagente: bool },
    Herramienta { nombre: String, resumen: String, subagente: bool },
    Denegado { herramienta: String, detalle: String },
    Sistema(String),
    Error(String),
}

#[derive(Debug, Default)]
pub struct Panel {
    pub modelo: Option<String>,
    pub version: Option<String>,
    pub modo_permisos: Option<String>,
    pub sesion: Option<String>,
    /// Suma de `usage` de cada `result` de la sesión.
    pub acumulado: Uso,
    pub ultimo: Option<Uso>,
    /// `total_cost_usd` del último `result`, tal cual.
    pub coste_ultimo: Option<f64>,
    pub contexto_usado: Option<u64>,
    pub ventana_contexto: Option<u64>,
    pub salida_en_curso: Option<u64>,
    pub limites: Vec<Ventana>,
    pub turnos: u32,
    pub denegaciones: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Estado {
    Listo,
    Esperando,
    Pensando,
    Escribiendo,
    Herramienta,
    Cerrado,
}

pub struct App {
    pub entradas: Vec<Entrada>,
    pub entrada: String,
    pub tema: usize,
    pub panel: Panel,
    pub estado: Estado,
    /// Líneas desplazadas hacia arriba desde el final.
    pub desplazamiento: u16,
    pub salir: bool,
    transmitidos: HashSet<String>,
    escribiendo_bloque: bool,
}

impl App {
    pub fn nueva() -> Self {
        App {
            entradas: vec![Entrada::Sistema(
                "Terminal Shania · envuelve el binario oficial «claude» con tu sesión. F2 cambia el tema; Ctrl+C sale.".into(),
            )],
            entrada: String::new(),
            tema: 0,
            panel: Panel::default(),
            estado: Estado::Listo,
            desplazamiento: 0,
            salir: false,
            transmitidos: HashSet::new(),
            escribiendo_bloque: false,
        }
    }

    pub fn siguiente_tema(&mut self) {
        self.tema = (self.tema + 1) % crate::tema::TEMAS.len();
    }

    /// Prepara el envío: devuelve el texto si se puede mandar.
    pub fn tomar_entrada(&mut self) -> Option<String> {
        let t = self.entrada.trim().to_owned();
        if t.is_empty() || matches!(self.estado, Estado::Cerrado) {
            return None;
        }
        self.entrada.clear();
        self.entradas.push(Entrada::Usuario(t.clone()));
        self.estado = Estado::Esperando;
        self.desplazamiento = 0;
        Some(t)
    }

    fn texto_asistente(&mut self, delta: &str) {
        if self.escribiendo_bloque {
            if let Some(Entrada::Asistente { texto, subagente: false }) = self.entradas.last_mut() {
                texto.push_str(delta);
                return;
            }
        }
        self.entradas.push(Entrada::Asistente { texto: delta.to_owned(), subagente: false });
        self.escribiendo_bloque = true;
    }

    pub fn aplicar(&mut self, ev: Evento) {
        match ev {
            Evento::Init { modelo, version, modo_permisos, sesion } => {
                self.panel.modelo = modelo.or(self.panel.modelo.take());
                self.panel.version = version;
                self.panel.modo_permisos = modo_permisos;
                self.panel.sesion = sesion;
            }
            Evento::InicioMensaje { id, modelo, contexto, subagente } => {
                if subagente {
                    return;
                }
                if let Some(id) = id {
                    self.transmitidos.insert(id);
                }
                if modelo.is_some() {
                    self.panel.modelo = modelo;
                }
                if contexto.is_some() {
                    self.panel.contexto_usado = contexto;
                }
                self.panel.salida_en_curso = None;
            }
            Evento::InicioBloque { tipo, subagente: false } => {
                self.escribiendo_bloque = false;
                self.estado = match tipo {
                    TipoBloque::Texto => {
                        self.texto_asistente("");
                        Estado::Escribiendo
                    }
                    TipoBloque::Pensamiento => Estado::Pensando,
                    TipoBloque::Herramienta(_) => Estado::Herramienta,
                    TipoBloque::Otro => self.estado,
                };
            }
            Evento::InicioBloque { .. } => {}
            Evento::TextoDelta { texto, subagente: false } => {
                self.estado = Estado::Escribiendo;
                self.texto_asistente(&texto);
            }
            Evento::TextoDelta { .. } => {}
            Evento::SalidaParcial { tokens_salida, subagente: false } => {
                if tokens_salida.is_some() {
                    self.panel.salida_en_curso = tokens_salida;
                }
            }
            Evento::SalidaParcial { .. } => {}
            Evento::Asistente { id, modelo, bloques, subagente } => {
                let ya_transmitido = !subagente && id.as_ref().map_or(false, |i| self.transmitidos.contains(i));
                if !subagente && modelo.is_some() {
                    self.panel.modelo = modelo;
                }
                for b in bloques {
                    match b {
                        Bloque::Texto(t) if !ya_transmitido && !t.is_empty() => {
                            self.entradas.push(Entrada::Asistente { texto: t, subagente });
                        }
                        Bloque::Herramienta { nombre, resumen } => {
                            self.entradas.push(Entrada::Herramienta { nombre, resumen, subagente });
                        }
                        _ => {}
                    }
                }
                self.escribiendo_bloque = false;
            }
            Evento::Limites(v) => {
                for w in v {
                    match self.panel.limites.iter_mut().find(|x| x.nombre == w.nombre) {
                        Some(x) => *x = w,
                        None => self.panel.limites.push(w),
                    }
                }
            }
            Evento::Reintento { detalle } => {
                self.entradas.push(Entrada::Sistema(format!("Reintentando la petición… {detalle}")));
            }
            Evento::Resultado(r) => {
                self.estado = Estado::Listo;
                self.escribiendo_bloque = false;
                self.panel.turnos += 1;
                self.panel.salida_en_curso = None;
                if let Some(u) = &r.uso {
                    let a = &mut self.panel.acumulado;
                    a.entrada += u.entrada;
                    a.salida += u.salida;
                    a.cache_lectura += u.cache_lectura;
                    a.cache_creacion += u.cache_creacion;
                }
                self.panel.ultimo = r.uso;
                if r.coste_usd.is_some() {
                    self.panel.coste_ultimo = r.coste_usd;
                }
                if r.ventana_contexto.is_some() {
                    self.panel.ventana_contexto = r.ventana_contexto;
                }
                for d in r.denegaciones {
                    self.panel.denegaciones += 1;
                    self.entradas.push(Entrada::Denegado { herramienta: d.herramienta, detalle: d.detalle });
                }
                if let Some(e) = r.error {
                    self.entradas.push(Entrada::Error(format!("La respuesta terminó con error: {e}")));
                }
            }
            Evento::Ignorado => {}
        }
    }

    pub fn proceso_cerrado(&mut self, motivo: &str) {
        self.estado = Estado::Cerrado;
        self.entradas.push(Entrada::Error(format!("El proceso «claude» se ha cerrado: {motivo}")));
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::stream::parsear_linea;

    #[test]
    fn aplicar_ejemplo_sin_duplicar_texto() {
        let mut app = App::nueva();
        app.entrada = "hola".into();
        assert_eq!(app.tomar_entrada().as_deref(), Some("hola"));
        for l in include_str!("../tests/datos/ejemplo.jsonl").lines() {
            app.aplicar(parsear_linea(l).unwrap());
        }
        let textos: Vec<_> = app
            .entradas
            .iter()
            .filter_map(|e| match e {
                Entrada::Asistente { texto, subagente: false } => Some(texto.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(textos, vec!["hola\n\n```bash\necho hola\n```"]);
        assert!(app.entradas.contains(&Entrada::Denegado { herramienta: "Bash".into(), detalle: "rm -rf /tmp/x".into() }));
        assert!(app.entradas.iter().any(|e| matches!(e, Entrada::Asistente { subagente: true, .. })));
        assert_eq!(app.estado, Estado::Listo);
        assert_eq!(app.panel.modelo.as_deref(), Some("claude-haiku-5-5"));
        assert_eq!(app.panel.acumulado.salida, 122);
        assert_eq!(app.panel.contexto_usado, Some(35025));
        assert_eq!(app.panel.ventana_contexto, Some(1_000_000));
        assert_eq!(app.panel.limites.len(), 2);
    }

    #[test]
    fn tema_da_la_vuelta() {
        let mut app = App::nueva();
        app.siguiente_tema();
        app.siguiente_tema();
        app.siguiente_tema();
        assert_eq!(app.tema, 0);
    }
}
