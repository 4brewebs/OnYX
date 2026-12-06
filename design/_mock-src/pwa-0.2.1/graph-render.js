const q = new URLSearchParams(location.search);
const view = q.get('view') || 'grid', mobile = q.get('mobile') === '1', zoom = q.get('zoom') || (mobile ? 'z1' : 'z2');
document.body.dataset.zoom = zoom;
document.getElementById('gb-zoom-level').textContent = { z1: 'Overview', z2: 'Runs', z3: 'Detail' }[zoom];
if (q.get('protan') === '1') { document.getElementById('shell').style.filter = 'url(#protanopia)'; document.getElementById('strip-r').textContent = 'simulación: protanopía (Machado 2009, sev. 1,0) · filtro SVG feColorMatrix'; }
else if (mobile) document.getElementById('strip-r').textContent = '360 × 740 · móvil';
const $ = id => document.getElementById(id);
const colIdx = t => COLS.indexOf(t) + 2;

// estante: chips de herramientas
for (const [n, appr] of TOOLS) { const b = h('button', 'gb-chip', n); b.type = 'button'; b.setAttribute('aria-pressed', 'false'); if (appr) b.append(h('span', 'tag', '🔒︎ approval')); $('chips-tools').append(b); }

// leyenda de estados
const lg = $('legend'); lg.append(h('li', 'gb-legend-title', 'States'));
for (const k of ['ok', 'dedup', 'error', 'denied', 'running', 'waiting', 'orphan']) {
  const s = STATES[k]; const li = h('li'); const sw = h('span', 'sw'); sw.dataset.state = k; sw.setAttribute('aria-hidden', 'true');
  li.append(sw, h('span', 'lt', s.g + ' ' + s.t), h('span', 'ld', '· ' + s.long)); lg.append(li);
}

// rejilla
const grid = $('gb-grid');
grid.style.setProperty('--cols', COLS.length);
const heads = h('div', 'gb-colheads'); heads.setAttribute('role', 'row');
heads.append(attr(h('span', 'gb-corner', 'Lane'), { role: 'columnheader' }));
let prev = null;
for (const t of COLS) {
  const c = h('span', ''); c.setAttribute('role', 'columnheader');
  const tick = t === 'now' ? NOW : t;
  const label = t === 'now' ? 'now · t' + NOW : (MILESTONES.includes(t) ? '' : 't' + t);
  if (t !== 'now' && MILESTONES.includes(t)) { const b = h('button', 'ms', '◆ t' + t); b.type = 'button'; c.append(b); } else c.append(document.createTextNode(label));
  if (prev != null && tick - prev > 1) c.append(h('span', 'gb-gap', '⋯ +' + (tick - prev) + ' ticks'));
  prev = tick; heads.append(c);
}
grid.append(heads);
let selKey = null;
for (const row of ROWS) {
  const r = h('div', 'gb-row'); r.setAttribute('role', 'row'); r.dataset.row = row.id;
  const rh = h('span', 'gb-rowhead'); rh.setAttribute('role', 'rowheader');
  const glyph = row.lane === 'llm' ? '❝' : row.lane === 'calls' ? '▶' : '?';
  if (mobile) { rh.append(h('span', '', glyph + ' ' + row.short)); } else { rh.append(attr(h('span', 'g', glyph), { 'aria-hidden': 'true' }), h('span', '', row.head + (row.agent ? ' · ' + row.agent : ''))); }
  r.append(rh);
  for (const it of row.items) {
    const a = colIdx(it.from), b = it.to != null ? colIdx(it.to) : a;
    const cell = h('div', 'gb-cell'); cell.setAttribute('role', 'gridcell'); cell.style.gridColumn = a + ' / ' + (b + 1);
    if (it.selected) { cell.setAttribute('aria-selected', 'true'); selKey = it.key; }
    const n = h('button', 'gb-node'); n.type = 'button'; n.dataset.lane = it.lane; n.dataset.key = it.key; if (it.state) n.dataset.state = it.state; if (it.group) n.dataset.group = it.group;
    const st = it.state && STATES[it.state];
    const g = it.glyph || (it.lane === 'llm' ? '❝' : '▶');
    const l1 = h('span', 'z2');
    l1.append(attr(h('span', 'gb-glyph', g), { 'aria-hidden': 'true' }), h('span', 'gb-label', it.label));
    n.append(l1);
    if (st && !it.group) n.append(h('span', 'gb-state', it.stateText || (st.g + ' ' + st.t)));
    if (it.group && st) n.append(h('span', 'gb-state', st.g + ' 12 ok'));
    if (it.sub && (it.group || it.lane === 'llm' || zoom === 'z3' || true)) n.append(h('span', 'gb-sub', it.sub));
    // Z1
    const z1 = it.group ? '×' + it.group : (st ? st.g : g);
    n.append(h('span', 'z1', (it.lane === 'llm' && !it.group ? '❝' : '') + (it.lane === 'llm' && it.group ? '❝' + z1 : (it.lane !== 'llm' ? z1 : ''))));
    n.setAttribute('aria-label', it.label + (st ? ', ' + st.t : '') + ', ' + it.key);
    cell.append(n); r.append(cell);
  }
  grid.append(r);
}
// cursor de scrub (previsualización del hito t3139)
const cur = h('div', 'gb-cursor'); cur.append(h('span', '', '▲ scrub t3139')); grid.append(cur);

