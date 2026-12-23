// © 2026 Shania Webstudio
// SPDX-License-Identifier: GPL-3.0-only
//! Terminal Shania: TUI que envuelve el binario oficial `claude` sin modificarlo.
//! Usa el login que ya tenga `claude` en este equipo; no lee ni toca credenciales ni ajustes.

mod app;
mod stream;
mod tema;
mod texto;
mod ui;

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};

use app::App;

enum Llegada {
    Linea(String),
    Stderr(String),
    Fin,
}

fn lanzar_claude() -> Result<(Child, ChildStdin, Receiver<Llegada>)> {
    let bin = std::env::var("CLAUDE_BIN").unwrap_or_else(|_| "claude".into());
    // Solo los indicadores del modo no interactivo. Sin --dangerously-skip-permissions ni
    // --permission-mode: se respetan los ajustes de Claude de cada persona; lo que -p deniegue se muestra.
    let mut hijo = Command::new(&bin)
        .args([
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-partial-messages",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("no se pudo lanzar «{bin}» (¿está en el PATH?)"))?;
    let stdin = hijo.stdin.take().context("sin stdin")?;
    let stdout = hijo.stdout.take().context("sin stdout")?;
    let stderr = hijo.stderr.take().context("sin stderr")?;
    let (tx, rx) = mpsc::channel();
    let tx2 = tx.clone();
    thread::spawn(move || {
        for l in BufReader::new(stdout).lines() {
            match l {
                Ok(l) => {
                    if tx.send(Llegada::Linea(l)).is_err() {
                        return;
                    }
                }
                Err(_) => break,
            }
        }
        let _ = tx.send(Llegada::Fin);
    });
    thread::spawn(move || {
        for l in BufReader::new(stderr).lines().map_while(|l| l.ok()) {
            if tx2.send(Llegada::Stderr(l)).is_err() {
                return;
            }
        }
    });
    Ok((hijo, stdin, rx))
}

fn bucle(terminal: &mut ratatui::DefaultTerminal, app: &mut App, rx: &Receiver<Llegada>, stdin: &mut Option<ChildStdin>) -> Result<()> {
    while !app.salir {
        while let Ok(m) = rx.try_recv() {
            match m {
                Llegada::Linea(l) => match stream::parsear_linea(&l) {
                    Ok(ev) => app.aplicar(ev),
                    Err(e) => app.entradas.push(app::Entrada::Error(format!("Línea del flujo no entendida: {e}"))),
                },
                Llegada::Stderr(l) if !l.trim().is_empty() => {
                    app.entradas.push(app::Entrada::Error(format!("claude: {l}")));
                }
                Llegada::Stderr(_) => {}
                Llegada::Fin => {
                    *stdin = None;
                    app.proceso_cerrado("fin de la salida");
                }
            }
        }
        terminal.draw(|f| ui::pintar(f, app))?;
        if !event::poll(Duration::from_millis(40))? {
            continue;
        }
        if let Event::Key(k) = event::read()? {
            if k.kind != KeyEventKind::Press {
                continue;
            }
            let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
            match k.code {
                KeyCode::Char('c') | KeyCode::Char('q') if ctrl => app.salir = true,
                KeyCode::F(2) => app.siguiente_tema(),
                KeyCode::Char('t') if ctrl => app.siguiente_tema(),
                KeyCode::Enter => {
                    if let Some(t) = app.tomar_entrada() {
                        let enviado = stdin.as_mut().map(|s| {
                            writeln!(s, "{}", stream::mensaje_usuario(&t)).and_then(|_| s.flush())
                        });
                        if !matches!(enviado, Some(Ok(()))) {
                            *stdin = None;
                            app.proceso_cerrado("no se pudo escribir en su entrada");
                        }
                    }
                }
                KeyCode::Backspace => {
                    app.entrada.pop();
                }
                KeyCode::PageUp => app.desplazamiento = app.desplazamiento.saturating_add(10),
                KeyCode::PageDown => app.desplazamiento = app.desplazamiento.saturating_sub(10),
                KeyCode::End => app.desplazamiento = 0,
                KeyCode::Char(c) if !ctrl => app.entrada.push(c),
                _ => {}
            }
        }
    }
    Ok(())
}

/// `terminal-shania --leer fichero.jsonl`: aplica un flujo guardado y lo resume (sin TUI).
fn leer_fichero(ruta: &str) -> Result<()> {
    let datos = std::fs::read_to_string(ruta).with_context(|| format!("no se pudo leer {ruta}"))?;
    let mut app = App::nueva();
    let mut malas = 0;
    for l in datos.lines() {
        match stream::parsear_linea(l) {
            Ok(ev) => app.aplicar(ev),
            Err(_) => malas += 1,
        }
    }
    for e in &app.entradas {
        println!("{e:?}");
    }
    println!("panel: {:?}", app.panel);
    println!("líneas no entendidas: {malas}");
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--leer") {
        return leer_fichero(args.get(2).context("falta la ruta del fichero")?);
    }
    if matches!(args.get(1).map(String::as_str), Some("--ayuda" | "--help" | "-h")) {
        println!("terminal-shania · TUI sobre «claude -p» en stream-json.\n  F2 o Ctrl+T: tema · Intro: enviar · RePág/AvPág: desplazar · Ctrl+C: salir\n  --leer <fichero.jsonl>: resume un flujo guardado\n  CLAUDE_BIN: ruta del binario claude (por defecto, «claude» del PATH)");
        return Ok(());
    }

    let (mut hijo, stdin, rx) = lanzar_claude()?;
    let mut stdin = Some(stdin);
    let mut app = App::nueva();
    // ratatui::init instala también un gancho de pánico que restaura el terminal.
    let mut terminal = ratatui::init();
    let res = bucle(&mut terminal, &mut app, &rx, &mut stdin);
    ratatui::restore();
    // Cierre ordenado: al cerrar su entrada, claude termina solo (y cierra sus MCP);
    // si en 2 s no lo ha hecho, se le mata.
    drop(stdin);
    for _ in 0..20 {
        if matches!(hijo.try_wait(), Ok(Some(_))) {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    if matches!(hijo.try_wait(), Ok(None)) {
        let _ = hijo.kill();
    }
    let _ = hijo.wait();
    res
}
