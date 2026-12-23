// © 2026 Shania Webstudio
// SPDX-License-Identifier: GPL-3.0-only
// Pinta el flujo de claude. Todo con textContent: nada de lo que llega se interpreta como HTML.
const $ = (id) => document.getElementById(id);
const hilo = $('hilo'), entrada = $('entrada');
const nodo = (etq, clase, texto) => { const n = document.createElement(etq); if (clase) n.className = clase; if (texto) n.textContent = texto; return n; };
let actual = null, idActual = null, conTexto = new Set(), contexto = null, ventana = null;
let ocupado = false, parado = false, ensayo = null;
const permisos = new Map();
// Los caracteres invisibles o que invierten el sentido del texto se enseñan con su código.
const visible = (t) => String(t ?? '').replace(/\p{Cf}/gu, (c) => `⟨U+${c.codePointAt(0).toString(16).toUpperCase().padStart(4, '0')}⟩`);

function anadir(n) {
  const abajo = hilo.scrollHeight - hilo.scrollTop - hilo.clientHeight < 80;
  hilo.append(n);
  if (abajo) hilo.scrollTop = hilo.scrollHeight;
  return n;
}
/** Texto con bloques ``` enmarcados (también a medio llegar). */
function pintarTexto(caja, texto) {
  caja.replaceChildren();
  texto.split(/^[ \t]*```/m).forEach((trozo, i) => {
    if (i % 2 === 0) { const t = trozo.replace(/^\n+|\n+$/g, ''); if (t) caja.append(nodo('p', '', t)); return; }
    const corte = trozo.indexOf('\n');
    const cod = nodo('div', 'cod');
    cod.append(nodo('div', '', (corte < 0 ? trozo : trozo.slice(0, corte)).trim() || 'código'), nodo('pre', '', corte < 0 ? '' : trozo.slice(corte + 1).replace(/\n$/, '')));
    caja.append(cod);
  });
}
function escribir(mas) {
  if (!actual) actual = { caja: anadir(nodo('div', 'a')), texto: '' };
  actual.texto += mas;
  const abajo = hilo.scrollHeight - hilo.scrollTop - hilo.clientHeight < 80;
  pintarTexto(actual.caja, actual.texto);
  if (abajo) hilo.scrollTop = hilo.scrollHeight;
}
function medidor(barra, etiqueta, fraccion, texto) {
  $(etiqueta).textContent = texto ?? (fraccion == null ? '—' : `${Math.round(fraccion * 100)} %`);
  $(barra).style.width = `${Math.min(100, (fraccion ?? 0) * 100)}%`;
}
const pintarContexto = () => medidor('b-ctx', 'ctx', contexto != null && ventana ? contexto / ventana : null, contexto != null && !ventana ? `${Math.round(contexto / 1000)} k` : undefined);
const actividad = (t) => { $('actividad').textContent = t; };
function marcar(v) { ocupado = v; $('parar').hidden = !v; }
function boton(texto, al) { const b = nodo('button', '', texto); b.type = 'button'; b.addEventListener('click', al); return b; }
/** Cierra una petición de permiso: quita los botones y deja dicho qué pasó. */
function zanjar(id, texto) {
  const caja = permisos.get(id);
  if (!caja) return;
  permisos.delete(id);
  caja.querySelectorAll('button, input').forEach((x) => { x.disabled = true; });
  caja.querySelector('.botones:last-child').replaceWith(nodo('div', 'dim', texto));
}
const zanjarTodos = (texto) => [...permisos.keys()].forEach((id) => zanjar(id, texto));
async function responder(id, permitir) {
  try { await tauri.core.invoke('responder', { id, permitir }); zanjar(id, permitir ? 'Permitido' : 'Denegado'); }
  catch (x) { zanjar(id, String(x)); }
}
/** Preguntas con opciones: se elige (o se escribe otra cosa) y se envía todo junto. */
function preguntar(e) {
  const caja = nodo('div', 'perm'), botones = nodo('div', 'botones');
  const campos = (e.preguntas ?? []).map((p) => {
    const elegidas = new Set(), fila = nodo('div', 'botones opciones');
    for (const o of p.options ?? []) {
      const b = boton(visible(o.label), () => {
        const estaba = elegidas.has(o.label);
        if (!p.multiSelect) { elegidas.clear(); fila.querySelectorAll('button').forEach((x) => x.classList.remove('si')); }
        estaba ? elegidas.delete(o.label) : elegidas.add(o.label);
        b.classList.toggle('si', elegidas.has(o.label));
      });
      b.title = visible(o.description ?? ''); fila.append(b);
    }
    const otra = nodo('input'); otra.placeholder = 'Otra respuesta…';
    caja.append(nodo('div', '', visible(p.question)), fila, ...(p.options ?? []).map((o) => nodo('small', 'dim', visible(`${o.label}: ${o.description ?? ''}`))), otra);
    return { p, valor: () => otra.value.trim() || [...elegidas].join(', ') };
  });
  botones.append(boton('Responder', async () => {
    if (campos.some((c) => !c.valor())) { actividad('Falta alguna respuesta'); return; }
    try { await tauri.core.invoke('contestar', { id: e.id, respuestas: Object.fromEntries(campos.map((c) => [c.p.question, c.valor()])) }); zanjar(e.id, `Respondido: ${campos.map((c) => c.valor()).join(' · ')}`); }
    catch (x) { zanjar(e.id, String(x)); }
  }), boton('No contestar', () => responder(e.id, false)));
  caja.append(botones); permisos.set(e.id, caja); anadir(caja);
}
async function parar() {
  if (!ocupado) return;
  parado = true; zanjarTodos('Anulado al parar');
  try { await tauri.core.invoke('interrumpir'); actividad('Parando…'); } catch (x) { manejar.aviso({ texto: String(x) }); }
}
const herramienta = (nombre, resumen, sub) => { const n = nodo('div', sub ? 'herr sub' : 'herr', sub ? '↳ ' : '⚙ '); n.append(nodo('b', '', nombre), ` ${visible(resumen)}`); anadir(n); };

const manejar = {
  inicio: (e) => { $('modelo').textContent = e.modelo || '—'; $('version').textContent = e.version || '—'; $('permisos').textContent = e.permisos || '—'; $('permisos').classList.toggle('err', ['bypassPermissions', 'auto'].includes(e.permisos)); },
  mensaje: (e) => { if (e.sub) return; marcar(true); idActual = e.id; actual = null; if (e.contexto != null) { contexto = e.contexto; pintarContexto(); } },
  pensando: () => actividad('Pensando…'),
  permiso: (e) => {
    actual = null;
    const caja = nodo('div', 'perm'), botones = nodo('div', 'botones');
    caja.append(nodo('div', '', visible(`¿Permitir ${e.herramienta}?${e.motivo ? ` ${e.motivo}` : ''}`)), nodo('pre', '', visible(e.detalle)));
    botones.append(boton('Permitir', () => responder(e.id, true)), boton('Denegar', () => responder(e.id, false)));
    caja.append(botones); permisos.set(e.id, caja); anadir(caja); actividad('Esperando tu permiso');
    if (ensayo) responder(e.id, false); // el ensayo solo sabe denegar
  },
  permiso_anulado: (e) => zanjar(e.id, 'Anulado'),
  pregunta: (e) => { actual = null; preguntar(e); actividad('Esperando tu respuesta'); },
  ajeno: (e) => { actual = null; marcar(true); anadir(nodo('div', 'perm', visible(`✉ ${e.de}: ${e.texto}`))).style.whiteSpace = 'pre-wrap'; },
  remoto: (e) => anadir(nodo('div', 'dim', `Control remoto: ${e.url}`)),
  delta: (e) => { if (ensayo?.parar) { ensayo.parar = false; parar(); } conTexto.add(idActual); escribir(e.texto); actividad('Respondiendo…'); },
  asistente: (e) => {
    for (const b of e.bloques) {
      if (b.herramienta !== undefined) { actual = null; herramienta(b.herramienta, b.resumen, e.sub); actividad(`Usando ${b.herramienta}…`); }
      else if (!e.sub && !conTexto.has(e.id)) { actual = null; escribir(b.texto); }
    }
  },
  cuota: (e) => { for (const v of e.ventanas) { if (v.nombre === 'five_hour') medidor('b-5h', 'c5h', v.uso); if (v.nombre === 'seven_day') medidor('b-sem', 'csem', v.uso); } },
  aviso: (e) => anadir(nodo('div', 'err', e.texto)),
  fin: (e) => {
    actual = null;
    for (const d of e.denegadas) anadir(nodo('div', 'perm', `⛔ Sin permiso: ${d.herramienta} ${d.detalle}`));
    if (!e.exito) anadir(nodo('div', parado ? 'dim' : 'err', parado ? 'Respuesta interrumpida.' : e.error || 'El turno terminó con error.'));
    parado = false; marcar(false); zanjarTodos('Sin contestar');
    if (e.coste != null) $('coste').textContent = `${e.coste.toFixed(4)} US$`;
    if (e.ms != null) $('duracion').textContent = `${(e.ms / 1000).toFixed(1)} s`;
    if (e.ventana) { ventana = e.ventana; pintarContexto(); }
    actividad('Listo');
    if (ensayo) tauri.core.invoke('informe', { texto: [hilo.innerText, `permisos: ${$('permisos').textContent}`, `modelo: ${$('modelo').textContent}`, `exito: ${e.exito}`].join('\n') });
  },
  cerrado: () => { marcar(false); zanjarTodos('claude se ha cerrado'); actividad('claude se ha cerrado'); anadir(nodo('div', 'err', 'claude se ha cerrado. Pulsa «Sesión nueva».')); },
};

const tauri = window.__TAURI__;
let arrancando = false; // dos arranques a la vez se pisarían
async function arrancar(sinAjustes = false, sesion = null) {
  if (arrancando) return;
  arrancando = true;
  try { await abrir(sinAjustes, sesion); } finally { arrancando = false; }
}
async function abrir(sinAjustes, sesion) {
  abierta = false;
  retomada = sesion;
  hilo.replaceChildren(); permisos.clear(); marcar(false); parado = false;
  actual = null; idActual = null; conTexto = new Set(); contexto = null; ventana = null; pintarContexto();
  try {
    const r = await tauri.core.invoke('arrancar', { sinAjustes, sesion });
    $('carpeta').textContent = visible(r.sin_ajustes ? `${r.carpeta} (sin sus ajustes)` : r.carpeta);
    abierta = !r.pide_confianza;
    if (r.pide_confianza) return preguntarConfianza(r.carpeta);
    for (const m of r.historial ?? []) {
      if (m.quien === 'u') { const u = nodo('div', 'u'); u.append(nodo('b', '', '›'), nodo('span', '', m.texto)); anadir(u); }
      else { const caja = anadir(nodo('div', 'a')); pintarTexto(caja, m.texto); }
    }
    if (r.historial) anadir(nodo('div', 'dim', r.copia ? 'Sesión retomada en una copia: la original se ha usado hace poco y puede seguir abierta.' : 'Sesión retomada.'));
    hilo.scrollTop = hilo.scrollHeight;
    actividad('Listo'); paneles();
  } catch (x) { actividad('Sin claude'); manejar.aviso({ texto: String(x) }); }
}
function preguntarConfianza(carpeta) {
  const caja = nodo('div', 'perm'), botones = nodo('div', 'botones');
  caja.append(nodo('div', '', '¿Confías en esta carpeta?'), nodo('pre', '', visible(carpeta)),
    nodo('p', '', 'Sus ajustes pueden ejecutar órdenes en este equipo sin preguntar. Di que sí solo si la carpeta es tuya.'));
  botones.append(boton('Sí, confío', async () => { try { await tauri.core.invoke('confiar'); await arrancar(false, retomada); await primerMensaje(); } catch (x) { manejar.aviso({ texto: String(x) }); } }),
    boton('No: abrir sin sus ajustes', async () => { await arrancar(true, retomada); await primerMensaje(); }));
  caja.append(botones); anadir(caja); actividad('Esperando tu respuesta');
}
/** El mensaje con el que un lanzador abre la sesión; si antes hay que confiar en la carpeta, espera. */
async function primerMensaje() {
  if (!abierta || retomada) return; // solo en la sesión que abre el lanzador, y ya en marcha
  const t = await tauri.core.invoke('primero');
  if (t) { entrada.value = t; await enviar(); }
}
let abierta = false;
function ajustar() { entrada.style.height = 'auto'; entrada.style.height = `${entrada.scrollHeight}px`; }
async function enviar() {
  const texto = entrada.value.replace(/\s+$/, '');
  if (!texto.trim()) return;
  if (ocupado) { actividad('Espera a que termine o pulsa Parar'); return; } // sin cola: el texto se queda en la caja
  try { await tauri.core.invoke('enviar', { texto }); } catch (x) { manejar.aviso({ texto: String(x) }); return; }
  actual = null;
  marcar(true);
  const u = nodo('div', 'u'); u.append(nodo('b', '', '›'), nodo('span', '', texto)); anadir(u); hilo.scrollTop = hilo.scrollHeight;
  entrada.value = ''; ajustar(); actividad('Enviado…');
}
// Con un lanzador de rol se fuerza el terminal solo en esta ventana (sessionStorage): no pisa la vista guardada.
const enTerminal = sessionStorage.getItem('de_rol') === '1' || localStorage.getItem('vista') !== 'conversacion';
const claveTema = enTerminal ? 'tema-terminal' : 'tema';
function tema(t) { document.body.classList.remove('A', 'B', 'C'); document.body.classList.add(t); localStorage.setItem(claveTema, t); $('tel').open = t !== 'C'; temaTerminal(); }
$('vista').textContent = enTerminal ? 'Vista conversación' : 'Vista terminal';
$('vista').addEventListener('click', () => { const cambiar = () => { localStorage.setItem('vista', enTerminal ? 'conversacion' : 'terminal'); location.reload(); }; if (enTerminal) confirmarSustituir(cambiar); else cambiar(); });

const hace = (s) => s < 3600 ? `${Math.max(1, Math.round(s / 60))} min` : s < 86400 ? `${Math.round(s / 3600)} h` : `${Math.round(s / 86400)} d`;
let retomada = null;
async function pintarSesiones() {
  const lista = await tauri.core.invoke('sesiones');
  $('sesiones').replaceChildren(...lista.map((s) => {
    const b = boton('', () => { if (ocupado) { actividad('Espera a que termine o pulsa Parar'); return; } enTerminal ? abrirTerminal(s.id) : arrancar(false, s.id); });
    b.className = s.id === retomada ? 'ses act' : 'ses'; b.title = visible(s.carpeta);
    b.append(nodo('span', '', visible(s.titulo)), nodo('small', '', visible(`${s.en_uso ? '● ' : ''}${s.carpeta.split('/').pop()} · ${hace(s.hace)}`)));
    return b;
  }));
}
function ficha(cabecera, titulo, detalle) {
  const d = nodo('details', 'ficha'), s = nodo('summary');
  s.append(nodo('small', '', visible(cabecera)), nodo('span', '', visible(titulo)));
  d.append(s, nodo('p', '', visible(detalle)));
  return d;
}
let ultimaTela = '';
async function pintarTelarana() {
  const t = await tauri.core.invoke('telarana');
  const clave = JSON.stringify(t);
  if (clave === ultimaTela) return; // sin cambios: no se cierran las fichas abiertas
  ultimaTela = clave;
  $('tel-n').textContent = t ? t.esperas.length + t.avisos.length : '—';
  $('tel').hidden = !t;
  if (!t) return;
  $('telarana').replaceChildren(...t.avisos.map((a) => ficha(`aviso · ${a.quien}`, a.titulo, a.detalle)),
    ...t.esperas.map((e) => ficha(`${e.tipo} · ${e.quien}`, e.que, e.detalle)));
}
// Cada panel va por su cuenta: con el disco compartido colgado no se acumulan sondeos ni se paran las sesiones.
const sinSolapar = (f) => { let ocupada = false; return async () => { if (ocupada) return; ocupada = true; try { await f(); } catch (x) { manejar.aviso({ texto: String(x) }); } finally { ocupada = false; } }; };
const sondeoSesiones = sinSolapar(pintarSesiones), sondeoTelarana = sinSolapar(pintarTelarana);
const paneles = () => { sondeoSesiones(); sondeoTelarana(); };

document.querySelectorAll('[data-tema]').forEach((b) => b.addEventListener('click', () => tema(b.dataset.tema)));
tema(localStorage.getItem(claveTema) || (enTerminal ? 'B' : 'A'));
entrada.addEventListener('input', ajustar);
entrada.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); enviar(); } });
$('nueva').addEventListener('click', () => (enTerminal ? abrirTerminal() : arrancar()));
$('parar').addEventListener('click', parar);
document.addEventListener('keydown', (e) => { if (e.key === 'Escape') parar(); });
if (tauri) tauri.event.listen('flujo', (m) => manejar[m.payload.t]?.(m.payload)).then(async () => {
  if (await tauri.core.invoke('de_rol')) {
    $('vista').hidden = true;
    if (!enTerminal) { sessionStorage.setItem('de_rol', '1'); return location.reload(); }
  }
  setInterval(paneles, 30000);
  if (enTerminal) return iniciarTerminal();
  paneles();
  await arrancar();
  await primerMensaje();
  ensayo = await tauri.core.invoke('prueba');
  if (ensayo) { entrada.value = ensayo.texto; await enviar(); }
});
