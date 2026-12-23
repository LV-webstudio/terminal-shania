// © 2026 Shania Webstudio
// SPDX-License-Identifier: GPL-3.0-only
//! Troceo del texto de la respuesta en prosa y bloques de código, y ajuste de líneas.

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

#[derive(Debug, Clone, PartialEq)]
pub enum Segmento {
    Prosa(String),
    Codigo { lenguaje: String, codigo: String, cerrado: bool },
}

/// Separa por vallas ``` (también funciona con un bloque aún abierto mientras llega el streaming).
pub fn segmentar(texto: &str) -> Vec<Segmento> {
    let mut out = Vec::new();
    let mut prosa = String::new();
    let mut codigo: Option<(String, String)> = None;
    for linea in texto.split('\n') {
        let recortada = linea.trim_start();
        if let Some(resto) = recortada.strip_prefix("```") {
            match codigo.take() {
                None => {
                    if !prosa.is_empty() {
                        out.push(Segmento::Prosa(prosa.trim_end_matches('\n').to_owned()));
                        prosa.clear();
                    }
                    codigo = Some((resto.trim().to_owned(), String::new()));
                }
                Some((lenguaje, c)) => {
                    out.push(Segmento::Codigo {
                        lenguaje,
                        codigo: c.strip_suffix('\n').unwrap_or(&c).to_owned(),
                        cerrado: true,
                    });
                }
            }
            continue;
        }
        match codigo.as_mut() {
            Some((_, c)) => {
                c.push_str(linea);
                c.push('\n');
            }
            None => {
                prosa.push_str(linea);
                prosa.push('\n');
            }
        }
    }
    if let Some((lenguaje, c)) = codigo {
        out.push(Segmento::Codigo { lenguaje, codigo: c.strip_suffix('\n').unwrap_or(&c).to_owned(), cerrado: false });
    }
    let p = prosa.trim_end_matches('\n');
    if !p.is_empty() {
        out.push(Segmento::Prosa(p.to_owned()));
    }
    out
}

/// Ajusta una línea a `ancho` columnas, cortando por espacios cuando se puede.
pub fn envolver(linea: &str, ancho: usize) -> Vec<String> {
    let ancho = ancho.max(1);
    if linea.width() <= ancho {
        return vec![linea.to_owned()];
    }
    let mut out = Vec::new();
    let mut actual = String::new();
    let mut w = 0usize;
    for palabra in linea.split_inclusive(' ') {
        let pw = palabra.width();
        if w + pw > ancho && w > 0 {
            out.push(actual.trim_end().to_owned());
            actual.clear();
            w = 0;
        }
        if pw > ancho {
            for ch in palabra.chars() {
                let cw = ch.width().unwrap_or(0);
                if w + cw > ancho {
                    out.push(std::mem::take(&mut actual));
                    w = 0;
                }
                actual.push(ch);
                w += cw;
            }
        } else {
            actual.push_str(palabra);
            w += pw;
        }
    }
    if !actual.is_empty() {
        out.push(actual.trim_end().to_owned());
    }
    out
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn prosa_y_codigo() {
        let s = segmentar("hola\n\n```bash\necho hola\n```\nfin");
        assert_eq!(
            s,
            vec![
                Segmento::Prosa("hola".into()),
                Segmento::Codigo { lenguaje: "bash".into(), codigo: "echo hola".into(), cerrado: true },
                Segmento::Prosa("fin".into()),
            ]
        );
    }

    #[test]
    fn bloque_abierto_en_streaming() {
        let s = segmentar("mira:\n```rust\nfn main() {");
        assert_eq!(s[1], Segmento::Codigo { lenguaje: "rust".into(), codigo: "fn main() {".into(), cerrado: false });
    }

    #[test]
    fn envolver_respeta_ancho() {
        let l = envolver("uno dos tres cuatro cinco", 9);
        assert!(l.iter().all(|x| x.width() <= 9), "{l:?}");
        assert_eq!(l.join(" "), "uno dos tres cuatro cinco");
        assert_eq!(envolver("abcdefghij", 4), vec!["abcd", "efgh", "ij"]);
    }
}
