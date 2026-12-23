// © 2026 Shania Webstudio
// SPDX-License-Identifier: GPL-3.0-only
//! Pintado con ratatui: conversación, entrada, panel lateral y barra de estado.

use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::Frame;
use unicode_width::UnicodeWidthStr;

use crate::app::{App, Entrada, Estado};
use crate::tema::{Disposicion, Tema, TEMAS};
use crate::texto::{envolver, segmentar, Segmento};

const ANCHO_PANEL: u16 = 30;

pub fn pintar(f: &mut Frame, app: &App) {
    let t = TEMAS[app.tema];
    let area = f.area();
    f.render_widget(Block::default().style(Style::default().bg(t.fondo).fg(t.texto)), area);

    match t.disposicion {
        Disposicion::Izquierda => {
            let [panel, principal] =
                Layout::horizontal([Constraint::Length(ANCHO_PANEL), Constraint::Min(20)]).areas(area);
            let [conv, ent, est] =
                Layout::vertical([Constraint::Min(3), Constraint::Length(3), Constraint::Length(1)]).areas(principal);
            pintar_panel(f, app, &t, panel, Borders::RIGHT);
            pintar_conversacion(f, app, &t, conv);
            pintar_entrada(f, app, &t, ent);
            pintar_estado(f, app, &t, est);
        }
        Disposicion::Derecha => {
            let [est, cuerpo] = Layout::vertical([Constraint::Length(1), Constraint::Min(4)]).areas(area);
            let [principal, panel] =
                Layout::horizontal([Constraint::Min(20), Constraint::Length(ANCHO_PANEL)]).areas(cuerpo);
            let [conv, ent] = Layout::vertical([Constraint::Min(3), Constraint::Length(3)]).areas(principal);
            pintar_estado(f, app, &t, est);
            pintar_conversacion(f, app, &t, conv);
            pintar_entrada(f, app, &t, ent);
            pintar_panel(f, app, &t, panel, Borders::LEFT);
        }
        Disposicion::Riel => {
            let [riel, resto, panel] = Layout::horizontal([
                Constraint::Length(4),
                Constraint::Min(20),
                Constraint::Length(ANCHO_PANEL - 2),
            ])
            .areas(area);
            // Columna central estrecha (máx. 96 columnas), como en el render C.
            let ancho = resto.width.min(96);
            let centro = Rect { x: resto.x + (resto.width - ancho) / 2, width: ancho, ..resto };
            let [conv, ent, est] =
                Layout::vertical([Constraint::Min(3), Constraint::Length(3), Constraint::Length(1)]).areas(centro);
            pintar_riel(f, app, &t, riel);
            pintar_conversacion(f, app, &t, conv);
            pintar_entrada(f, app, &t, ent);
            pintar_estado(f, app, &t, est);
            pintar_panel(f, app, &t, panel, Borders::LEFT);
        }
    }
}

fn lineas_conversacion(app: &App, t: &Tema, ancho: usize) -> Vec<Line<'static>> {
    let mut out: Vec<Line<'static>> = Vec::new();
    let normal = Style::default().fg(t.texto);
    for e in &app.entradas {
        match e {
            Entrada::Usuario(txt) => {
                for (i, l) in txt.split('\n').flat_map(|l| envolver(l, ancho.saturating_sub(2))).enumerate() {
                    let pre = if i == 0 { "❯ " } else { "  " };
                    out.push(Line::from(vec![
                        Span::styled(pre, Style::default().fg(t.ambar).add_modifier(Modifier::BOLD)),
                        Span::styled(l, normal.add_modifier(Modifier::BOLD)),
                    ]));
                }
            }
            Entrada::Asistente { texto, subagente } => {
                let pre = if *subagente { "↳ " } else { "" };
                let estilo = if *subagente { Style::default().fg(t.texto2) } else { normal };
                for seg in segmentar(texto) {
                    match seg {
                        Segmento::Prosa(p) => {
                            for l in p.split('\n').flat_map(|l| envolver(l, ancho.saturating_sub(pre.len()))) {
                                out.push(Line::from(vec![
                                    Span::styled(pre, Style::default().fg(t.texto3)),
                                    Span::styled(l, estilo),
                                ]));
                            }
                        }
                        Segmento::Codigo { lenguaje, codigo, cerrado } => {
                            let fondo = Style::default().bg(t.codigo_fondo);
                            let cab = if lenguaje.is_empty() { "código".to_owned() } else { lenguaje };
                            let cab = format!("╭─ {cab} {}", if cerrado { "" } else { "…" });
                            out.push(Line::from(Span::styled(
                                rellenar(&cab, ancho),
                                fondo.fg(t.bronce).add_modifier(Modifier::BOLD),
                            )));
                            for l in codigo.split('\n').flat_map(|l| envolver(l, ancho.saturating_sub(2))) {
                                out.push(Line::from(vec![
                                    Span::styled("│ ", fondo.fg(t.bronce)),
                                    Span::styled(rellenar(&l, ancho.saturating_sub(2)), fondo.fg(t.codigo_texto)),
                                ]));
                            }
                            if cerrado {
                                out.push(Line::from(Span::styled(rellenar("╰─", ancho), fondo.fg(t.bronce))));
                            }
                        }
                    }
                }
            }
            Entrada::Herramienta { nombre, resumen, subagente } => {
                let pre = if *subagente { "↳ ⚙ " } else { "⚙ " };
                let txt = if resumen.is_empty() { nombre.clone() } else { format!("{nombre} · {resumen}") };
                for l in envolver(&txt, ancho.saturating_sub(4)) {
                    out.push(Line::from(vec![
                        Span::styled(pre, Style::default().fg(t.ambar)),
                        Span::styled(l, Style::default().fg(t.texto2)),
                    ]));
                }
            }
            Entrada::Denegado { herramienta, detalle } => {
                let txt = if detalle.is_empty() {
                    format!("Denegado: {herramienta}")
                } else {
                    format!("Denegado: {herramienta} · {detalle}")
                };
                for l in envolver(&txt, ancho.saturating_sub(2)) {
                    out.push(Line::from(vec![
                        Span::styled("⛔", Style::default().bg(t.permiso_fondo).fg(t.rojo)),
                        Span::styled(
                            rellenar(&format!(" {l}"), ancho.saturating_sub(2)),
                            Style::default().bg(t.permiso_fondo).fg(t.rojo).add_modifier(Modifier::BOLD),
                        ),
                    ]));
                }
            }
            Entrada::Sistema(s) => {
                for l in envolver(s, ancho) {
                    out.push(Line::from(Span::styled(l, Style::default().fg(t.texto3).add_modifier(Modifier::ITALIC))));
                }
            }
            Entrada::Error(s) => {
                for l in envolver(s, ancho) {
                    out.push(Line::from(Span::styled(l, Style::default().fg(t.rojo))));
                }
            }
        }
        out.push(Line::from(""));
    }
    out
}

