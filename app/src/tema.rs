// © 2026 Shania Webstudio
// SPDX-License-Identifier: GPL-3.0-only
//! Los tres temas del diseño.

use ratatui::style::Color;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Disposicion {
    /// A: panel a la izquierda, estado abajo.
    Izquierda,
    /// B: estado arriba, panel a la derecha.
    Derecha,
    /// C: riel de iconos, columna central estrecha, panel como cajón a la derecha.
    Riel,
}

#[derive(Debug, Clone, Copy)]
pub struct Tema {
    pub nombre: &'static str,
    pub disposicion: Disposicion,
    pub fondo: Color,
    pub lateral: Color,
    pub linea: Color,
    pub texto: Color,
    pub texto2: Color,
    pub texto3: Color,
    pub ambar: Color,
    pub codigo_fondo: Color,
    pub codigo_texto: Color,
    pub entrada: Color,
    pub barra: Color,
    pub verde: Color,
    pub rojo: Color,
    pub bronce: Color,
    pub permiso_fondo: Color,
}

const fn c(h: u32) -> Color {
    Color::Rgb((h >> 16) as u8, (h >> 8 & 0xff) as u8, (h & 0xff) as u8)
}

pub const TEMAS: [Tema; 3] = [
    Tema {
        nombre: "A · Travertino",
        disposicion: Disposicion::Izquierda,
        fondo: c(0xf3efe5),
        lateral: c(0xece6d8),
        linea: c(0xcfc4af),
        texto: c(0x24201a),
        texto2: c(0x6d5f4c),
        texto3: c(0xa39577),
        ambar: c(0xb0641c),
        codigo_fondo: c(0xfaf7f0),
        codigo_texto: c(0x8a4a1c),
        entrada: c(0xfbf8f1),
        barra: c(0xdccfb7),
        verde: c(0x5d7a3a),
        rojo: c(0x9a4a3a),
        bronce: c(0xa18057),
        permiso_fondo: c(0xfbf1e1),
    },
    Tema {
        nombre: "B · Noche ámbar",
        disposicion: Disposicion::Derecha,
        fondo: c(0x120e09),
        lateral: c(0x17120c),
        linea: c(0x33281a),
        texto: c(0xe8b768),
        texto2: c(0xa07e46),
        texto3: c(0x6d5632),
        ambar: c(0xffae3a),
        codigo_fondo: c(0x0d0a06),
        codigo_texto: c(0xffcf7a),
        entrada: c(0x17120c),
        barra: c(0x33281a),
        verde: c(0x9bc267),
        rojo: c(0xd9694e),
        bronce: c(0x7a5f35),
        permiso_fondo: c(0x201706),
    },
    Tema {
        nombre: "C · Cuero y latón",
        disposicion: Disposicion::Riel,
        fondo: c(0x2a2119),
        lateral: c(0x251d15),
        linea: c(0x43362a),
        texto: c(0xefe6d4),
        texto2: c(0xb3a38a),
        texto3: c(0x7f705a),
        ambar: c(0xe0a14a),
        codigo_fondo: c(0x211a13),
        codigo_texto: c(0xf0c27a),
        entrada: c(0x30261c),
        barra: c(0x43362a),
        verde: c(0xa7c777),
        rojo: c(0xd9765a),
        bronce: c(0xa18057),
        permiso_fondo: c(0x33271a),
    },
];