// inspector
function buildInspector() {
  const f = document.createDocumentFragment();
  f.append(h('p', 'gb-insp-h', '', h('span', '', 'fs_edit · call #41 · t3143')));
  f.append(h('p', 'gb-insp-sub', 'agent #1 openonyx-1 · lane Tool calls'));
  const bd = h('p', '', ''); bd.append(h('span', 'gb-badge', '✖ error · tool_error')); f.append(bd);
  const dl = h('dl', 'gb-dl'); dl.style.marginTop = '8px';
  for (const [k, v] of [['call', '#41 · t3143'], ['reply', '#42 · tool_error']]) dl.append(h('dt', '', k), h('dd', '', v));
  f.append(dl);
  const d1 = h('details', ''); d1.open = true; d1.append(h('summary', '', 'Call'), h('pre', '', 'fs_edit {"path": "stats.py",\n "old_text": "    return sum(...)",\n "new_text": "    if not values: ..."}'));
  const d2 = h('details', ''); d2.open = true; d2.append(h('summary', '', 'Result · error'), h('pre', '', 'old_text not found in stats.py (0 matches).'));
  f.append(d1, d2);
  // vecinos radio 1
  const nb = h('section', 'gb-nb'); nb.setAttribute('aria-labelledby', 'nb-title');
  nb.append(attr(h('h3', 'gb-sec', 'Neighbors · radius 1'), { id: 'nb-title' }));
  nb.append(h('p', 'gb-nb-center', '', attr(h('span', '', '● '), { 'aria-hidden': 'true' }), h('b', '', 'fs_edit · call #41'), h('span', 'gb-nb-dim', ' (selected node)')));
  const groups = [
    ['◀', 'Incoming', 'agent.has_memory', [['◆', 'agent #1 openonyx-1', 'agent · waiting']]],
    ['⇢', 'Derived', 'not graph edges: pairing / mem_tool', [['▶', 'reply #42 · tool_error', 'memory · t3143'], ['▣', 'fs_edit', 'tool · needs approval']]],
  ];
  for (const [gl, dir, rel, items] of groups) {
    const gh = h('h4', 'gb-nb-h', '', attr(h('span', '', gl + ' '), { 'aria-hidden': 'true' }), h('span', '', dir + ' · ' + rel + ' · ' + items.length));
    nb.append(gh);
    if (!items.length) { nb.append(h('p', 'gb-nb-none', 'none')); continue; }
    const ul = h('ul', 'gb-nb-list'); ul.setAttribute('role', 'list');
    for (const [ig, name, kind] of items) { const li = h('li'); const b = h('button', 'gb-link'); b.type = 'button'; b.append(attr(h('span', '', ig + ' '), { 'aria-hidden': 'true' }), h('b', '', name), h('span', 'gb-nb-dim', ' · ' + kind)); li.append(b); ul.append(li); }
    nb.append(ul);
  }
  f.append(nb);
  const act = h('div', 'gb-act'); const bt = h('button', 'gb-btn', 'View at this tick'); bt.type = 'button'; act.append(bt); f.append(act);
  return f;
}
$('gb-insp-body').append(buildInspector());

