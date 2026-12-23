#!/usr/bin/env python3
# © 2026 Shania Webstudio
# SPDX-License-Identifier: GPL-3.0-only
"""Genera el logo y los banners de Terminal Shania (SVG y PNG con Google Chrome)."""
import math, os, pathlib, subprocess, shutil, tempfile
AQUI = pathlib.Path(__file__).resolve().parent
MEDIA = AQUI.parent
CHROME = os.environ.get("CHROME", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")

def punto(cx, cy, r, g):
    a = math.radians(g)
    return f"{cx + r*math.cos(a):.1f} {cy - r*math.sin(a):.1f}"

def arco():
    """Arco de medio punto con 9 dovelas, jambas y umbral; el hueco es la noche ámbar."""
    cx, cy, R, r, pie = 512, 494, 292, 196, 778
    p = [f'<path d="M{cx-r} {pie}V{cy}A{r} {r} 0 0 1 {cx+r} {cy}V{pie}Z" fill="url(#noche)"/>']
    paso = 180/9
    for i in range(9):
        a0, a1 = i*paso + .7, (i+1)*paso - .7
        clave = i == 4
        ro = R + 30 if clave else R
        color = "url(#laton)" if clave else ("url(#piedra)" if i % 2 == 0 else "url(#piedra2)")
        p.append(f'<path d="M{punto(cx,cy,ro,a0)}A{ro} {ro} 0 0 0 {punto(cx,cy,ro,a1)}L{punto(cx,cy,r,a1)}A{r} {r} 0 0 1 {punto(cx,cy,r,a0)}Z" fill="{color}"/>')
    alto = (pie - cy - 8) / 3
    for lado, x in enumerate((cx-R, cx+r)):
        for j in range(3):
            y = cy + 8 + j*alto
            color = "url(#piedra)" if (j + lado) % 2 == 0 else "url(#piedra2)"
            p.append(f'<rect x="{x}" y="{y:.1f}" width="{R-r}" height="{alto-7:.1f}" rx="3" fill="{color}"/>')
    p.append(f'<rect x="{cx-R-34}" y="{pie}" width="{2*R+68}" height="44" rx="6" fill="url(#piedra)"/>')
    p.append('<path d="M404 540l82 74-82 74" fill="none" stroke="#ffae3a" stroke-width="44" stroke-linecap="round" stroke-linejoin="round"/>')
    p.append('<rect x="530" y="668" width="104" height="40" rx="6" fill="#f3ead8"/>')
    return "".join(p)

DEFS = """<defs>
<linearGradient id="cuero" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#3b2d20"/><stop offset="1" stop-color="#1b140d"/></linearGradient>
<linearGradient id="piedra" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#f3ecdd"/><stop offset="1" stop-color="#d9ccb2"/></linearGradient>
<linearGradient id="piedra2" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#e2d8c2"/><stop offset="1" stop-color="#c5b597"/></linearGradient>
<linearGradient id="laton" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#f0cd86"/><stop offset=".55" stop-color="#c18f45"/><stop offset="1" stop-color="#8a6330"/></linearGradient>
<radialGradient id="noche" cx=".5" cy=".82" r=".8"><stop offset="0" stop-color="#4a2f10"/><stop offset=".6" stop-color="#180f08"/><stop offset="1" stop-color="#0b0806"/></radialGradient>
</defs>"""

LOGO = f"""<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">{DEFS}
<rect x="100" y="100" width="824" height="824" rx="186" fill="url(#cuero)"/>
<rect x="107" y="107" width="810" height="810" rx="180" fill="none" stroke="url(#laton)" stroke-width="12"/>
{arco()}</svg>"""

def ventana(x, y, an, al, nombre, lineas):
    s = [f'<g transform="translate({x} {y})"><rect width="{an}" height="{al}" rx="14" fill="#120e09" stroke="#4a3a24" stroke-width="1.5"/>',
         f'<path d="M0 14a14 14 0 0 1 14-14H{an-14}a14 14 0 0 1 14 14V40H0Z" fill="#1f1810"/>']
    for i, c in enumerate(("#d9694e", "#c79a52", "#8fa06a")):
        s.append(f'<circle cx="{20+i*18}" cy="20" r="5.5" fill="{c}"/>')
    s.append(f'<text x="{an/2}" y="25" text-anchor="middle" class="m" font-size="12.5" fill="#a07e46">{nombre}</text>')
    for i, (t, c) in enumerate(lineas):
        s.append(f'<text x="18" y="{72+i*27}" class="m" font-size="14.5" fill="{c}">{t}</text>')
    s.append(f'<rect x="14" y="{al-78}" width="{an-28}" height="38" rx="9" fill="none" stroke="#4a3a24"/>')
    s.append(f'<text x="28" y="{al-54}" class="m" font-size="14.5" fill="#ffae3a">›</text><rect x="44" y="{al-66}" width="8" height="16" fill="#f3ead8"/>')
    s.append(f'<text x="18" y="{al-16}" class="m" font-size="11.5" fill="#a07e46">contexto 18 %    5 h 12 %    semanal 23 %</text></g>')
    return "".join(s)

A, B, T = "#ffae3a", "#a07e46", "#e8b768"
IZQ = [("› reparte las tareas de hoy", A), ("⏺ Leo la cola y aviso a la", T), ("  sesión de la derecha.", T), ("⏺ SendMessage(revisor)", B), ("  ⎿ mensaje enviado", B)]
DER = [("✉ mensaje de otra sesión", A), ("⏺ Read(src/pty.rs)", B), ("⏺ Bash(cargo test)", B), ("  ⎿ 22 passed", "#8fa06a"), ("⏺ Listo para revisar.", T)]

def banner(an, al, ancho_vent, alto_vent, titulo_px, con_ventanas=True):
    estilo = "<style>.t{font-family:Optima,Marcellus,serif}.m{font-family:Menlo,monospace;white-space:pre}</style>"
    marca = LOGO.replace('width="1024" height="1024"', f'x="{{x}}" y="{{y}}" width="{{l}}" height="{{l}}"', 1)
    s = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{an}" height="{al}" viewBox="0 0 {an} {al}">{DEFS}{estilo}',
         f'<rect width="{an}" height="{al}" fill="url(#cuero)"/>']
    # Sillería tenue de fondo.
    for f in range(0, al, 80):
        s.append(f'<path d="M0 {f}H{an}" stroke="#f3ead8" stroke-opacity=".05"/>')
        for c in range((f//80 % 2)*90, an, 180):
            s.append(f'<path d="M{c} {f}v80" stroke="#f3ead8" stroke-opacity=".05"/>')
    mx = 70
    s.append(marca.replace("{x}", str(mx-18)).replace("{y}", "54" if al > 600 else "40").replace("{l}", "190"))
    base = 330 if al > 600 else 310
    s.append(f'<text x="{mx}" y="{base}" class="t" font-size="{titulo_px}" fill="#f3ead8">Terminal Shania</text>')
    s.append(f'<rect x="{mx}" y="{base+28}" width="96" height="4" fill="url(#laton)"/>')
    for i, t in enumerate(("Una terminal de escritorio ligera,", "en Rust, pensada para tener", "varias sesiones a la vista.")):
        s.append(f'<text x="{mx}" y="{base+80+i*36}" class="t" font-size="27" fill="#d9ccb2">{t}</text>')
    s.append(f'<text x="{mx}" y="{al-40}" class="t" font-size="17" fill="#b3a38a">Shania Webstudio. Proyecto independiente, sin relación con Anthropic.</text>')
    x0 = an - 2*ancho_vent - 16 - 48
    y0 = (al - alto_vent)//2
    s.append(ventana(x0, y0, ancho_vent, alto_vent, "COORDINADOR", IZQ))
    s.append(ventana(x0+ancho_vent+16, y0, ancho_vent, alto_vent, "REVISOR", DER))
    s.append("</svg>")
    return "".join(s)

def png(svg, salida, an, al):
    with tempfile.TemporaryDirectory() as d:
        h = pathlib.Path(d, "p.html")
        h.write_text(f'<!doctype html><meta charset="utf-8"><style>html,body{{margin:0;background:transparent}}svg{{display:block}}</style>{svg}', encoding="utf-8")
        perfil = pathlib.Path(d, "perfil")
        tmp = pathlib.Path(d, "s.png")
        p = subprocess.Popen([CHROME, "--headless=new", "--disable-gpu", "--hide-scrollbars", "--force-device-scale-factor=1",
                              f"--user-data-dir={perfil}", "--default-background-color=00000000", f"--window-size={an},{al}",
                              f"--screenshot={tmp}", h.as_uri()], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            p.wait(timeout=40)
        except subprocess.TimeoutExpired:
            p.kill(); p.wait()
        shutil.copyfile(tmp, salida)

(MEDIA/"logo.svg").write_text(LOGO, encoding="utf-8")
png(LOGO, MEDIA/"logo.png", 1024, 1024)
for nombre, an, al, av, hv, tp in (("banner.png", 1600, 640, 412, 440, 70), ("social.png", 1280, 640, 330, 420, 56)):
    svg = banner(an, al, av, hv, tp)
    (MEDIA/nombre).with_suffix(".svg").write_text(svg, encoding="utf-8")
    png(svg, MEDIA/nombre, an, al)
print("hecho")
