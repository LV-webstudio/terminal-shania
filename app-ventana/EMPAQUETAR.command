#!/bin/sh
# © 2026 Shania Webstudio
# SPDX-License-Identifier: GPL-3.0-only
# Compila y deja «Terminal Shania.app» en ~/Applications: se abre desde el Dock, sin ventana de Terminal.
# Con argumentos de sesión: open -na "Terminal Shania" --args --remote-control <nombre>
set -eu
cd "$(dirname "$0")"
cargo build --release
BIN="${CARGO_TARGET_DIR:-target}/release/terminal-shania-ventana"
APP="$HOME/Applications/Terminal Shania.app"
TMP="$(mktemp -d)"
mkdir -p "$TMP/i.iconset" "$APP/Contents/MacOS" "$APP/Contents/Resources"
for n in 16 32 128 256 512; do
  sips -z $n $n icons/icon.png --out "$TMP/i.iconset/icon_${n}x${n}.png" >/dev/null
  sips -z $((n * 2)) $((n * 2)) icons/icon.png --out "$TMP/i.iconset/icon_${n}x${n}@2x.png" >/dev/null
done
iconutil -c icns "$TMP/i.iconset" -o "$APP/Contents/Resources/icono.icns"
rm -rf "$TMP"
# Se renombra encima: si la app está abierta, sigue con su copia.
cp "$BIN" "$APP/Contents/MacOS/nuevo" && mv -f "$APP/Contents/MacOS/nuevo" "$APP/Contents/MacOS/terminal-shania-ventana"
cat > "$APP/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Terminal Shania</string>
  <key>CFBundleIdentifier</key><string>es.shaniawebstudio.terminal</string>
  <key>CFBundleExecutable</key><string>terminal-shania-ventana</string>
  <key>CFBundleIconFile</key><string>icono</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>NSHumanReadableCopyright</key><string>© 2026 Shania Webstudio</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "$APP"
echo "Lista: $APP"
