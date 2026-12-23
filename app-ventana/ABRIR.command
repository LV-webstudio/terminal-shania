#!/bin/sh
# © 2026 Shania Webstudio
# SPDX-License-Identifier: GPL-3.0-only
# Compila (la primera vez tarda) y abre la ventana. Claude trabaja en $CARPETA o en la carpeta personal.
cd "$(dirname "$0")" && exec cargo run --release