fn rellenar(s: &str, ancho: usize) -> String {
    let w = s.width();
    if w >= ancho {
        s.to_owned()
    } else {
        format!("{s}{}", " ".repeat(ancho - w))
    }
}

fn pintar_conversacion(f: &mut Frame, app: &App, t: &Tema, area: Rect) {
    let interior = Rect { x: area.x + 1, width: area.width.saturating_sub(2), ..area };
    let lineas = lineas_conversacion(app, t, interior.width as usize);
    let total = lineas.len() as u16;
    let maximo = total.saturating_sub(interior.height);
    let arriba = maximo.saturating_sub(app.desplazamiento.min(maximo));
    f.render_widget(
        Paragraph::new(lineas).scroll((arriba, 0)).style(Style::default().bg(t.fondo)),
        interior,
    );
}

fn pintar_entrada(f: &mut Frame, app: &App, t: &Tema, area: Rect) {
    let titulo = match app.estado {
        Estado::Cerrado => " sin conexión con claude ",
        Estado::Listo => " escribe y pulsa Intro ",
        _ => " Claude está trabajando… ",
    };
    let bloque = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(if app.estado == Estado::Listo { t.ambar } else { t.linea }))
        .title(Span::styled(titulo, Style::default().fg(t.texto2)))
        .style(Style::default().bg(t.entrada));
    let interior = bloque.inner(area);
    let ancho = interior.width.saturating_sub(2) as usize;
    // Si el texto no cabe, se ve el final.
    let visible: String = {
        let mut v: Vec<char> = Vec::new();
        let mut w = 0;
        for ch in app.entrada.chars().rev() {
            let cw = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0);
            if w + cw > ancho {
                break;
            }
            w += cw;
            v.push(ch);
        }
        v.into_iter().rev().collect()
    };
    let p = Paragraph::new(Line::from(vec![
        Span::styled("❯ ", Style::default().fg(t.ambar)),
        Span::styled(visible.clone(), Style::default().fg(t.texto)),
    ]))
    .block(bloque);
    f.render_widget(p, area);
    if app.estado != Estado::Cerrado {
        f.set_cursor_position(Position::new(interior.x + 2 + visible.width() as u16, interior.y));
    }
}

fn pintar_estado(f: &mut Frame, app: &App, t: &Tema, area: Rect) {
    let (txt, color) = match app.estado {
        Estado::Listo => ("● listo", t.verde),
        Estado::Esperando => ("◌ esperando", t.ambar),
        Estado::Pensando => ("◌ pensando", t.ambar),
        Estado::Escribiendo => ("◉ respondiendo", t.ambar),
        Estado::Herramienta => ("⚙ herramienta", t.ambar),
        Estado::Cerrado => ("○ cerrado", t.rojo),
    };
    let l = Line::from(vec![
        Span::styled(format!(" {txt} "), Style::default().fg(color).add_modifier(Modifier::BOLD)),
        Span::styled(format!("· {} ", t.nombre), Style::default().fg(t.texto2)),
        Span::styled("· F2 tema · RePág/AvPág desplazar · Ctrl+C salir", Style::default().fg(t.texto3)),
    ]);
    f.render_widget(Paragraph::new(l).style(Style::default().bg(t.barra)), area);
}

