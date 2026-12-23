// © 2026 Shania Webstudio
// SPDX-License-Identifier: GPL-3.0-only
// El claude interactivo dentro de la ventana. Aquí solo se pinta y se teclea.
const COLORES = {
  A: { background: '#f3efe5', foreground: '#24201a', cursor: '#b0641c', selectionBackground: '#dccfb7', white: '#6d5f4c', brightWhite: '#24201a' },
  B: { background: '#120e09', foreground: '#e8b768', cursor: '#ffae3a', selectionBackground: '#4a3a24' },
  C: { background: '#2a2119', foreground: '#efe6d4', cursor: '#e0a14a', selectionBackground: '#5b4a38' },
};
let term = null, ajuste = null, vivo = false;
const escribirPty = (datos) => tauri.core.invoke('pty_escribir', { datos });
const temaTerminal = () => { if (term) term.options.theme = COLORES[['A', 'B', 'C'].find((t) => document.body.classList.contains(t))] ?? COLORES.B; };
function letra(n) {
  term.options.fontSize = Math.min(28, Math.max(10, n));
  localStorage.setItem('letra', term.options.fontSize); ajuste.fit();
}
/** Abrir otra sesión mata la que está viva: si la hay, antes se pregunta (panel, «Sesión nueva» y cambio de vista). */
function confirmarSustituir(accion) {
  if (!vivo) return accion();
  const caja = $('sustituir');
  caja.hidden = false;
  $('sustituir-si').onclick = () => { caja.hidden = true; accion(); };
  $('sustituir-no').onclick = () => { caja.hidden = true; term.focus(); };
}
const abrirTerminal = (sesion = null) => confirmarSustituir(() => abrirTerminalYa(sesion));
async function abrirTerminalYa(sesion = null) {
  const anterior = retomada;
  retomada = sesion;
  term.reset();
  try { await tauri.core.invoke('pty_abrir', { sesion, cols: term.cols, filas: term.rows }); vivo = true; }
  // Si falló sin llegar a matar la anterior, sigue viva y hay que seguir preguntando.
  catch (x) { vivo = await tauri.core.invoke('pty_vivo'); if (vivo) retomada = anterior; term.writeln(String(x)); }
  term.focus(); paneles();
}
/** Las rutas sueltas en la ventana se pegan escapadas, como en el Terminal. */
const EN_WINDOWS = navigator.userAgent.includes('Windows');
const ruta = (p) => EN_WINDOWS ? (/[\s&()'`]/.test(p) ? `"${p}"` : p) : p.replace(/[ \t"'`$&|;<>()*?[\]{}!#~\\]/g, '\\$&');
/** Los enlaces se abren con ⌘+clic (Ctrl en Windows y Linux), como en el Terminal; la dirección real sale al pasar el ratón. */
const enlace = {
  activate: (e, url) => { if (e.metaKey || e.ctrlKey) tauri.core.invoke('abrir_enlace', { url }).catch((x) => term.writeln(`\r\n${x}`)); },
  hover: (e, url) => { $('term').title = url; },
  leave: () => { $('term').title = ''; },
};
/** Direcciones escritas en claro (las de una sola línea, aunque esté partida por el ancho). */
function direcciones(y, dar) {
  const b = term.buffer.active;
  let ini = y - 1;
  while (ini > 0 && b.getLine(ini)?.isWrapped) ini--;
  // Se lee celda a celda: un emoji o un carácter CJK ocupa dos columnas y no un carácter de texto.
  let texto = '';
  const celdas = [];
  for (let i = ini; i === ini || b.getLine(i)?.isWrapped; i++) {
    const linea = b.getLine(i);
    for (let x = 0; x < term.cols; x++) {
      const c = linea.getCell(x);
      if (!c || c.getWidth() === 0) continue;
      const t = c.getChars() || ' ';
      for (let k = 0; k < t.length; k++) celdas.push({ x: x + 1, y: i + 1 });
      texto += t;
    }
  }
  dar([...texto.matchAll(/https?:\/\/[^\s"'<>`│]+/g)].map((m) => {
    const url = recortar(m[0]);
    return { ...enlace, text: url, range: { start: celdas[m.index], end: celdas[m.index + url.length - 1] } };
  }));
}
/** Quita la puntuación final; un «)» o «]» se queda si cierra uno abierto dentro de la propia dirección. */
function recortar(url) {
  const sobra = (abre, cierra) => url.endsWith(cierra) && url.split(cierra).length > url.split(abre).length;
  while (/[.,;:!?}]$/.test(url) || sobra('(', ')') || sobra('[', ']')) url = url.slice(0, -1);
  return url;
}
let alEntrar = null; // mientras corre «claude auth login»
/** La primera vez, o sin sesión iniciada: rutas y login antes de abrir nada. */
async function primerArranque() {
  const i = await tauri.core.invoke('inicio_estado');
  if (!i.pendiente) return;
  const caja = $('inicio'), aviso = $('i-sesion');
  $('i-claude').value = i.claude; $('i-carpeta').value = i.carpeta;
  const pintar = (s) => {
    aviso.textContent = s === true ? 'Sesión iniciada.' : s === false ? 'Falta iniciar sesión.' : 'No encuentro claude en esa ruta. Instálalo o corrígela.';
    $('i-entrar').hidden = s !== false; $('i-empezar').disabled = s !== true;
  };
  const comprobar = async () => {
    try { pintar(await tauri.core.invoke('inicio_sesion', { claude: $('i-claude').value.trim() })); }
    catch (x) { pintar(null); aviso.textContent = String(x); }
  };
  caja.hidden = false; pintar(i.sesion);
  $('i-claude').addEventListener('change', comprobar);
  $('i-entrar').addEventListener('click', async () => {
    caja.hidden = true; term.reset(); ajuste.fit();
    alEntrar = () => { alEntrar = null; caja.hidden = false; comprobar(); };
    try { await tauri.core.invoke('inicio_entrar', { claude: $('i-claude').value.trim(), cols: term.cols, filas: term.rows }); vivo = true; term.focus(); }
    catch (x) { alEntrar(); aviso.textContent = String(x); }
  });
  await new Promise((listo) => $('i-empezar').addEventListener('click', async () => {
    try { await tauri.core.invoke('inicio_guardar', { claude: $('i-claude').value.trim(), carpeta: $('i-carpeta').value.trim() }); caja.hidden = true; listo(); }
    catch (x) { aviso.textContent = String(x); }
  }));
}
async function iniciarTerminal() {
  document.body.classList.add('term');
  term = new Terminal({ fontSize: Number(localStorage.getItem('letra')) || 15, fontFamily: 'Menlo, "JetBrains Mono", monospace', scrollback: 10000, macOptionIsMeta: false, cursorBlink: true, allowProposedApi: true, linkHandler: enlace });
  // Anchos de Unicode 11: sin esto los emojis de la barra de estado pisan las cifras.
  term.loadAddon(new Unicode11Addon.Unicode11Addon()); term.unicode.activeVersion = '11';
  ajuste = new FitAddon.FitAddon();
  term.loadAddon(ajuste); term.open($('term')); temaTerminal(); ajuste.fit();
  term.registerLinkProvider({ provideLinks: direcciones });
  term.onData(escribirPty);
  term.onResize(({ cols, rows }) => tauri.core.invoke('pty_tam', { cols, filas: rows }));
  new ResizeObserver(() => ajuste.fit()).observe($('term'));
  term.attachCustomKeyEventHandler((e) => {
    if (e.key === 'Enter' && e.shiftKey) { if (e.type === 'keydown') escribirPty('\x1b\r'); e.preventDefault(); return false; }
    // En Windows, Ctrl+V pega y Ctrl+C copia si hay selección (sin ella, interrumpe). Lo hace el navegador:
    // devolver false sin preventDefault evita que xterm mande el carácter de control.
    if (EN_WINDOWS && e.ctrlKey && !e.altKey && !e.shiftKey) {
      const k = e.key.toLowerCase();
      if (k === 'v') return false;
      if (k === 'c' && term.hasSelection()) { if (e.type === 'keydown') setTimeout(() => term.clearSelection(), 100); return false; }
    }
    if ((e.metaKey || (EN_WINDOWS && e.ctrlKey && !e.altKey)) && ['+', '=', '-', '0'].includes(e.key)) {
      if (e.type === 'keydown') letra(e.key === '0' ? 15 : term.options.fontSize + (e.key === '-' ? -1 : 1));
      e.preventDefault(); return false;
    }
    return true;
  });
  // Una imagen en el portapapeles la lee claude por su cuenta con Ctrl+V.
  $('term').addEventListener('paste', (e) => {
    const d = e.clipboardData;
    if (d && !d.getData('text/plain') && [...d.items].some((i) => i.kind === 'file')) { e.preventDefault(); e.stopPropagation(); escribirPty('\x16'); }
  }, true);
  await tauri.event.listen('pty', (m) => term.write(m.payload));
  await tauri.event.listen('pty_fin', () => { vivo = false; if (alEntrar) return alEntrar(); term.writeln('\r\n\x1b[33mclaude se ha cerrado. Pulsa «Sesión nueva».\x1b[0m'); });
  await tauri.event.listen('tauri://drag-drop', (m) => { const r = (m.payload.paths ?? []).filter((p) => !/\p{Cc}/u.test(p)); if (r.length && !$('inicio').hidden) { $('i-carpeta').value = r[0]; return; } if (r.length) term.paste(`${r.map(ruta).join(' ')} `); term.focus(); });
  await tauri.event.listen('cerrar', () => { $('salida').hidden = false; });
  $('salir').addEventListener('click', () => tauri.core.invoke('salir'));
  $('quedar').addEventListener('click', () => { $('salida').hidden = true; term.focus(); });
  await primerArranque();
  await abrirTerminalYa();
  // Solo en la compilación de prueba: teclea un mensaje y vuelca lo que se ve.
  const e = await tauri.core.invoke('prueba');
  if (!e) return;
  setTimeout(() => escribirPty(e.texto), 15000);
  setTimeout(() => escribirPty('\r'), 16000);
  setTimeout(() => {
    const b = term.buffer.active, lineas = [];
    for (let i = 0; i < b.length; i++) lineas.push(b.getLine(i).translateToString(true));
    tauri.core.invoke('informe', { texto: `${term.cols}x${term.rows} letra ${term.options.fontSize} tema ${document.body.className}\n${lineas.join('\n')}` });
  }, 40000);
}