// lista
const lw = $('view-list');
const tb = h('table', 'gb-list'); tb.setAttribute('aria-label', 'Agent events, in order');
tb.append(h('caption', '', 'Same events as the grid, one row each · groups folded · sorted by tick'));
const th = h('thead', '', '', h('tr', '', '', h('th', '', 'Tick'), h('th', '', 'Lane'), h('th', '', 'Agent'), h('th', '', 'Event'), h('th', '', 'State'), h('th', '', 'Summary')));
const tbd = h('tbody');
for (const e of LIST) {
  const tr = h('tr'); if (e.sel) tr.setAttribute('aria-selected', 'true');
  const laneTxt = { llm: 'LLM', calls: 'Tool calls', unplaced: 'Unplaced' }[e.lane];
  const nm = h('td', 'nm' + (e.group ? ' grp' : ''), '', attr(h('span', 'gl', e.glyph), { 'aria-hidden': 'true' }), document.createTextNode((e.group ? '▸ ' : '') + e.name));
  const stc = h('td'); const s = STATES[e.state];
  stc.append(h('span', 'gb-chipstate', e.state === 'none' ? '—' : (e.stateText || s.g + ' ' + s.t))); stc.firstChild.dataset.state = e.state;
  tr.append(h('td', 'tk', e.t), h('td', '', laneTxt), h('td', 'ag', e.ag), nm, stc, h('td', 'sm', e.sm));
  tbd.append(tr);
}
tb.append(th, tbd); lw.append(tb);

// conmutador y modo
if (view === 'list') { $('view-grid').style.display = 'none'; lw.style.display = 'block'; $('seg-grid').setAttribute('aria-pressed', 'false'); $('seg-list').setAttribute('aria-pressed', 'true'); $('zoom-grp').style.opacity = '.45'; $('zoom-lbl').textContent = 'Zoom (grid only)'; $('gb-zoom-level').textContent = '—'; $('zoom-grp').querySelectorAll('button').forEach(b => b.disabled = true); }
// móvil: pie en una fila + «More»; hoja de Inspector
if (mobile) {
  document.querySelector('[data-cat=tools]').open = false;
  const mo = $('gb-more-m'); mo.style.display = ''; 
  for (const id of ['gb-live-tick', 'gb-milestones', 'gb-rewind-btn', 'gb-fork-btn']) { $(id).style.display = 'none'; }
  const body = h('div', ''); body.style.cssText = 'display:flex;gap:8px;padding:8px 0;flex-wrap:wrap';
  const bb = (t, cls) => { const b = h('button', 'gb-act-btn ' + cls, t); b.type = 'button'; return b; };
  body.append(bb('Rewind to tick 3139', 'gb-act-rewind'), bb('Fork from tick 3139', 'gb-act-fork'));
  mo.append(body);
  $('gb-sheet-host').append(h('div', 'gb-insp-body', '', buildInspector()));
  $('gb-sheet-host').querySelector('.gb-insp-body').querySelector('#nb-title')?.removeAttribute('id');
  $('gb-live-btn').lastChild.textContent = ' LIVE';
}
// posición del cursor de scrub y scroll
requestAnimationFrame(() => {
  const heads = [...document.querySelectorAll('.gb-colheads [role=columnheader]')];
  const c4 = heads[1 + COLS.indexOf(3139)];
  cur.style.insetInlineStart = (c4.offsetLeft - 1) + 'px';
  if (mobile) { const sc = $('gb-scroller'); sc.scrollLeft = sc.scrollWidth; cur.style.display = 'none'; }
  if (mobile && q.get('sheet') !== '0') $('gb-insp-sheet').showModal();
});