fn pintar_riel(f: &mut Frame, app: &App, t: &Tema, area: Rect) {
    let ic = |s: &'static str, activo: bool| {
        Line::from(Span::styled(s, Style::default().fg(if activo { t.ambar } else { t.texto3 })))
    };
    let trabajando = !matches!(app.estado, Estado::Listo | Estado::Cerrado);
    let lineas = vec![
        Line::from(""),
        ic(" ◆", true),
        Line::from(""),
        ic(" ❯", app.estado == Estado::Listo),
        ic(" ◉", trabajando),
        ic(" ⛔", app.panel.denegaciones > 0),
    ];
    f.render_widget(
        Paragraph::new(lineas)
            .block(Block::default().borders(Borders::RIGHT).border_style(Style::default().fg(t.linea)))
            .style(Style::default().bg(t.lateral)),
        area,
    );
}

fn miles(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

fn pintar_panel(f: &mut Frame, app: &App, t: &Tema, area: Rect, borde: Borders) {
    let p = &app.panel;
    let et = Style::default().fg(t.texto3);
    let val = Style::default().fg(t.texto);
    let tit = Style::default().fg(t.ambar).add_modifier(Modifier::BOLD);
    let nada = || "—".to_owned();
    let fila = |k: &str, v: String| Line::from(vec![Span::styled(format!("{k:<11}"), et), Span::styled(v, val)]);

    let mut l = vec![
        Line::from(Span::styled("SESIÓN", tit)),
        fila("Modelo", p.modelo.clone().unwrap_or_else(nada)),
        fila("Claude", p.version.clone().unwrap_or_else(nada)),
        fila("Permisos", p.modo_permisos.clone().unwrap_or_else(nada)),
        fila("Sesión", p.sesion.as_deref().map(|s| s.chars().take(8).collect()).unwrap_or_else(nada)),
        fila("Turnos", p.turnos.to_string()),
        Line::from(""),
        Line::from(Span::styled("TOKENS (sesión)", tit)),
        fila("Entrada", miles(p.acumulado.entrada)),
        fila("Salida", miles(p.acumulado.salida)),
        fila("Caché leída", miles(p.acumulado.cache_lectura)),
        fila("Caché nueva", miles(p.acumulado.cache_creacion)),
    ];
    if let Some(s) = p.salida_en_curso {
        l.push(fila("En curso", format!("{} sal.", miles(s))));
    }
    l.push(fila(
        "Coste últ.",
        p.coste_ultimo.map(|c| format!("{c:.4} $")).unwrap_or_else(nada),
    ));
    l.push(Line::from(""));
    l.push(Line::from(Span::styled("CONTEXTO", tit)));
    let ctx = match (p.contexto_usado, p.ventana_contexto) {
        (Some(u), Some(v)) if v > 0 => format!("{} / {} ({:.1} %)", miles(u), miles(v), u as f64 * 100.0 / v as f64),
        (Some(u), None) => miles(u),
        _ => nada(),
    };
    l.push(Line::from(Span::styled(ctx, val)));
    l.push(Line::from(""));
    l.push(Line::from(Span::styled("CUOTA (del flujo)", tit)));
    if p.limites.is_empty() {
        l.push(Line::from(Span::styled("— aún no ha llegado", et)));
    }
    for w in &p.limites {
        let nombre = match w.nombre.as_str() {
            "five_hour" => "5 horas".to_owned(),
            "seven_day" => "Semanal".to_owned(),
            otro => otro.replace('_', " "),
        };
        let v = w.utilizacion.map(|u| format!("{:.0} %", u * 100.0)).unwrap_or_else(nada);
        let color = match w.estado.as_deref() {
            Some("allowed") | None => t.texto,
            _ => t.rojo,
        };
        l.push(Line::from(vec![Span::styled(format!("{nombre:<11}"), et), Span::styled(v, Style::default().fg(color))]));
    }
    if p.denegaciones > 0 {
        l.push(Line::from(""));
        l.push(Line::from(Span::styled(format!("⛔ {} denegado(s)", p.denegaciones), Style::default().fg(t.rojo))));
    }
    f.render_widget(
        Paragraph::new(l)
            .block(
                Block::default()
                    .borders(borde)
                    .border_style(Style::default().fg(t.linea))
                    .padding(ratatui::widgets::Padding::horizontal(1)),
            )
            .style(Style::default().bg(t.lateral)),
        area,
    );
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn pinta_los_tres_temas_sin_panico() {
        let mut app = App::nueva();
        for l in include_str!("../tests/datos/ejemplo.jsonl").lines() {
            app.aplicar(crate::stream::parsear_linea(l).unwrap());
        }
        for tema in 0..TEMAS.len() {
            app.tema = tema;
            for (w, h) in [(120, 40), (60, 15), (20, 6)] {
                let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
                term.draw(|f| pintar(f, &app)).unwrap();
            }
        }
    }

    #[test]
    fn miles_con_puntos() {
        assert_eq!(miles(1_000_000), "1.000.000");
        assert_eq!(miles(35025), "35.025");
        assert_eq!(miles(12), "12");
    }
}
