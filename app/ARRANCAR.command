#!/bin/bash
# © 2026 Shania Webstudio
# SPDX-License-Identifier: GPL-3.0-only
# Abre el Terminal Shania (TUI sobre el binario oficial «claude», con tu login de siempre).
# Doble clic desde el Finder. Compila si hace falta; el target va a ~/.cache/terminal-rust-target.
export PATH="$HOME/.local/bin:$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"
cd "$(dirname "$0")" || exit 1
export CARGO_TARGET_DIR="$HOME/.cache/terminal-rust-target"
if ! command -v claude >/dev/null; then echo "No encuentro «claude» en el PATH."; read -r -p "Intro para cerrar"; exit 1; fi
cargo build --release --quiet || { echo "La compilación ha fallado."; read -r -p "Intro para cerrar"; exit 1; }
# Claude trabaja en la carpeta indicada en CARPETA (por defecto, tu carpeta personal).
cd "${CARPETA:-$HOME}" || exit 1
exec "$CARGO_TARGET_DIR/release/terminal-shania"
