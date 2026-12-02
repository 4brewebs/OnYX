// openOnyx Glass-Box Graph (SDD-12 Fase 3) — isolated read-only viewer.
// 100% DOM-safe (createElement + textContent + setAttribute only).
// Compatible with strict CSP `script-src 'self'; require-trusted-types-for 'script'`:
// no inline scripts, no eval, no dynamic styles.

(() => {
  'use strict';

  const dom = {
    statusDot: document.getElementById('gb-status-dot'),
    statusLabel: document.getElementById('gb-status-label'),
    tickLabel: document.getElementById('gb-tick-label'),
    modePill: document.getElementById('gb-mode-pill'),
    degradedWarn: document.getElementById('gb-degraded-warn'),
    stage: document.getElementById('gb-stage'),
    svg: document.getElementById('gb-svg'),
    world: document.getElementById('gb-world'),
    empty: document.getElementById('gb-empty'),
    zoomHud: document.getElementById('gb-zoom-hud'),
    inspector: document.getElementById('gb-inspector'),
    inspTitle: document.getElementById('gb-insp-title'),
    inspClose: document.getElementById('gb-insp-close'),
    inspBody: document.getElementById('gb-insp-body'),
    liveBtn: document.getElementById('gb-live-btn'),
    liveTick: document.getElementById('gb-live-tick'),
  };

  // ── Estado unidireccional (SDD-12 §6.2) ──────────────────────────────────
  // Actualizado exclusivamente vía setState(patch); el redibujado se agrupa
  // en requestAnimationFrame por 4 zonas independientes.
  const state = {
    mode: 'live', // 'live' | 'historical' (el histórico lo conecta Fase 4)
    connected: false,
    liveTick: 0,
    viewedTick: 0,
    topology: null,
    selectedId: null,
    selectedDetail: null,
    filters: {},
    viewport: { x: 0, y: 0, scale: 1 },
    fitted: false,
  };
  let rafPending = false;

  function setState(patch) {
    Object.assign(state, patch);
    if (!rafPending) {
      rafPending = true;
      requestAnimationFrame(() => {
        rafPending = false;
        renderHeader();
        renderSvgCanvas();
        renderInspector();
        renderScrubber();
      });
    }
  }

  // Mismo token de tema que la PWA de chat (`onyx_theme` compartida).
  try {
    const saved = localStorage.getItem('onyx_theme') || 'auto';
    if (saved === 'dark' || saved === 'light') {
      document.documentElement.setAttribute('data-theme', saved);
    }
  } catch (_) {}

  // ── Utilidades SVG ───────────────────────────────────────────────────────
  const SVG_NS = 'http://www.w3.org/2000/svg';

  function el(tag, attrs) {
    const n = document.createElementNS(SVG_NS, tag);
    for (const [k, v] of Object.entries(attrs || {})) n.setAttribute(k, v);
    return n;
  }

  function clamp(v, lo, hi) {
    return Math.min(hi, Math.max(lo, v));
  }

  function isMobile() {
    return window.matchMedia('(max-width: 767px)').matches;
  }

  // ── Layout determinista (SDD-12 §6.3) ───────────────────────────────────
  // Escritorio: 3 columnas fijas — 0: workspace+file, 1: agentes,
  // 2: memoria agrupada por turno (call → observe) + bloque de tools.
  // Móvil: flujo vertical Agentes → Memoria colapsada → Archivos/Herramientas.
  const CARD_W = 340;
  const CARD_H = 58;
  const GAP = 14;
  const LANE_PAD_TOP = 64;
  const DESKTOP_LANES = [
    { x: 40, title: 'Workspace · Files' },
    { x: 460, title: 'Agents' },
    { x: 880, title: 'Memory · Tools' },
  ];
  const CANVAS_W = 880 + CARD_W + 40;

  function memorySort(a, b) {
    const rank = (n) => (n.kind === 'mem_call' ? 0 : n.kind === 'mem_observe' ? 1 : 2);
    return rank(a) - rank(b) || a.id - b.id;
  }

  function groupTurns(mems) {
    const turns = new Map();
    for (const m of mems) {
      const seq = m.mem_seq == null ? m.id : m.mem_seq;
      if (!turns.has(seq)) turns.set(seq, []);
      turns.get(seq).push(m);
    }
    for (const arr of turns.values()) arr.sort(memorySort);
    return [...turns.entries()].sort((a, b) => a[0] - b[0]);
  }

  function layoutDesktop(topo) {
    const nodes = topo.nodes;
    const lane0 = nodes.filter((n) => n.lane === 0).sort((a, b) => a.id - b.id);
    const lane1 = nodes.filter((n) => n.lane === 1).sort((a, b) => a.id - b.id);
    const mems = nodes.filter((n) => n.lane === 2 && n.kind !== 'tool').sort((a, b) => a.id - b.id);
    const tools = nodes.filter((n) => n.kind === 'tool').sort((a, b) => a.id - b.id);

    const cards = [];
    const labels = [];
    let h0 = LANE_PAD_TOP;
    for (const n of lane0) {
      cards.push({ node: n, x: DESKTOP_LANES[0].x, y: h0 });
      h0 += CARD_H + GAP;
    }
    let h1 = LANE_PAD_TOP;
    for (const n of lane1) {
      cards.push({ node: n, x: DESKTOP_LANES[1].x, y: h1 });
      h1 += CARD_H + GAP;
    }
    let h2 = LANE_PAD_TOP;
    for (const [seq, arr] of groupTurns(mems)) {
      labels.push({ text: 'turn ' + seq, x: DESKTOP_LANES[2].x, y: h2, cls: 'gb-turn-label' });
      h2 += 18;
      for (const n of arr) {
        cards.push({ node: n, x: DESKTOP_LANES[2].x, y: h2 });
        h2 += CARD_H + GAP;
      }
    }
    if (tools.length) {
      labels.push({ text: 'tools', x: DESKTOP_LANES[2].x, y: h2, cls: 'gb-turn-label' });
      h2 += 18;
      for (const n of tools) {
        cards.push({ node: n, x: DESKTOP_LANES[2].x, y: h2 });
        h2 += CARD_H + GAP;
      }
    }
    for (const lane of DESKTOP_LANES) {
      labels.unshift({ text: lane.title, x: lane.x, y: 28, cls: 'gb-lane-label' });
    }
    const height = Math.max(h0, h1, h2, LANE_PAD_TOP + CARD_H) + 24;
    return { cards, labels, width: CANVAS_W, height };
  }

  function layoutMobile(topo) {
    const nodes = topo.nodes;
    const agents = nodes.filter((n) => n.lane === 1).sort((a, b) => a.id - b.id);
    const mems = nodes.filter((n) => n.lane === 2 && n.kind !== 'tool').sort((a, b) => a.id - b.id);
    const filesTools = nodes
      .filter((n) => n.lane === 0 || n.kind === 'tool')
      .sort((a, b) => a.id - b.id);

    const x = 16;
    const w = Math.min(480, Math.max(280, (window.innerWidth || 360) - 32));
    const cards = [];
    const labels = [];
    let y = 40;

    labels.push({ text: 'Agents', x, y: 24, cls: 'gb-lane-label' });
    for (const n of agents) {
      cards.push({ node: n, x, y, w });
      y += CARD_H + GAP;
    }

    labels.push({ text: 'Memory (collapsed)', x, y: y + 8, cls: 'gb-lane-label' });
    y += 28;
    for (const [seq, arr] of groupTurns(mems)) {
      cards.push({ node: arr[0], x, y, w, collapsed: arr, turn: seq });
      y += CARD_H + GAP;
    }

    labels.push({ text: 'Files & Tools', x, y: y + 8, cls: 'gb-lane-label' });
    y += 28;
    for (const n of filesTools) {
      cards.push({ node: n, x, y, w });
      y += CARD_H + GAP;
    }
    return { cards, labels, width: x + w + 16, height: y + 16 };
  }

  function relClass(rel) {
    if (rel.includes('memory')) return 'rel-memory';
    if (rel.includes('tool')) return 'rel-tool';
    if (rel.includes('approval')) return 'rel-approval';
    if (rel.includes('delegat')) return 'rel-delegate';
    return '';
  }

  function edgeGeometry(a, b) {
    const aw = a.w || CARD_W;
    const bw = b.w || CARD_W;
    if (b.x >= a.x + aw) {
      // Horizontal: borde derecho → borde izquierdo (Bézier).
      const x1 = a.x + aw;
      const y1 = a.y + CARD_H / 2;
      const x2 = b.x - 6;
      const y2 = b.y + CARD_H / 2;
      const dx = Math.max(36, (x2 - x1) * 0.45);
      return {
        d: `M ${x1} ${y1} C ${x1 + dx} ${y1}, ${x2 - dx} ${y2}, ${x2} ${y2}`,
        arrow: `M ${x2 + 8} ${y2} L ${x2 - 1} ${y2 - 4.5} L ${x2 - 1} ${y2 + 4.5} Z`,
      };
    }
    // Vertical (móvil): borde inferior → borde superior.
    const x1 = a.x + aw / 2;
    const y1 = a.y + CARD_H;
    const x2 = b.x + bw / 2;
    const y2 = b.y - 6;
    const dy = Math.max(28, (y2 - y1) * 0.45);
    return {
      d: `M ${x1} ${y1} C ${x1} ${y1 + dy}, ${x2} ${y2 - dy}, ${x2} ${y2}`,
      arrow: `M ${x2} ${y2 + 8} L ${x2 - 4.5} ${y2 - 1} L ${x2 + 4.5} ${y2 - 1} Z`,
    };
  }

  function nodeSub(n) {
    const bits = [n.kind];
    if (n.state) bits.push(n.state);
    if (n.mem_seq != null) bits.push('seq ' + n.mem_seq);
    if (n.mem_tick != null) bits.push('@t' + n.mem_tick);
    if (n.badges.includes('dirty')) bits.push('dirty');
    return bits.join(' · ');
  }

  function fitLabel(text) {
    return text.length > 34 ? text.slice(0, 33) + '…' : text;
  }

  function drawCard(world, c, neigh) {
    const n = c.node;
    const w = c.w || CARD_W;
    const selected = state.selectedId === n.id;
    const dim = neigh != null && !neigh.has(n.id);

    const classes = ['gb-node'];
    if (selected) classes.push('is-selected');
    if (dim) classes.push('is-dimmed');
    if (n.badges.includes('dedup_stub')) classes.push('has-dedup');
    if (n.badges.includes('approval_pending')) classes.push('has-approval');
    if (n.badges.includes('requires_approval')) classes.push('has-needs-approval');

    const g = el('g', {
      class: classes.join(' '),
      transform: `translate(${c.x} ${c.y})`,
      'aria-label': fitLabel(n.label),
    });
    g.appendChild(el('rect', { class: 'gb-node-box', width: w, height: CARD_H, rx: 12, ry: 12 }));
    g.appendChild(
      el('rect', {
        class: 'gb-node-accent gb-kind-' + n.kind,
        x: 0,
        y: 0,
        width: 5,
        height: CARD_H,
        rx: 2.5,
      })
    );

    const label = el('text', { class: 'gb-node-label', x: 16, y: 24 });
    label.textContent = c.collapsed ? 'turn ' + c.turn : fitLabel(n.label);
    g.appendChild(label);

    const sub = el('text', { class: 'gb-node-sub', x: 16, y: 42 });
    sub.textContent = c.collapsed
      ? c.collapsed.length + (c.collapsed.length === 1 ? ' memory · call → observe' : ' memories · call → observe')
      : nodeSub(n);
    g.appendChild(sub);

    if (n.badges.includes('dedup_stub')) {
      const badge = el('text', { class: 'gb-badge-dedup', x: w - 12, y: 42, 'text-anchor': 'end' });
      badge.textContent = 'dedup @t' + (n.dedup_since_tick == null ? '?' : n.dedup_since_tick);
      g.appendChild(badge);
    }
    if (n.badges.includes('dirty')) {
      g.appendChild(el('circle', { class: 'gb-dirty-dot', cx: w - 14, cy: 16, r: 5 }));
    }

    g.addEventListener('click', () => onNodeClick(n));
    world.appendChild(g);
  }

  function renderSvgCanvas() {
    const world = dom.world;
    while (world.firstChild) world.removeChild(world.firstChild);

    const vp = state.viewport;
    world.setAttribute('transform', `translate(${vp.x} ${vp.y}) scale(${vp.scale})`);

    const topo = state.topology;
    dom.empty.hidden = !!(topo && topo.nodes.length);
    if (!topo || !topo.nodes.length) {
      dom.zoomHud.textContent = '100%';
      return;
    }

    const mobile = isMobile();
    const layout = mobile ? layoutMobile(topo) : layoutDesktop(topo);

    // Fit inicial único: centra el lienzo completo en el primer frame.
    if (!state.fitted) {
      const rect = dom.stage.getBoundingClientRect();
      const scale = clamp(Math.min(rect.width / layout.width, rect.height / layout.height, 1) * 0.94, 0.1, 1);
      setState({
        fitted: true,
        viewport: {
          x: (rect.width - layout.width * scale) / 2,
          y: (rect.height - layout.height * scale) / 2,
          scale,
        },
      });
    }

    const pos = new Map();
    for (const c of layout.cards) pos.set(c.node.id, c);

    // Vecinos del nodo seleccionado (para resaltar el camino conectado).
    let neigh = null;
    if (state.selectedId != null) {
      neigh = new Set([state.selectedId]);
      for (const e of topo.edges) {
        if (e.src === state.selectedId) neigh.add(e.dst);
        if (e.dst === state.selectedId) neigh.add(e.src);
      }
    }

    for (const e of topo.edges) {
      const a = pos.get(e.src);
      const b = pos.get(e.dst);
      if (!a || !b) continue;
      const hot = neigh != null && (e.src === state.selectedId || e.dst === state.selectedId);
      const dim = neigh != null && !hot;
      const base = 'gb-edge ' + relClass(e.rel) + (hot ? ' is-hot' : '') + (dim ? ' is-dim' : '');
      const geo = edgeGeometry(a, b);
      world.appendChild(el('path', { d: geo.d, class: base }));
      world.appendChild(el('path', { d: geo.arrow, class: base + ' gb-edge-arrow' }));
    }

    for (const l of layout.labels) {
      const t = el('text', { x: l.x, y: l.y, class: l.cls });
      t.textContent = l.text;
      world.appendChild(t);
    }

    for (const c of layout.cards) drawCard(world, c, neigh);

    dom.zoomHud.textContent = Math.round(vp.scale * 100) + '%';
  }

  // ── Inspector ────────────────────────────────────────────────────────────
  function renderInspector() {
    dom.inspBody.textContent = '';
    const d = state.selectedDetail;
    if (!d) {
      dom.inspTitle.textContent = 'Inspector';
      const p = document.createElement('p');
      p.className = 'gb-insp-hint';
      p.textContent = isMobile()
        ? 'Toca un nodo para inspeccionar sus propiedades saneadas.'
        : 'Select a node to inspect its sanitized properties.';
      dom.inspBody.appendChild(p);
      return;
    }
    dom.inspTitle.textContent = 'Concept #' + d.id + ' @t' + d.tick;

    const props = document.createElement('div');
    props.className = 'gb-props';
    for (const [k, v] of Object.entries(d.props || {})) {
      const row = document.createElement('div');
      row.className = 'gb-prop';
      const keyEl = document.createElement('span');
      keyEl.className = 'gb-prop-key';
      keyEl.textContent = k;
      const valEl = document.createElement('span');
      valEl.className = 'gb-prop-val';
      valEl.textContent = typeof v === 'string' ? v : JSON.stringify(v);
      row.appendChild(keyEl);
      row.appendChild(valEl);
      props.appendChild(row);
    }
    dom.inspBody.appendChild(props);

    if (d.truncated) {
      const note = document.createElement('p');
      note.className = 'gb-trunc-note';
      note.textContent = '…field truncated to 16 KiB by the projector (deterministic budget).';
      dom.inspBody.appendChild(note);
    }

    if (d.links && d.links.length) {
      const h = document.createElement('h3');
      h.className = 'gb-insp-sub';
      h.textContent = 'Outgoing links';
      dom.inspBody.appendChild(h);
      for (const l of d.links) {
        const row = document.createElement('div');
        row.className = 'gb-link-row';
        row.textContent = l.rel + ' → #' + l.dst;
        dom.inspBody.appendChild(row);
      }
    }
  }

  // ── Cabecera y scrubber ──────────────────────────────────────────────────
  function renderHeader() {
    dom.statusDot.className = 'gb-dot ' + (state.connected ? 'is-on' : 'is-off');
    dom.statusLabel.textContent = state.connected ? 'stream live' : 'reconnecting…';
    dom.tickLabel.textContent = 't ' + state.viewedTick;
    dom.modePill.hidden = state.mode === 'live';
    dom.degradedWarn.hidden = !(state.topology && state.topology.degraded);
  }

  function renderScrubber() {
    // Fase 3: solo estado live. Milestones, slider y rewind/fork llegan en
    // Fase 4 conectando /milestones, /tick/{n} y POST /api/v1/command.
    dom.liveTick.textContent = 'Live: tick ' + state.liveTick;
  }

  // ── SSE (GraphSubscriberGuard del servidor) ──────────────────────────────
  let stream = null;

  function closeStream() {
    if (stream) {
      stream.close();
      stream = null;
    }
    setState({ connected: false });
  }

  function openStream() {
    if (stream) stream.close();
    const es = new EventSource('/api/v1/graph/events');
    stream = es;
    es.addEventListener('topology', (e) => {
      try {
        const data = JSON.parse(e.data);
        setState({
          connected: true,
          topology: data,
          liveTick: data.tick,
          viewedTick: data.tick,
          mode: 'live',
        });
      } catch (_) {}
    });
    es.onopen = () => setState({ connected: true });
    es.onerror = () => setState({ connected: false });
  }

  // Ciclo de vida móvil (SDD-12 §6.5): pagehide libera el guard RAII al
  // instante; visibilitychange cierra al pasar a hidden y reconecta al volver
  // (cold-start recupera la última topología).
  window.addEventListener('pagehide', closeStream);
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'hidden') closeStream();
    else openStream();
  });

  // ── Detalle de concepto (503 → reintento único respetando Retry-After) ──
  let detailGen = 0;

  async function fetchDetail(id, retriesLeft) {
    const gen = ++detailGen;
    try {
      const res = await fetch('/api/v1/graph/concept/' + encodeURIComponent(String(id)), {
        credentials: 'same-origin',
      });
      if (gen !== detailGen) return;
      if (res.status === 503) {
        if (retriesLeft > 0) {
          const retryAfter = Number(res.headers.get('Retry-After')) || 0.35;
          setTimeout(() => {
            if (gen === detailGen && state.selectedId === id) fetchDetail(id, retriesLeft - 1);
          }, Math.max(350, retryAfter * 1000));
        }
        return;
      }
      if (res.status === 404) {
        if (state.selectedId === id) setState({ selectedDetail: null });
        return;
      }
      if (!res.ok) return;
      const detail = await res.json();
      if (gen === detailGen && state.selectedId === id) setState({ selectedDetail: detail });
    } catch (_) {
      /* stream offline: se conserva el inspector actual */
    }
  }

  function onNodeClick(n) {
    if (panMoved > 8) return; // era un pan, no un tap/click
    setState({ selectedId: n.id, selectedDetail: null });
    if (isMobile()) dom.inspector.classList.add('is-open');
    fetchDetail(n.id, 1);
  }

  // ── Pan / zoom (pointer events: mouse + táctil, sin setPointerCapture para
  //   no interferir con el click de selección de nodos) ────────────────────
  const pointers = new Map();
  let pinchBase = null;
  let panMoved = 0;

  dom.svg.addEventListener('pointerdown', (e) => {
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    panMoved = 0;
    if (pointers.size === 2) {
      const [a, b] = [...pointers.values()];
      pinchBase = {
        dist: Math.hypot(a.x - b.x, a.y - b.y) || 1,
        scale: state.viewport.scale,
        mid: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 },
      };
    }
    dom.svg.classList.add('is-grabbing');
  });

  window.addEventListener('pointermove', (e) => {
    if (!pointers.has(e.pointerId)) return;
    const prev = pointers.get(e.pointerId);
    const cur = { x: e.clientX, y: e.clientY };
    pointers.set(e.pointerId, cur);
    panMoved += Math.abs(cur.x - prev.x) + Math.abs(cur.y - prev.y);
    const vp = state.viewport;
    if (pointers.size === 1 && pinchBase === null) {
      setState({
        viewport: { x: vp.x + (cur.x - prev.x), y: vp.y + (cur.y - prev.y), scale: vp.scale },
      });
    } else if (pointers.size === 2 && pinchBase) {
      const [a, b] = [...pointers.values()];
      const dist = Math.hypot(a.x - b.x, a.y - b.y) || 1;
      const rect = dom.svg.getBoundingClientRect();
      const mx = pinchBase.mid.x - rect.left;
      const my = pinchBase.mid.y - rect.top;
      const scale = clamp(pinchBase.scale * (dist / pinchBase.dist), 0.2, 4);
      const k = scale / vp.scale;
      setState({
        viewport: { x: mx - (mx - vp.x) * k, y: my - (my - vp.y) * k, scale },
      });
    }
  });

  function endPointer(e) {
    pointers.delete(e.pointerId);
    if (pointers.size < 2) pinchBase = null;
    if (pointers.size === 0) dom.svg.classList.remove('is-grabbing');
  }
  window.addEventListener('pointerup', endPointer);
  window.addEventListener('pointercancel', endPointer);

  dom.stage.addEventListener(
    'wheel',
    (e) => {
      e.preventDefault();
      const rect = dom.svg.getBoundingClientRect();
      const mx = e.clientX - rect.left;
      const my = e.clientY - rect.top;
      const vp = state.viewport;
      const scale = clamp(vp.scale * Math.exp(-e.deltaY * 0.0012), 0.2, 4);
      const k = scale / vp.scale;
      setState({
        viewport: { x: mx - (mx - vp.x) * k, y: my - (my - vp.y) * k, scale },
      });
    },
    { passive: false }
  );

  // ── Controles ────────────────────────────────────────────────────────────
  dom.inspClose.addEventListener('click', () => {
    dom.inspector.classList.remove('is-open');
    setState({ selectedId: null, selectedDetail: null });
  });

  dom.liveBtn.addEventListener('click', () => {
    setState({ mode: 'live', viewedTick: state.liveTick });
  });

  openStream();
})();
